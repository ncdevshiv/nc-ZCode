//! Live-SSH e2e for the agent-daemon lifecycle over `nc-code-services-remote-transport`.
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
//! the running user's `~/.ssh/known_hosts` — the transport never trusts an unknown host.
//!
//! The lifecycle commands manage a real background process through a pid file. To exercise the
//! full start → status → restart → stop state machine against a genuine process, the launch
//! command is a persistent `sleep` (the transport lifecycle is what's under test, not the agent
//! binary itself). Every dial uses the real `russh` transport end-to-end.

use nc_code_services_remote_transport::{
    build_remote_command, daemon_restart_command, daemon_start_command, daemon_status_command,
    daemon_stop_command, known_hosts_verifier, RemoteTransport, SshConnectConfig, SshTransport,
};

/// Resolve the fixture target from env. Returns `None` (skip) when `ZCODE_E2E_SSH != "1"`.
fn fixture() -> Option<SshConnectConfig> {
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
    Some(SshConnectConfig {
        host,
        port,
        username,
        private_key_path: Some(private_key_path),
        ssh_config_alias: None,
    })
}

async fn run(config: &SshConnectConfig, command: &str) -> String {
    let transport = SshTransport::new();
    let verifier = known_hosts_verifier(config.host.clone(), config.port);
    let outcome = transport
        .exec(config, command, verifier)
        .await
        .expect("live exec should succeed");
    assert_eq!(
        outcome.exit_status,
        Some(0),
        "command `{command}` should exit 0: stdout={}; stderr={}",
        outcome.stdout,
        outcome.stderr
    );
    outcome.stdout.trim().to_string()
}

/// The full daemon lifecycle against a real persistent process: start → status(running) →
/// restart(new pid) → status(running) → stop → status(stopped). Idempotency is exercised too:
/// a start while running reports (not spawns) and a stop while stopped is a no-op.
#[tokio::test]
async fn live_daemon_lifecycle_transitions_a_real_process() {
    let Some(config) = fixture() else {
        eprintln!("skipped: set ZCODE_E2E_SSH=1 + target env to run the live SSH e2e");
        return;
    };

    // Use a persistent, operator-supplied launch so the pid stays live across calls. `sleep 300`
    // is a real process — the lifecycle mechanism is what's under test.
    let launch = "sleep 300";

    // Clean slate: stop is a no-op when nothing is running, and leaves the pid cleared.
    let stopped = run(&config, &daemon_stop_command()).await;
    assert_eq!(stopped, "stopped", "initial stop should report stopped");

    // Start → started:<pid>; the pid is live immediately after backgrounding.
    let started = run(&config, &daemon_start_command(launch)).await;
    assert!(started.starts_with("started:"), "start should report started:<pid>, got {started}");
    let first_pid: u32 = started
        .trim_start_matches("started:")
        .parse()
        .expect("pid is numeric");
    assert!(first_pid > 0, "captured pid should be a real pid");

    // Status → running:<same pid>.
    let status = run(&config, &daemon_status_command()).await;
    assert_eq!(status, format!("running:{first_pid}"), "status should report the live pid");

    // Idempotent start while running reports running (does not spawn a second process).
    let again = run(&config, &daemon_start_command(launch)).await;
    assert_eq!(again, format!("running:{first_pid}"), "start while running is a no-op");

    // Restart → stop the old pid, start a new one.
    let restarted = run(&config, &daemon_restart_command(launch)).await;
    assert!(
        restarted.starts_with("started:"),
        "restart should report started:<pid>, got {restarted}"
    );
    let second_pid: u32 = restarted
        .trim_start_matches("started:")
        .parse()
        .expect("pid is numeric");
    assert_ne!(
        second_pid, first_pid,
        "restart should spawn a fresh process with a new pid"
    );
    let status = run(&config, &daemon_status_command()).await;
    assert_eq!(status, format!("running:{second_pid}"), "status after restart");

    // Stop → stopped, and a subsequent status confirms the pid is gone.
    let stopped = run(&config, &daemon_stop_command()).await;
    assert_eq!(stopped, "stopped", "stop should report stopped");
    let status = run(&config, &daemon_status_command()).await;
    assert_eq!(status, "stopped", "status after stop should be stopped");

    // Idempotent stop while already stopped is a no-op.
    let stopped_again = run(&config, &daemon_stop_command()).await;
    assert_eq!(stopped_again, "stopped", "stop while stopped is a no-op");
}

/// The public `build_remote_command` dispatch produces runnable lifecycle commands (this proves
/// the operation enum → shell-command path, not just the standalone builders).
#[tokio::test]
async fn live_build_remote_command_runs_the_lifecycle_dispatch() {
    let Some(config) = fixture() else {
        eprintln!("skipped: set ZCODE_E2E_SSH=1 + target env to run the live SSH e2e");
        return;
    };

    // status via the dispatch is runnable and reports stopped (nothing started here).
    let status_cmd = build_remote_command(
        nc_code_services_remote_transport::RemoteOperation::DaemonStatus,
    );
    let status = run(&config, &status_cmd).await;
    assert!(
        status == "stopped" || status.starts_with("running:"),
        "dispatched status should report a state, got {status}"
    );

    // stop via the dispatch clears any pid and reports stopped.
    let stop_cmd = build_remote_command(nc_code_services_remote_transport::RemoteOperation::DaemonStop);
    let stopped = run(&config, &stop_cmd).await;
    assert_eq!(stopped, "stopped", "dispatched stop should report stopped");
}
