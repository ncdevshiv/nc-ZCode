//! Live SSH end-to-end tests for the user-config-sync push path.
//!
//! These exercise the real `russh` transport against a **reachable SSH host** — the
//! containerized fixture stood up by `native/e2e-ssh-fixture/` (a non-root sshd in WSL on
//! `127.0.0.1:2222`, keypair auth). They are the evidence that the push path is genuinely
//! executed end-to-end (dial → auth → exec → remote write), not merely compile-verified.
//!
//! Gated: set `ZCODE_E2E_SSH=1` plus the target env vars to run. When unset the tests report
//! "skipped" so a normal `cargo test` (no live host) still passes. Required env:
//!   ZCODE_E2E_SSH=1
//!   ZCODE_E2E_SSH_HOST=127.0.0.1
//!   ZCODE_E2E_SSH_PORT=2222
//!   ZCODE_E2E_SSH_USER=shiv
//!   ZCODE_E2E_SSH_KEY=<path to the fixture client private key>
//!
//! The fail-closed `known_hosts_verifier` is used, so the fixture's host key must be present in
//! the caller's `~/.ssh/known_hosts` (the fixture setup prints the exact line to append).

use nc_code_channels::{CancelToken, Channel, ChannelContext, ClientMode};
use nc_code_rpc::WireValue;
use nc_code_services_remote_transport::{RemoteTransport, SshConnectConfig, SshTransport};
use nc_code_services_user_config_sync::REMOTE_CONFIG_ROOT;
use serde_json::json;

struct LiveTarget {
    config: SshConnectConfig,
}

fn live_target() -> Option<LiveTarget> {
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
    Some(LiveTarget {
        config: SshConnectConfig {
            host,
            port,
            username,
            private_key_path: Some(private_key_path),
            ssh_config_alias: None,
        },
    })
}

#[tokio::test]
async fn live_push_subagents_writes_readable_files_on_remote() {
    let Some(LiveTarget { config }) = live_target() else {
        eprintln!("skipped: set ZCODE_E2E_SSH=1 + target env to run the live SSH e2e");
        return;
    };
    let transport = SshTransport::new();

    // The push helper writes to the canonical remote dir (remote `$HOME` is expanded by the
    // remote shell, unquoted in remote_write_command). Read back from exactly that path —
    // unquoted so `$HOME` expands the same way on the read.
    let remote_dir = format!("{REMOTE_CONFIG_ROOT}/agents");

    // Write two subagents with distinct UTF-8 (incl. a multi-byte char) via the push helper.
    let items = vec![
        nc_code_services_user_config_sync::CollectedSubagent {
            key: "reviewer".into(),
            name: "Reviewer".into(),
            file_name: "Reviewer.md".into(),
            content: "# Reviewer ✓".as_bytes().to_vec(),
            enabled: true,
        },
        nc_code_services_user_config_sync::CollectedSubagent {
            key: "planner".into(),
            name: "Planner".into(),
            file_name: "Planner.md".into(),
            content: "# Planner\nplan body".as_bytes().to_vec(),
            enabled: true,
        },
    ];

    // Push directly through the transport (same helper the channel's `push` command uses).
    let pushed = nc_code_services_user_config_sync::push_subagents(
        &transport,
        &config,
        &items,
    )
    .await
    .expect("live push_subagents must succeed against the reachable host");
    assert_eq!(pushed, 2);

    // Read the files back over the SAME live transport and assert exact bytes survived. Paths
    // are left unquoted so the remote `$HOME` expands exactly as it did on the write; the test
    // filenames are shell-safe.
    for item in &items {
        let target = format!("{remote_dir}/{}", item.file_name);
        let read_cmd = format!("cat {target}");
        let outcome = transport
            .exec(&config, &read_cmd, nc_code_services_remote_transport::known_hosts_verifier(config.host.clone(), config.port))
            .await
            .expect("read back pushed file");
        assert_eq!(outcome.exit_status, Some(0), "cat exit for {}", item.file_name);
        assert_eq!(
            outcome.stdout, String::from_utf8_lossy(&item.content),
            "round-tripped content mismatch for {}",
            item.file_name
        );
    }
}

#[tokio::test]
async fn live_push_commands_preserves_nested_paths_on_remote() {
    let Some(LiveTarget { config }) = live_target() else {
        eprintln!("skipped: set ZCODE_E2E_SSH=1 + target env to run the live SSH e2e");
        return;
    };
    let transport = SshTransport::new();
    let remote_dir = format!("{REMOTE_CONFIG_ROOT}/commands");

    let items = vec![
        nc_code_services_user_config_sync::CollectedCommand {
            key: "/commit".into(),
            name: "commit.md".into(),
            relative_path: "commit.md".into(),
            content: "commit body".as_bytes().to_vec(),
            enabled: true,
        },
        nc_code_services_user_config_sync::CollectedCommand {
            key: "/git/push".into(),
            name: "git/push.md".into(),
            relative_path: "git/push.md".into(),
            content: "push body".as_bytes().to_vec(),
            enabled: true,
        },
    ];

    let pushed = nc_code_services_user_config_sync::push_commands(&transport, &config, &items)
        .await
        .expect("live push_commands must succeed");
    assert_eq!(pushed, 2);

    // push_commands flattens `/` to `__` in the filename; verify both landed and are readable.
    let list_cmd = format!("ls -1 {remote_dir}");
    let outcome = transport
        .exec(&config, &list_cmd, nc_code_services_remote_transport::known_hosts_verifier(config.host.clone(), config.port))
        .await
        .expect("ls remote command dir");
    assert_eq!(outcome.exit_status, Some(0));
    let mut names: Vec<&str> = outcome.stdout.lines().collect();
    names.sort();
    assert_eq!(names, vec!["commit.md", "git__push.md"], "nested command flattened");

    let read = transport
        .exec(
            &config,
            &format!("cat {remote_dir}/git__push.md"),
            nc_code_services_remote_transport::known_hosts_verifier(config.host.clone(), config.port),
        )
        .await
        .expect("read nested command");
    assert_eq!(read.stdout, "push body");
}

#[tokio::test]
async fn live_channel_push_round_trips_through_the_channel_boundary() {
    let Some(LiveTarget { config }) = live_target() else {
        eprintln!("skipped: set ZCODE_E2E_SSH=1 + target env to run the live SSH e2e");
        return;
    };
    let svc = nc_code_services_user_config_sync::UserConfigSyncService::new();
    let channel: &dyn Channel = svc.as_ref();
    let ctx = ChannelContext::new("user-config-sync", ClientMode::DesktopContinuous);

    let remote_dir = format!("{REMOTE_CONFIG_ROOT}/agents");

    // Drive the channel's `push` command with a serialized target + items (the real wire shape).
    let result = channel
        .call(
            &ctx,
            "push",
            vec![WireValue::Json(json!({
                "category": "subagents",
                "target": {
                    "host": config.host,
                    "port": config.port,
                    "username": config.username,
                    "privateKeyPath": config.private_key_path,
                    "sshConfigAlias": config.ssh_config_alias,
                },
                "items": [{
                    "key": "reviewer",
                    "name": "Reviewer",
                    "fileName": "Reviewer.md",
                    "content": Vec::<u8>::from("# Reviewer ✓".as_bytes()),
                    "enabled": true,
                }],
            }))],
            CancelToken::new(),
        )
        .await
        .expect("channel push against live host");
    let WireValue::Json(value) = result else {
        panic!("expected json push result")
    };
    assert_eq!(value["pushed"], json!(1), "{value}");
    assert_eq!(value["category"], json!("subagents"));

    // Confirm the byte actually landed on the remote via an independent read.
    let transport = SshTransport::new();
    let read = transport
        .exec(
            &config,
            &format!("cat {remote_dir}/Reviewer.md"),
            nc_code_services_remote_transport::known_hosts_verifier(config.host.clone(), config.port),
        )
        .await
        .expect("read back channel-pushed file");
    assert_eq!(read.stdout, "# Reviewer ✓");
}

#[tokio::test]
async fn live_push_hooks_merges_into_remote_config_json() {
    let Some(LiveTarget { config }) = live_target() else {
        eprintln!("skipped: set ZCODE_E2E_SSH=1 + target env to run the live SSH e2e");
        return;
    };
    use nc_code_services_user_config_sync::hooks::{parse_config_object, to_hook_key};
    use nc_code_services_user_config_sync::base64_encode;
    let transport = SshTransport::new();
    let verifier = || {
        nc_code_services_remote_transport::known_hosts_verifier(config.host.clone(), config.port)
    };

    // Seed a remote config.json with an existing PreToolUse hook + an unrelated top-level key.
    let seed = serde_json::json!({
        "other": "keep",
        "hooks": {
            "events": { "PreToolUse": [ { "matcher": "Bash", "hooks": [
                { "type": "command", "command": "existing" }
            ] } ] }
        }
    });
    let seed_b64 = base64_encode(seed.to_string().as_bytes());
    let seed_cmd = format!(
        "mkdir -p \"$HOME/.zcode/cli\"; printf '%s' '{b64}' | base64 -d > \"$HOME/.zcode/cli/config.json\"",
        b64 = seed_b64
    );
    let seeded = transport.exec(&config, &seed_cmd, verifier()).await.expect("seed remote config");
    assert_eq!(seeded.exit_status, Some(0), "seed write: {}", seeded.stderr);

    // Push a brand-new Stop hook via createOnly through the channel boundary.
    let svc = nc_code_services_user_config_sync::UserConfigSyncService::new();
    let channel: &dyn Channel = svc.as_ref();
    let ctx = ChannelContext::new("user-config-sync", ClientMode::DesktopContinuous);
    let new_definition = serde_json::json!({ "type": "command", "command": "brand-new-hook" });
    let new_key = to_hook_key("Stop", None::<&str>, new_definition.as_object().expect("def"));

    let result = channel
        .call(
            &ctx,
            "push",
            vec![WireValue::Json(serde_json::json!({
                "category": "hooks",
                "target": {
                    "host": config.host,
                    "port": config.port,
                    "username": config.username,
                    "privateKeyPath": config.private_key_path,
                    "sshConfigAlias": config.ssh_config_alias,
                },
                "rootEnabled": true,
                "payload": [{
                    "key": new_key,
                    "event": "Stop",
                    "definition": new_definition,
                }],
                "items": [{ "key": new_key, "mode": "createOnly" }],
            }))],
            CancelToken::new(),
        )
        .await
        .expect("channel hooks push against live host");
    let WireValue::Json(value) = result else {
        panic!("expected json hooks push result")
    };
    assert_eq!(value["changed"], serde_json::json!(true), "{value}");
    assert_eq!(value["results"][0]["status"], serde_json::json!("created"), "{value}");

    // Read the merged remote config back and assert the merge semantics held.
    let read = transport
        .exec(&config, "cat \"$HOME/.zcode/cli/config.json\"", verifier())
        .await
        .expect("read merged remote config");
    assert_eq!(read.exit_status, Some(0));
    let merged = parse_config_object(read.stdout.as_bytes()).expect("merged config parses");
    assert_eq!(merged["other"], serde_json::json!("keep"), "unrelated key preserved");
    assert_eq!(merged["hooks"]["enabled"], serde_json::json!(true), "root enabled turned on");
    // Existing PreToolUse hook untouched.
    let pre = &merged["hooks"]["events"]["PreToolUse"][0]["hooks"][0];
    assert_eq!(pre["command"], serde_json::json!("existing"), "existing hook preserved");
    // New Stop hook created.
    let stop = &merged["hooks"]["events"]["Stop"][0]["hooks"][0];
    assert_eq!(stop["command"], serde_json::json!("brand-new-hook"), "new hook created");
}
