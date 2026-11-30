//! Cold-resume vs a dangling permission interaction — regression test for the
//! "stuck approval" fix.
//!
//! Scenario: a tool permission is opened and the user never answers; the host process
//! dies; a new host cold-resumes the session from the durable store and a fresh
//! subscriber subscribes.
//!
//! Before the fix, the transcript kept the tool row in `pendingApproval` while the
//! in-memory interaction registry (empty after restart) could never answer the stale
//! `approvalInteractionId`: Confirm was an idempotent no-op and the dialog never closed.
//!
//! The fix settles interrupted rows fail-closed to `cancelled` during cold resume, so
//! the snapshot is authoritative: no dangling approval link, no dead dialog.
//!
//! A watchdog thread force-exits the process if a blocking read never returns — the
//! point of this test is to observe the restored surface, not to hang the suite.

use crate::common;
use common::{
    command_envelope, deltas_from_frame, text_sse, tool_use_sse, Client, HostProcess,
    ScriptedResponder,
};
use serde_json::{json, Value};
use std::time::Duration;

fn temp_base(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "zcode-host-perm-resume-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn write_provider_config(port: u16, path: &std::path::Path) {
    std::fs::write(
        path,
        json!({
            "kind": "anthropic",
            "baseUrl": format!("http://127.0.0.1:{port}"),
            "apiKey": "test-key-not-a-real-credential",
            "model": "test-model",
            "maxTokens": 1024,
        })
        .to_string(),
    )
    .expect("provider config");
}

fn write_input() -> Value {
    json!({"file_path": "notes.txt", "content": "created by the native host\n"})
}

fn client_for(process: &mut HostProcess) -> Client {
    Client {
        id_counter: 0,
        stdin: process.stdin(),
        stdout: process.stdout(),
        pending: std::collections::VecDeque::new(),
    }
}

#[test]
fn stale_pending_approval_is_settled_fail_closed_on_cold_resume() {
    // Watchdog: this test intentionally probes a surface that may go quiet; never hang the suite.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(75));
        eprintln!("[perm-resume] watchdog: test did not finish in 75s; exiting");
        std::process::exit(101);
    });

    let (_provider, port) = ScriptedResponder::spawn(vec![
        tool_use_sse("Write", &write_input()),
        text_sse("written after approval"),
    ]);
    let base_dir = temp_base("dangling");
    let workspace = base_dir.join("workspace");
    let data_dir = base_dir.join("data");
    std::fs::create_dir_all(&workspace).expect("workspace");
    std::fs::create_dir_all(&data_dir).expect("data dir");
    let config_path = base_dir.join("provider.json");
    write_provider_config(port, &config_path);

    // ── host #1: open the permission ask and leave it unanswered ──
    let mut process = HostProcess::spawn(&workspace, &data_dir, &config_path, false);
    let mut client = client_for(&mut process);
    let id = client.send(
        "v4/command",
        command_envelope("createSession", "cmd-create", None, json!({})),
    );
    let session_id = client.response(id)["result"]["result"]["sessionId"]
        .as_str()
        .expect("session id")
        .to_string();
    let id = client.send(
        "v4/conversation/subscribe",
        json!({
            "sessionId": session_id,
            "connectionId": "conn-1",
            "clientMode": "desktop-continuous"
        }),
    );
    client.response(id);
    let id = client.send(
        "v4/command",
        command_envelope(
            "sendText",
            "cmd-ask",
            Some(&session_id),
            json!({"text": "create notes.txt"}),
        ),
    );
    assert_eq!(client.response(id)["result"]["status"], json!("accepted"));

    let sid1 = format!("conn-1:conversation/{session_id}");
    let mut interaction_id = String::new();
    for _ in 0..400 {
        let line = client.next_line();
        if line["params"]["frame"]["subscriptionId"].as_str() != Some(sid1.as_str()) {
            continue;
        }
        let found = deltas_from_frame(&line).iter().find_map(|delta| {
            let row = delta.get("row")?;
            (row["status"].as_str() == Some("pendingApproval")).then(|| {
                row["approvalInteractionId"]
                    .as_str()
                    .unwrap_or("")
                    .to_string()
            })
        });
        if let Some(linked) = found.filter(|linked| !linked.is_empty()) {
            interaction_id = linked;
            break;
        }
    }
    assert!(
        !interaction_id.is_empty(),
        "host #1 must open the permission ask (pendingApproval row with an approval link)"
    );
    eprintln!("[perm-resume] host #1 opened interaction {interaction_id}");

    // The 10ms flush ticker persists the projection; give it a moment, then kill the
    // host exactly while the permission is still pending (the user never answered).
    std::thread::sleep(Duration::from_millis(500));
    drop(client);
    drop(process);

    // ── host #2: cold resume from the same durable store ──
    // The provider config is a one-shot secret file the host unlinks after reading;
    // write a fresh one so the resumed host starts configured the same way.
    write_provider_config(port, &config_path);
    let mut process = HostProcess::spawn(&workspace, &data_dir, &config_path, false);
    let mut client = client_for(&mut process);
    let id = client.send(
        "v4/conversation/subscribe",
        json!({
            "sessionId": session_id,
            "connectionId": "conn-2",
            "clientMode": "desktop-continuous"
        }),
    );
    let subscribe_ack = client.response(id);
    eprintln!("[perm-resume] host #2 subscribe ack: {subscribe_ack}");

    // A fresh subscriber gets a full snapshot frame; decode the authoritative surface.
    let sid2 = format!("conn-2:conversation/{session_id}");
    let mut snapshot: Value = Value::Null;
    for _ in 0..120 {
        let line = client.next_line();
        if line["params"]["frame"]["subscriptionId"].as_str() != Some(sid2.as_str()) {
            continue;
        }
        let payload = &line["params"]["frame"]["payload"];
        if payload["kind"] == json!("snapshot") {
            snapshot = payload["snapshot"].clone();
            break;
        }
        eprintln!("[perm-resume] pre-snapshot frame: {line}");
    }
    assert!(
        snapshot.is_object(),
        "the restored host must send a snapshot frame for a fresh subscriber"
    );
    let rows: Vec<Value> = snapshot["rows"]["window"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let pending_interactions = snapshot["pendingInteractions"].as_array().cloned();
    eprintln!(
        "[perm-resume] snapshot pendingInteractions: {}",
        snapshot["pendingInteractions"]
    );
    eprintln!("[perm-resume] snapshot rows ({}): {rows:?}", rows.len());

    // FIX: the interrupted tool row is settled to a terminal state during cold resume.
    let restored_row = rows
        .iter()
        .find(|row| row["kind"] == json!("toolCall") && row["toolName"] == json!("Write"))
        .cloned()
        .expect("the restored transcript must keep the Write tool row");
    eprintln!("[perm-resume] restored Write row: {restored_row}");
    assert_eq!(
        restored_row["status"],
        json!("cancelled"),
        "the interrupted tool row must be settled fail-closed on resume: {restored_row}"
    );
    assert!(
        restored_row.get("approvalInteractionId").is_none(),
        "a terminal row must not carry the dangling approval link: {restored_row}"
    );
    assert!(
        pending_interactions
            .iter()
            .flatten()
            .all(|item| item["interactionId"] != json!(interaction_id)),
        "the dead interaction must not be re-armed after resume: {}",
        snapshot["pendingInteractions"]
    );

    // A late Confirm click on the now-dead interaction is still an idempotent ACK,
    // but the authoritative rows stay settled (no dead dialog, no tool execution).
    let id = client.send(
        "v4/command",
        command_envelope(
            "resolveInteraction",
            "cmd-resolve",
            Some(&session_id),
            json!({
                "interactionId": interaction_id,
                "answer": {"optionId": "allowOnce"}
            }),
        ),
    );
    let ack = client.response(id);
    eprintln!("[perm-resume] resolve ack: {ack}");
    assert_eq!(
        ack["result"]["status"],
        json!("accepted"),
        "late resolve is idempotent-success: {ack}"
    );

    std::thread::sleep(Duration::from_millis(500));
    let id = client.send(
        "v4/conversation/rowsRange",
        json!({"sessionId": session_id, "limit": 200}),
    );
    let rows_after = client.response(id)["result"]["rows"]
        .as_array()
        .cloned()
        .expect("rows query");
    let tool_row = rows_after
        .iter()
        .find(|row| row["kind"] == json!("toolCall") && row["toolName"] == json!("Write"))
        .expect("the Write tool row must still exist");
    eprintln!("[perm-resume] Write row after resolve: {tool_row}");
    assert_eq!(
        tool_row["status"],
        json!("cancelled"),
        "the row must stay settled after a late resolve: {tool_row}"
    );
    assert!(
        !workspace.join("notes.txt").exists(),
        "the cancelled tool must not run"
    );
}
