//! Live SSH client adapter — the isolated `russh` boundary over the planning layer.
//!
//! Security posture (deliberate):
//! - **Host-key verification is fail-closed and injected.** The caller supplies a
//!   `HostKeyVerifier`; the default rejects every key, so the transport can never silently
//!   trust an unknown host (no implicit TOFU / no "accept all"). A real deployment wires a
//!   known-hosts store into the verifier.
//! - **Credentials are passed per-call** and never stored on the transport or logged.
//! - The connection is bounded by the caller's future (e.g. a timeout), so a hung dial cannot
//!   block the host.
//!
//! This adapter is compile-verified against `russh` 0.65 (`ring` backend) but its live behaviour
//! requires real SSH hosts; it is exercised end-to-end only in a deployed environment with
//! reachable targets.

use async_trait::async_trait;
use russh::client::{self, Handle};
use russh::keys::{load_secret_key, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::ChannelMsg;
use std::sync::Arc;

use crate::SshConnectConfig;

/// Outcome of running a command on a remote host.
#[derive(Clone, Debug, PartialEq)]
pub struct ExecOutcome {
    pub exit_status: Option<u32>,
    pub stdout: String,
    pub stderr: String,
}

/// Decide whether to trust a remote host key. Return `false` to abort the connection.
/// Implementations should consult a known-hosts store; the default rejects all keys.
pub type HostKeyVerifier = Box<dyn Fn(&PublicKeyOrCertificate) -> bool + Send + Sync>;

/// Build a **strict known-hosts** verifier: accept a server key only if it matches the user's
/// `~/.ssh/known_hosts`. An unknown host is rejected (fail-closed) — no implicit trust-on-first-
/// use, so the transport can never silently fall to a MITM. A deployment that wants TOFU wires a
/// different `HostKeyVerifier`.
pub fn known_hosts_verifier(host: impl Into<String>, port: u16) -> HostKeyVerifier {
    let host = host.into();
    Box::new(move |server_key| {
        russh::keys::check_known_hosts(&host, port, &server_key.public_key()).unwrap_or(false)
    })
}

/// Async remote command execution. One impl per transport (SSH today; WSL/docker later).
#[async_trait]
pub trait RemoteTransport: Send + Sync {
    /// Run `command` on the remote described by `config`, capturing exit status + output.
    async fn exec(
        &self,
        config: &SshConnectConfig,
        command: &str,
        verifier: HostKeyVerifier,
    ) -> Result<ExecOutcome, TransportError>;
}

/// A transport-level failure. Contained here — it never propagates past the boundary as a panic
/// and never fabricates success.
#[derive(Clone, Debug, PartialEq)]
pub struct TransportError {
    pub message: String,
}

impl TransportError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "remote transport error: {}", self.message)
    }
}

impl std::error::Error for TransportError {}

/// `russh` client handler. Rejects every host key unless the injected verifier accepts it.
struct VerifyingHandler {
    verifier: HostKeyVerifier,
}

// `russh::client::Handler` uses native async-fn-in-trait (RPITIT), so this impl must NOT be
// annotated with `#[async_trait]` — doing so changes the method signatures and breaks the impl.
impl client::Handler for VerifyingHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        Ok((self.verifier)(server_key))
    }
}

/// `russh`-backed SSH transport using public-key auth from a local private-key file.
pub struct SshTransport;

impl SshTransport {
    pub fn new() -> Self {
        Self
    }

    async fn connect(
        &self,
        config: &SshConnectConfig,
        verifier: HostKeyVerifier,
    ) -> Result<Handle<VerifyingHandler>, TransportError> {
        let Some(key_path) = config.private_key_path.as_deref() else {
            // Fail closed rather than guessing credentials. Password auth is added by a caller
            // that can supply the secret out of band; this foundation uses key files only.
            return Err(TransportError::new(
                "no SSH private key configured for this profile",
            ));
        };
        let key_pair = load_secret_key(key_path, None)
            .map_err(|error| TransportError::new(format!("load private key failed: {error}")))?;
        let handler = VerifyingHandler { verifier };
        let ssh_config = Arc::new(client::Config::default());
        let addr = (config.host.as_str(), config.port);
        let mut session = client::connect(ssh_config, addr, handler)
            .await
            .map_err(|error| {
                TransportError::new(format!(
                    "ssh connect to {}:{} failed: {error}",
                    config.host, config.port
                ))
            })?;
        let auth = session
            .authenticate_publickey(
                &config.username,
                PrivateKeyWithHashAlg::new(Arc::new(key_pair), None),
            )
            .await
            .map_err(|error| TransportError::new(format!("publickey auth failed: {error}")))?;
        if !auth.success() {
            return Err(TransportError::new(format!(
                "ssh authentication failed for {}@{}",
                config.username, config.host
            )));
        }
        Ok(session)
    }
}

impl Default for SshTransport {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl RemoteTransport for SshTransport {
    async fn exec(
        &self,
        config: &SshConnectConfig,
        command: &str,
        verifier: HostKeyVerifier,
    ) -> Result<ExecOutcome, TransportError> {
        let session = self.connect(config, verifier).await?;
        let mut channel = session
            .channel_open_session()
            .await
            .map_err(|error| TransportError::new(format!("open channel failed: {error}")))?;
        channel
            .exec(true, command)
            .await
            .map_err(|error| TransportError::new(format!("exec failed: {error}")))?;

        // Drain the channel until it closes, splitting stdout / stderr and capturing the exit
        // status. The loop must not break on ExitStatus — more data can follow it.
        let mut stdout = String::new();
        let mut stderr = String::new();
        let mut exit_status: Option<u32> = None;
        loop {
            let Some(msg) = channel.wait().await else {
                break;
            };
            match msg {
                ChannelMsg::Data { ref data } => {
                    stdout.push_str(&String::from_utf8_lossy(data));
                }
                ChannelMsg::ExtendedData { ref data, .. } => {
                    stderr.push_str(&String::from_utf8_lossy(data));
                }
                ChannelMsg::ExitStatus { exit_status: code } => {
                    exit_status = Some(code);
                }
                _ => {}
            }
        }
        Ok(ExecOutcome {
            exit_status,
            stdout,
            stderr,
        })
    }
}
