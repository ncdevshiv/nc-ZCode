//! Real WSL install + spawn e2e (ignored by default).
//!
//! Requires a Linux `zcode-server` binary at `native/target/linux/zcode-server`
//! (or `ZCODE_WSL_E2E_SOURCE`) and a real WSL distro (`ZCODE_WSL_E2E_DISTRO`,
//! default `Ubuntu-26.04`). Run with:
//!
//! ```text
//! cargo test -p nc-code-server --test wsl_install_e2e -- --ignored --test-threads=1
//! ```
//!
//! It proves the deploy half that unit tests cannot: upload bytes through
//! `wsl.exe` stdin, chmod+atomic rename in the distro, manifest SHA-256 matches
//! the local file, a second install is a no-op, and the installed host spawns
//! over stdio and reports a real host exit.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use nc_code_channels::{CancelToken, ChannelContext, ClientMode};
use nc_code_rpc::WireValue;
use nc_code_service_core::AppPaths;
use nc_code_services_client::remote_host_deploy::{
    install_host_in_wsl, sha256_file, InstalledHost,
};
use nc_code_services_client::remote_registry::RemoteProvisioningSource;
use nc_code_services_client::{RemoteConnectionRegistry, WsChannelClient};
use nc_code_services_config::credential::CredentialService;
use nc_code_services_config::setting::SettingService;
use nc_code_services_provider::provisioning::ProviderProvisioningSource;
use nc_code_services_provider::store::{
    default_model_config, ModelRecord, ProviderRecord, ProviderStore,
};
use serde_json::{json, Value};

async fn next_kind(
    receiver: &mut tokio::sync::broadcast::Receiver<WireValue>,
    kind: &str,
) -> Value {
    loop {
        let value = tokio::time::timeout(Duration::from_secs(30), receiver.recv())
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

fn source() -> Option<PathBuf> {
    if let Ok(value) = std::env::var("ZCODE_WSL_E2E_SOURCE") {
        let path = PathBuf::from(value);
        return path.is_file().then_some(path);
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/linux/zcode-server");
    path.is_file().then_some(path)
}

fn distro() -> String {
    std::env::var("ZCODE_WSL_E2E_DISTRO").unwrap_or_else(|_| "Ubuntu-26.04".to_string())
}

fn wsl_output(args: &[&str]) -> Option<String> {
    let mut command = std::process::Command::new("wsl.exe");
    command.args(["-d", &distro()]).args(args);
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).to_string())
}

fn remote_home() -> Option<String> {
    wsl_output(&["--", "sh", "-lc", "printf %s \"$HOME\""])
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

async fn next_log_contains(
    receiver: &mut tokio::sync::broadcast::Receiver<WireValue>,
    needle: &str,
) -> Value {
    loop {
        let value = tokio::time::timeout(Duration::from_secs(30), receiver.recv())
            .await
            .expect("lifecycle event timed out")
            .expect("lifecycle channel closed");
        if let WireValue::Json(value) = value {
            if value["kind"] == json!("connection-log")
                && value["payload"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .contains(needle)
            {
                return value;
            }
        }
    }
}

struct ProvisioningSourceAdapter(Arc<ProviderProvisioningSource>);

#[async_trait::async_trait]
impl RemoteProvisioningSource for ProvisioningSourceAdapter {
    async fn read(&self, sync_id: &str) -> Result<Value, nc_code_service_core::ServiceError> {
        self.0.read(sync_id).await
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires a Linux zcode-server and a real WSL distro"]
async fn wsl_connect_provisions_local_providers_into_the_remote_host() {
    let Some(source_bin) = source() else {
        eprintln!("[wsl-e2e] skipped: no Linux zcode-server source");
        return;
    };
    let Some(home) = remote_home() else {
        eprintln!("[wsl-e2e] skipped: no WSL home");
        return;
    };
    std::env::set_var("ZCODE_REMOTE_HOST_SOURCE", &source_bin);

    // Local source environment with a uniquely named provider.
    let provider_id = format!("personal:e2e-{}", std::process::id());
    let local_root = std::env::temp_dir().join(format!(
        "nc-provision-source-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(local_root.join("home")).expect("home");
    std::fs::create_dir_all(local_root.join("data")).expect("data");
    let local_paths = AppPaths::new(local_root.join("home"), local_root.join("data"));
    let local_store = ProviderStore::new(local_paths.clone());
    let provider_id_for_store = provider_id.clone();
    local_store
        .mutate(move |snapshot| {
            snapshot.providers.push(ProviderRecord {
                provider_id: provider_id_for_store.clone(),
                provider_name: "WSL Provisioned Provider".to_string(),
                template_id: None,
                enabled: true,
                config: json!({
                    "group": "standard-personal",
                    "visibility": "visible",
                    "api": {"type": "openai-chat-completions", "baseUrl": "https://api.example.com/v1"},
                    "access": {"type": "api-key", "apiKey": "sk-e2e-secret"}
                }),
                models: vec![ModelRecord {
                    model_id: "provisioned-model".to_string(),
                    config: default_model_config(),
                    enabled: true,
                    use_recommended: true,
                }],
            });
            snapshot.provider_order.push(provider_id_for_store.clone());
            snapshot.default_model_selection = Some(json!({
                "providerId": provider_id_for_store,
                "modelId": "provisioned-model"
            }));
            Ok(())
        })
        .await
        .expect("seed local store");
    let local_settings = Arc::new(SettingService::new(local_paths.clone()));
    let local_credentials = Arc::new(CredentialService::new(local_paths.clone()));
    let source = ProviderProvisioningSource::new(
        local_paths,
        Arc::clone(&local_store),
        local_settings,
        local_credentials,
    );

    let registry = RemoteConnectionRegistry::new();
    registry.set_provisioning_source(Arc::new(ProvisioningSourceAdapter(source)));
    let mut events = registry.subscribe();
    let snapshot = registry
        .connect_wsl_host(Some(&distro()), None, home.clone(), home.clone(), None)
        .await
        .expect("connect WSL host with provisioning");

    // The remote host resolved the provider through the provisioning target.
    let client = registry
        .stdio_client_for(&snapshot.remote_session_id)
        .expect("stdio client");
    let view = client
        .invoke("model-selection", "getView", WireValue::Json(json!({})))
        .await
        .expect("remote model-selection.getView");
    let view = view.as_json().expect("json");
    assert!(
        view["providers"]
            .as_array()
            .expect("providers")
            .iter()
            .any(|provider| provider["providerId"] == json!(provider_id)),
        "remote host must see the provisioned provider: {view}"
    );

    let log = next_log_contains(&mut events, "provider provisioning applied").await;
    assert_eq!(log["payload"]["level"], json!("info"));
    assert_eq!(
        log["payload"]["sessionId"],
        json!(snapshot.remote_session_id)
    );

    // A provider mutation re-syncs connected remotes (TS coordinator requestAll).
    let provider_two = format!("personal:e2e-resync-{}", std::process::id());
    let provider_two_for_store = provider_two.clone();
    local_store
        .mutate(move |snapshot| {
            snapshot.providers.push(ProviderRecord {
                provider_id: provider_two_for_store.clone(),
                provider_name: "Resynced Provider".to_string(),
                template_id: None,
                enabled: true,
                config: json!({
                    "group": "standard-personal",
                    "visibility": "visible",
                    "api": {"type": "openai-chat-completions", "baseUrl": "https://api.example.com/v1"},
                    "access": {"type": "api-key", "apiKey": "sk-e2e-secret-2"}
                }),
                models: vec![ModelRecord {
                    model_id: "resynced-model".to_string(),
                    config: default_model_config(),
                    enabled: true,
                    use_recommended: true,
                }],
            });
            Ok(())
        })
        .await
        .expect("add second provider");
    registry.reprovision_all("provider-settings-changed").await;
    let resynced = client
        .invoke("model-selection", "getView", WireValue::Json(json!({})))
        .await
        .expect("remote model-selection.getView after re-sync");
    assert!(
        resynced
            .as_json()
            .expect("json")
            .get("providers")
            .and_then(Value::as_array)
            .expect("providers")
            .iter()
            .any(|provider| provider["providerId"] == json!(provider_two)),
        "re-sync must publish the new provider: {resynced:?}"
    );

    registry.dispose_session(&snapshot.remote_session_id);
    std::env::remove_var("ZCODE_REMOTE_HOST_SOURCE");
    let _ = std::fs::remove_dir_all(&local_root);
}

#[test]
#[ignore = "requires a Linux zcode-server and a real WSL distro"]
fn wsl_install_uploads_verifies_and_is_idempotent() {
    let Some(source) = source() else {
        eprintln!("[wsl-e2e] skipped: no Linux zcode-server source");
        return;
    };
    // Force a fresh upload so the first install is observable.
    let Some(home) = remote_home() else {
        eprintln!("[wsl-e2e] skipped: no WSL home");
        return;
    };
    let installed_dir = format!("{home}/.nc-code/host");
    let _ = wsl_output(&["--", "rm", "-rf", &installed_dir]);
    let first: InstalledHost =
        install_host_in_wsl(&source, Some(&distro()), None).expect("install into WSL");
    assert!(first.uploaded, "the first install must upload");
    let local_sha = sha256_file(&source).expect("local sha");
    assert_eq!(first.sha256, local_sha);

    let remote_sha = wsl_output(&["--", "sha256sum", &first.path])
        .expect("sha256sum in WSL")
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string();
    assert_eq!(remote_sha, local_sha, "installed bytes must match");

    let second = install_host_in_wsl(&source, Some(&distro()), None).expect("second install");
    assert!(!second.uploaded, "matching manifest must skip the upload");
    assert_eq!(second.path, first.path);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires a Linux zcode-server and a real WSL distro"]
async fn wsl_host_installs_spawns_and_reports_its_exit() {
    let Some(source) = source() else {
        eprintln!("[wsl-e2e] skipped: no Linux zcode-server source");
        return;
    };
    let Some(home) = remote_home() else {
        eprintln!("[wsl-e2e] skipped: no WSL home");
        return;
    };
    std::env::set_var("ZCODE_REMOTE_HOST_SOURCE", &source);
    std::env::set_var("ZCODE_REMOTE_HOST_BIN", "unused-when-source-is-set");

    let registry = RemoteConnectionRegistry::new();
    let mut events = registry.subscribe();
    let snapshot = registry
        .connect_wsl_host(
            Some(&distro()),
            None,
            home.clone(),
            home.clone(),
            Some("wsl-e2e-request".to_string()),
        )
        .await
        .expect("connect WSL host");

    // The installed path is the manifest target and is executable.
    let installed_path = format!("{home}/.nc-code/host/zcode-server");
    let executable = wsl_output(&["--", "test", "-x", &installed_path]);
    assert!(executable.is_some(), "installed host must be executable");

    // The facade is the real stdio proxy: a task call round-trips through WSL.
    let tasks = registry
        .resolve_scoped(&snapshot.remote_session_id, &home, &home)
        .expect("scoped facade");
    let ctx = ChannelContext::new("wsl-e2e", ClientMode::DesktopContinuous);
    let listed = tasks
        .call(
            &ctx,
            "listTasks",
            vec![WireValue::Json(json!({"workspacePath": home}))],
            CancelToken::new(),
        )
        .await
        .expect("listTasks inside WSL");
    assert!(
        matches!(listed, WireValue::Json(Value::Array(_))),
        "task list must be a real array: {listed:?}"
    );

    // Unexpected host exit propagates to the renderer event.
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
    assert!(registry.get_session(&snapshot.remote_session_id).is_some());
    registry.dispose_session(&snapshot.remote_session_id);

    std::env::remove_var("ZCODE_REMOTE_HOST_SOURCE");
    std::env::remove_var("ZCODE_REMOTE_HOST_BIN");
}
/// The full Electron bridge path: a real local server with the same registry,
/// then the exact scoped `/ws` URL the bridge opens, then a real task call that
/// must be served by the WSL host (not the local one).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires a Linux zcode-server and a real WSL distro"]
async fn scoped_ws_over_a_real_server_routes_task_calls_to_wsl() {
    let Some(source) = source() else {
        eprintln!("[wsl-e2e] skipped: no Linux zcode-server source");
        return;
    };
    let Some(home) = remote_home() else {
        eprintln!("[wsl-e2e] skipped: no WSL home");
        return;
    };
    std::env::set_var("ZCODE_REMOTE_HOST_SOURCE", &source);

    let root = std::env::temp_dir().join(format!(
        "nc-scoped-ws-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(root.join("home")).expect("home");
    std::fs::create_dir_all(root.join("data")).expect("data");
    let paths = AppPaths::new(root.join("home"), root.join("data"));
    let backend = nc_code_app::build(paths).expect("build app");
    let remotes = Arc::clone(&backend.client.remotes);
    let snapshot = remotes
        .connect_wsl_host(
            Some(&distro()),
            None,
            home.clone(),
            home.clone(),
            Some("scoped-ws".to_string()),
        )
        .await
        .expect("connect WSL host");

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind local server");
    let addr = listener.local_addr().expect("addr");
    let registry = Arc::clone(&backend.registry);
    let remotes_for_server = Arc::clone(&remotes);
    let server = tokio::spawn(async move {
        let _ = nc_code_server::serve(
            listener,
            registry,
            nc_code_server::ServerOptions {
                remote: Some(remotes_for_server),
                ..Default::default()
            },
        )
        .await;
    });

    let url = format!(
        "ws://{addr}/ws?remoteSessionId={}&workspacePath={}&workspaceIdentity={}",
        snapshot.remote_session_id, home, home
    );
    let scoped = WsChannelClient::connect(&url)
        .await
        .expect("scoped ws connect");
    let listed = scoped
        .invoke(
            "zcode-task",
            "listTasks",
            WireValue::Array(vec![WireValue::Json(json!({"workspacePath": home}))]),
        )
        .await
        .expect("listTasks through the scoped WS");
    assert!(
        matches!(listed, WireValue::Json(Value::Array(_))),
        "task list must be a real array: {listed:?}"
    );

    remotes.dispose_session(&snapshot.remote_session_id);
    server.abort();
    std::env::remove_var("ZCODE_REMOTE_HOST_SOURCE");
    let _ = std::fs::remove_dir_all(&root);
}
