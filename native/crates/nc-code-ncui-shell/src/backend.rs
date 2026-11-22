//! Embedded ZCode backend for the NC-UI window.
//!
//! The composition is the same one the Tauri shell uses
//! (`nc-code-shell/src/backend.rs`): a channel registry, the automation
//! scheduler, the in-process NC-AG runtime and `nc_code_server::serve` on a
//! loopback listener. Unlike NC-UI's own asset server this listener uses a
//! pinned port, so the page can be told its origin explicitly.

use std::path::Path;
use std::sync::Arc;

use nc_code_server::{ServerOptions, WorkspaceInfo};
use nc_code_service_core::AppPaths;
use tokio::net::TcpListener;

pub struct BackendHandle {
    pub origin: String,
    pub channels: usize,
}

const DEFAULT_SHELL_PORT: u16 = 43117;

/// Start the backend. The returned origin is what `zcode.backendOrigin` reports.
pub async fn start(
    static_dir: &Path,
    browser_port: Option<Arc<dyn nc_code_host::tools::browser::BrowserControlPort>>,
) -> Result<BackendHandle, String> {
    if !static_dir.join("index.html").is_file() {
        return Err(format!(
            "web frontend build not found at {}",
            static_dir.display()
        ));
    }
    let backend = nc_code_app::build_with_ports(AppPaths::from_env(), browser_port, None)
        .map_err(|error| format!("channel registration failed: {error}"))?;
    let registry = Arc::clone(&backend.registry);
    let channels = registry.len();

    // The scheduler and NC-AG run for the whole process lifetime on the runtime
    // created in main; dropping their join handles does not stop them.
    tokio::spawn(nc_code_app::run_automation_scheduler(Arc::clone(
        &backend.agent.service,
    )));
    let ncag = match nc_code_orchestrator::NcagConfig::from_env() {
        Ok(config) => {
            nc_code_orchestrator::main_support::runtime_from_config(config, &backend.paths)
                .map(Arc::new)
                .ok()
        }
        Err(_) => None,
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
        static_dir: Some(static_dir.to_path_buf()),
        spa_fallback: true,
        server_id: "zcode-shell".to_owned(),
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
    // the whole bootstrap contract depends on the origin we hand to the page.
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
            eprintln!("zcode-ncui-shell: backend server stopped: {error}");
        }
    });
    Ok(BackendHandle { origin, channels })
}

/// Bind the configured port without serving, for diagnostics and tests.
#[cfg(test)]
use std::net::SocketAddr;

#[cfg(test)]
pub async fn bind_for_test() -> Result<SocketAddr, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|error| format!("cannot bind a loopback listener: {error}"))?;
    listener
        .local_addr()
        .map_err(|error| format!("cannot read the listener address: {error}"))
}

#[cfg(test)]
mod tests {
    use super::bind_for_test;

    #[tokio::test]
    async fn binds_a_loopback_address() {
        let address = bind_for_test().await.expect("bind succeeds");
        assert!(address.ip().is_loopback());
        assert_ne!(address.port(), 0);
    }
}
