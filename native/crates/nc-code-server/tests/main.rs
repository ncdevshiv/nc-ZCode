//! Consolidated integration-test binary for `nc-code-server`.
//!
//! `autotests = false` in `Cargo.toml` stops Cargo from linking one binary per
//! file; the files below remain separate modules but share one link. The
//! module names preserve the file stems, so the nextest tier filters still see
//! `e2e`/`wsl`/`live` in the test name.
//!
//! Spec: `specs/native-test-architecture.md` phase 3.

#[path = "auth_router.rs"]
mod auth_router;
#[path = "e2e_stdio_ish.rs"]
mod e2e_stdio_ish;
#[path = "host_capability_api.rs"]
mod host_capability_api;
#[path = "ncag_api.rs"]
mod ncag_api;
#[path = "remote_api.rs"]
mod remote_api;
#[path = "remote_scope_e2e.rs"]
mod remote_scope_e2e;
#[path = "remote_stdio_supervisor.rs"]
mod remote_stdio_supervisor;
#[path = "router.rs"]
mod router;
#[path = "server_identity_e2e.rs"]
mod server_identity_e2e;
#[path = "server_status.rs"]
mod server_status;
#[path = "ws_channel_live.rs"]
mod ws_channel_live;
#[path = "ws_e2e.rs"]
mod ws_e2e;
#[path = "wsl_install_e2e.rs"]
mod wsl_install_e2e;
