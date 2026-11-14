//! Rust window-connection registry (spec ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¾Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â¦ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§2).
//!
//! Re-invents TS `windowRemoteConnectionRegistry.ts` semantics over an
//! in-process facade set: `connect` mints a `remoteSessionId` for a
//! workspace (SSH host key / WSL distro+user / Docker dedicated), later
//! resolves that id back to the owning `TaskService` facade. The registry
//! is the single owner of remote-session routing for the window
//! controller; the controller never guesses a facade by workspace path.
//!
//! Transports: the facade supplied at `connect` time is the already-
//! forwarded channel for that target (WSL bind / Docker volume share /
//! SSH tunnel to a remote `zcode-server`). SSH tunnel children are owned by
//! the registry and monitored: an unexpected exit is a real host exit and
//! publishes `session-closed` + a `warn` connection log, while `dispose`
//! stops the monitor first so a deliberate close never looks like a crash.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use nc_code_channels::{Channel, EventBus};
use nc_code_rpc::WireValue;
use nc_code_service_core::ServiceError;
use nc_code_services_agent::TaskService;
use serde_json::json;

use crate::remote_scope::RemoteTransport;
use crate::remote_stdio_facade::{StdioChannelClient, StdioTaskService};
use crate::remote_ws_facade::WsTaskService;

/// Local half of cross-environment provider provisioning (TS
/// `ProviderProvisioningSource`). Implemented by the provider crate; injected
/// by the composition root so this crate stays free of provider storage.
#[async_trait::async_trait]
pub trait RemoteProvisioningSource: Send + Sync {
    async fn read(&self, sync_id: &str) -> Result<serde_json::Value, ServiceError>;
}

#[derive(Debug, Clone)]
pub struct RemoteSessionSnapshot {
    pub remote_session_id: String,
    pub workspace_path: String,
    pub workspace_identity: String,
    pub generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteConnectionState {
    Connecting,
    Online,
    Closing,
    Failed,
    Disconnected,
}

struct Entry {
    workspace_path: String,
    workspace_identity: String,
    generation: u64,
    state: RemoteConnectionState,
    /// Task-channel facade: in-process `TaskService` (local/host-remote) or
    /// `crate::remote_ws_facade::WsTaskService` (WS-forwarded over a tunnel).
    tasks: Arc<dyn Channel>,
    /// Live remote transport for per-connection scoping (None for an in-process
    /// local facade).
    transport: Option<RemoteTransport>,
    tunnel: Option<Tunnel>,
}

/// One live remote host child. The registry stops it through `stop` + pid; the
/// transport (SSH tunnel / stdio host) owns the process handle itself.
struct Tunnel {
    stop: Arc<AtomicBool>,
    kind: ChildKind,
}

enum ChildKind {
    /// `ssh -N -L`: the registry spawned the Child and owns the pid directly.
    Ssh { pid: u32 },
    /// WSL/Docker host over stdio: the `StdioChannelClient` owns/reaps the Child.
    Stdio { client: Arc<StdioChannelClient> },
}

/// Window-scoped remote-connection registry. One instance per window host.
pub struct RemoteConnectionRegistry {
    sessions: Arc<std::sync::Mutex<HashMap<String, Entry>>>,
    next_id: std::sync::atomic::AtomicU64,
    /// Lifecycle facts for the Tauri/Electron bridge:
    /// `{"kind":"connection-log","payload":<RemoteConnectionRuntimeLog>}` and
    /// `{"kind":"session-closed","payload":<RemoteSessionClosedEvent>}`.
    events: EventBus,
    /// `window-host-<id>` label carried by connection logs (TS parity).
    label: String,
    /// Local provider/settings/credential source used to provision a remote
    /// environment right after connect (TS `ProviderProvisioningSource`).
    provisioning_source: OnceLock<Arc<dyn RemoteProvisioningSource>>,
}

impl RemoteConnectionRegistry {
    pub fn new() -> Arc<Self> {
        Self::with_label("window-host-main")
    }

    pub fn with_label(label: impl Into<String>) -> Arc<Self> {
        Arc::new(Self {
            sessions: Arc::new(std::sync::Mutex::new(HashMap::new())),
            next_id: std::sync::atomic::AtomicU64::new(1),
            events: EventBus::default(),
            label: label.into(),
            provisioning_source: OnceLock::new(),
        })
    }

    /// Inject the local provisioning source from the composition root.
    pub fn set_provisioning_source(&self, source: Arc<dyn RemoteProvisioningSource>) {
        let _ = self.provisioning_source.set(source);
    }

    /// Subscribe to lifecycle events (`connection-log` / `session-closed`).
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<WireValue> {
        self.events.subscribe()
    }

    fn next_id(&self, prefix: &str) -> String {
        let seq = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!(
            "{prefix}-{}-{seq}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        )
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
        self.sessions.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Connect a remote workspace: register the forwarded facade and mint a
    /// logical session id (mirrors TS `connect` ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¾Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¾ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ descriptor with
    /// `remoteSessionId` + `generation`).
    pub fn connect(
        &self,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
        tasks: Arc<TaskService>,
    ) -> RemoteSessionSnapshot {
        let tasks: Arc<dyn Channel> = tasks;
        self.connect_with_tunnel(workspace_path, workspace_identity, tasks, None, None)
    }

    /// Register a pre-built WS facade (e.g. [`WsTaskService`] connected to a
    /// tunneled `ws://ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¾Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â¦ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¦/ws` endpoint) without spawning a tunnel child. The
    /// caller owns the tunnel lifetime; `dispose` closes the session.
    pub fn connect_ws_facade(
        &self,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
        tasks: Arc<WsTaskService>,
    ) -> RemoteSessionSnapshot {
        let transport = RemoteTransport::Ws(Arc::clone(tasks.client()));
        let tasks: Arc<dyn Channel> = tasks;
        self.connect_with_tunnel(
            workspace_path,
            workspace_identity,
            tasks,
            Some(transport),
            None,
        )
    }

    /// SSH tunnel + WS facade: `ssh -N -L` to the remote `zcode-server`, then
    /// a [`WsTaskService`] over the tunneled WS endpoint (real wire proxy ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¾Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â¦ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â
    /// invokes go over WS, never an in-process `TaskService`). The registry
    /// owns the tunnel child and kills it on dispose (no process leak).
    pub async fn connect_ssh_tunnel_ws(
        &self,
        host: &str,
        remote_port: u16,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
    ) -> Result<RemoteSessionSnapshot, ServiceError> {
        self.connect_ssh_tunnel_ws_with_port(
            host,
            None,
            remote_port,
            workspace_path,
            workspace_identity,
        )
        .await
    }

    /// Same as [`Self::connect_ssh_tunnel_ws`] with an explicit SSH transport port
    /// (`ssh -p`). `None` keeps the OpenSSH default (22).
    pub async fn connect_ssh_tunnel_ws_with_port(
        &self,
        host: &str,
        ssh_port: Option<u16>,
        remote_port: u16,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
    ) -> Result<RemoteSessionSnapshot, ServiceError> {
        self.connect_ssh_tunnel_ws_with_port_and_request(
            host,
            ssh_port,
            remote_port,
            workspace_path,
            workspace_identity,
            None,
        )
        .await
    }

    /// Same as [`Self::connect_ssh_tunnel_ws_with_port`] with the renderer's
    /// `requestId`, so connection logs can be correlated with the connect call
    /// (TS `remoteConnectionProgressContext` contract).
    pub async fn connect_ssh_tunnel_ws_with_port_and_request(
        &self,
        host: &str,
        ssh_port: Option<u16>,
        remote_port: u16,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
        request_id: Option<String>,
    ) -> Result<RemoteSessionSnapshot, ServiceError> {
        let host = host.trim();
        if host.is_empty() {
            return Err(ServiceError::invalid_params("ssh host is required"));
        }
        self.report_log(
            request_id.as_deref(),
            None,
            "info",
            format!("connecting remote source target=ssh:{host}:{remote_port}"),
        );
        let ssh_bin = std::env::var("ZCODE_SSH_BIN").unwrap_or_else(|_| "ssh".to_string());
        let (tunnel, local_port) =
            match self.ssh_tunnel_with_port(&ssh_bin, host, ssh_port, remote_port) {
                Ok(value) => value,
                Err(reason) => {
                    self.report_log(
                        request_id.as_deref(),
                        None,
                        "error",
                        format!("ssh tunnel failed ({host}:{remote_port}): {reason}"),
                    );
                    return Err(ServiceError::named(
                        "RemoteSourceUnavailable",
                        format!("ssh tunnel failed ({host}:{remote_port}): {reason}"),
                    ));
                }
            };
        let facade = WsTaskService::connect(&format!("ws://127.0.0.1:{local_port}/ws"))
            .await
            .map_err(|error| {
                ServiceError::named(
                    "RemoteSourceUnavailable",
                    format!("ws facade connect failed ({host}:{remote_port}): {error}"),
                )
            });
        match facade {
            Ok(facade) => {
                let ws_client = Arc::clone(facade.client());
                let facade: Arc<dyn Channel> = facade;
                let snapshot = self.connect_with_tunnel(
                    workspace_path,
                    workspace_identity,
                    facade,
                    Some(RemoteTransport::Ws(Arc::clone(&ws_client))),
                    Some(tunnel),
                );
                if let Err(error) = self
                    .provision_remote(
                        &snapshot,
                        &format!("ssh:{host}:{remote_port}"),
                        &RemoteTransport::Ws(Arc::clone(&ws_client)),
                        request_id.as_deref(),
                    )
                    .await
                {
                    self.dispose_session(&snapshot.remote_session_id);
                    return Err(error);
                }
                self.report_log(
                    request_id.as_deref(),
                    Some(&snapshot.remote_session_id),
                    "info",
                    format!("remote source ready ({host}:{remote_port})"),
                );
                Ok(snapshot)
            }
            Err(error) => {
                self.report_log(
                    request_id.as_deref(),
                    None,
                    "error",
                    format!("ws facade connect failed ({host}:{remote_port}): {error}"),
                );
                let mut tunnel = Some(tunnel);
                kill_tunnel(&mut tunnel);
                Err(error)
            }
        }
    }

    fn connect_with_tunnel(
        &self,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
        tasks: Arc<dyn Channel>,
        transport: Option<RemoteTransport>,
        tunnel: Option<std::process::Child>,
    ) -> RemoteSessionSnapshot {
        let workspace_path = workspace_path.into();
        let workspace_identity = workspace_identity.into();
        let remote_session_id = self.next_id("remote-session");
        let tunnel =
            tunnel.map(|child| self.start_tunnel_monitor(remote_session_id.clone(), child));
        self.lock().insert(
            remote_session_id.clone(),
            Entry {
                workspace_path: workspace_path.clone(),
                workspace_identity: workspace_identity.clone(),
                generation: 1,
                state: RemoteConnectionState::Online,
                tasks,
                transport,
                tunnel,
            },
        );
        RemoteSessionSnapshot {
            remote_session_id,
            workspace_path,
            workspace_identity,
            generation: 1,
        }
    }

    /// Provision the remote environment right after connect. TS runs the same
    /// initial sync before resolving the connect; a failure disposes the session.
    async fn provision_remote(
        &self,
        snapshot: &RemoteSessionSnapshot,
        label: &str,
        client: &RemoteTransport,
        request_id: Option<&str>,
    ) -> Result<(), ServiceError> {
        let Some(source) = self.provisioning_source.get() else {
            return Ok(());
        };
        // A fresh id per attempt: the target records results by syncId, and a
        // re-sync after a provider change must actually apply (TS uses a UUID).
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let sync_id = format!("remote-provision-{}-{nonce}", snapshot.remote_session_id);
        let envelope = match source.read(&sync_id).await {
            Ok(envelope) => envelope,
            Err(error) => {
                let message = format!("provider provisioning source failed ({label}): {error}");
                self.report_log(
                    request_id,
                    Some(&snapshot.remote_session_id),
                    "error",
                    message.clone(),
                );
                return Err(ServiceError::named("RemoteSourceUnavailable", message));
            }
        };
        match client
            .invoke(
                "provider-provisioning-target",
                "apply",
                WireValue::Json(envelope),
            )
            .await
        {
            Ok(result) => {
                let status = result
                    .as_json()
                    .and_then(|value| {
                        value
                            .get("status")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| "unknown".to_string());
                self.report_log(
                    request_id,
                    Some(&snapshot.remote_session_id),
                    "info",
                    format!("provider provisioning {status} ({label})"),
                );
                Ok(())
            }
            Err(error) => {
                let message = format!("provider provisioning failed ({label}): {error}");
                self.report_log(
                    request_id,
                    Some(&snapshot.remote_session_id),
                    "error",
                    message.clone(),
                );
                Err(ServiceError::named("RemoteSourceUnavailable", message))
            }
        }
    }

    /// Re-apply the local provider snapshot to every connected remote
    /// environment (TS `ProviderProvisioningEnvironmentCoordinator.requestAll`).
    /// A failure is logged and never disposes a live session.
    pub async fn reprovision_all(&self, trigger: &str) {
        if self.provisioning_source.get().is_none() {
            return;
        }
        let sessions: Vec<(RemoteSessionSnapshot, RemoteTransport)> = {
            let guard = self.lock();
            guard
                .iter()
                .filter_map(|(id, entry)| {
                    if !matches!(entry.state, RemoteConnectionState::Online) {
                        return None;
                    }
                    let transport = entry.transport.clone()?;
                    Some((
                        RemoteSessionSnapshot {
                            remote_session_id: id.clone(),
                            workspace_path: entry.workspace_path.clone(),
                            workspace_identity: entry.workspace_identity.clone(),
                            generation: entry.generation,
                        },
                        transport,
                    ))
                })
                .collect()
        };
        for (snapshot, transport) in sessions {
            let label = format!("remote:{}", snapshot.workspace_path);
            if let Err(error) = self
                .provision_remote(&snapshot, &label, &transport, None)
                .await
            {
                self.report_log(
                    None,
                    Some(&snapshot.remote_session_id),
                    "warn",
                    format!("provider re-sync failed ({trigger}): {error}"),
                );
            }
        }
    }

    /// Publish one renderer-facing connection log. `source`/`label` mirror the
    /// Electron main-process values (`window-host-controller` / `window-host-<id>`).
    pub fn report_log(
        &self,
        request_id: Option<&str>,
        session_id: Option<&str>,
        level: &str,
        message: impl Into<String>,
    ) {
        let mut payload = json!({
            "label": self.label,
            "level": level,
            "source": "window-host-controller",
            "message": message.into(),
            "timestamp": local_hhmmss(),
        });
        if let Some(request_id) = request_id.filter(|value| !value.trim().is_empty()) {
            payload["requestId"] = json!(request_id);
        }
        if let Some(session_id) = session_id.filter(|value| !value.trim().is_empty()) {
            payload["sessionId"] = json!(session_id);
        }
        self.events.send(WireValue::Json(json!({
            "kind": "connection-log",
            "payload": payload,
        })));
    }

    /// Monitor the owned SSH tunnel. A child that exits on its own is a real
    /// host exit: the entry becomes `Disconnected` and the renderer receives
    /// `session-closed` + a `warn` log (TS `handle.onDidClose` ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¾Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¾ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ `handleClosed`).
    /// A disposal sets `stop` first, so killing the tunnel never emits a close.
    fn start_tunnel_monitor(
        &self,
        remote_session_id: String,
        mut child: std::process::Child,
    ) -> Tunnel {
        let pid = child.id();
        let stop = Arc::new(AtomicBool::new(false));
        let sessions = Arc::clone(&self.sessions);
        let events = self.events.clone();
        let label = self.label.clone();
        let stop_for_thread = Arc::clone(&stop);
        std::thread::spawn(move || {
            let exit = loop {
                if stop_for_thread.load(Ordering::SeqCst) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                match child.try_wait() {
                    Ok(Some(status)) => break Some(status),
                    Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
                    Err(_) => break None,
                }
            };
            let exit_code = exit.as_ref().and_then(|status| status.code());
            let signal = exit.as_ref().and_then(exit_signal_name);
            publish_host_exit(
                &sessions,
                &events,
                &label,
                &remote_session_id,
                exit_code,
                signal,
                stop_for_thread.load(Ordering::SeqCst),
            );
        });
        Tunnel {
            stop,
            kind: ChildKind::Ssh { pid },
        }
    }

    /// Insert a stdio-hosted remote session and monitor its child. The
    /// `StdioChannelClient` owns the child; disposal sets `stop` then tree-kills
    /// by pid, so a deliberate close never emits a host-exit event.
    fn connect_with_stdio(
        &self,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
        tasks: Arc<dyn Channel>,
        client: Arc<StdioChannelClient>,
        stop: Arc<AtomicBool>,
    ) -> RemoteSessionSnapshot {
        let workspace_path = workspace_path.into();
        let workspace_identity = workspace_identity.into();
        let remote_session_id = self.next_id("remote-session");
        self.lock().insert(
            remote_session_id.clone(),
            Entry {
                workspace_path: workspace_path.clone(),
                workspace_identity: workspace_identity.clone(),
                generation: 1,
                state: RemoteConnectionState::Online,
                tasks,
                transport: Some(RemoteTransport::Stdio(Arc::clone(&client))),
                tunnel: Some(Tunnel {
                    stop: Arc::clone(&stop),
                    kind: ChildKind::Stdio {
                        client: Arc::clone(&client),
                    },
                }),
            },
        );
        // Start after insertion: an immediately-exiting child must find its
        // entry and still emit the host-exit facts.
        self.start_host_monitor(remote_session_id.clone(), client, stop);
        RemoteSessionSnapshot {
            remote_session_id,
            workspace_path,
            workspace_identity,
            generation: 1,
        }
    }

    fn start_host_monitor(
        &self,
        remote_session_id: String,
        client: Arc<StdioChannelClient>,
        stop: Arc<AtomicBool>,
    ) {
        let sessions = Arc::clone(&self.sessions);
        let events = self.events.clone();
        let label = self.label.clone();
        tokio::spawn(async move {
            let mut exit_rx = client.exit_receiver();
            if exit_rx.borrow().is_none() && exit_rx.changed().await.is_err() {
                return;
            }
            let status = *exit_rx.borrow();
            if stop.load(Ordering::SeqCst) {
                return;
            }
            let exit_code = status.and_then(|status| status.code());
            let signal = status.as_ref().and_then(exit_signal_name);
            publish_host_exit(
                &sessions,
                &events,
                &label,
                &remote_session_id,
                exit_code,
                signal,
                stop.load(Ordering::SeqCst),
            );
        });
    }

    /// SSH transport gate: spawn `ssh` (argv form, no shell) to prove the
    /// target is reachable before registering the forwarded facade. Fails
    /// closed with `RemoteSourceUnavailable` when `ssh` is missing, times out,
    /// or the probe output lacks the marker ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¾Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â¦ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â never registers a fake session.
    pub fn connect_ssh(
        &self,
        host: &str,
        port: u16,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
        tasks: Arc<TaskService>,
    ) -> Result<RemoteSessionSnapshot, ServiceError> {
        let host = host.trim();
        if host.is_empty() {
            return Err(ServiceError::invalid_params("ssh host is required"));
        }
        let ssh_bin = std::env::var("ZCODE_SSH_BIN").unwrap_or_else(|_| "ssh".to_string());
        self.report_log(
            None,
            None,
            "info",
            format!("connecting remote source target=ssh:{host}:{port}"),
        );
        self.ssh_probe(&ssh_bin, host, port).map_err(|reason| {
            self.report_log(
                None,
                None,
                "error",
                format!("ssh target unreachable ({host}:{port}): {reason}"),
            );
            ServiceError::named(
                "RemoteSourceUnavailable",
                format!("ssh target unreachable ({host}:{port}): {reason}"),
            )
        })?;
        let snapshot = self.connect(workspace_path, workspace_identity, tasks);
        self.report_log(
            None,
            Some(&snapshot.remote_session_id),
            "info",
            format!("remote source ready ({host}:{port})"),
        );
        Ok(snapshot)
    }

    /// WSL remote host: spawn the deployed stdio host inside `distro` (optional
    /// `user`) and register a real stdio task facade. Mirrors TS
    /// `buildWslArgs` (`-d`, `-u`, `--`) + `WSLBackend.exec`.
    pub async fn connect_wsl_host(
        &self,
        distro: Option<&str>,
        user: Option<&str>,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
        request_id: Option<String>,
    ) -> Result<RemoteSessionSnapshot, ServiceError> {
        let workspace_path = workspace_path.into();
        let workspace_identity = workspace_identity.into();
        let program = std::env::var("ZCODE_WSL_BIN").unwrap_or_else(|_| "wsl.exe".to_string());
        let label = format!(
            "wsl:{}",
            distro
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or("default")
        );
        let host_bin = self
            .resolve_deployed_host_for_wsl(distro, user, request_id.as_deref(), &label)
            .await?;
        let mut command = vec![host_bin];
        command.extend(host_process_args(&workspace_path));
        let args = wsl_host_args(distro, user, &command);
        self.connect_stdio_host(
            &program,
            &args,
            workspace_path,
            workspace_identity,
            request_id,
            &label,
        )
        .await
    }

    /// Deploy the host into WSL when a local Linux source is configured;
    /// otherwise use the configured/pre-installed bin. Installation is
    /// idempotent (manifest SHA-256) and every outcome is logged.
    async fn resolve_deployed_host_for_wsl(
        &self,
        distro: Option<&str>,
        user: Option<&str>,
        request_id: Option<&str>,
        label: &str,
    ) -> Result<String, ServiceError> {
        let Some(source) = crate::remote_host_deploy::default_host_source() else {
            return Ok(remote_host_bin());
        };
        let distro = distro.map(str::to_string);
        let user = user.map(str::to_string);
        let installed = tokio::task::spawn_blocking(move || {
            crate::remote_host_deploy::install_host_in_wsl(
                &source,
                distro.as_deref(),
                user.as_deref(),
            )
        })
        .await
        .map_err(|error| {
            ServiceError::named(
                "RemoteSourceUnavailable",
                format!("host install task failed ({label}): {error}"),
            )
        })
        .and_then(|result| result);
        match installed {
            Ok(installed) => {
                let short = &installed.sha256[..installed.sha256.len().min(12)];
                self.report_log(
                    request_id,
                    None,
                    "info",
                    if installed.uploaded {
                        format!(
                            "installed remote host {} sha256={short} ({label})",
                            installed.version
                        )
                    } else {
                        format!(
                            "remote host {} already installed sha256={short} ({label})",
                            installed.version
                        )
                    },
                );
                Ok(installed.path)
            }
            Err(error) => {
                self.report_log(
                    request_id,
                    None,
                    "error",
                    format!("remote host install failed ({label}): {error}"),
                );
                Err(error)
            }
        }
    }

    /// Docker remote host: spawn the deployed stdio host inside a running
    /// container (`docker exec -i`) and register a real stdio task facade.
    pub async fn connect_docker_host(
        &self,
        container: &str,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
        request_id: Option<String>,
    ) -> Result<RemoteSessionSnapshot, ServiceError> {
        let container = container.trim();
        if container.is_empty() {
            return Err(ServiceError::invalid_params(
                "target.container is required for docker",
            ));
        }
        let workspace_path = workspace_path.into();
        let workspace_identity = workspace_identity.into();
        let program = std::env::var("ZCODE_DOCKER_BIN").unwrap_or_else(|_| "docker".to_string());
        let label = format!("docker:{container}");
        let host_bin = self
            .resolve_deployed_host_for_docker(container, request_id.as_deref(), &label)
            .await?;
        let mut command = vec![host_bin];
        command.extend(host_process_args(&workspace_path));
        let args = docker_host_args(container, &command);
        self.connect_stdio_host(
            &program,
            &args,
            workspace_path,
            workspace_identity,
            request_id,
            &label,
        )
        .await
    }

    async fn resolve_deployed_host_for_docker(
        &self,
        container: &str,
        request_id: Option<&str>,
        label: &str,
    ) -> Result<String, ServiceError> {
        let Some(source) = crate::remote_host_deploy::default_host_source() else {
            return Ok(remote_host_bin());
        };
        let container = container.to_string();
        let installed = tokio::task::spawn_blocking(move || {
            crate::remote_host_deploy::install_host_in_docker(&source, &container)
        })
        .await
        .map_err(|error| {
            ServiceError::named(
                "RemoteSourceUnavailable",
                format!("host install task failed ({label}): {error}"),
            )
        })
        .and_then(|result| result);
        match installed {
            Ok(installed) => {
                let short = &installed.sha256[..installed.sha256.len().min(12)];
                self.report_log(
                    request_id,
                    None,
                    "info",
                    if installed.uploaded {
                        format!(
                            "installed remote host {} sha256={short} ({label})",
                            installed.version
                        )
                    } else {
                        format!(
                            "remote host {} already installed sha256={short} ({label})",
                            installed.version
                        )
                    },
                );
                Ok(installed.path)
            }
            Err(error) => {
                self.report_log(
                    request_id,
                    None,
                    "error",
                    format!("remote host install failed ({label}): {error}"),
                );
                Err(error)
            }
        }
    }

    /// Generic stdio host transport: spawn `program args...`, handshake over the
    /// channel protocol, register the stdio task facade, and monitor the child.
    /// WSL/Docker connect through this; a caller-supplied command is also how the
    /// remote host deployment step will plug in.
    #[allow(clippy::too_many_arguments)]
    pub async fn connect_stdio_host(
        &self,
        program: &str,
        args: &[String],
        workspace_path: String,
        workspace_identity: String,
        request_id: Option<String>,
        target_label: &str,
    ) -> Result<RemoteSessionSnapshot, ServiceError> {
        self.report_log(
            request_id.as_deref(),
            None,
            "info",
            format!("connecting remote source target={target_label}"),
        );
        let facade = match StdioTaskService::spawn(program, args).await {
            Ok(facade) => facade,
            Err(error) => {
                self.report_log(
                    request_id.as_deref(),
                    None,
                    "error",
                    format!("remote host start failed ({target_label}): {error}"),
                );
                return Err(error);
            }
        };
        // Handshake: one channel round-trip proves the deployed host speaks the
        // channel protocol before a logical session is registered.
        if let Err(error) = facade
            .client()
            .invoke("system", "info", WireValue::Json(json!({})))
            .await
        {
            facade.client().close().await;
            let message = format!("remote host handshake failed ({target_label}): {error}");
            self.report_log(request_id.as_deref(), None, "error", message.clone());
            return Err(ServiceError::named("RemoteSourceUnavailable", message));
        }
        let stop = Arc::new(AtomicBool::new(false));
        let client = Arc::clone(facade.client());
        let provisioning_client = Arc::clone(&client);
        let tasks: Arc<dyn Channel> = facade;
        let snapshot =
            self.connect_with_stdio(workspace_path, workspace_identity, tasks, client, stop);
        // Initial provider sync before the renderer can use the session; TS
        // rejects the connect when the first sync fails.
        if let Err(error) = self
            .provision_remote(
                &snapshot,
                target_label,
                &RemoteTransport::Stdio(Arc::clone(&provisioning_client)),
                request_id.as_deref(),
            )
            .await
        {
            self.dispose_session(&snapshot.remote_session_id);
            return Err(error);
        }
        self.report_log(
            request_id.as_deref(),
            Some(&snapshot.remote_session_id),
            "info",
            format!("remote source ready ({target_label})"),
        );
        Ok(snapshot)
    }

    /// SSH tunnel: `ssh -N -L <local>:<host>:<remotePort>` to a remote
    /// `zcode-server`, health-probed via HTTP `/healthz` on the local end.
    /// The tunnel `Child` is owned by the registry entry and killed on
    /// dispose/disconnect. The registered facade is still the in-process
    /// `TaskService` (WSL bind / Docker volume share parity); a WS-channel
    /// proxy over the tunnel is the documented next step for pure SSH hosts.
    pub fn connect_ssh_tunnel(
        &self,
        host: &str,
        remote_port: u16,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
        tasks: Arc<TaskService>,
    ) -> Result<RemoteSessionSnapshot, ServiceError> {
        let host = host.trim();
        if host.is_empty() {
            return Err(ServiceError::invalid_params("ssh host is required"));
        }
        let ssh_bin = std::env::var("ZCODE_SSH_BIN").unwrap_or_else(|_| "ssh".to_string());
        self.report_log(
            None,
            None,
            "info",
            format!("connecting remote source target=ssh:{host}:{remote_port}"),
        );
        let tunnel = match self.ssh_tunnel(&ssh_bin, host, remote_port) {
            Ok(tunnel) => tunnel,
            Err(reason) => {
                self.report_log(
                    None,
                    None,
                    "error",
                    format!("ssh tunnel failed ({host}:{remote_port}): {reason}"),
                );
                return Err(ServiceError::named(
                    "RemoteSourceUnavailable",
                    format!("ssh tunnel failed ({host}:{remote_port}): {reason}"),
                ));
            }
        };
        let tasks: Arc<dyn Channel> = tasks;
        let snapshot = self.connect_with_tunnel(
            workspace_path,
            workspace_identity,
            tasks,
            None,
            Some(tunnel),
        );
        self.report_log(
            None,
            Some(&snapshot.remote_session_id),
            "info",
            format!("remote source ready ({host}:{remote_port})"),
        );
        Ok(snapshot)
    }

    fn ssh_tunnel(
        &self,
        ssh_bin: &str,
        host: &str,
        remote_port: u16,
    ) -> Result<std::process::Child, String> {
        Ok(self
            .ssh_tunnel_with_port(ssh_bin, host, None, remote_port)?
            .0)
    }

    fn ssh_tunnel_with_port(
        &self,
        ssh_bin: &str,
        host: &str,
        ssh_port: Option<u16>,
        remote_port: u16,
    ) -> Result<(std::process::Child, u16), String> {
        let local_port = free_tcp_port().ok_or_else(|| "cannot bind a local port".to_string())?;
        let args = ssh_tunnel_args(host, ssh_port, remote_port, local_port);
        let mut child = std::process::Command::new(ssh_bin)
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn ssh ({ssh_bin}): {e}"))?;
        // Poll the local port: the remote `zcode-server` must answer /healthz.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while std::time::Instant::now() < deadline {
            if child
                .try_wait()
                .map_err(|e| format!("wait ssh tunnel: {e}"))?
                .is_some()
            {
                return Err("ssh tunnel exited before health probe".to_string());
            }
            if tcp_probe_health(local_port) {
                return Ok((child, local_port));
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = nc_code_proc::kill_tree(child.id(), 2_000);
        let _ = child.kill();
        Err("ssh tunnel /healthz probe timed out after 15s".to_string())
    }

    fn ssh_probe(&self, ssh_bin: &str, host: &str, port: u16) -> Result<String, String> {
        let port_str = port.to_string();
        let mut child = std::process::Command::new(ssh_bin)
            .args([
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=10",
                "-o",
                "StrictHostKeyChecking=accept-new",
                "-p",
                &port_str,
                host,
                "echo zcode-remote-ok",
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn ssh ({ssh_bin}): {e}"))?;
        let pid = child.id();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(child.wait());
        });
        use std::time::{Duration, Instant};
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(Ok(status)) => {
                    if !status.success() {
                        return Err(format!("ssh exited with {status}"));
                    }
                    return Ok("zcode-remote-ok".to_string());
                }
                Ok(Err(e)) => return Err(format!("wait ssh: {e}")),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("ssh wait channel closed".to_string())
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = nc_code_proc::kill_tree(pid, 2_000);
        Err("ssh probe timed out after 15s".to_string())
    }

    /// Bind (or rebind) a logical session to a workspace context: bumps the
    /// generation so stale owners cannot write through the old context.
    pub fn bind_workspace_context(
        &self,
        remote_session_id: &str,
        workspace_path: impl Into<String>,
        workspace_identity: impl Into<String>,
    ) -> Result<u64, ServiceError> {
        let workspace_path = workspace_path.into();
        let workspace_identity = workspace_identity.into();
        let mut sessions = self.lock();
        let entry = sessions.get_mut(remote_session_id).ok_or_else(|| {
            ServiceError::named(
                "RemoteSourceUnavailable",
                format!("remote session not found, remoteSessionId={remote_session_id}"),
            )
        })?;
        entry.workspace_path = workspace_path;
        entry.workspace_identity = workspace_identity;
        entry.generation += 1;
        entry.state = RemoteConnectionState::Online;
        Ok(entry.generation)
    }

    /// Resolve the owning facade for a fully-scoped attachment/mutation.
    /// Fails closed: unknown id, mismatched workspace, or non-online state
    /// all report `RemoteSourceUnavailable` (a routing fact, not a silent miss).
    pub fn resolve_scoped(
        &self,
        remote_session_id: &str,
        workspace_path: &str,
        workspace_identity: &str,
    ) -> Result<Arc<dyn Channel>, ServiceError> {
        let sessions = self.lock();
        let entry = sessions.get(remote_session_id).ok_or_else(|| {
            ServiceError::named(
                "RemoteSourceUnavailable",
                format!("remote session not found, remoteSessionId={remote_session_id}"),
            )
        })?;
        if entry.workspace_path != workspace_path || entry.workspace_identity != workspace_identity
        {
            return Err(ServiceError::named(
                "RemoteSourceUnavailable",
                format!("remote attachment scope does not match logical session, remoteSessionId={remote_session_id}"),
            ));
        }
        if !matches!(entry.state, RemoteConnectionState::Online) {
            return Err(ServiceError::named(
                "RemoteSourceUnavailable",
                format!("remote connection is not online, remoteSessionId={remote_session_id}"),
            ));
        }
        Ok(Arc::clone(&entry.tasks))
    }

    /// Live transport for a fully-scoped remote connection (`/ws?remoteSessionId=ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦`).
    /// Same fail-closed checks as [`Self::resolve_scoped`]; a local in-process
    /// session has no remote transport and is rejected (it must use the plain
    /// local connection).
    pub fn scoped_transport(
        &self,
        remote_session_id: &str,
        workspace_path: &str,
        workspace_identity: &str,
    ) -> Result<RemoteTransport, ServiceError> {
        let sessions = self.lock();
        let entry = sessions.get(remote_session_id).ok_or_else(|| {
            ServiceError::named(
                "RemoteSourceUnavailable",
                format!("remote session not found, remoteSessionId={remote_session_id}"),
            )
        })?;
        if entry.workspace_path != workspace_path || entry.workspace_identity != workspace_identity
        {
            return Err(ServiceError::named(
                "RemoteSourceUnavailable",
                format!("remote attachment scope does not match logical session, remoteSessionId={remote_session_id}"),
            ));
        }
        if !matches!(entry.state, RemoteConnectionState::Online) {
            return Err(ServiceError::named(
                "RemoteSourceUnavailable",
                format!("remote connection is not online, remoteSessionId={remote_session_id}"),
            ));
        }
        entry.transport.clone().ok_or_else(|| {
            ServiceError::named(
                "RemoteSourceUnavailable",
                format!(
                    "remote session has no live transport, remoteSessionId={remote_session_id}"
                ),
            )
        })
    }

    /// Find the unique logical session owning a workspace. More than one
    /// match is ambiguous and fails closed (mirrors TS `findSessionForWorkspace`).
    pub fn find_session_for_workspace(
        &self,
        workspace_path: &str,
        workspace_identity: &str,
    ) -> Result<Option<RemoteSessionSnapshot>, ServiceError> {
        let sessions = self.lock();
        let matches: Vec<(String, &Entry)> = sessions
            .iter()
            .filter(|(_, e)| {
                e.workspace_path == workspace_path && e.workspace_identity == workspace_identity
            })
            .map(|(id, e)| (id.clone(), e))
            .collect();
        if matches.len() > 1 {
            return Err(ServiceError::message(format!(
                "remote workspace scope matches multiple logical sessions, workspacePath={workspace_path}"
            )));
        }
        Ok(matches
            .into_iter()
            .next()
            .map(|(id, e)| RemoteSessionSnapshot {
                remote_session_id: id,
                workspace_path: e.workspace_path.clone(),
                workspace_identity: e.workspace_identity.clone(),
                generation: e.generation,
            }))
    }

    pub fn get_session(&self, remote_session_id: &str) -> Option<RemoteSessionSnapshot> {
        let sessions = self.lock();
        sessions
            .get(remote_session_id)
            .map(|e| RemoteSessionSnapshot {
                remote_session_id: remote_session_id.to_string(),
                workspace_path: e.workspace_path.clone(),
                workspace_identity: e.workspace_identity.clone(),
                generation: e.generation,
            })
    }

    /// Pid of the child backing a remote session (SSH tunnel or stdio host).
    pub fn host_pid(&self, remote_session_id: &str) -> Option<u32> {
        let sessions = self.lock();
        match &sessions.get(remote_session_id)?.tunnel {
            Some(tunnel) => match &tunnel.kind {
                ChildKind::Ssh { pid } => Some(*pid),
                ChildKind::Stdio { client } => client.pid(),
            },
            None => None,
        }
    }

    /// Stdio transport handle for a WSL/Docker session (diagnostics, tests, and
    /// channel calls that are not the task channel).
    pub fn stdio_client_for(&self, remote_session_id: &str) -> Option<Arc<StdioChannelClient>> {
        let sessions = self.lock();
        match &sessions.get(remote_session_id)?.tunnel {
            Some(Tunnel {
                kind: ChildKind::Stdio { client },
                ..
            }) => Some(Arc::clone(client)),
            _ => None,
        }
    }

    pub fn list_sessions(&self) -> Vec<RemoteSessionSnapshot> {
        let sessions = self.lock();
        let mut list: Vec<RemoteSessionSnapshot> = sessions
            .iter()
            .map(|(id, e)| RemoteSessionSnapshot {
                remote_session_id: id.clone(),
                workspace_path: e.workspace_path.clone(),
                workspace_identity: e.workspace_identity.clone(),
                generation: e.generation,
            })
            .collect();
        list.sort_by(|a, b| a.remote_session_id.cmp(&b.remote_session_id));
        list
    }

    pub fn stats(&self) -> (usize, usize) {
        let sessions = self.lock();
        let online = sessions
            .values()
            .filter(|e| matches!(e.state, RemoteConnectionState::Online))
            .count();
        (sessions.len(), online)
    }

    /// Dispose a logical session (idempotent: unknown id is a no-op).
    /// Signals the monitor first (so a kill never looks like a host exit), then
    /// removes the entry and tree-kills the owned SSH tunnel child. No
    /// `session-closed` event is emitted: the renderer initiated the disposal.
    pub fn dispose_session(&self, remote_session_id: &str) {
        let mut sessions = self.lock();
        if let Some(entry) = sessions.get(remote_session_id) {
            if let Some(tunnel) = &entry.tunnel {
                tunnel.stop.store(true, Ordering::SeqCst);
            }
        }
        if let Some(entry) = sessions.remove(remote_session_id) {
            if let Some(tunnel) = entry.tunnel {
                tunnel.stop.store(true, Ordering::SeqCst);
                match tunnel.kind {
                    ChildKind::Ssh { pid } => {
                        let _ = nc_code_proc::kill_tree(pid, 2_000);
                    }
                    ChildKind::Stdio { client } => {
                        if let Some(pid) = client.pid() {
                            let _ = nc_code_proc::kill_tree(pid, 2_000);
                        }
                    }
                }
            }
        }
    }

    /// Mark a session disconnected (frozen rows stay, writes fail closed).
    pub fn disconnect_session(&self, remote_session_id: &str) {
        let mut sessions = self.lock();
        if let Some(entry) = sessions.get_mut(remote_session_id) {
            entry.state = RemoteConnectionState::Disconnected;
        }
    }
}

impl Default for RemoteConnectionRegistry {
    fn default() -> Self {
        Self {
            sessions: Arc::new(std::sync::Mutex::new(HashMap::new())),
            next_id: std::sync::atomic::AtomicU64::new(1),
            events: EventBus::default(),
            label: "window-host-main".to_string(),
            provisioning_source: OnceLock::new(),
        }
    }
}

fn free_tcp_port() -> Option<u16> {
    std::net::TcpListener::bind("127.0.0.1:0")
        .ok()
        .and_then(|listener| listener.local_addr().ok())
        .map(|addr| addr.port())
}

/// Host binary that speaks the channel protocol over stdio inside WSL/Docker.
/// Deployment is a separate step; an absent binary fails closed at spawn.
fn remote_host_bin() -> String {
    std::env::var("ZCODE_REMOTE_HOST_BIN")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "zcode-server".to_string())
}

/// Args for the stdio host itself (`--stdio`, plus the remote workspace/data dir).
pub fn host_process_args(workspace_path: &str) -> Vec<String> {
    let mut args = vec!["--stdio".to_string()];
    if !workspace_path.trim().is_empty() {
        args.push("--workspace".to_string());
        args.push(workspace_path.to_string());
    }
    if let Ok(data_dir) = std::env::var("ZCODE_REMOTE_DATA_DIR") {
        let data_dir = data_dir.trim();
        if !data_dir.is_empty() {
            args.push("--data-dir".to_string());
            args.push(data_dir.to_string());
        }
    }
    args
}

/// `wsl.exe [-d <distro>] [-u <user>] -- <command...>` (TS `buildWslArgs`).
pub fn wsl_host_args(distro: Option<&str>, user: Option<&str>, command: &[String]) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(distro) = distro.map(str::trim).filter(|value| !value.is_empty()) {
        args.push("-d".to_string());
        args.push(distro.to_string());
    }
    if let Some(user) = user.map(str::trim).filter(|value| !value.is_empty()) {
        args.push("-u".to_string());
        args.push(user.to_string());
    }
    args.push("--".to_string());
    args.extend(command.iter().cloned());
    args
}

/// `docker exec -i <container> <command...>` (TS `buildDockerExecArgs`).
pub fn docker_host_args(container: &str, command: &[String]) -> Vec<String> {
    let mut args = vec![
        "exec".to_string(),
        "-i".to_string(),
        container.trim().to_string(),
    ];
    args.extend(command.iter().cloned());
    args
}

/// SSH tunnel argv (no shell). Forwards a free local port to the remote
/// `zcode-server` on loopback ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¾Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â¦ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â the SSH destination may be `user@host`, and
/// `ssh_port` (when present) is passed as `-p`. Pure so the argv shape is pinned
/// by a unit test rather than only by a live ssh run.
fn ssh_tunnel_args(
    destination: &str,
    ssh_port: Option<u16>,
    remote_port: u16,
    local_port: u16,
) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    if let Some(port) = ssh_port {
        args.push("-p".to_string());
        args.push(port.to_string());
    }
    args.extend([
        "-N".to_string(),
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "ConnectTimeout=10".to_string(),
        "-o".to_string(),
        "StrictHostKeyChecking=accept-new".to_string(),
        "-L".to_string(),
        format!("{local_port}:127.0.0.1:{remote_port}"),
        destination.to_string(),
    ]);
    args
}

fn tcp_probe_health(local_port: u16) -> bool {
    use std::io::{Read, Write};
    let Ok(mut stream) = std::net::TcpStream::connect(("127.0.0.1", local_port)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(2)));
    let request = format!(
        "GET /healthz HTTP/1.0\r\nHost: 127.0.0.1:{local_port}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut buf = [0u8; 4096];
    match stream.read(&mut buf) {
        Ok(n) => {
            let text = String::from_utf8_lossy(&buf[..n]);
            text.contains("200") && text.contains("\"status\":\"ok\"")
        }
        Err(_) => false,
    }
}

fn local_hhmmss() -> String {
    // TS `toLocaleTimeString(undefined, {hour12:false, hour/minute/second})`.
    chrono::Local::now().format("%H:%M:%S").to_string()
}

/// Mark the entry disconnected and publish `session-closed` + the warn log.
/// Returns false when the entry is gone or disposal won the race.
#[allow(clippy::too_many_arguments)]
fn publish_host_exit(
    sessions: &Arc<std::sync::Mutex<HashMap<String, Entry>>>,
    events: &EventBus,
    label: &str,
    remote_session_id: &str,
    exit_code: Option<i32>,
    signal: Option<String>,
    stopped: bool,
) -> bool {
    if stopped {
        return false;
    }
    let exists = {
        let mut guard = sessions.lock().unwrap_or_else(|p| p.into_inner());
        if stopped {
            return false;
        }
        match guard.get_mut(remote_session_id) {
            Some(entry) => {
                entry.state = RemoteConnectionState::Disconnected;
                true
            }
            None => false,
        }
    };
    if !exists {
        return false;
    }
    events.send(WireValue::Json(json!({
        "kind": "session-closed",
        "payload": {
            "sessionId": remote_session_id,
            "reason": "host-exit",
            "exitCode": exit_code,
            "signal": signal,
        }
    })));
    events.send(WireValue::Json(json!({
        "kind": "connection-log",
        "payload": {
            "label": label,
            "sessionId": remote_session_id,
            "level": "warn",
            "source": "window-host-controller",
            "message": host_exit_message(exit_code, signal.as_deref()),
            "timestamp": local_hhmmss(),
        }
    })));
    true
}

#[cfg(unix)]
fn exit_signal_name(status: &std::process::ExitStatus) -> Option<String> {
    use std::os::unix::process::ExitStatusExt;
    status.signal().map(|signal| match signal {
        1 => "SIGHUP".to_string(),
        2 => "SIGINT".to_string(),
        3 => "SIGQUIT".to_string(),
        6 => "SIGABRT".to_string(),
        9 => "SIGKILL".to_string(),
        15 => "SIGTERM".to_string(),
        other => format!("SIG{other}"),
    })
}

#[cfg(not(unix))]
fn exit_signal_name(_status: &std::process::ExitStatus) -> Option<String> {
    None
}

fn host_exit_message(exit_code: Option<i32>, signal: Option<&str>) -> String {
    match (exit_code, signal) {
        (Some(code), _) => format!("remote workspace host exited (exit code {code})"),
        (None, Some(signal)) => format!("remote workspace host exited ({signal})"),
        (None, None) => "remote workspace host exited".to_string(),
    }
}

fn kill_tunnel(tunnel: &mut Option<std::process::Child>) {
    if let Some(mut child) = tunnel.take() {
        let _ = nc_code_proc::kill_tree(child.id(), 2_000);
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Snapshot JSON matching `WindowRemoteLogicalSessionSnapshot` (strict fields).
pub fn snapshot_json(snap: &RemoteSessionSnapshot) -> serde_json::Value {
    json!({
        "remoteSessionId": snap.remote_session_id,
        "workspacePath": snap.workspace_path,
        "workspaceIdentity": snap.workspace_identity,
        "generation": snap.generation,
        "state": "online",
        "sourceAvailability": "online",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nc_code_service_core::AppPaths;
    use nc_code_services_agent::AgentServices;
    use nc_code_services_provider::ProviderStore;
    use serde_json::Value;

    fn test_tasks(tag: &str) -> (Arc<TaskService>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("nc-remote-reg-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let paths = AppPaths::new(dir.join("home"), dir.join("data"));
        std::fs::create_dir_all(paths.app_config_dir()).unwrap();
        let agent = AgentServices::new(paths.clone(), ProviderStore::new(paths.clone()));
        let tasks = agent.tasks.clone();
        (tasks, dir)
    }

    #[test]
    fn ssh_tunnel_args_pin_the_transport_shape() {
        // Default SSH port: no `-p`, forward local ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¾Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¾ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ remote loopback.
        let args = ssh_tunnel_args("dev@build.example.com", None, 43117, 5000);
        assert_eq!(
            args,
            vec![
                "-N",
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=10",
                "-o",
                "StrictHostKeyChecking=accept-new",
                "-L",
                "5000:127.0.0.1:43117",
                "dev@build.example.com",
            ]
        );
        // Explicit transport port: `-p` precedes the destination options.
        let args = ssh_tunnel_args("dev@build.example.com", Some(2222), 43117, 5001);
        assert_eq!(args[0], "-p");
        assert_eq!(args[1], "2222");
        assert!(args.iter().any(|a| a == "5001:127.0.0.1:43117"));
        assert_eq!(
            args.last().map(String::as_str),
            Some("dev@build.example.com")
        );
        // The forward target is always the remote loopback, never the SSH hostname.
        assert!(args.iter().all(|a| !a.contains("build.example.com:43117")));
    }

    #[test]
    fn connect_bind_resolve_round_trip() {
        let (tasks, dir) = test_tasks("roundtrip");
        let registry = RemoteConnectionRegistry::new();
        let snap = registry.connect("/ws-remote", "id-remote", tasks.clone());
        assert_eq!(snap.generation, 1);
        let resolved = registry
            .resolve_scoped(&snap.remote_session_id, "/ws-remote", "id-remote")
            .expect("resolve");
        // Behavioral proof the resolved facade is the registered one: a real
        // `listTasks` call through the resolved Channel answers (never a
        // nil facade). The in-process facade returns the (empty) real list.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let listed = runtime.block_on(async {
            let ctx = nc_code_channels::ChannelContext::new(
                "test",
                nc_code_channels::ClientMode::DesktopContinuous,
            );
            resolved
                .call(
                    &ctx,
                    "listTasks",
                    vec![nc_code_rpc::WireValue::Json(serde_json::json!({
                        "workspacePath": "/ws-remote",
                    }))],
                    nc_code_channels::CancelToken::new(),
                )
                .await
        });
        assert!(
            matches!(listed, Ok(nc_code_rpc::WireValue::Json(ref v)) if v.is_array()),
            "resolved facade must answer listTasks, got: {listed:?}"
        );
        // Rebind bumps generation.
        let gen = registry
            .bind_workspace_context(&snap.remote_session_id, "/ws-remote-2", "id-remote-2")
            .expect("rebind");
        assert_eq!(gen, 2);
        assert!(registry
            .resolve_scoped(&snap.remote_session_id, "/ws-remote", "id-remote")
            .is_err());
        assert!(registry
            .resolve_scoped(&snap.remote_session_id, "/ws-remote-2", "id-remote-2")
            .is_ok());
        assert_eq!(registry.list_sessions().len(), 1);
        registry.dispose_session(&snap.remote_session_id);
        assert!(registry.get_session(&snap.remote_session_id).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_for_workspace_fails_closed_on_ambiguity() {
        let (tasks, dir) = test_tasks("ambiguity");
        let registry = RemoteConnectionRegistry::new();
        let a = registry.connect("/ws", "id", Arc::clone(&tasks));
        let _b = registry.connect("/ws", "id", Arc::clone(&tasks));
        let err = registry.find_session_for_workspace("/ws", "id");
        assert!(
            err.is_err(),
            "two logical sessions for one workspace must fail closed"
        );
        registry.dispose_session(&a.remote_session_id);
        let found = registry
            .find_session_for_workspace("/ws", "id")
            .expect("single owner")
            .expect("must find one");
        assert_eq!(found.workspace_path, "/ws");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_session_is_named_remote_unavailable() {
        let registry = RemoteConnectionRegistry::new();
        let err = match registry.resolve_scoped("missing", "/p", "id") {
            Ok(_) => panic!("unknown session must fail"),
            Err(e) => e,
        };
        assert_eq!(err.name, "RemoteSourceUnavailable");
    }

    #[test]
    fn ssh_connect_fails_closed_on_empty_host() {
        let registry = RemoteConnectionRegistry::new();
        // Empty host is a validation error, never a registered session.
        let (tasks, dir) = test_tasks("ssh-empty");
        let err = registry
            .connect_ssh("", 22, "/ws", "id", Arc::clone(&tasks))
            .unwrap_err();
        assert_eq!(err.name, "ZodError");
        assert!(registry.list_sessions().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ssh_connect_fails_closed_on_missing_binary() {
        let registry = RemoteConnectionRegistry::new();
        std::env::set_var("ZCODE_SSH_BIN", "zcode-nonexistent-ssh-bin-xyz");
        let (tasks, dir) = test_tasks("ssh-missing");
        let err = registry
            .connect_ssh("127.0.0.1", 22, "/ws", "id", Arc::clone(&tasks))
            .unwrap_err();
        assert_eq!(err.name, "RemoteSourceUnavailable");
        assert!(err.message.contains("spawn ssh"));
        assert!(registry.list_sessions().is_empty());
        std::env::remove_var("ZCODE_SSH_BIN");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ssh_tunnel_fails_closed_on_empty_host_and_missing_binary() {
        let registry = RemoteConnectionRegistry::new();
        let (tasks, dir) = test_tasks("ssh-tunnel-empty");
        let err = registry
            .connect_ssh_tunnel("", 8080, "/ws", "id", Arc::clone(&tasks))
            .unwrap_err();
        assert_eq!(err.name, "ZodError");
        std::env::set_var("ZCODE_SSH_BIN", "zcode-nonexistent-ssh-bin-xyz");
        let err = registry
            .connect_ssh_tunnel("127.0.0.1", 8080, "/ws", "id", Arc::clone(&tasks))
            .unwrap_err();
        assert_eq!(err.name, "RemoteSourceUnavailable");
        assert!(registry.list_sessions().is_empty());
        std::env::remove_var("ZCODE_SSH_BIN");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ssh_tunnel_ws_fails_closed_on_empty_host() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let registry = RemoteConnectionRegistry::new();
        let err = runtime
            .block_on(registry.connect_ssh_tunnel_ws("", 8080, "/ws", "id"))
            .unwrap_err();
        assert_eq!(err.name, "ZodError");
        assert!(registry.list_sessions().is_empty());
    }

    #[test]
    fn ssh_tunnel_ws_fails_closed_on_missing_binary() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let registry = RemoteConnectionRegistry::new();
        std::env::set_var("ZCODE_SSH_BIN", "zcode-nonexistent-ssh-bin-xyz");
        let err = runtime
            .block_on(registry.connect_ssh_tunnel_ws("127.0.0.1", 8080, "/ws", "id"))
            .unwrap_err();
        assert_eq!(err.name, "RemoteSourceUnavailable");
        assert!(registry.list_sessions().is_empty());
        std::env::remove_var("ZCODE_SSH_BIN");
    }

    #[test]
    fn dispose_kills_tunnel_child_process_no_leak() {
        // Real long-lived tunnel-child stand-in: `ping -t` never exits on
        // its own on Windows; `sleep 30` on unix. kill_tunnel must tree-kill
        // and reap it (the same code path dispose runs for `ssh -N`).
        #[cfg(windows)]
        let mut child = std::process::Command::new("ping")
            .args(["-t", "127.0.0.1"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn ping tunnel stand-in");
        #[cfg(not(windows))]
        let mut child = std::process::Command::new("sleep")
            .args(["30"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn sleep tunnel stand-in");
        let pid = child.id();
        assert!(child.try_wait().expect("try_wait").is_none());
        let mut tunnel = Some(child);
        kill_tunnel(&mut tunnel);
        assert!(tunnel.is_none(), "disposed tunnel handle must be consumed");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let reaped = loop {
            if std::process::Command::new("tasklist")
                .arg("/FI")
                .arg(format!("PID eq {pid}"))
                .output()
                .map(|out| {
                    let text = String::from_utf8_lossy(&out.stdout).to_string();
                    !text.contains(&pid.to_string())
                })
                .unwrap_or(true)
            {
                break true;
            }
            if std::time::Instant::now() >= deadline {
                break false;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert!(
            reaped,
            "tunnel child pid {pid} must be reaped after dispose"
        );
    }

    /// Wait for the next lifecycle event of `kind`, ignoring the other kind.
    async fn next_kind(
        receiver: &mut tokio::sync::broadcast::Receiver<WireValue>,
        kind: &str,
    ) -> Value {
        loop {
            let value = tokio::time::timeout(std::time::Duration::from_secs(10), receiver.recv())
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
    async fn an_unexpected_tunnel_exit_emits_session_closed_and_a_warn_log() {
        let registry = RemoteConnectionRegistry::new();
        let mut events = registry.subscribe();
        let (tasks, dir) = test_tasks("tunnel-exit");
        // Real child that exits on its own with a non-zero code.
        #[cfg(windows)]
        let child = std::process::Command::new("cmd")
            .args(["/C", "ping -n 2 127.0.0.1 >NUL & exit /b 7"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn exit stand-in");
        #[cfg(not(windows))]
        let child = std::process::Command::new("sh")
            .args(["-c", "sleep 0.2; exit 7"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn exit stand-in");

        let snapshot = registry.connect_with_tunnel(
            "/ws",
            "id",
            Arc::clone(&tasks) as Arc<dyn Channel>,
            None,
            Some(child),
        );

        let closed = next_kind(&mut events, "session-closed").await;
        assert_eq!(
            closed["payload"]["sessionId"],
            json!(snapshot.remote_session_id)
        );
        assert_eq!(closed["payload"]["reason"], json!("host-exit"));
        assert_eq!(closed["payload"]["exitCode"], json!(7));
        assert_eq!(closed["payload"]["signal"], Value::Null);

        let log = next_kind(&mut events, "connection-log").await;
        assert_eq!(
            log["payload"]["sessionId"],
            json!(snapshot.remote_session_id)
        );
        assert_eq!(log["payload"]["level"], json!("warn"));
        assert_eq!(log["payload"]["source"], json!("window-host-controller"));
        assert_eq!(log["payload"]["label"], json!("window-host-main"));
        let timestamp = log["payload"]["timestamp"].as_str().expect("timestamp");
        assert_eq!(timestamp.len(), 8, "HH:MM:SS: {timestamp}");
        assert!(
            log["payload"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains("exit code 7"),
            "{log}"
        );
        // The entry is retained as disconnected (TS keeps frozen rows), not deleted.
        assert!(registry.get_session(&snapshot.remote_session_id).is_some());
        assert_eq!(registry.stats().1, 0, "no online session after host exit");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn disposing_a_tunnel_never_emits_session_closed() {
        let registry = RemoteConnectionRegistry::new();
        let mut events = registry.subscribe();
        let (tasks, dir) = test_tasks("tunnel-dispose");
        #[cfg(windows)]
        let child = std::process::Command::new("ping")
            .args(["-t", "127.0.0.1"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn ping tunnel stand-in");
        #[cfg(not(windows))]
        let child = std::process::Command::new("sleep")
            .args(["30"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn sleep tunnel stand-in");

        let snapshot = registry.connect_with_tunnel(
            "/ws",
            "id",
            Arc::clone(&tasks) as Arc<dyn Channel>,
            None,
            Some(child),
        );
        registry.dispose_session(&snapshot.remote_session_id);
        assert!(registry.get_session(&snapshot.remote_session_id).is_none());

        let outcome =
            tokio::time::timeout(std::time::Duration::from_millis(800), events.recv()).await;
        assert!(
            outcome.is_err(),
            "dispose must not emit a host-exit event: {outcome:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn report_log_matches_the_renderer_event_shape() {
        let registry = RemoteConnectionRegistry::with_label("window-host-9");
        let mut events = registry.subscribe();
        registry.report_log(
            Some("req-1"),
            Some("remote-session-1"),
            "info",
            "connecting remote source",
        );
        let log = next_kind(&mut events, "connection-log").await;
        assert_eq!(log["payload"]["label"], json!("window-host-9"));
        assert_eq!(log["payload"]["requestId"], json!("req-1"));
        assert_eq!(log["payload"]["sessionId"], json!("remote-session-1"));
        assert_eq!(log["payload"]["level"], json!("info"));
        assert_eq!(log["payload"]["source"], json!("window-host-controller"));
        assert_eq!(log["payload"]["message"], json!("connecting remote source"));
        assert_eq!(log["payload"]["timestamp"].as_str().map(str::len), Some(8));
    }
}
