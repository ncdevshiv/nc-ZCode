//! Channel-level tests: the `terminal` service driven through the real
//! `nc_code_channels` registry and connection runtime with the exact message shapes the
//! TypeScript client sends (`ProxyChannel.toService` → positional argument array,
//! `listen(name, arg)` for `onDynamic…` events).
//!
//! The registry/connection are per-test (channel identity must be isolated), but the
//! `TerminalService` is the process-wide warmed one from `common` — its shell spawn
//! is the expensive part, and these tests only assert wire behaviour, not global
//! terminal-map state.

mod common;

use std::sync::Arc;
use std::time::Duration;

use nc_code_channels::{ChannelConnection, ChannelContext, ChannelRegistry, ClientMode};
use nc_code_rpc::{ChannelMessage, WireValue};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio::time::timeout;

use common::shared_service;

struct Harness {
    connection: ChannelConnection,
    outbound: mpsc::UnboundedReceiver<Vec<u8>>,
    /// The shared warmed service, re-registered under this test's own registry.
    service: Arc<nc_code_services_terminal::TerminalService>,
    registry: Arc<ChannelRegistry>,
}

fn harness_with(service: Arc<nc_code_services_terminal::TerminalService>) -> Harness {
    let registry = Arc::new(ChannelRegistry::new());
    registry
        .register("terminal", service.clone())
        .expect("the terminal channel registers once");
    let (sender, receiver) = mpsc::unbounded_channel();
    let connection = ChannelConnection::new(
        Arc::clone(&registry),
        ChannelContext::new("conn-terminal", ClientMode::DesktopContinuous),
        sender,
    );
    Harness {
        connection,
        outbound: receiver,
        service,
        registry,
    }
}

/// Most tests only need the wire behaviour; give them the warm shared service.
async fn harness() -> Harness {
    harness_with(shared_service().await)
}

fn promise(id: u32, method: &str, args: Vec<WireValue>) -> Vec<u8> {
    ChannelMessage::Promise {
        id,
        channel: "terminal".to_string(),
        method: method.to_string(),
        arg: WireValue::Array(args),
    }
    .encode()
}

/// A no-argument direct call still sends `undefined`, like the raw channel client.
fn promise_no_args(id: u32, method: &str) -> Vec<u8> {
    ChannelMessage::Promise {
        id,
        channel: "terminal".to_string(),
        method: method.to_string(),
        arg: WireValue::Undefined,
    }
    .encode()
}

fn event_listen(id: u32, method: &str, arg: WireValue) -> Vec<u8> {
    ChannelMessage::EventListen {
        id,
        channel: "terminal".to_string(),
        method: method.to_string(),
        arg,
    }
    .encode()
}

async fn next_message(harness: &mut Harness, budget: Duration) -> Option<ChannelMessage> {
    let payload = timeout(budget, harness.outbound.recv())
        .await
        .ok()
        .flatten()?;
    Some(ChannelMessage::decode(&payload).expect("outbound payload decodes"))
}

/// Waits for the `PromiseSuccess` carrying the `create` result.
async fn create_terminal(harness: &mut Harness, request_id: u32, cols: u32, rows: u32) -> Value {
    harness
        .connection
        .handle_payload(&promise(
            request_id,
            "create",
            vec![WireValue::Json(json!({ "cols": cols, "rows": rows }))],
        ))
        .expect("dispatch create");
    loop {
        match next_message(harness, Duration::from_secs(30)).await {
            Some(ChannelMessage::PromiseSuccess { id, data }) if id == request_id => {
                let WireValue::Json(value) = data else {
                    panic!("create returns an object");
                };
                return value;
            }
            Some(ChannelMessage::PromiseError { id, data }) if id == request_id => {
                panic!("create failed: {data}");
            }
            // Other frames may be interspersed during the waiting period (subscription push, etc.): skipped, the timeout will still be reported by the None branch.
            Some(_) => continue,
            None => panic!("no response for create"),
        }
    }
}

#[tokio::test]
async fn initialize_is_sent_immediately_and_the_channel_is_registered() {
    let mut harness = harness().await;
    assert!(harness.registry.contains("terminal"));
    assert_eq!(harness.registry.names(), vec!["terminal".to_string()]);

    harness.connection.start().expect("start");
    let message = next_message(&mut harness, Duration::from_secs(5))
        .await
        .expect("initialize frame");
    assert_eq!(message, ChannelMessage::Initialize);
}

#[tokio::test]
async fn registering_the_same_channel_twice_is_a_startup_error() {
    let registry = Arc::new(ChannelRegistry::new());
    let service = shared_service().await;
    registry
        .register("terminal", service.clone())
        .expect("first registration");
    let error = registry
        .register("terminal", service)
        .expect_err("duplicate registration must fail");
    assert_eq!(error.name, "terminal");
}

#[tokio::test]
async fn create_write_resize_and_dispose_round_trip_over_the_connection() {
    let mut harness = harness().await;
    harness.connection.start().expect("start");
    let initialize = next_message(&mut harness, Duration::from_secs(5)).await;
    assert_eq!(initialize, Some(ChannelMessage::Initialize));

    let created = create_terminal(&mut harness, 0, 96, 28).await;
    let id = created["id"].as_str().expect("id").to_string();
    // The service is shared across this binary's tests, so ids keep counting up;
    // pinning the exact value would be asserting fixture state, not product
    // behaviour. What matters: ids are unique non-empty strings.
    assert!(!id.is_empty(), "create must assign a terminal id");
    assert!(!created["shell"].as_str().expect("shell").is_empty());

    // onDynamicData is subscribed with the terminal id as the listen argument.
    harness
        .connection
        .handle_payload(&event_listen(
            1,
            "onDynamicData",
            WireValue::String(id.clone()),
        ))
        .expect("dispatch listen");

    // ConPTY asks for a cursor-position report (ESC[6n) while the console starts;
    // PSReadLine blocks until it gets ESC[1;1R. A real client answers automatically,
    // so the test must too - otherwise the shell never processes the queued `exit`.
    let warm_up = next_message(&mut harness, Duration::from_secs(30)).await;
    let _ = warm_up; // banner bytes (may arrive in any number of frames)
    harness
        .connection
        .handle_payload(&promise(
            2,
            "write",
            vec![WireValue::Json(json!({ "id": &id, "data": "\u{1b}[1;1R" }))],
        ))
        .expect("dispatch cursor report");
    // The child answers, so the connection must emit EventFire frames for id 1.
    harness
        .connection
        .handle_payload(&promise(
            3,
            "write",
            vec![WireValue::Json(json!({ "id": &id, "data": "exit\r" }))],
        ))
        .expect("dispatch write");

    let mut saw_exit_prompt = false;
    let mut saw_write_response = false;
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < deadline && !(saw_exit_prompt && saw_write_response) {
        let Some(message) = next_message(&mut harness, Duration::from_secs(10)).await else {
            break;
        };
        match message {
            ChannelMessage::EventFire { id: listener, data } => {
                assert_eq!(listener, 1, "events carry the listen id");
                let WireValue::String(text) = data else {
                    panic!("onDynamicData payload must be a string, got {data:?}");
                };
                if !text.is_empty() {
                    saw_exit_prompt = true;
                }
            }
            ChannelMessage::PromiseSuccess { id: request, data } => {
                if request == 2 || request == 3 || request == 4 {
                    assert_eq!(data, WireValue::Undefined, "write resolves to undefined");
                    saw_write_response = true;
                }
            }
            other => panic!("unexpected frame: {other:?}"),
        }
    }
    assert!(saw_exit_prompt, "no PTY output reached the connection");
    assert!(saw_write_response, "no response for write");

    harness
        .connection
        .handle_payload(&promise(
            4,
            "resize",
            vec![WireValue::Json(
                json!({ "id": &id, "cols": 64, "rows": 16 }),
            )],
        ))
        .expect("dispatch resize");
    // Shell 响应 resize 时可能先发异步 PTY 输出（如实测到的 ESC[6n 光标查询），
    // 再回到 ack。与上方 write 循环同口径：跳过期间的 EventFire，直到 resize 的
    // PromiseSuccess（或超时失败），不得假设 ack 一定是下一帧。
    let mut resized = None;
    let resize_deadline = std::time::Instant::now() + Duration::from_secs(10);
    while resized.is_none() && std::time::Instant::now() < resize_deadline {
        match next_message(&mut harness, Duration::from_secs(10)).await {
            Some(ChannelMessage::PromiseSuccess { id: 4, data }) => resized = Some(data),
            Some(ChannelMessage::PromiseSuccess { id: 3, .. }) => continue,
            Some(ChannelMessage::PromiseError { id: 4, data }) => {
                panic!("resize failed: {data}")
            }
            Some(ChannelMessage::EventFire { .. }) => continue,
            Some(other) => panic!("unexpected frame: {other:?}"),
            None => break,
        }
    }
    assert_eq!(
        resized,
        Some(WireValue::Undefined),
        "resize must resolve to undefined"
    );
    assert_eq!(
        harness.service.terminal_size(&id),
        Some((64, 16)),
        "the resize went through to the PTY"
    );

    // The shell exits, so the exit subscription (id 4) reports the status once.
    harness
        .connection
        .handle_payload(&event_listen(
            5,
            "onDynamicExit",
            WireValue::String(id.clone()),
        ))
        .expect("dispatch exit listen");
    // …which was started above; if it already ended the listener is gone like in TS.
    harness
        .connection
        .handle_payload(&promise(
            6,
            "dispose",
            vec![WireValue::Json(json!({ "id": &id }))],
        ))
        .expect("dispatch dispose");
    // The exit-write ack (id 3) can still be queued ahead of the dispose ack.
    let mut disposed = None;
    for _ in 0..10 {
        match next_message(&mut harness, Duration::from_secs(15)).await {
            Some(ChannelMessage::PromiseSuccess { id: 6, data }) => {
                disposed = Some(ChannelMessage::PromiseSuccess { id: 6, data });
                break;
            }
            Some(ChannelMessage::PromiseSuccess { .. }) => continue,
            Some(ChannelMessage::EventFire { .. }) => continue,
            Some(other) => panic!("unexpected frame: {other:?}"),
            None => break,
        }
    }
    assert!(
        matches!(disposed, Some(ChannelMessage::PromiseSuccess { id: 6, .. })),
        "dispose must resolve, got {disposed:?}"
    );
    assert_eq!(harness.service.open_count(), 0);

    // Writing to a disposed terminal is the TypeScript `Terminal not found` error.
    harness
        .connection
        .handle_payload(&promise(
            7,
            "write",
            vec![WireValue::Json(json!({ "id": &id, "data": "x" }))],
        ))
        .expect("dispatch write after dispose");
    let mut error = None;
    for _ in 0..10 {
        match next_message(&mut harness, Duration::from_secs(5)).await {
            Some(ChannelMessage::PromiseError { id: 7, data }) => {
                error = Some(data);
                break;
            }
            Some(ChannelMessage::PromiseSuccess { .. }) => continue,
            Some(ChannelMessage::EventFire { .. }) => continue,
            Some(other) => panic!("unexpected frame: {other:?}"),
            None => break,
        }
    }
    let error = error.expect("PromiseError for the disposed terminal");
    assert_eq!(error["name"], json!("Error"));
    assert_eq!(error["message"], json!(format!("Terminal not found: {id}")));
}

#[tokio::test]
async fn unknown_methods_fail_like_the_typescript_channel() {
    let mut harness = harness().await;
    harness.connection.start().expect("start");
    let _ = next_message(&mut harness, Duration::from_secs(5)).await;

    harness
        .connection
        .handle_payload(&promise_no_args(7, "launchNuclearMissile"))
        .expect("dispatch");
    match next_message(&mut harness, Duration::from_secs(10)).await {
        Some(ChannelMessage::PromiseError { id, data }) => {
            assert_eq!(id, 7);
            assert_eq!(data["name"], json!("Error"));
            assert_eq!(
                data["message"],
                json!("Method not found: launchNuclearMissile")
            );
        }
        other => panic!("expected PromiseError, got {other:?}"),
    }

    // Bad arguments keep the ZodError name the argument kit produces.
    harness
        .connection
        .handle_payload(&promise(
            8,
            "create",
            vec![WireValue::Json(json!({ "cols": 80 }))],
        ))
        .expect("dispatch");
    match next_message(&mut harness, Duration::from_secs(10)).await {
        Some(ChannelMessage::PromiseError { id, data }) => {
            assert_eq!(id, 8);
            assert_eq!(data["name"], json!("ZodError"));
        }
        other => panic!("expected a ZodError-shaped rejection, got {other:?}"),
    }
}

#[tokio::test]
async fn listening_to_an_unknown_event_is_dropped_silently() {
    let mut harness = harness().await;
    harness.connection.start().expect("start");
    let _ = next_message(&mut harness, Duration::from_secs(5)).await;

    harness
        .connection
        .handle_payload(&event_listen(
            9,
            "onDynamicMystery",
            WireValue::String("0".into()),
        ))
        .expect("dispatch");
    assert_eq!(
        next_message(&mut harness, Duration::from_millis(500)).await,
        None,
        "EventListen failures produce no frame, matching the TS server"
    );
}

#[tokio::test]
async fn an_unregistered_channel_fails_fast() {
    let mut harness = harness().await;
    harness.connection.start().expect("start");
    let _ = next_message(&mut harness, Duration::from_secs(5)).await;

    harness
        .connection
        .handle_payload(
            &ChannelMessage::Promise {
                id: 10,
                channel: "pty".to_string(),
                method: "create".to_string(),
                arg: WireValue::Array(vec![WireValue::Json(json!({ "cols": 80, "rows": 24 }))]),
            }
            .encode(),
        )
        .expect("dispatch");
    match next_message(&mut harness, Duration::from_secs(5)).await {
        Some(ChannelMessage::PromiseError { id, data }) => {
            assert_eq!(id, 10);
            assert_eq!(data["name"], json!("Unknown channel"));
        }
        other => panic!("expected the fail-fast Unknown channel error, got {other:?}"),
    }
}
