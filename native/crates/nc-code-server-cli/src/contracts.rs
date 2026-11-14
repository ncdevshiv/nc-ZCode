//! Wire shapes shared with the TypeScript CLI (`contracts.ts`).
//!
//! Field names are camelCase because the TS client validates responses with the
//! strict zod schemas; the protocol version is 1.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SERVER_CLI_PROTOCOL_VERSION: u32 = 1;
pub const CRASH_WINDOW_MS: u64 = 5 * 60_000;
pub const CRASH_BACKOFF_MS: [u64; 5] = [1_000, 2_000, 4_000, 8_000, 16_000];
pub const MAX_CONTROL_FRAME_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LifecycleState {
    Starting,
    Ready,
    Stopping,
    StopFailed,
    Stopped,
    Crashed,
    CrashLoopStopped,
    Updating,
    Uninstalling,
    Uninstalled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CrashBudgetSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_started_at: Option<u64>,
    pub crash_count: u32,
    pub next_restart_delay_ms: u64,
    pub exhausted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub protocol_version: u32,
    pub state: LifecycleState,
    pub pid: Option<u32>,
    pub port: Option<u16>,
    pub host: Option<String>,
    pub version: String,
    pub generation: u64,
    pub started_at: Option<u64>,
    pub last_exit_reason: Option<String>,
    pub service_registered: bool,
    pub running_task_count: u32,
    pub crash_budget: CrashBudgetSnapshot,
    pub updated_at: u64,
}

impl ServerStatus {
    pub fn stopped(version: &str, service_registered: bool, now: u64) -> Self {
        Self {
            protocol_version: SERVER_CLI_PROTOCOL_VERSION,
            state: LifecycleState::Stopped,
            pid: None,
            port: None,
            host: None,
            version: version.to_string(),
            generation: 0,
            started_at: None,
            last_exit_reason: None,
            service_registered,
            running_task_count: 0,
            crash_budget: CrashBudgetSnapshot {
                window_started_at: None,
                crash_count: 0,
                next_restart_delay_ms: CRASH_BACKOFF_MS[0],
                exhausted: false,
            },
            updated_at: now,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ControlRequest {
    pub id: String,
    #[serde(flatten)]
    pub command: ControlCommand,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "command", rename_all = "kebab-case")]
pub enum ControlCommand {
    Ping,
    Status,
    Stop,
    Restart,
    PrepareUpdate,
    ApplyUpdate {
        #[serde(default)]
        force: bool,
    },
    PrepareUninstall,
    ConfirmUninstall {
        #[serde(default)]
        confirmation: String,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ControlResponse {
    pub id: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ControlErrorBody>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ControlErrorBody {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retryable: Option<bool>,
}

/// Release pointer written to `current.json` / `pending.json`.
///
/// Only the fields the supervisor relies on are typed; unknown fields are kept
/// because the updater (still TypeScript for download/prepare) writes the full
/// manifest and future fields must not break the supervisor.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseManifest {
    pub version: String,
    pub release_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_size_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub components: Option<Vec<crate::release::RuntimeComponent>>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl ReleaseManifest {
    pub fn validate(&self) -> Result<(), String> {
        if self.release_dir.trim().is_empty() {
            return Err("releaseDir is required".to_string());
        }
        let version = self.version.trim();
        let valid = version
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphanumeric())
            && version
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '+' | '-'));
        if !valid {
            return Err(format!("invalid release version: {}", self.version));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn status_serializes_the_ts_field_names() {
        let status = ServerStatus::stopped("9.9.9", false, 42);
        let value = serde_json::to_value(&status).expect("json");
        assert_eq!(value["protocolVersion"], json!(1));
        assert_eq!(value["state"], json!("stopped"));
        assert_eq!(value["pid"], Value::Null);
        assert_eq!(value["serviceRegistered"], json!(false));
        assert_eq!(value["crashBudget"]["nextRestartDelayMs"], json!(1_000));
        assert_eq!(value["updatedAt"], json!(42));
    }

    #[test]
    fn control_requests_match_the_ts_tag_values() {
        let request: ControlRequest =
            serde_json::from_value(json!({"id": "cli", "command": "prepare-update"}))
                .expect("prepare-update");
        assert!(matches!(request.command, ControlCommand::PrepareUpdate));
        let request: ControlRequest =
            serde_json::from_value(json!({"id": "cli", "command": "apply-update", "force": true}))
                .expect("apply-update");
        assert!(matches!(
            request.command,
            ControlCommand::ApplyUpdate { force: true }
        ));
        let request: ControlRequest = serde_json::from_value(
            json!({"id": "cli", "command": "confirm-uninstall", "confirmation": "DELETE"}),
        )
        .expect("confirm-uninstall");
        assert!(matches!(
            request.command,
            ControlCommand::ConfirmUninstall { ref confirmation } if confirmation == "DELETE"
        ));
    }

    #[test]
    fn release_manifest_rejects_traversal_versions() {
        let manifest = ReleaseManifest {
            version: "../3.0.0".to_string(),
            release_dir: "/tmp/release".to_string(),
            node_version: None,
            release_id: None,
            app_version: None,
            target: None,
            archive_sha256: None,
            archive_size_bytes: None,
            components: None,
            extra: Default::default(),
        };
        assert!(manifest.validate().is_err());
    }
}
