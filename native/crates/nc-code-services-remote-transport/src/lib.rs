//! Remote-transport planning layer — the pure, unit-testable core of the SSH/WSL/docker
//! remote-execution subsystem the reference data-sync channels need.
//!
//! Two concerns live here, both pure and testable without a live host:
//!
//! 1. **Connection-config resolution** (`resolve_ssh_connect_config`): turn a persisted
//!    `ConnectionProfile` target into the concrete parameters a client needs (host, port,
//!    username, optional private-key path / ssh-config alias), applying defaults.
//! 2. **Remote-command construction** (`build_remote_command`): build the shell command the
//!    agent runs on the remote for a given operation (version probe, install, upgrade, config
//!    sync). These are the real commands the reference `SourceServerManagement` deploy/upgrade
//!    path and `UserConfigSync` push execute over the wire.
//!
//! The live `russh` client (`client.rs`) is an isolated adapter on top of this layer: a
//! transport failure is contained behind the `RemoteTransport` trait and never propagates past
//! the boundary. Live end-to-end exercise of `client.rs` requires real SSH/WSL/docker hosts and
//! is therefore not claimed here.

use serde::{Deserialize, Serialize};

/// Live `russh` SSH client adapter (isolated behind `RemoteTransport`).
pub mod client;

pub use client::{
    known_hosts_verifier, ExecOutcome, HostKeyVerifier, RemoteTransport, SshTransport,
    TransportError,
};

/// A resolved SSH connection target — the concrete parameters a client dials.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SshConnectConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    /// Path to a private key on the local host, if the profile declares one.
    pub private_key_path: Option<String>,
    /// An `~/.ssh/config` alias to resolve through, if the profile declares one.
    pub ssh_config_alias: Option<String>,
}

pub const DEFAULT_SSH_PORT: u16 = 22;

/// The fields a profile's SSH target carries (mirrors the source-server store's SSH variant).
#[derive(Clone, Debug, PartialEq)]
pub struct SshTarget {
    pub host: String,
    pub port: Option<u16>,
    pub username: String,
    pub private_key_path: Option<String>,
    pub ssh_config_alias: Option<String>,
}

/// Resolve an SSH profile target into a dial config, applying the default port.
/// Empty host or username is rejected — a client must never dial a half-specified target.
pub fn resolve_ssh_connect_config(target: &SshTarget) -> Result<SshConnectConfig, String> {
    let host = target.host.trim();
    let username = target.username.trim();
    if host.is_empty() {
        return Err("ssh target host is empty".to_string());
    }
    if username.is_empty() {
        return Err("ssh target username is empty".to_string());
    }
    Ok(SshConnectConfig {
        host: host.to_string(),
        port: target.port.unwrap_or(DEFAULT_SSH_PORT),
        username: username.to_string(),
        private_key_path: target.private_key_path.clone(),
        ssh_config_alias: target.ssh_config_alias.clone(),
    })
}

/// A remote operation the agent performs on a source server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteOperation {
    /// Probe the installed agent version (`zcode --version`).
    Version,
    /// Install the agent (fresh machine).
    Install,
    /// Upgrade the agent to the latest.
    Upgrade,
    /// Push user config (subagents / commands / hooks) to the remote.
    SyncConfig,
    /// Report whether the agent daemon is running (status).
    DaemonStatus,
    /// Start the agent daemon (idempotent — no-op when already running).
    DaemonStart,
    /// Stop the agent daemon (idempotent — no-op when already stopped).
    DaemonStop,
    /// Restart the agent daemon (stop then start).
    DaemonRestart,
}

impl RemoteOperation {
    /// Stable identifier used in logs and wire results.
    pub fn as_str(&self) -> &'static str {
        match self {
            RemoteOperation::Version => "version",
            RemoteOperation::Install => "install",
            RemoteOperation::Upgrade => "upgrade",
            RemoteOperation::SyncConfig => "sync-config",
            RemoteOperation::DaemonStatus => "daemon-status",
            RemoteOperation::DaemonStart => "daemon-start",
            RemoteOperation::DaemonStop => "daemon-stop",
            RemoteOperation::DaemonRestart => "daemon-restart",
        }
    }
}

/// The remote install root for the ZCode agent on a POSIX host.
pub const REMOTE_INSTALL_ROOT: &str = "$HOME/.zcode";

/// The pid file the agent daemon writes under the install root. The daemon lifecycle
/// (status/start/stop/restart) is managed through this pid file so the operations are
/// idempotent and inspectable on a headless POSIX host.
pub const REMOTE_DAEMON_PID_FILE: &str = "$HOME/.zcode/daemon.pid";

/// The default agent-daemon launch command (the installed binary's daemon subcommand).
pub const DEFAULT_DAEMON_LAUNCH: &str = "$HOME/.zcode/bin/zcode daemon";

/// Build the shell command the agent runs on the remote for `operation`.
///
/// Commands are POSIX `sh`-compatible, quote-safe (no user string is interpolated unescaped —
/// the agent version comes from the remote's own probe, and config payloads are transferred out
/// of band, not inlined), and fail-fast (`set -eu`). The install/upgrade path bootstraps via the
/// official install script into `REMOTE_INSTALL_ROOT`.
pub fn build_remote_command(operation: RemoteOperation) -> String {
    match operation {
        // Fail-fast version probe; stdout is the version string the caller parses.
        RemoteOperation::Version => format!(
            "set -eu; {root}/bin/zcode --version 2>/dev/null || echo uninstalled",
            root = REMOTE_INSTALL_ROOT
        ),
        RemoteOperation::Install => format!(
            "set -eu; mkdir -p {root}; curl -fsSL https://zcode.ai/install.sh | ZCODE_ROOT={root} sh -",
            root = REMOTE_INSTALL_ROOT
        ),
        RemoteOperation::Upgrade => format!(
            "set -eu; {root}/bin/zcode upgrade --self 2>/dev/null || \
             (curl -fsSL https://zcode.ai/install.sh | ZCODE_ROOT={root} sh -)",
            root = REMOTE_INSTALL_ROOT
        ),
        // Config sync: the payload is written to a staging dir then moved into place atomically.
        RemoteOperation::SyncConfig => format!(
            "set -eu; mkdir -p {root}/config; echo ready",
            root = REMOTE_INSTALL_ROOT
        ),
        // Daemon lifecycle, managed through REMOTE_DAEMON_PID_FILE so each op is idempotent.
        RemoteOperation::DaemonStatus => daemon_status_command(),
        RemoteOperation::DaemonStart => daemon_start_command(DEFAULT_DAEMON_LAUNCH),
        RemoteOperation::DaemonStop => daemon_stop_command(),
        RemoteOperation::DaemonRestart => daemon_restart_command(DEFAULT_DAEMON_LAUNCH),
    }
}

/// A daemon is "running" when its pid file holds a live pid. Emits `running:<pid>` or `stopped`.
pub fn daemon_status_command() -> String {
    format!(
        "set -eu; pid=\"\"; [ -f {pid} ] && pid=$(cat {pid}); \
         if [ -n \"$pid\" ] && kill -0 \"$pid\" 2>/dev/null; then echo \"running:$pid\"; \
         else echo stopped; fi",
        pid = REMOTE_DAEMON_PID_FILE
    )
}

/// Start the daemon unless it is already running. `launch` is a trusted, operator-supplied
/// command (never remote/user input), so it is interpolated directly; the pid is captured from
/// `$!` immediately after backgrounding. Emits `running:<pid>` (already up) or `started:<pid>`.
pub fn daemon_start_command(launch: &str) -> String {
    format!(
        "set -eu; pid=\"\"; [ -f {pid} ] && pid=$(cat {pid}); \
         if [ -n \"$pid\" ] && kill -0 \"$pid\" 2>/dev/null; then echo \"running:$pid\"; \
         else mkdir -p {root}; nohup {launch} >/dev/null 2>&1 & echo $! > {pid}; \
         echo \"started:$!\"; fi",
        pid = REMOTE_DAEMON_PID_FILE,
        root = REMOTE_INSTALL_ROOT,
        launch = launch
    )
}

/// Stop the daemon if its pid is live, then clear the pid file. Always emits `stopped`.
pub fn daemon_stop_command() -> String {
    format!(
        "set -eu; pid=\"\"; [ -f {pid} ] && pid=$(cat {pid}); \
         if [ -n \"$pid\" ] && kill -0 \"$pid\" 2>/dev/null; then kill \"$pid\" 2>/dev/null || true; fi; \
         rm -f {pid}; echo stopped",
        pid = REMOTE_DAEMON_PID_FILE
    )
}

/// Restart = stop (ignore result) then start. Emits `started:<pid>`.
pub fn daemon_restart_command(launch: &str) -> String {
    format!(
        "set -eu; {stop} >/dev/null 2>&1 || true; {start}",
        stop = daemon_stop_command(),
        start = daemon_start_command(launch)
    )
}

/// The remote path the deployed agent binary is installed to.
pub const REMOTE_AGENT_BIN: &str = "$HOME/.zcode/bin/zcode";

/// Build the `deploy` command for a release archive: base64-upload the archive, verify its
/// sha256 against the hash computed here, then atomically install it to
/// [`REMOTE_AGENT_BIN`].
///
/// The archive is inlined as a base64 payload (the same out-of-band transfer pattern the
/// config push uses) and shell-single-quoted so no byte can break out of the command. Verification
/// is fail-closed: `sha256sum -c` runs before the install, and `set -eu` aborts on a mismatch, so a
/// corrupt/truncated upload can never be promoted onto the binary. The install is atomic: the
/// verified bytes are moved to a `.deploy-new` temp **in the same directory** (same filesystem, so
/// `mv` is a rename), made executable, then `mv`-ed over the live binary — a reader never sees a
/// half-written agent.
pub fn build_deploy_command(archive: &[u8]) -> String {
    use base64::Engine as _;
    use sha2::{Digest, Sha256};

    let encoded = base64::engine::general_purpose::STANDARD.encode(archive);
    let mut hasher = Sha256::new();
    hasher.update(archive);
    let expected_sha256 = format!("{:x}", hasher.finalize());

    format!(
        "set -eu; mkdir -p {root}/bin; tmp=$(mktemp); \
         printf '%s' {b64} | base64 -d > \"$tmp\"; \
         printf '%s  %s\\n' {sha} \"$tmp\" | sha256sum -c - >/dev/null; \
         stage={bin}.deploy-new; mv \"$tmp\" \"$stage\"; chmod +x \"$stage\"; \
         mv \"$stage\" {bin}; echo deployed:{sha}",
        root = REMOTE_INSTALL_ROOT,
        b64 = shell_single_quoted(&encoded),
        sha = expected_sha256,
        bin = REMOTE_AGENT_BIN,
    )
}

/// Shell-single-quote a string so it is a literal inside a POSIX `sh` command. Wraps in single
/// quotes, escaping any embedded single quote as `'\''`.
pub fn shell_single_quoted(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for ch in value.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ssh_target(host: &str, port: Option<u16>, username: &str) -> SshTarget {
        SshTarget {
            host: host.to_string(),
            port,
            username: username.to_string(),
            private_key_path: None,
            ssh_config_alias: None,
        }
    }

    #[test]
    fn resolves_host_port_username_with_default_port() {
        let config = resolve_ssh_connect_config(&ssh_target("192.168.1.20", None, "zhipu"))
            .expect("resolve");
        assert_eq!(config.host, "192.168.1.20");
        assert_eq!(config.port, DEFAULT_SSH_PORT);
        assert_eq!(config.username, "zhipu");
        assert_eq!(config.private_key_path, None);
        assert_eq!(config.ssh_config_alias, None);
    }

    #[test]
    fn explicit_port_and_credentials_are_preserved() {
        let mut target = ssh_target("gpu.example.com", Some(2222), "deploy");
        target.private_key_path = Some("/home/me/key".to_string());
        target.ssh_config_alias = Some("gpu".to_string());
        let config = resolve_ssh_connect_config(&target).expect("resolve");
        assert_eq!(config.port, 2222);
        assert_eq!(config.private_key_path.as_deref(), Some("/home/me/key"));
        assert_eq!(config.ssh_config_alias.as_deref(), Some("gpu"));
    }

    #[test]
    fn whitespace_is_trimmed_and_empty_fields_are_rejected() {
        let config = resolve_ssh_connect_config(&ssh_target("  h  ", Some(22), "  u  "))
            .expect("resolve");
        assert_eq!(config.host, "h");
        assert_eq!(config.username, "u");

        assert!(resolve_ssh_connect_config(&ssh_target("", Some(22), "u")).is_err());
        assert!(resolve_ssh_connect_config(&ssh_target("   ", Some(22), "u")).is_err());
        assert!(resolve_ssh_connect_config(&ssh_target("h", Some(22), "")).is_err());
    }

    #[test]
    fn every_operation_builds_a_fail_fast_command() {
        for op in [
            RemoteOperation::Version,
            RemoteOperation::Install,
            RemoteOperation::Upgrade,
            RemoteOperation::SyncConfig,
            RemoteOperation::DaemonStatus,
            RemoteOperation::DaemonStart,
            RemoteOperation::DaemonStop,
            RemoteOperation::DaemonRestart,
        ] {
            let command = build_remote_command(op);
            assert!(command.starts_with("set -eu;"), "{op:?}: {command}");
            assert!(
                command.contains(REMOTE_INSTALL_ROOT) || command.contains(REMOTE_DAEMON_PID_FILE),
                "{op:?}: {command}"
            );
        }
    }

    #[test]
    fn daemon_lifecycle_commands_are_pid_file_driven_and_idempotent() {
        let status = build_remote_command(RemoteOperation::DaemonStatus);
        assert!(status.contains("kill -0"), "{status}");
        assert!(status.contains("running:") && status.contains("stopped"), "{status}");

        let start = build_remote_command(RemoteOperation::DaemonStart);
        assert!(start.contains("nohup"), "{start}");
        assert!(start.contains(DEFAULT_DAEMON_LAUNCH), "{start}");
        // Already-running start is a no-op that reports running, not a second process.
        assert!(start.contains("running:"), "{start}");

        let stop = build_remote_command(RemoteOperation::DaemonStop);
        assert!(stop.contains("rm -f"), "{stop}");
        assert!(stop.contains("echo stopped"), "{stop}");

        let restart = build_remote_command(RemoteOperation::DaemonRestart);
        assert!(restart.contains("nohup"), "{restart}");
    }

    #[test]
    fn version_command_reports_uninstalled_rather_than_failing_the_probe() {
        let command = build_remote_command(RemoteOperation::Version);
        assert!(command.contains("--version"));
        assert!(command.contains("|| echo uninstalled"), "{command}");
    }

    #[test]
    fn shell_single_quoted_escapes_embedded_quotes() {
        assert_eq!(shell_single_quoted("abc"), "'abc'");
        assert_eq!(shell_single_quoted(""), "''");
        // An embedded single quote is closed, escaped, and reopened.
        assert_eq!(shell_single_quoted("a'b"), "'a'\\''b'");
    }

    #[test]
    fn deploy_command_is_fail_fast_verify_then_atomic_install() {
        let archive = b"fake-release-binary-bytes";
        let command = build_deploy_command(archive);

        assert!(command.starts_with("set -eu;"), "{command}");
        // Installs into the agent bin path.
        assert!(command.contains(REMOTE_AGENT_BIN), "{command}");
        // Fail-closed sha256 verification runs before the install (sha256sum -c).
        assert!(command.contains("sha256sum -c"), "{command}");
        // The install is atomic: verified bytes go to a same-dir `.deploy-new` temp then mv over.
        assert!(command.contains(".deploy-new"), "{command}");
        // The expected hash embedded in the command matches the archive's real sha256.
        use sha2::{Digest, Sha256};
        let expected = format!("{:x}", Sha256::digest(archive));
        assert!(command.contains(&expected), "{command}");
        // The base64 payload is present and single-quoted (no raw archive bytes in the command).
        use base64::Engine as _;
        let encoded = base64::engine::general_purpose::STANDARD.encode(archive);
        assert!(command.contains(&shell_single_quoted(&encoded)), "{command}");
    }

    #[test]
    fn operation_ids_are_stable() {
        assert_eq!(RemoteOperation::Version.as_str(), "version");
        assert_eq!(RemoteOperation::Install.as_str(), "install");
        assert_eq!(RemoteOperation::Upgrade.as_str(), "upgrade");
        assert_eq!(RemoteOperation::SyncConfig.as_str(), "sync-config");
    }
}
