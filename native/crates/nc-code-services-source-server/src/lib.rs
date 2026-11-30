//! `source-server` channel — the local store of remote source servers and their connection
//! profiles, plus a `getSnapshot` projection the settings UI consumes.
//!
//! This is the **foundation** of the reference SSH remote-device subsystem
//! (`packages/services/src/source-server/*`). It is the genuinely-portable local layer:
//! persisted `SourceServerRecord`s + `ConnectionProfile`s + workspace history, atomic JSON on
//! disk (mirroring `ProviderStore` / `DeviceSyncStateService`), with CRUD + snapshot.
//!
//! The **remote-execution** half of the subsystem — live SSH transport, agent deployment,
//! workspace migration, and the derived connection-state machine — is deliberately NOT here.
//! It requires a live SSH/WSL/docker exec layer that nc-code does not yet have. This store is
//! the dependency the other channels (`user-config-sync`, `source-server-workspace`) and the
//! settings UI are built on; the derived `states`, `failedPathCount`, `abandonedPathCount` and
//! `migrationCounts` are therefore reported empty until a live transport feeds them.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use nc_code_channels::{CancelToken, Channel, ChannelContext, ChannelFailure};
use nc_code_rpc::WireValue;
use nc_code_service_core::atomic::{atomic_write_text, read_text_if_exists};
use nc_code_service_core::{ServiceArgs, ServiceError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex;

use nc_code_services_remote_transport::{
    build_deploy_command, build_remote_command, known_hosts_verifier, resolve_ssh_connect_config,
    RemoteOperation, RemoteTransport, SshTarget, SshTransport, TransportError,
};

const STORE_FILE_VERSION: i64 = 1;

fn system_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn default_lifecycle() -> String {
    "active".to_string()
}

fn default_install_state() -> String {
    "installed".to_string()
}

/// Target of a connection profile, discriminated on `kind` (mirror of
/// `sourceServerProfileTargetSchema`). Only the core transport fields are persisted; live
/// credential resolution is a remote-execution concern.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ProfileTarget {
    Ssh {
        host: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
        username: String,
        #[serde(
            rename = "sshConfigAlias",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        ssh_config_alias: Option<String>,
        #[serde(
            rename = "privateKeyPath",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        private_key_path: Option<String>,
    },
    Wsl {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        distro: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        user: Option<String>,
    },
    Docker {
        container: String,
    },
}

impl ProfileTarget {
    /// The `transport` discriminant implied by this target's `kind`.
    fn transport(&self) -> &'static str {
        match self {
            ProfileTarget::Ssh { .. } => "ssh",
            ProfileTarget::Wsl { .. } => "wsl",
            ProfileTarget::Docker { .. } => "docker",
        }
    }
}

/// A saved way to reach a source server (mirror of `connectionProfileSchema`). The profile is
/// the persisted identity; `source_server_id` links it to a `SourceServerRecord`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionProfile {
    pub profile_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_server_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    pub transport: String,
    pub target: ProfileTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_connected_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_connect_error: Option<String>,
    pub created_at: i64,
    #[serde(default = "default_lifecycle")]
    pub lifecycle_state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired_at: Option<i64>,
}

/// A workspace path the user opened on a source server, remembered for migration offers
/// (mirror of `sourceServerWorkspaceHistoryEntrySchema`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceHistoryEntry {
    pub workspace_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_identity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_workspace_identity: Option<String>,
    pub profile_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_server_id: Option<String>,
    pub last_opened_at: i64,
}

/// A remote source server device (mirror of `sourceServerRecordSchema`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceServerRecord {
    pub source_server_id: String,
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os_user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_online_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_profile_id: Option<String>,
    #[serde(default = "default_install_state")]
    pub install_state: String,
    #[serde(default)]
    pub declared_workspaces: Vec<Value>,
}

/// The on-disk store: servers + profiles + workspace history + a monotonic generation.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct StoreFile {
    #[serde(default)]
    version: i64,
    #[serde(default)]
    generation: u64,
    #[serde(default)]
    servers: Vec<SourceServerRecord>,
    #[serde(default)]
    profiles: Vec<ConnectionProfile>,
    #[serde(default)]
    workspace_history: Vec<WorkspaceHistoryEntry>,
}

impl StoreFile {
    fn server(&self, id: &str) -> Option<&SourceServerRecord> {
        self.servers.iter().find(|s| s.source_server_id == id)
    }
    fn profile(&self, id: &str) -> Option<&ConnectionProfile> {
        self.profiles.iter().find(|p| p.profile_id == id)
    }
}

pub struct SourceServerManagementService {
    file_path: PathBuf,
    now_ms: Box<dyn Fn() -> i64 + Send + Sync>,
    next_id: Box<dyn Fn() -> String + Send + Sync>,
    write_lock: Mutex<()>,
    transport: Arc<dyn RemoteTransport>,
}

impl SourceServerManagementService {
    pub fn new(file_path: PathBuf) -> Arc<Self> {
        Arc::new(Self::with_deps(
            file_path,
            Box::new(system_now_ms),
            Box::new(Self::generate_id),
        ))
    }

    /// Test constructor: inject clock + id generator for deterministic assertions.
    pub fn with_deps(
        file_path: PathBuf,
        now_ms: Box<dyn Fn() -> i64 + Send + Sync>,
        next_id: Box<dyn Fn() -> String + Send + Sync>,
    ) -> Self {
        Self {
            file_path,
            now_ms,
            next_id,
            write_lock: Mutex::new(()),
            transport: Arc::new(SshTransport::new()),
        }
    }

    /// Deterministic id generator (nc-code has no `uuid` crate; mirrors the ProviderStore's
    /// collision-checked `personal:{index}` approach). `srv-{n}` / `profile-{n}` share one
    /// monotonic counter for readability.
    fn generate_id() -> String {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        format!("srv-{}", n)
    }

    /// Build the UI-facing snapshot (mirror of `sourceServerManagementSnapshotSchema`). The
    /// derived connection/migration fields are empty because there is no live transport yet.
    fn build_snapshot(file: &StoreFile) -> Value {
        json!({
            "generation": file.generation,
            "profiles": file.profiles,
            "servers": file.servers,
            "workspaceHistory": file.workspace_history,
            "states": [],
            "failedPathCount": 0,
            "abandonedPathCount": 0,
            "migrationCounts": [],
        })
    }

    pub async fn get_snapshot(&self) -> Result<Value, ServiceError> {
        let file = self.read().await?;
        Ok(Self::build_snapshot(&file))
    }

    /// Add a connection profile. When no `sourceServerId` is supplied a new source-server
    /// record is created for it (the profile introduces the device). Returns the new snapshot.
    pub async fn add_profile(
        &self,
        transport: &str,
        target: ProfileTarget,
        display_name: Option<String>,
        source_server_id: Option<String>,
    ) -> Result<Value, ServiceError> {
        if target.transport() != transport {
            return Err(ServiceError::new(format!(
                "transport {} does not match target kind {}",
                transport,
                target.transport()
            ))
            .with_code("invalid_profile_transport"));
        }
        let _guard = self.write_lock.lock().await;
        let mut file = self.read_unlocked().await?;
        let now = (self.now_ms)();
        let profile_id = format!("profile-{}", (self.next_id)());
        let source_server_id = match source_server_id {
            Some(existing) => {
                if file.server(&existing).is_none() {
                    return Err(ServiceError::new(format!(
                        "unknown sourceServerId: {existing}"
                    ))
                    .with_code("source_server_not_found"));
                }
                existing
            }
            None => {
                let new_id = format!("srv-{}", (self.next_id)());
                file.servers.push(SourceServerRecord {
                    source_server_id: new_id.clone(),
                    display_name: display_name
                        .clone()
                        .unwrap_or_else(|| transport.to_string()),
                    os_user: None,
                    hostname: None,
                    last_seen_version: None,
                    last_online_at: None,
                    preferred_profile_id: Some(profile_id.clone()),
                    install_state: default_install_state(),
                    declared_workspaces: Vec::new(),
                });
                new_id
            }
        };
        file.profiles.push(ConnectionProfile {
            profile_id: profile_id.clone(),
            source_server_id: Some(source_server_id),
            display_name,
            transport: transport.to_string(),
            target,
            last_connected_at: None,
            last_connect_error: None,
            created_at: now,
            lifecycle_state: default_lifecycle(),
            retired_reason: None,
            retired_at: None,
        });
        file.generation += 1;
        self.write(&file).await?;
        Ok(Self::build_snapshot(&file))
    }

    /// Retire (soft-remove) a profile; the profile keeps its identity but is no longer active.
    pub async fn retire_profile(&self, profile_id: &str) -> Result<Value, ServiceError> {
        let _guard = self.write_lock.lock().await;
        let mut file = self.read_unlocked().await?;
        let profile = file
            .profiles
            .iter_mut()
            .find(|p| p.profile_id == profile_id)
            .ok_or_else(|| ServiceError::new(format!("unknown profileId: {profile_id}")).with_code("profile_not_found"))?;
        profile.lifecycle_state = "retired".to_string();
        profile.retired_reason = Some("source-reinstalled".to_string());
        profile.retired_at = Some((self.now_ms)());
        file.generation += 1;
        self.write(&file).await?;
        Ok(Self::build_snapshot(&file))
    }

    /// Hard-remove a source server and all of its profiles.
    pub async fn remove_source_server(&self, source_server_id: &str) -> Result<Value, ServiceError> {
        let _guard = self.write_lock.lock().await;
        let mut file = self.read_unlocked().await?;
        let before = file.servers.len();
        file.servers.retain(|s| s.source_server_id != source_server_id);
        if file.servers.len() == before {
            return Err(ServiceError::new(format!(
                "unknown sourceServerId: {source_server_id}"
            ))
            .with_code("source_server_not_found"));
        }
        let removed_profiles: Vec<String> = file
            .profiles
            .iter()
            .filter(|p| p.source_server_id.as_deref() == Some(source_server_id))
            .map(|p| p.profile_id.clone())
            .collect();
        file.profiles
            .retain(|p| p.source_server_id.as_deref() != Some(source_server_id));
        file.workspace_history
            .retain(|h| h.source_server_id.as_deref() != Some(source_server_id));
        file.generation += 1;
        self.write(&file).await?;
        Ok(json!({ "removedProfiles": removed_profiles }))
    }

    /// Set which profile is preferred for a source server.
    pub async fn set_preferred_profile(
        &self,
        source_server_id: &str,
        profile_id: &str,
    ) -> Result<Value, ServiceError> {
        let _guard = self.write_lock.lock().await;
        let mut file = self.read_unlocked().await?;
        if file.profile(profile_id).is_none() {
            return Err(ServiceError::new(format!("unknown profileId: {profile_id}"))
                .with_code("profile_not_found"));
        }
        let server = file
            .servers
            .iter_mut()
            .find(|s| s.source_server_id == source_server_id)
            .ok_or_else(|| {
                ServiceError::new(format!("unknown sourceServerId: {source_server_id}"))
                    .with_code("source_server_not_found")
            })?;
        server.preferred_profile_id = Some(profile_id.to_string());
        file.generation += 1;
        self.write(&file).await?;
        Ok(Self::build_snapshot(&file))
    }

    /// Record a workspace open, feeding the migration-offer history.
    pub async fn record_workspace_open(
        &self,
        workspace_path: &str,
        profile_id: &str,
        source_server_id: Option<String>,
        workspace_identity: Option<String>,
    ) -> Result<Value, ServiceError> {
        let _guard = self.write_lock.lock().await;
        let mut file = self.read_unlocked().await?;
        if file.profile(profile_id).is_none() {
            return Err(ServiceError::new(format!("unknown profileId: {profile_id}"))
                .with_code("profile_not_found"));
        }
        file.workspace_history.push(WorkspaceHistoryEntry {
            workspace_path: workspace_path.to_string(),
            workspace_identity,
            legacy_workspace_identity: None,
            profile_id: profile_id.to_string(),
            source_server_id,
            last_opened_at: (self.now_ms)(),
        });
        file.generation += 1;
        self.write(&file).await?;
        Ok(Self::build_snapshot(&file))
    }

    async fn read_unlocked(&self) -> Result<StoreFile, ServiceError> {
        let Some(text) = read_text_if_exists(&self.file_path)
            .await
            .map_err(|error| ServiceError::new(error.to_string()))?
        else {
            return Ok(StoreFile {
                version: STORE_FILE_VERSION,
                ..StoreFile::default()
            });
        };
        let mut file: StoreFile = serde_json::from_str(&text)
            .map_err(|error| ServiceError::new(error.to_string()))?;
        file.version = STORE_FILE_VERSION;
        Ok(file)
    }

    async fn read(&self) -> Result<StoreFile, ServiceError> {
        self.read_unlocked().await
    }

    async fn write(&self, file: &StoreFile) -> Result<(), ServiceError> {
        let mut out = file.clone();
        out.version = STORE_FILE_VERSION;
        let contents = format!(
            "{}\n",
            serde_json::to_string_pretty(&out).map_err(|error| ServiceError::new(error.to_string()))?
        );
        atomic_write_text(&self.file_path, &contents)
            .await
            .map_err(|error| ServiceError::new(error.to_string()))
    }

    /// Probe the agent version on the remote described by `profile_id` over live SSH.
    ///
    /// This is the genuinely-remote path: it resolves the profile's SSH target, dials it via the
    /// `russh` transport with **strict known-hosts verification** (unknown host ⇒ typed refusal,
    /// never implicit TOFU), runs the fail-fast version command, and returns the remote's own
    /// version string. Without a reachable host / known host key / valid key this fails with a
    /// typed error — it never fabricates a version.
    pub async fn probe_version(&self, profile_id: &str) -> Result<Value, ServiceError> {
        let file = self.read().await?;
        let profile = file
            .profile(profile_id)
            .ok_or_else(|| ServiceError::new(format!("unknown profileId: {profile_id}")).with_code("profile_not_found"))?;
        let ssh_target = extract_ssh_target(&profile.target)?;
        let config = resolve_ssh_connect_config(&ssh_target)
            .map_err(|message| ServiceError::new(message).with_code("invalid_ssh_target"))?;
        let host = config.host.clone();
        let port = config.port;
        let verifier = known_hosts_verifier(host, port);
        let outcome = self
            .transport
            .exec(&config, &build_remote_command(RemoteOperation::Version), verifier)
            .await
            .map_err(transport_error_to_service_error)?;
        let raw = outcome.stdout.trim().to_string();
        let installed = !raw.is_empty() && raw != "uninstalled";
        Ok(json!({
            "profileId": profile_id,
            "reachable": true,
            "installed": installed,
            "version": if installed { Value::String(raw) } else { Value::Null },
            "exitStatus": outcome.exit_status,
        }))
    }

    /// Run a daemon lifecycle operation (status/start/stop/restart) on the remote described by
    /// `profile_id` over live SSH. This is the transport-level agent lifecycle: it resolves the
    /// profile's SSH target, dials it via the `russh` transport with **strict known-hosts
    /// verification**, runs the idempotent pid-file-driven lifecycle command, and returns the
    /// remote's own reported state. Without a reachable host / known host key / valid key this
    /// fails with a typed error — it never fabricates a daemon state.
    pub async fn daemon_lifecycle(
        &self,
        profile_id: &str,
        operation: RemoteOperation,
    ) -> Result<Value, ServiceError> {
        let file = self.read().await?;
        let profile = file
            .profile(profile_id)
            .ok_or_else(|| ServiceError::new(format!("unknown profileId: {profile_id}")).with_code("profile_not_found"))?;
        let ssh_target = extract_ssh_target(&profile.target)?;
        let config = resolve_ssh_connect_config(&ssh_target)
            .map_err(|message| ServiceError::new(message).with_code("invalid_ssh_target"))?;
        let host = config.host.clone();
        let port = config.port;
        let verifier = known_hosts_verifier(host, port);
        let outcome = self
            .transport
            .exec(&config, &build_remote_command(operation), verifier)
            .await
            .map_err(transport_error_to_service_error)?;
        let raw = outcome.stdout.trim().to_string();
        Ok(json!({
            "profileId": profile_id,
            "operation": operation.as_str(),
            "reachable": true,
            "state": raw,
            "exitStatus": outcome.exit_status,
        }))
    }

    /// Deploy a release archive to the remote described by `profile_id` over live SSH: base64
    /// upload → sha256 verify → atomic install to `$HOME/.zcode/bin/zcode`. This is the
    /// transport-level `deploy` — it resolves the profile's SSH target, dials it via the `russh`
    /// transport with **strict known-hosts verification**, and runs the fail-closed deploy command
    /// (`sha256sum -c` gates the install; the binary is `mv`-ed into place atomically). Without a
    /// reachable host / known host key / valid key this fails with a typed error — it never
    /// fabricates a deploy.
    pub async fn deploy(
        &self,
        profile_id: &str,
        release_archive: &[u8],
    ) -> Result<Value, ServiceError> {
        let file = self.read().await?;
        let profile = file
            .profile(profile_id)
            .ok_or_else(|| ServiceError::new(format!("unknown profileId: {profile_id}")).with_code("profile_not_found"))?;
        let ssh_target = extract_ssh_target(&profile.target)?;
        let config = resolve_ssh_connect_config(&ssh_target)
            .map_err(|message| ServiceError::new(message).with_code("invalid_ssh_target"))?;
        let host = config.host.clone();
        let port = config.port;
        let verifier = known_hosts_verifier(host, port);
        let command = build_deploy_command(release_archive);
        let outcome = self
            .transport
            .exec(&config, &command, verifier)
            .await
            .map_err(transport_error_to_service_error)?;
        // A non-zero exit means the verify or install failed on the remote — surface it as a typed
        // error rather than reporting success with a failed exit status.
        if outcome.exit_status != Some(0) {
            return Err(ServiceError::new(format!(
                "remote deploy failed (exit {:?}): {}",
                outcome.exit_status, outcome.stderr
            ))
            .with_code("remote_deploy_failed"));
        }
        let raw = outcome.stdout.trim().to_string();
        Ok(json!({
            "profileId": profile_id,
            "operation": "deploy",
            "reachable": true,
            "state": raw,
            "exitStatus": outcome.exit_status,
        }))
    }
}

/// Extract the transport-layer SSH target from a persisted profile target. Non-SSH transports
/// are rejected with a typed code — the WSL/docker adapters are separate future transports.
fn extract_ssh_target(target: &ProfileTarget) -> Result<SshTarget, ServiceError> {
    match target {
        ProfileTarget::Ssh {
            host,
            port,
            username,
            ssh_config_alias,
            private_key_path,
        } => Ok(SshTarget {
            host: host.clone(),
            port: *port,
            username: username.clone(),
            private_key_path: private_key_path.clone(),
            ssh_config_alias: ssh_config_alias.clone(),
        }),
        ProfileTarget::Wsl { .. } => Err(ServiceError::new(
            "WSL transport adapter is not assembled",
        )
        .with_code("transport_adapter_not_available")),
        ProfileTarget::Docker { .. } => Err(ServiceError::new(
            "docker transport adapter is not assembled",
        )
        .with_code("transport_adapter_not_available")),
    }
}

fn transport_error_to_service_error(error: TransportError) -> ServiceError {
    ServiceError::new(error.message).with_code("remote_transport_error")
}

#[async_trait]
impl Channel for SourceServerManagementService {
    async fn call(
        &self,
        _ctx: &ChannelContext,
        command: &str,
        args: Vec<WireValue>,
        _cancel: CancelToken,
    ) -> Result<WireValue, ChannelFailure> {
        let args = ServiceArgs::new(args);
        let value = match command {
            "getSnapshot" => self.get_snapshot().await?,
            "addProfile" => {
                let input = args.required_json(0, "params")?;
                let transport = input
                    .get("transport")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing transport"))?;
                let target = input
                    .get("target")
                    .cloned()
                    .ok_or_else(|| ServiceError::new("missing target"))?;
                let target: ProfileTarget = serde_json::from_value(target)
                    .map_err(|error| ServiceError::new(error.to_string()).with_code("invalid_target"))?;
                let display_name = input
                    .get("displayName")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let source_server_id = input
                    .get("sourceServerId")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                self.add_profile(transport, target, display_name, source_server_id)
                    .await?
            }
            "retireProfile" => {
                let input = args.required_json(0, "params")?;
                let profile_id = input
                    .get("profileId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing profileId"))?;
                self.retire_profile(profile_id).await?
            }
            "removeSourceServer" => {
                let input = args.required_json(0, "params")?;
                let source_server_id = input
                    .get("sourceServerId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing sourceServerId"))?;
                self.remove_source_server(source_server_id).await?
            }
            "setPreferredProfile" => {
                let input = args.required_json(0, "params")?;
                let source_server_id = input
                    .get("sourceServerId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing sourceServerId"))?;
                let profile_id = input
                    .get("profileId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing profileId"))?;
                self.set_preferred_profile(source_server_id, profile_id)
                    .await?
            }
            "recordWorkspaceOpen" => {
                let input = args.required_json(0, "params")?;
                let workspace_path = input
                    .get("workspacePath")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing workspacePath"))?;
                let profile_id = input
                    .get("profileId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing profileId"))?;
                let source_server_id = input
                    .get("sourceServerId")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let workspace_identity = input
                    .get("workspaceIdentity")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                self.record_workspace_open(workspace_path, profile_id, source_server_id, workspace_identity)
                    .await?
            }
            // Live remote version probe over SSH (real `russh` transport + strict known-hosts).
            "probeVersion" => {
                let input = args.required_json(0, "params")?;
                let profile_id = input
                    .get("profileId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing profileId"))?;
                self.probe_version(profile_id).await?
            }
            // Transport-level agent-daemon lifecycle over live SSH (pid-file driven, idempotent).
            // These are the genuinely-portable connect/stop/restart primitives: each dials the
            // profile's host via `russh` with strict known-hosts and runs the real lifecycle
            // command, returning the remote's own reported state.
            "start" | "stop" | "restart" | "status" => {
                let input = args.required_json(0, "params")?;
                let profile_id = input
                    .get("profileId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing profileId"))?;
                let operation = match command {
                    "start" => RemoteOperation::DaemonStart,
                    "stop" => RemoteOperation::DaemonStop,
                    "restart" => RemoteOperation::DaemonRestart,
                    _ => RemoteOperation::DaemonStatus,
                };
                self.daemon_lifecycle(profile_id, operation).await?
            }
            // Transport-level `deploy` over live SSH: base64-upload a release archive, sha256-verify
            // it on the remote, then atomically install it to `$HOME/.zcode/bin/zcode`.
            "deploy" => {
                let input = args.required_json(0, "params")?;
                let profile_id = input
                    .get("profileId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing profileId"))?;
                let archive_b64 = input
                    .get("releaseArchiveBase64")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing releaseArchiveBase64"))?;
                use base64::Engine as _;
                let archive = base64::engine::general_purpose::STANDARD
                    .decode(archive_b64)
                    .map_err(|error| {
                        ServiceError::new(format!("invalid releaseArchiveBase64: {error}"))
                            .with_code("invalid_release_archive")
                    })?;
                self.deploy(profile_id, &archive).await?
            }
            // `connect`/`connectProfile` need the full product daemon HTTP/WS handshake to a
            // running ZCode Server (product infrastructure outside the portable transport). The
            // remaining methods need services not assembled here. They stay typed errors — never
            // fake success.
            "connect" | "connectProfile" | "updateServer"
            | "updateConnectionProfile" | "listMigrationReports" | "abandonFailedWorkspace"
            | "retryWorkspaceMigration" | "resolveWorkspace" => {
                return Err(ChannelFailure::error(
                    "SourceServerRemoteTransportNotAvailable",
                ))
            }
            other => return Err(ChannelFailure::method_not_found(other)),
        };
        Ok(WireValue::Json(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nc_code_channels::ClientMode;
    use serde_json::json;

    fn temp_file(tag: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "nc-code-source-server-test-{}-{}-{}.json",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        path
    }

    fn service(tag: &str, now: i64) -> SourceServerManagementService {
        // Deterministic injected clock + monotonic id counter for reproducible assertions.
        let counter = std::sync::Mutex::new(1u64);
        let next_id: Box<dyn Fn() -> String + Send + Sync> = Box::new(move || {
            let n = {
                let mut guard = counter.lock().unwrap();
                let v = *guard;
                *guard = v + 1;
                v
            };
            format!("srv-{}", n)
        });
        SourceServerManagementService::with_deps(temp_file(tag), Box::new(move || now), next_id)
    }

    fn ctx() -> ChannelContext {
        ChannelContext::new("source-server", ClientMode::DesktopContinuous)
    }

    #[tokio::test]
    async fn empty_store_reports_empty_snapshot() {
        let svc = SourceServerManagementService::new(temp_file("empty"));
        let snapshot = svc.get_snapshot().await.expect("snapshot");
        assert_eq!(snapshot["profiles"], json!([]));
        assert_eq!(snapshot["servers"], json!([]));
        assert_eq!(snapshot["workspaceHistory"], json!([]));
        assert_eq!(snapshot["states"], json!([]));
        assert_eq!(snapshot["failedPathCount"], json!(0));
        assert_eq!(snapshot["migrationCounts"], json!([]));
    }

    #[tokio::test]
    async fn add_profile_introduces_a_server_and_persists() {
        let svc = service("add", 1_700_000_000_000);
        let snapshot = svc
            .add_profile(
                "ssh",
                ProfileTarget::Ssh {
                    host: "192.168.1.20".to_string(),
                    port: Some(22),
                    username: "zhipu".to_string(),
                    ssh_config_alias: None,
                    private_key_path: None,
                },
                Some("GPU box".to_string()),
                None,
            )
            .await
            .expect("add");
        assert_eq!(snapshot["servers"].as_array().expect("servers").len(), 1);
        assert_eq!(snapshot["profiles"].as_array().expect("profiles").len(), 1);
        let profile = &snapshot["profiles"][0];
        assert_eq!(profile["transport"], json!("ssh"));
        assert_eq!(profile["target"]["host"], json!("192.168.1.20"));
        assert_eq!(profile["target"]["kind"], json!("ssh"));
        assert_eq!(profile["lifecycleState"], json!("active"));
        // The profile introduced the device, so it is the preferred profile.
        let server = &snapshot["servers"][0];
        assert_eq!(server["preferredProfileId"], profile["profileId"]);
        assert_eq!(server["displayName"], json!("GPU box"));

        // A fresh service on the same file re-reads the persisted state.
        let reloaded = SourceServerManagementService::new(
            svc.file_path.clone(),
        );
        let again = reloaded.get_snapshot().await.expect("reload");
        assert_eq!(again["servers"][0]["sourceServerId"], server["sourceServerId"]);
    }

    #[tokio::test]
    async fn transport_must_match_target_kind() {
        let svc = service("mismatch", 1);
        let err = svc
            .add_profile(
                "docker",
                ProfileTarget::Ssh {
                    host: "h".to_string(),
                    port: None,
                    username: "u".to_string(),
                    ssh_config_alias: None,
                    private_key_path: None,
                },
                None,
                None,
            )
            .await
            .expect_err("mismatch must fail");
        assert_eq!(err.code.as_deref(), Some(&json!("invalid_profile_transport")));
    }

    #[tokio::test]
    async fn adding_profile_to_unknown_server_is_rejected() {
        let svc = service("unknown-srv", 1);
        let err = svc
            .add_profile(
                "wsl",
                ProfileTarget::Wsl {
                    distro: Some("Ubuntu".to_string()),
                    user: None,
                },
                None,
                Some("srv-nope".to_string()),
            )
            .await
            .expect_err("unknown server must fail");
        assert_eq!(err.code.as_deref(), Some(&json!("source_server_not_found")));
    }

    #[tokio::test]
    async fn remove_source_server_cascades_to_profiles() {
        let svc = service("remove", 1);
        let snapshot = svc
            .add_profile(
                "ssh",
                ProfileTarget::Ssh {
                    host: "h".to_string(),
                    port: None,
                    username: "u".to_string(),
                    ssh_config_alias: None,
                    private_key_path: None,
                },
                Some("box".to_string()),
                None,
            )
            .await
            .expect("add");
        let server_id = snapshot["servers"][0]["sourceServerId"]
            .as_str()
            .expect("id")
            .to_string();
        let result = svc.remove_source_server(&server_id).await.expect("remove");
        assert_eq!(result["removedProfiles"].as_array().expect("rm").len(), 1);
        let after = svc.get_snapshot().await.expect("snapshot");
        assert_eq!(after["servers"], json!([]));
        assert_eq!(after["profiles"], json!([]));
    }

    #[tokio::test]
    async fn set_preferred_profile_and_workspace_history_round_trip() {
        let svc = service("pref", 1_700_000_000_000);
        let first = svc
            .add_profile(
                "ssh",
                ProfileTarget::Ssh {
                    host: "h".to_string(),
                    port: None,
                    username: "u".to_string(),
                    ssh_config_alias: None,
                    private_key_path: None,
                },
                Some("box".to_string()),
                None,
            )
            .await
            .expect("add first");
        let server_id = first["servers"][0]["sourceServerId"]
            .as_str()
            .expect("id")
            .to_string();
        let profile_id = first["profiles"][0]["profileId"]
            .as_str()
            .expect("pid")
            .to_string();

        let opened = svc
            .record_workspace_open(
                "/home/zhipu/work",
                &profile_id,
                Some(server_id.clone()),
                Some("ident-1".to_string()),
            )
            .await
            .expect("record");
        assert_eq!(opened["workspaceHistory"].as_array().expect("hist").len(), 1);
        assert_eq!(
            opened["workspaceHistory"][0]["workspacePath"],
            json!("/home/zhipu/work")
        );

        let ret = svc.retire_profile(&profile_id).await.expect("retire");
        assert_eq!(ret["profiles"][0]["lifecycleState"], json!("retired"));
        assert_eq!(ret["profiles"][0]["retiredReason"], json!("source-reinstalled"));
    }

    #[tokio::test]
    async fn remote_transport_methods_fail_with_a_typed_error() {
        let svc = service("remote", 1);
        let channel: &dyn Channel = &svc;
        // `stop`/`restart`/`start`/`status` are real transport-level daemon-lifecycle commands and
        // `deploy` is a real transport-level release install (all exercised against a live host in
        // the gated e2e). The remaining methods need the full product daemon HTTP/WS handshake and
        // stay typed errors.
        for method in ["connect", "connectProfile", "resolveWorkspace"] {
            let err = channel
                .call(&ctx(), method, vec![], CancelToken::new())
                .await
                .expect_err(method);
            let text = err.to_string();
            assert!(
                text.contains("SourceServerRemoteTransportNotAvailable"),
                "{method}: {text}"
            );
        }
    }

    #[tokio::test]
    async fn unknown_method_is_not_found() {
        let svc = service("nope", 1);
        let channel: &dyn Channel = &svc;
        let err = channel
            .call(&ctx(), "nope", vec![], CancelToken::new())
            .await
            .expect_err("not found");
        let text = err.to_string().to_lowercase();
        assert!(text.contains("nope") || text.contains("method"));
    }

    async fn add_ssh_profile(svc: &SourceServerManagementService, key_path: Option<String>) -> String {
        let snapshot = svc
            .add_profile(
                "ssh",
                ProfileTarget::Ssh {
                    host: "127.0.0.1".to_string(),
                    port: Some(1), // nothing listens here; fails fast if a dial is attempted
                    username: "zhipu".to_string(),
                    ssh_config_alias: None,
                    private_key_path: key_path,
                },
                Some("probe-box".to_string()),
                None,
            )
            .await
            .expect("add ssh profile");
        snapshot["profiles"][0]["profileId"]
            .as_str()
            .expect("profile id")
            .to_string()
    }

    #[tokio::test]
    async fn probe_version_unknown_profile_is_profile_not_found() {
        let svc = service("probe-unknown", 1);
        let err = svc.probe_version("profile-nope").await.expect_err("unknown");
        assert_eq!(err.code.as_deref(), Some(&json!("profile_not_found")));
    }

    #[tokio::test]
    async fn probe_version_without_key_fails_closed_with_transport_error() {
        // No private key configured: the transport must fail CLOSED (never guess credentials,
        // never fabricate a version). This exercises the real probe path deterministically.
        let svc = service("probe-nokey", 1);
        let profile_id = add_ssh_profile(&svc, None).await;
        let err = svc.probe_version(&profile_id).await.expect_err("no key");
        assert_eq!(err.code.as_deref(), Some(&json!("remote_transport_error")));
        assert!(err.to_string().contains("private key"), "{err}");
    }

    #[tokio::test]
    async fn probe_version_on_docker_profile_is_adapter_not_available() {
        let svc = service("probe-docker", 1);
        let snapshot = svc
            .add_profile(
                "docker",
                ProfileTarget::Docker {
                    container: "dev".to_string(),
                },
                Some("container".to_string()),
                None,
            )
            .await
            .expect("add docker profile");
        let profile_id = snapshot["profiles"][0]["profileId"]
            .as_str()
            .expect("id")
            .to_string();
        let err = svc.probe_version(&profile_id).await.expect_err("docker");
        assert_eq!(
            err.code.as_deref(),
            Some(&json!("transport_adapter_not_available"))
        );
    }
}
