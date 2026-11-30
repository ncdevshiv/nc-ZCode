//! Embedded ZCode backend for the GPUI window.
//!
//! Same composition as the Tauri shell (`nc-code-shell/src/backend.rs`) and the
//! NC-UI shell (`nc-code-ncui-shell/src/backend.rs`): a channel registry, the
//! automation scheduler, the in-process NC-AG runtime and
//! `nc_code_server::serve` on a pinned loopback listener. The GPUI client
//! connects over the same `/ws?client_mode=desktop-continuous` channel
//! transport; no web assets are served (the UI is native).

use std::sync::Arc;

use nc_code_server::{ServerOptions, WorkspaceInfo};
use nc_code_service_core::AppPaths;
use nc_code_service_core::logger::ServiceLogger;
use tokio::net::TcpListener;

pub struct BackendHandle {
    pub origin: String,
    pub channels: usize,
}

const DEFAULT_SHELL_PORT: u16 = 43117;

/// Start the backend on its own Tokio runtime thread and return once the
/// listener is bound. The runtime intentionally leaks: it serves for the whole
/// process lifetime, like the shell runtimes do.
pub fn spawn() -> Result<BackendHandle, String> {
    let (tx, rx) = std::sync::mpsc::channel::<Result<BackendHandle, String>>();
    std::thread::Builder::new()
        .name("zcode-gpui-backend".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = tx.send(Err(format!("cannot start the async runtime: {error}")));
                    return;
                }
            };
            match runtime.block_on(start()) {
                Ok(handle) => {
                    let _ = tx.send(Ok(handle));
                    // Keep the runtime alive for the process lifetime.
                    std::mem::forget(runtime);
                }
                Err(error) => {
                    let _ = tx.send(Err(error));
                }
            }
        })
        .map_err(|error| format!("cannot spawn the backend thread: {error}"))?;
    rx.recv().map_err(|_| "backend thread exited".to_string())?
}

async fn start() -> Result<BackendHandle, String> {
    let backend = nc_code_app::build_with_ports(AppPaths::from_env(), None, None)
        .map_err(|error| format!("channel registration failed: {error}"))?;
    let registry = Arc::clone(&backend.registry);
    let channels = registry.len();

    // The automation scheduling loop shares the same implementation as the
    // server entry point (20s polling, claim -> dispatch -> settle).
    tokio::spawn(nc_code_app::run_automation_scheduler(Arc::clone(
        &backend.agent.service,
    )));
    // NC-AG runs in-process with the desktop shell (specs/nc-ag-orchestration.md §8).
    let ncag = match nc_code_orchestrator::NcagConfig::from_env() {
        Ok(config) => {
            nc_code_orchestrator::main_support::runtime_from_config(config, &backend.paths)
                .map(Arc::new)
                .ok()
        }
        Err(error) => {
            ServiceLogger::new("nc-code-gpui")
                .warn(None, format!("NC-AG disabled: {}", error.message));
            None
        }
    };
    if let Some(runtime) = &ncag {
        let shutdown = nc_code_orchestrator::new_shutdown_flag();
        let flag = Arc::clone(&shutdown);
        let task = Arc::clone(runtime);
        tokio::spawn(async move { task.run_background(flag).await });
        std::mem::forget(shutdown);
    }

    struct AgentTaskActivity(Arc<nc_code_services_agent::AgentService>);
    #[async_trait::async_trait]
    impl nc_code_server::TaskActivity for AgentTaskActivity {
        async fn running_task_count(&self) -> usize {
            self.0.running_task_count().await
        }
    }
    let options = ServerOptions {
        // The GPUI shell serves no web assets; only the channel endpoints are used.
        static_dir: None,
        spa_fallback: false,
        server_id: "zcode-gpui".to_owned(),
        name: None,
        workspaces: vec![WorkspaceInfo::new(
            backend.paths.home_dir().to_string_lossy().to_string(),
        )],
        ncag,
        task_activity: Some(Arc::new(AgentTaskActivity(Arc::clone(
            &backend.agent.service,
        )))),
    };

    // A second instance must fail loudly rather than move to an ephemeral port:
    // the bootstrap contract depends on the origin we hand to the UI.
    let preferred = std::env::var("ZCODE_SHELL_PORT")
        .ok()
        .and_then(|value| value.trim().parse::<u16>().ok())
        .unwrap_or(DEFAULT_SHELL_PORT);
    let listener = TcpListener::bind(("127.0.0.1", preferred)).await.map_err(|error| {
        format!("cannot bind the backend on 127.0.0.1:{preferred}: {error} (another ZCode instance may be running)")
    })?;
    let address = listener
        .local_addr()
        .map_err(|error| format!("cannot read the listener address: {error}"))?;
    let origin = format!("http://{address}/");
    tokio::spawn(async move {
        if let Err(error) = nc_code_server::serve(listener, registry, options).await {
            ServiceLogger::new("nc-code-gpui")
                .error(None, format!("backend server stopped: {error}"));
        }
    });
    Ok(BackendHandle { origin, channels })
}
