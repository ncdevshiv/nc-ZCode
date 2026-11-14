//! Event-surface proof: every event declared by the TypeScript service inventory
//! must be recognized by the Rust channel's `listen` dispatch.
//!
//! The runtime channel probe calls members as promises, so an event name it sends
//! looks like `Method not found` even when `EventListen` handles it. This test
//! closes that gap with the real dispatch: an event is either subscribed (`Ok`) or
//! rejected for its arguments — never with `Event not found`.
//!
//! Argument shape: events take different params (`operationId`, `sessionId`,
//! `workspace`, ...). One benign superset object is passed; an invalid-argument
//! rejection is acceptable and explicit, a missing event is not.

use std::collections::BTreeSet;

use nc_code_channels::{ChannelContext, ClientMode};
use nc_code_rpc::WireValue;
use serde_json::{json, Value};

const WORKSPACE_PATH: &str = ".";

/// Events whose product surface is explicitly removed by a boundary spec (cloud
/// share / remote connection / telemetry relay / CUA host). They are allowed to
/// be absent from `listen`; everything else must be recognized.
const BOUNDARY_EVENTS: &[&str] = &[
    "conversation-share.onDynamicImportProgress",
    "conversation-share.onDynamicPublishProgress",
    "prompt-attachment-transfer.onDynamicProgress",
    "zcode-agent.onDynamicConversationTelemetryFact",
    "zcode-agent.onDynamicCuaPermissionObservation",
    "zcode-agent.onDynamicMcpResourceSamples",
    "zcode-agent.onDynamicMcpTelemetry",
    "zcode-agent.onDynamicProcessResourceSample",
    "zcode-agent.onDynamicSessionEvent",
    "zcode-agent.onDynamicSessionRuntimePreferencesRequest",
    "zcode-agent.onDynamicToolExecResource",
];

fn inventory() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fixtures")
        .join("service-channels.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    serde_json::from_str(&raw).expect("inventory json")
}

fn event_arg() -> Value {
    json!({
        "workspacePath": WORKSPACE_PATH,
        "workspaceIdentity": WORKSPACE_PATH,
        "workspace": {
            "workspacePath": WORKSPACE_PATH,
            "workspaceIdentity": WORKSPACE_PATH,
            "workspaceKey": WORKSPACE_PATH
        },
        "sessionId": "probe-session",
        "taskId": "probe-task",
        "operationId": "probe-operation",
        "subscriptionId": "probe-subscription",
        "connectionId": "probe-connection"
    })
}

#[tokio::test]
async fn every_inventory_event_is_recognized_by_listen() {
    let root = std::env::temp_dir().join(format!("zcode-event-surface-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("data dir");
    let backend = nc_code_app::build(nc_code_service_core::AppPaths::new(
        root.clone(),
        root.clone(),
    ))
    .expect("build");
    let ctx = ChannelContext::new("event-surface", ClientMode::DesktopContinuous);

    let inventory = inventory();
    let mut checked = 0usize;
    let mut missing = Vec::new();
    let mut channels = BTreeSet::new();
    for service in inventory["services"]
        .as_array()
        .cloned()
        .unwrap_or_default()
    {
        let Some(channel_name) = service["channelName"].as_str() else {
            continue;
        };
        let Some(channel) = backend.registry.get(channel_name) else {
            continue;
        };
        channels.insert(channel_name.to_string());
        for method in service["methods"].as_array().cloned().unwrap_or_default() {
            let event = method["name"].as_str().unwrap_or_default();
            let role = method["role"].as_str().unwrap_or_default();
            if !role.contains("event") {
                continue;
            }
            let qualified = format!("{channel_name}.{event}");
            if BOUNDARY_EVENTS.contains(&qualified.as_str()) {
                continue;
            }
            checked += 1;
            if let Err(error) = channel
                .listen(&ctx, event, WireValue::Json(event_arg()))
                .await
            {
                let message = error.to_string();
                if message.contains("Event not found") {
                    missing.push(format!("{channel_name}.{event}"));
                }
                assert!(
                    !message.is_empty(),
                    "{channel_name}.{event}: an error must say why"
                );
            }
        }
    }

    assert!(
        missing.is_empty(),
        "events not recognized by listen: {missing:?}"
    );
    assert!(
        checked >= 20,
        "inventory must expose the event surface (checked {checked})"
    );
    assert!(channels.len() >= 10, "checked channels: {channels:?}");
    let _ = std::fs::remove_dir_all(&root);
}
