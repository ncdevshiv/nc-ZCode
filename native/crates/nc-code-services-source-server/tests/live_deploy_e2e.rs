//! Live-SSH e2e for the transport-level `deploy` on the `source-server` channel.
//!
//! Gated: set `ZCODE_E2E_SSH=1` plus the target env vars to run. When unset the tests report
//! "skipped" and pass, so the suite is safe in CI without a host:
//!   ZCODE_E2E_SSH=1
//!   ZCODE_E2E_SSH_HOST=127.0.0.1
//!   ZCODE_E2E_SSH_PORT=2222
//!   ZCODE_E2E_SSH_USER=<user>
//!   ZCODE_E2E_SSH_KEY=<path to the fixture client private key>
//!
//! The fail-closed `known_hosts_verifier` is used, so the fixture's host key must be present in
//! the running user's `~/.ssh/known_hosts` — the channel never trusts an unknown host.
//!
//! The deploy uploads a real executable "release" (a self-reporting shell script), verifies its
//! sha256 on the remote, atomically installs it to `$HOME/.zcode/bin/zcode`, and then probes the
//! version through the *same* channel to prove the deployed bytes are what actually runs. A second,
//! distinct release is then deployed over it (the upgrade path) and the probe reports the new
//! version. This is a single sequential test because both deploys target the one remote binary
//! path `$HOME/.zcode/bin/zcode` — running them as parallel tests would race. Every dial uses the
//! real `russh` transport end-to-end.

use base64::Engine as _;
use nc_code_channels::{CancelToken, ChannelContext, ChannelFailure, ClientMode};
use nc_code_rpc::WireValue;
use nc_code_services_source_server::SourceServerManagementService;
use serde_json::json;
use std::path::PathBuf;

/// The self-reporting "release" we deploy: a real executable that answers `--version`.
const RELEASE_V1: &str =
    "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo zcode-e2e-1.2.3; fi\n";
const RELEASE_V2: &str =
    "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo zcode-e2e-2.0.0; fi\n";

/// Resolve the fixture target from env. Returns `None` (skip) when `ZCODE_E2E_SSH != "1"`.
fn fixture() -> Option<(String, u16, String, String)> {
    if std::env::var("ZCODE_E2E_SSH").ok()?.as_str() != "1" {
        return None;
    }
    let host = std::env::var("ZCODE_E2E_SSH_HOST").expect("ZCODE_E2E_SSH_HOST");
    let port: u16 = std::env::var("ZCODE_E2E_SSH_PORT")
        .expect("ZCODE_E2E_SSH_PORT")
        .parse()
        .expect("port number");
    let username = std::env::var("ZCODE_E2E_SSH_USER").expect("ZCODE_E2E_SSH_USER");
    let private_key_path = std::env::var("ZCODE_E2E_SSH_KEY").expect("ZCODE_E2E_SSH_KEY");
    Some((host, port, username, private_key_path))
}

fn temp_store(tag: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!(
        "nc-code-source-server-deploy-e2e-{}-{}.json",
        tag,
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    path
}

/// Deploy a base64 release archive through the `deploy` channel command.
async fn deploy_release(
    channel: &dyn nc_code_channels::Channel,
    ctx: &ChannelContext,
    profile_id: &str,
    release: &str,
) -> Result<serde_json::Value, ChannelFailure> {
    let archive_b64 = base64::engine::general_purpose::STANDARD.encode(release);
    let WireValue::Json(value) = channel
        .call(
            ctx,
            "deploy",
            vec![WireValue::Json(json!({
                "profileId": profile_id,
                "releaseArchiveBase64": archive_b64,
            }))],
            CancelToken::new(),
        )
        .await?
    else {
        panic!("deploy should return JSON")
    };
    Ok(value)
}

/// Probe the installed agent version through the `probeVersion` channel command.
async fn probe_version(
    channel: &dyn nc_code_channels::Channel,
    ctx: &ChannelContext,
    profile_id: &str,
) -> Result<serde_json::Value, ChannelFailure> {
    let WireValue::Json(value) = channel
        .call(
            ctx,
            "probeVersion",
            vec![WireValue::Json(json!({ "profileId": profile_id }))],
            CancelToken::new(),
        )
        .await?
    else {
        panic!("probeVersion should return JSON")
    };
    Ok(value)
}

/// Deploy a real release through the channel, prove the deployed bytes run (version probe reads
/// the remote's own `$HOME/.zcode/bin/zcode`), then deploy a distinct release over it and prove
/// the upgrade took effect. One sequential test — both deploys target the same remote binary path.
#[tokio::test]
async fn live_channel_deploy_installs_upgrades_and_runs_the_release() {
    let Some((host, port, username, key)) = fixture() else {
        eprintln!("skipped: set ZCODE_E2E_SSH=1 + target env to run the live SSH deploy e2e");
        return;
    };

    let store = temp_store("channel");
    let svc = SourceServerManagementService::new(store.clone());
    let channel: &dyn nc_code_channels::Channel = svc.as_ref();
    let ctx = ChannelContext::new("source-server", ClientMode::DesktopContinuous);

    // Add an SSH profile pointing at the live fixture (real private key on the local host).
    let WireValue::Json(added) = channel
        .call(
            &ctx,
            "addProfile",
            vec![WireValue::Json(json!({
                "transport": "ssh",
                "target": {
                    "kind": "ssh", "host": host, "port": port,
                    "username": username, "privateKeyPath": key,
                },
                "displayName": "e2e deploy host",
            }))],
            CancelToken::new(),
        )
        .await
        .expect("addProfile")
    else {
        panic!("addProfile should return JSON")
    };
    let profile_id = added["profiles"][0]["profileId"]
        .as_str()
        .expect("profile id")
        .to_string();

    // Deploy v1 through the channel.
    let deployed = deploy_release(channel, &ctx, &profile_id, RELEASE_V1)
        .await
        .expect("deploy v1 should succeed against the live host");
    assert_eq!(deployed["operation"], json!("deploy"), "{deployed}");
    assert_eq!(deployed["exitStatus"], json!(0), "{deployed}");
    assert!(
        deployed["state"].as_str().unwrap_or("").starts_with("deployed:"),
        "deploy should report deployed:<sha>, got {deployed}"
    );

    // Probe the version through the same channel: it runs the *deployed* binary, so it must
    // report v1's own version string — proving the install is live, not fabricated.
    let probe_v1 = probe_version(channel, &ctx, &profile_id)
        .await
        .expect("probeVersion after deploy v1");
    assert_eq!(probe_v1["installed"], json!(true), "{probe_v1}");
    assert_eq!(probe_v1["version"], json!("zcode-e2e-1.2.3"), "{probe_v1}");

    // Deploy a distinct v2 over it (the upgrade path) and prove the probe reports the new version.
    let deployed_v2 = deploy_release(channel, &ctx, &profile_id, RELEASE_V2)
        .await
        .expect("deploy v2 (upgrade) should succeed");
    assert_eq!(deployed_v2["exitStatus"], json!(0), "{deployed_v2}");

    let probe_v2 = probe_version(channel, &ctx, &profile_id)
        .await
        .expect("probeVersion after upgrade");
    assert_eq!(probe_v2["version"], json!("zcode-e2e-2.0.0"), "{probe_v2}");

    let _ = std::fs::remove_file(&store);
}
