//! Standalone ZCode server supervisor.
//!
//! Replaces the TypeScript `zcode-server-cli` lifecycle:
//! - `layout`: data-root layout, endpoint id, install ownership marker;
//! - `lock`: the single-instance data-root lock;
//! - `status`: the persisted `status.json` observation;
//! - `contracts`: the wire shapes shared with the TypeScript CLI;
//! - `control`: JSON-lines over a Unix socket / Windows named pipe;
//! - `service`: launchd/systemd/Task Scheduler registration + stable launcher;
//! - `supervisor`: spawns `zcode-server`, watches it, restarts with a crash
//!   budget, and serves the control commands.

pub mod contracts;
pub mod control;
pub mod layout;
pub mod lock;
pub mod release;
pub mod service;
pub mod status;
pub mod supervisor;
pub mod uninstall;

pub use contracts::{
    ControlCommand, ControlRequest, ControlResponse, CrashBudgetSnapshot, LifecycleState,
    ReleaseManifest, ServerStatus, CRASH_BACKOFF_MS, CRASH_WINDOW_MS, MAX_CONTROL_FRAME_BYTES,
    SERVER_CLI_PROTOCOL_VERSION,
};
pub use control::{request, ControlError, ControlHandler, ControlServer};
pub use layout::{
    ensure_install_ownership, resolve_layout, stable_path_id, validate_install_ownership,
    ControlEndpoint, ServerLayout,
};
pub use lock::{DataRootLock, LockInspection};
pub use release::{
    compare_versions, current_server_target, discard_prepared_update, download_release,
    prepare_online_update, prepared_json, refresh_launcher, Preparation, PreparedUpdate,
    ReleaseStore,
};
pub use service::{
    create_daemon_service_descriptor, create_service_descriptor, descriptor_path,
    has_legacy_service_registration, register_daemon_service, registration_summary,
    unregister_installed_service, unregister_legacy_service_for_root, LauncherBootstrap,
    ProcessServiceExecutor, ServiceDescriptor, ServiceExecutor, ServicePlatform,
};
pub use status::{read_status, read_status_detailed, write_status, StatusRead};
pub use supervisor::{Supervisor, SupervisorOptions};
pub use uninstall::{uninstall, wait_for_server_stopped};
