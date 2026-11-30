//! `readSessionEvents` e2e: the protocol event ledger is a real, persisted
//! append-only log written by the turn itself.
//!
//! Properties asserted here (the ones consumers depend on):
//! 1. a created session starts with `session.created`;
//! 2. a real turn records `turn.started` (with the prompt), `message.upserted`,
//!    `part.upserted`/`part.delta` and `turn.completed` (with the answer);
//! 3. `seq` is strictly increasing and starts at 1;
//! 4. `afterSeq` filters and `limit` keeps the last N (TS `slice(-limit)`);
//! 5. the ledger survives a host restart with the same `seq` values.
use crate::common;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::{text_sse, ScriptedResponder};
use nc_code_host::provider_config::ProviderConfig;
use nc_code_host::HostServer;
use serde_json::{json, Value};
use std::sync::Arc;

fn envelope(
    command_type: &str,
    command_id: &str,
    session_id: Option<&str>,
    payload: Value,
) -> Value {
    json!({
        "type": command_type,
        "commandId": command_id,
        "clientId": "events-e2e",
        "sessionId": session_id,
        "payload": payload,
        "issuedAt": 1_700_000_000_000.0,
    })
}

async fn send(server: &Arc<HostServer>, id: u64, method: &str, params: Value) -> Option<Value> {
    let line = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string();
    let (response, _) = server.handle_line(&line).await;
    response.and_then(|line| serde_json::from_str::<Value>(&line).ok())
}

fn session_event_types(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| {
            event
                .get("type")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_records_a_persisted_paginated_event_ledger() {
    let (_responder, port) = ScriptedResponder::spawn(vec![text_sse("EVENT-PROOF")]);
    let base: PathBuf =
        std::env::temp_dir().join(format!("zcode-session-events-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let workspace = base.join("workspace");
    let data_dir = base.join("data");
    std::fs::create_dir_all(&workspace).expect("workspace");
    std::fs::create_dir_all(&data_dir).expect("data");
    let config_path = base.join("provider.json");
    std::fs::write(
        &config_path,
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

    let provider = ProviderConfig::load(&config_path).expect("provider config");
    let (server, _outbox) = HostServer::new(
        workspace.clone(),
        data_dir.clone(),
        Some(provider),
        true,
        vec![],
        nc_code_host::nc_tools::NcToolset::Curated,
    )
    .expect("host");
    server.set_inline_responses(true);

    let created = send(
        &server,
        1,
        "v4/command",
        envelope("createSession", "cmd-create", None, json!({})),
    )
    .await
    .expect("createSession");
    let session_id = created["result"]["result"]["sessionId"]
        .as_str()
        .expect("session id")
        .to_string();

    let _ = send(
        &server,
        2,
        "v4/command",
        envelope(
            "sendText",
            "cmd-turn",
            Some(&session_id),
            json!({"text": "say hi"}),
        ),
    )
    .await;

    let deadline = Instant::now() + Duration::from_secs(30);
    let mut events: Vec<Value> = Vec::new();
    while Instant::now() < deadline {
        events = server
            .session_events(&session_id, 0, None)
            .expect("session events");
        if events
            .iter()
            .any(|event| event["type"] == json!("turn.completed"))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let types = session_event_types(&events);
    assert_eq!(types.first().map(String::as_str), Some("session.created"));
    for expected in [
        "turn.started",
        "message.upserted",
        "part.upserted",
        "turn.completed",
    ] {
        assert!(
            types.iter().any(|kind| kind == expected),
            "missing {expected} in {types:?}"
        );
    }

    // seq is the protocol seq: contiguous from 1.
    for (index, event) in events.iter().enumerate() {
        assert_eq!(event["seq"].as_u64(), Some(index as u64 + 1));
        assert_eq!(event["sessionId"], json!(session_id));
        assert!(event["eventId"].as_str().is_some_and(|id| !id.is_empty()));
    }

    let turn_started = events
        .iter()
        .find(|event| event["type"] == json!("turn.started"))
        .expect("turn.started");
    assert_eq!(turn_started["payload"]["input"], json!("say hi"));
    assert_eq!(turn_started["payload"]["turnNumber"], json!(1));

    let user_message = events
        .iter()
        .find(|event| {
            event["type"] == json!("message.upserted") && event["payload"]["type"] == json!("user")
        })
        .expect("user message");
    assert_eq!(user_message["payload"]["content"], json!("say hi"));

    let completed = events
        .iter()
        .find(|event| event["type"] == json!("turn.completed"))
        .expect("turn.completed");
    assert_eq!(completed["payload"]["response"], json!("EVENT-PROOF"));
    assert_eq!(completed["payload"]["resultType"], json!("success"));

    // afterSeq: strictly newer events only.
    let after = turn_started["seq"].as_u64().unwrap();
    let newer = server
        .session_events(&session_id, after, None)
        .expect("after seq");
    assert!(newer
        .iter()
        .all(|event| event["seq"].as_u64().unwrap() > after));
    assert!(!session_event_types(&newer)
        .iter()
        .any(|kind| kind == "turn.started"));

    // limit keeps the last N (TS `slice(-limit)`).
    let limited = server
        .session_events(&session_id, 0, Some(2))
        .expect("limit");
    assert_eq!(limited.len(), 2);
    assert_eq!(limited, events[events.len() - 2..].to_vec());

    // Persistence: a fresh host over the same data dir replays the same ledger.
    drop(server);
    let provider = ProviderConfig::load(&config_path).expect("provider config");
    let (restarted, _outbox) = HostServer::new(
        workspace,
        data_dir,
        Some(provider),
        true,
        vec![],
        nc_code_host::nc_tools::NcToolset::Curated,
    )
    .expect("restart");
    restarted.set_inline_responses(true);
    let replayed = restarted
        .session_events(&session_id, 0, None)
        .expect("replayed events");
    assert!(
        replayed.len() >= events.len(),
        "restart must keep the ledger: {} >= {}",
        replayed.len(),
        events.len()
    );
    assert_eq!(&replayed[..events.len()], events.as_slice());
    assert!(session_event_types(&replayed)
        .iter()
        .any(|kind| kind == "session.resumed"));
    let last_seq = events.last().unwrap()["seq"].as_u64().unwrap();
    assert!(
        replayed
            .iter()
            .skip(events.len())
            .all(|event| event["seq"].as_u64().unwrap() > last_seq),
        "post-restart events continue the sequence"
    );

    let _ = std::fs::remove_dir_all(&base);
}
