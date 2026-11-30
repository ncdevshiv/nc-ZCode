//! The packaged composition root builds a registry with the live channel families.

use nc_code_channels::{CancelToken, ChannelContext, ClientMode};
use nc_code_rpc::WireValue;
use serde_json::json;

#[test]
fn app_crate_builds_the_live_registry() {
    let root = std::env::temp_dir().join(format!("zcode-app-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("data dir");
    let backend = nc_code_app::build(nc_code_service_core::AppPaths::new(
        root.clone(),
        root.clone(),
    ))
    .expect("build");
    assert!(backend.registry.get("zcode-agent").is_some());
    assert!(backend.registry.get("zcode-session").is_some());
    assert!(backend.registry.get("media-preview").is_some());
    assert!(backend.registry.get("settings-sync").is_some());
    assert!(backend.registry.get("device-sync-state").is_some());
    assert!(backend.registry.get("source-server").is_some());
    assert!(backend.registry.get("user-config-sync").is_some());
    assert!(backend.registry.get("source-server-workspace").is_some());
    let _ = std::fs::remove_dir_all(&root);
}

/// The device-sync-state channel must be real end-to-end through the packaged registry:
/// an initial read is empty, a recorded push result is returned and then read back.
#[tokio::test]
async fn device_sync_state_channel_round_trips_a_push_result() {
    let root = std::env::temp_dir().join(format!("zcode-app-ds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("data dir");
    let backend = nc_code_app::build(nc_code_service_core::AppPaths::new(
        root.clone(),
        root.clone(),
    ))
    .expect("build");
    let channel = backend
        .registry
        .get("device-sync-state")
        .expect("device-sync-state registered");
    let ctx = ChannelContext::new("device-sync-state", ClientMode::DesktopContinuous);

    // Initially no device has synced.
    let WireValue::Json(initial) = channel
        .call(&ctx, "getDeviceSyncStates", vec![], CancelToken::new())
        .await
        .expect("getDeviceSyncStates")
    else {
        panic!("initial read should be JSON")
    };
    assert_eq!(initial, json!({}));

    // Record a successful push to a source server.
    let WireValue::Json(recorded) = channel
        .call(
            &ctx,
            "recordDeviceSyncResult",
            vec![WireValue::Json(json!({
                "sourceServerId": "srv-1",
                "result": "success"
            }))],
            CancelToken::new(),
        )
        .await
        .expect("recordDeviceSyncResult")
    else {
        panic!("record should return the written state JSON")
    };
    assert_eq!(recorded["lastResult"], json!("success"));
    assert!(recorded["lastSyncAt"].is_i64(), "{recorded}");

    // The recorded state is the single source of truth for "last synced".
    let WireValue::Json(states) = channel
        .call(&ctx, "getDeviceSyncStates", vec![], CancelToken::new())
        .await
        .expect("getDeviceSyncStates after record")
    else {
        panic!("states read should be JSON")
    };
    assert_eq!(states["srv-1"]["lastResult"], json!("success"), "{states}");
    assert_eq!(states["srv-1"]["lastSyncAt"], recorded["lastSyncAt"]);

    // An invalid result is rejected with a typed code, not silently accepted.
    let error = channel
        .call(
            &ctx,
            "recordDeviceSyncResult",
            vec![WireValue::Json(json!({
                "sourceServerId": "srv-1",
                "result": "catastrophic"
            }))],
            CancelToken::new(),
        )
        .await
        .expect_err("invalid result must fail");
    let failure = error.to_string();
    assert!(failure.contains("invalid device sync result"), "{failure}");

    let _ = std::fs::remove_dir_all(&root);
}

/// The source-server channel must be real end-to-end through the packaged registry: the
/// snapshot starts empty, adding an SSH profile introduces + persists a source server, and
/// the remote-execution methods fail with a typed "transport not available" error.
#[tokio::test]
async fn source_server_channel_round_trips_a_profile() {
    let root = std::env::temp_dir().join(format!("zcode-app-ss-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("data dir");
    let backend = nc_code_app::build(nc_code_service_core::AppPaths::new(
        root.clone(),
        root.clone(),
    ))
    .expect("build");
    let channel = backend
        .registry
        .get("source-server")
        .expect("source-server registered");
    let ctx = ChannelContext::new("source-server", ClientMode::DesktopContinuous);

    // Initially the store is empty.
    let WireValue::Json(initial) = channel
        .call(&ctx, "getSnapshot", vec![], CancelToken::new())
        .await
        .expect("getSnapshot")
    else {
        panic!("initial snapshot should be JSON")
    };
    assert_eq!(initial["servers"], json!([]), "{initial}");
    assert_eq!(initial["profiles"], json!([]), "{initial}");

    // Adding an SSH profile introduces a source-server record + persists it.
    let WireValue::Json(added) = channel
        .call(
            &ctx,
            "addProfile",
            vec![WireValue::Json(json!({
                "transport": "ssh",
                "target": { "kind": "ssh", "host": "192.168.1.20", "port": 22, "username": "zhipu" },
                "displayName": "GPU box"
            }))],
            CancelToken::new(),
        )
        .await
        .expect("addProfile")
    else {
        panic!("addProfile should return the snapshot JSON")
    };
    assert_eq!(added["servers"].as_array().expect("servers").len(), 1);
    assert_eq!(added["profiles"].as_array().expect("profiles").len(), 1);
    assert_eq!(added["profiles"][0]["transport"], json!("ssh"));
    assert_eq!(added["profiles"][0]["target"]["host"], json!("192.168.1.20"));
    assert_eq!(added["profiles"][0]["lifecycleState"], json!("active"));

    // The remote-execution half is not assembled: connect must fail typed, not fake success.
    let error = channel
        .call(&ctx, "connect", vec![], CancelToken::new())
        .await
        .expect_err("connect has no live transport");
    let failure = error.to_string();
    assert!(
        failure.contains("SourceServerRemoteTransportNotAvailable"),
        "{failure}"
    );

    // `probeVersion` is the real SSH path: it dials the profile's host via the russh transport.
    // This profile has no private key, so the transport fails CLOSED with a typed error (never a
    // fabricated version) — proving the live-SSH command is wired end-to-end through the registry.
    let profile_id = added["profiles"][0]["profileId"].as_str().expect("profile id");
    let probe_error = channel
        .call(
            &ctx,
            "probeVersion",
            vec![WireValue::Json(json!({ "profileId": profile_id }))],
            CancelToken::new(),
        )
        .await
        .expect_err("probe without a key must fail closed");
    let probe_failure = probe_error.to_string();
    assert!(
        probe_failure.contains("remote_transport_error") || probe_failure.contains("private key"),
        "{probe_failure}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// The user-config-sync channel must be real end-to-end through the packaged registry: `collect`
/// reads local subagents off a fixture dir into the wire payload (no live host needed), and a
/// bad category is rejected with a typed error.
#[tokio::test]
async fn user_config_sync_collect_round_trips_subagents() {
    let root = std::env::temp_dir().join(format!("zcode-app-ucs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let agents_dir = root.join("agents");
    std::fs::create_dir_all(&agents_dir).expect("agents dir");
    std::fs::write(agents_dir.join("Reviewer.md"), "# Reviewer").expect("write subagent");
    std::fs::write(agents_dir.join("notes.txt"), "ignored").expect("write txt");

    let data_root = std::env::temp_dir().join(format!("zcode-app-ucs-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data_root);
    std::fs::create_dir_all(&data_root).expect("data dir");
    let backend = nc_code_app::build(nc_code_service_core::AppPaths::new(
        data_root.clone(),
        data_root.clone(),
    ))
    .expect("build");
    let channel = backend
        .registry
        .get("user-config-sync")
        .expect("user-config-sync registered");
    let ctx = ChannelContext::new("user-config-sync", ClientMode::DesktopContinuous);

    // Collect reads the local agents dir into the wire payload; the .txt file is ignored.
    let WireValue::Json(collected) = channel
        .call(
            &ctx,
            "collect",
            vec![WireValue::Json(json!({
                "category": "subagents",
                "root": agents_dir.display().to_string(),
            }))],
            CancelToken::new(),
        )
        .await
        .expect("collect")
    else {
        panic!("collect should return JSON")
    };
    assert_eq!(collected["items"].as_array().expect("items").len(), 1, "{collected}");
    assert_eq!(collected["items"][0]["key"], json!("reviewer"));
    assert_eq!(collected["items"][0]["fileName"], json!("Reviewer.md"));

    // A bad category is rejected with a typed error, not a fake empty payload. (Hooks now
    // resolves against a config.json; an unknown category is what's rejected.)
    let bad = channel
        .call(
            &ctx,
            "collect",
            vec![WireValue::Json(json!({ "category": "unknown", "root": "." }))],
            CancelToken::new(),
        )
        .await
        .expect_err("unknown category must be rejected");
    assert!(bad.to_string().contains("unknown category: unknown"), "{bad}");

    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&data_root);
}

/// The source-server-workspace channel must be real end-to-end through the packaged registry:
/// a brand-new workspace binds a stable route-independent identity, re-resolving is stable, and a
/// migration report is exposed.
#[tokio::test]
async fn source_server_workspace_channel_resolves_a_stable_identity() {
    let root = std::env::temp_dir().join(format!("zcode-app-ssws-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("data dir");
    let backend = nc_code_app::build(nc_code_service_core::AppPaths::new(
        root.clone(),
        root.clone(),
    ))
    .expect("build");
    let channel = backend
        .registry
        .get("source-server-workspace")
        .expect("source-server-workspace registered");
    let ctx = ChannelContext::new(
        "source-server-workspace",
        ClientMode::DesktopContinuous,
    );

    // First resolve of a new workspace binds the stable server identity.
    let WireValue::Json(first) = channel
        .call(
            &ctx,
            "resolveWorkspace",
            vec![WireValue::Json(json!({
                "workspacePath": "/home/me/proj",
                "sourceServerId": "srv-1",
            }))],
            CancelToken::new(),
        )
        .await
        .expect("resolve")
    else {
        panic!("resolve should return JSON")
    };
    assert_eq!(
        first["canonicalWorkspaceKey"],
        json!("remote:server:srv-1:/home/me/proj"),
        "{first}"
    );
    assert_eq!(
        first["resolvedIdentity"],
        json!("remote:server:srv-1:/home/me/proj")
    );

    // Re-resolving is stable (route-independent identity, no merge).
    let WireValue::Json(again) = channel
        .call(
            &ctx,
            "resolveWorkspace",
            vec![WireValue::Json(json!({
                "workspacePath": "/home/me/proj",
                "sourceServerId": "srv-1",
            }))],
            CancelToken::new(),
        )
        .await
        .expect("re-resolve")
    else {
        panic!("re-resolve should return JSON")
    };
    assert_eq!(
        again["canonicalWorkspaceKey"],
        first["canonicalWorkspaceKey"]
    );
    assert_eq!(again["mergedKeys"], json!([]));

    // A migration report is available (empty here).
    let WireValue::Json(report) = channel
        .call(&ctx, "getMigrationReport", vec![], CancelToken::new())
        .await
        .expect("report")
    else {
        panic!("report should return JSON")
    };
    assert_eq!(report["failedPathCount"], json!(0), "{report}");
    assert!(report["reports"].is_array());

    let _ = std::fs::remove_dir_all(&root);
}
