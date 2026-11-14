//! WSL/Docker stdio host supervisor e2e.
//!
//! Spawns the real `zcode-server --stdio` child (the same command shape
//! `wsl.exe ... -- <host>` / `docker exec -i <container> <host>` runs) and
//! asserts the full supervisor contract:
//!
//! 1. the channel handshake succeeds and the task facade is registered;
//! 2. an unexpected host exit emits `session-closed` + a warn log;
//! 3. disposal kills the child and emits **no** host-exit event;
//! 4. the WSL/Docker argv builders mirror the TS `buildWslArgs` /
//!    `buildDockerExecArgs` shape.

use std::path::PathBuf;
use std::time::Duration;

use nc_code_channels::{CancelToken, ChannelContext, ClientMode};
use nc_code_rpc::WireValue;
use nc_code_services_client::remote_registry::{
    docker_host_args, host_process_args, wsl_host_args,
};
use nc_code_services_client::RemoteConnectionRegistry;
use serde_json::{json, Value};

fn temp_base(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "zcode-remote-stdio-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn server_bin() -> &'static str {
    env!("CARGO_BIN_EXE_zcode-server")
}

fn host_args(workspace: &PathBuf, data: &PathBuf) -> Vec<String> {
    vec![
        "--stdio".to_string(),
        "--workspace".to_string(),
        workspace.to_string_lossy().to_string(),
        "--data-dir".to_string(),
        data.to_string_lossy().to_string(),
    ]
}

async fn next_kind(
    receiver: &mut tokio::sync::broadcast::Receiver<WireValue>,
    kind: &str,
) -> Value {
    loop {
        let value = tokio::time::timeout(Duration::from_secs(15), receiver.recv())
            .await
            .expect("lifecycle event timed out")
            .expect("lifecycle channel closed");
        if let WireValue::Json(value) = value {
            if value["kind"] == json!(kind) {
                return value;
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn stdio_host_registers_a_real_task_facade_and_reports_its_exit() {
    let base = temp_base("exit");
    let workspace = base.join("workspace");
    let data = base.join("data");
    std::fs::create_dir_all(&workspace).expect("workspace");
    std::fs::create_dir_all(&data).expect("data");

    let registry = RemoteConnectionRegistry::new();
    let mut events = registry.subscribe();
    let snapshot = registry
        .connect_stdio_host(
            server_bin(),
            &host_args(&workspace, &data),
            workspace.to_string_lossy().to_string(),
            workspace.to_string_lossy().to_string(),
            Some("req-wsl-1".to_string()),
            "wsl:test",
        )
        .await
        .expect("stdio host connect");

    // The registered facade is the real stdio proxy: a task call round-trips
    // through the child's channel server.
    let tasks = registry
        .resolve_scoped(
            &snapshot.remote_session_id,
            &workspace.to_string_lossy(),
            &workspace.to_string_lossy(),
        )
        .expect("scoped facade");
    let ctx = ChannelContext::new("stdio-e2e", ClientMode::DesktopContinuous);
    let listed = tasks
        .call(
            &ctx,
            "listTasks",
            vec![WireValue::Json(json!({
                "workspacePath": workspace.to_string_lossy()
            }))],
            CancelToken::new(),
        )
        .await
        .expect("listTasks over stdio");
    assert!(
        matches!(listed, WireValue::Json(Value::Array(_))),
        "task list must be a real array: {listed:?}"
    );

    let pid = registry
        .host_pid(&snapshot.remote_session_id)
        .expect("host pid");
    let _ = nc_code_proc::kill_tree(pid, 2_000);

    let closed = next_kind(&mut events, "session-closed").await;
    assert_eq!(
        closed["payload"]["sessionId"],
        json!(snapshot.remote_session_id)
    );
    assert_eq!(closed["payload"]["reason"], json!("host-exit"));
    assert!(closed["payload"]["exitCode"].is_number() || closed["payload"]["exitCode"].is_null());
    let log = next_kind(&mut events, "connection-log").await;
    assert_eq!(log["payload"]["level"], json!("warn"));
    assert_eq!(
        log["payload"]["sessionId"],
        json!(snapshot.remote_session_id)
    );
    assert_eq!(log["payload"]["source"], json!("window-host-controller"));
    assert!(registry.get_session(&snapshot.remote_session_id).is_some());
    let _ = std::fs::remove_dir_all(&base);
}

#[tokio::test(flavor = "multi_thread")]
async fn disposing_a_stdio_host_emits_no_close_event_and_leaves_no_child() {
    let base = temp_base("dispose");
    let workspace = base.join("workspace");
    let data = base.join("data");
    std::fs::create_dir_all(&workspace).expect("workspace");
    std::fs::create_dir_all(&data).expect("data");

    let registry = RemoteConnectionRegistry::new();
    let mut events = registry.subscribe();
    let snapshot = registry
        .connect_stdio_host(
            server_bin(),
            &host_args(&workspace, &data),
            workspace.to_string_lossy().to_string(),
            workspace.to_string_lossy().to_string(),
            None,
            "docker:test",
        )
        .await
        .expect("stdio host connect");
    let pid = registry.host_pid(&snapshot.remote_session_id).expect("pid");
    registry.dispose_session(&snapshot.remote_session_id);
    assert!(registry.get_session(&snapshot.remote_session_id).is_none());

    // Drain the connect logs emitted before disposal; only a host-exit event
    // would arrive after this point.
    while events.try_recv().is_ok() {}
    let outcome = tokio::time::timeout(Duration::from_millis(800), events.recv()).await;
    assert!(
        outcome.is_err(),
        "dispose must not emit a host-exit event: {outcome:?}"
    );
    // The child is killed by pid; give the OS a moment, then assert it is gone.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while nc_code_proc::pid_alive(pid) && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        !nc_code_proc::pid_alive(pid),
        "host child {pid} must be gone"
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn wsl_and_docker_argv_match_the_ts_builders() {
    let command = vec![
        "zcode-server".to_string(),
        "--stdio".to_string(),
        "--workspace".to_string(),
        "/home/dev/app".to_string(),
    ];
    assert_eq!(
        wsl_host_args(Some("Ubuntu-24.04"), Some("dev"), &command),
        vec![
            "-d",
            "Ubuntu-24.04",
            "-u",
            "dev",
            "--",
            "zcode-server",
            "--stdio",
            "--workspace",
            "/home/dev/app"
        ]
    );
    // Blank selectors are omitted, not passed as empty values.
    assert_eq!(
        wsl_host_args(Some("  "), None, &command),
        vec![
            "--",
            "zcode-server",
            "--stdio",
            "--workspace",
            "/home/dev/app"
        ]
    );
    assert_eq!(
        docker_host_args("my-container", &command),
        vec![
            "exec",
            "-i",
            "my-container",
            "zcode-server",
            "--stdio",
            "--workspace",
            "/home/dev/app"
        ]
    );
    assert_eq!(
        host_process_args("/home/dev/app"),
        vec!["--stdio", "--workspace", "/home/dev/app"]
    );
}
