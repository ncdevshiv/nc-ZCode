//! sessions-index 订阅面 e2e（spec rust-backend-replacement §4.6）。
//!
//! 2026-11-14 之前这条路是死的：UI 的 sessions-index 订阅从不带 sessionId，而 host
//! 的 conversation subscribe 第一行就要求它（`params.sessionId: required string`），
//! 内置的 sessions-index 投影在 RPC 分发层不可达。本测试从真实 stdio 分发面证明：
//! 按 topic 订阅（无 sessionId）→ snapshot+initial；createSession → `session.upserted`
//! delta；他连接 resync → notOwned；本连接 forceSnapshot resync → recovery snapshot。
//!
//! 读取带超时：被测路径哪天阻塞的话，测试必须失败，而不是把整个套件挂住。

use crate::common;
use common::HostProcess;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

fn spawn_line_reader(
    stdout: std::io::BufReader<std::process::ChildStdout>,
) -> mpsc::Receiver<Value> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let stdout = stdout;
        for line in stdout.lines().map_while(Result::ok) {
            if line.trim().is_empty() {
                continue;
            }
            let parsed: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
            if tx.send(parsed).is_err() {
                return;
            }
        }
    });
    rx
}

fn send_line(stdin: &mut std::process::ChildStdin, request: &Value) {
    let line = serde_json::to_string(request).expect("serialize request");
    stdin
        .write_all(line.as_bytes())
        .and_then(|_| stdin.write_all(b"\n"))
        .and_then(|_| stdin.flush())
        .expect("write request");
}

fn recv_within(rx: &mpsc::Receiver<Value>, what: &str) -> Value {
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(line) => line,
        Err(error) => panic!("{what} never arrived within 5s: {error}"),
    }
}

fn request(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

#[test]
fn sessions_index_topic_serves_the_sidebar_task_list() {
    let base = std::env::temp_dir().join(format!("zcode-host-six-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let workspace = base.join("workspace");
    let data_dir = base.join("data");
    std::fs::create_dir_all(&workspace).expect("workspace");
    std::fs::create_dir_all(&data_dir).expect("data dir");

    let mut process = HostProcess::spawn_without_provider_config(&workspace, &data_dir, false, &[]);
    let mut stdin = process.stdin();
    let rx = spawn_line_reader(process.stdout());

    // host 的 identity = workspace 路径原样（identity_key(None, path)）。
    let topic = format!("sessions-index/{}", workspace.to_string_lossy());

    // 1) 无 sessionId、按 topic 订阅。修复前这里必然 `params.sessionId: required string`。
    send_line(
        &mut stdin,
        &request(
            1,
            "v4/conversation/subscribe",
            json!({
                "topic": topic,
                "connectionId": "conn-six-1",
                "clientMode": "desktop-continuous",
                "runtimePolicy": "existing-only"
            }),
        ),
    );
    let response = recv_within(&rx, "sessions-index subscribe response");
    assert_eq!(response["id"].as_u64(), Some(1), "{response}");
    assert!(
        response.get("error").is_none(),
        "sessions-index subscribe must not require sessionId: {response}"
    );
    let ack = &response["result"]["ack"];
    assert_eq!(
        ack["mode"],
        json!("snapshot"),
        "fresh workspace must snapshot: {response}"
    );
    let subscription_id = ack["subscriptionId"]
        .as_str()
        .expect("subscriptionId")
        .to_string();
    assert!(
        subscription_id.starts_with("six-"),
        "sessions-index subscription ids are six-prefixed: {subscription_id}"
    );

    // 2) initial snapshot 帧（全新 workspace，还没有会话）。deliveryKind 在 params 顶层。
    let frame = recv_within(&rx, "sessions-index initial snapshot frame");
    let delivered = &frame["params"];
    assert_eq!(delivered["deliveryKind"], json!("initial"), "{frame}");
    assert_eq!(delivered["frame"]["topic"], json!(topic), "{frame}");
    assert_eq!(
        delivered["frame"]["payload"]["kind"],
        json!("snapshot"),
        "{frame}"
    );
    assert_eq!(
        delivered["frame"]["payload"]["snapshot"]["sessions"],
        json!([]),
        "{frame}"
    );

    // 3) 创建会话 → 侧栏投影必须出现该会话的 session.upserted delta。
    send_line(
        &mut stdin,
        &request(
            2,
            "v4/command",
            json!({
                "type": "createSession",
                "commandId": "cmd-six-create",
                "clientId": "e2e",
                "sessionId": null,
                "payload": {},
                "issuedAt": 1_700_000_000_000.0
            }),
        ),
    );
    let response = recv_within(&rx, "createSession response");
    let session_id = response["result"]["result"]["sessionId"]
        .as_str()
        .expect("session id")
        .to_string();

    // ticker 500ms 一跳；逐帧找 upserted，超时由 recv_within 兜底。
    let mut upserted = Value::Null;
    for _ in 0..40 {
        let line = recv_within(&rx, "sessions-index delta frame");
        let payload = &line["params"]["frame"]["payload"];
        if payload["kind"] != json!("deltas") {
            continue;
        }
        let deltas = payload["deltas"].as_array().cloned().unwrap_or_default();
        if let Some(found) = deltas.iter().find(|delta| {
            delta["op"] == json!("session.upserted")
                && delta["session"]["sessionId"] == json!(session_id)
        }) {
            upserted = found.clone();
            break;
        }
    }
    assert_eq!(
        upserted["op"],
        json!("session.upserted"),
        "session creation must reach the sessions-index projection: {upserted}"
    );
    assert_eq!(
        upserted["session"]["sessionId"],
        json!(session_id),
        "{upserted}"
    );

    // 4) 他连接的 resync → notOwned（与 conversation resync 同语义，客户端据此自愈）。
    send_line(
        &mut stdin,
        &request(
            3,
            "v4/conversation/resync",
            json!({
                "topic": topic,
                "connectionId": "conn-other",
                "subscriptionId": subscription_id,
                "forceSnapshot": true
            }),
        ),
    );
    let response = recv_within(&rx, "foreign-connection resync response");
    assert_eq!(
        response["error"]["message"],
        json!("fault.subscription.notOwned"),
        "{response}"
    );

    // 5) 本连接 forceSnapshot resync → recovery snapshot 帧必须真实到达。
    send_line(
        &mut stdin,
        &request(
            4,
            "v4/conversation/resync",
            json!({
                "topic": topic,
                "connectionId": "conn-six-1",
                "subscriptionId": subscription_id,
                "forceSnapshot": true
            }),
        ),
    );
    let response = recv_within(&rx, "forceSnapshot resync response");
    assert_eq!(
        response["result"]["ack"]["mode"],
        json!("snapshot"),
        "{response}"
    );
    let frame = recv_within(&rx, "recovery snapshot frame");
    let delivered = &frame["params"];
    assert_eq!(delivered["deliveryKind"], json!("recovery"), "{frame}");
    assert_eq!(
        delivered["frame"]["payload"]["kind"],
        json!("snapshot"),
        "{frame}"
    );
    let sessions = delivered["frame"]["payload"]["snapshot"]["sessions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        sessions.iter().any(|s| s["sessionId"] == json!(session_id)),
        "recovery snapshot must contain the created session: {sessions:?}"
    );

    // 6) 退订后再 resync → notOwned（订阅已随退订消失）。
    send_line(
        &mut stdin,
        &request(
            5,
            "v4/conversation/unsubscribe",
            json!({
                "topic": topic,
                "connectionId": "conn-six-1",
                "subscriptionId": subscription_id
            }),
        ),
    );
    let response = recv_within(&rx, "unsubscribe response");
    assert!(
        response.get("error").is_none(),
        "unsubscribe must succeed: {response}"
    );
    send_line(
        &mut stdin,
        &request(
            6,
            "v4/conversation/resync",
            json!({
                "topic": topic,
                "connectionId": "conn-six-1",
                "subscriptionId": subscription_id,
                "forceSnapshot": true
            }),
        ),
    );
    let response = recv_within(&rx, "post-unsubscribe resync response");
    assert_eq!(
        response["error"]["message"],
        json!("fault.subscription.notOwned"),
        "resync after unsubscribe must be rejected: {response}"
    );

    drop(process);
    let _ = std::fs::remove_dir_all(&base);
}
