//! `workspace-config/<workspaceId>` topic (v4): the workspace-scoped composer
//! configuration and slash-command directory.
//!
//! TS reference: `packages/shared/src/zcode-protocol-v4/workspace-config.ts`,
//! `zcodeSessionSettingsToZCodeConfigOptions` and the `workspace-config` branches
//! of `zcodeAgentService.ts`.
//!
//! The channel contract is ack-only (`{ack:{subscriptionId, mode, logEpoch}}`);
//! the snapshot/deltas arrive on the event emitter (`onDynamicWorkspaceConfigFrame`).
//! This module owns both halves plus the subscription bookkeeping, so there is one
//! write path and no second copy of the frame shape.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use nc_code_channels::EventBus;
use nc_code_rpc::WireValue;
use nc_code_service_core::ServiceError;
use nc_code_services_provider::selection::build_view;
use nc_code_services_provider::store::ProviderStore;
use serde_json::{json, Value};

use crate::service::SlashCommandDirectory;

pub const TOPIC_PREFIX: &str = "workspace-config/";
const FRAME_BUFFER: usize = 256;
const THOUGHT_LEVEL_CONFIG_ID: &str = "thought_level";
const MODE_CONFIG_ID: &str = "mode";
const MODEL_CONFIG_ID: &str = "model";

#[derive(Debug, Clone)]
struct Subscription {
    connection_id: String,
    workspace_key: String,
}

pub struct WorkspaceConfig {
    subscriptions: Mutex<HashMap<String, Subscription>>,
    /// Workspace-scoped current values (the host's `ZCodeConfig`): last write wins,
    /// exactly like the TS host's workspace config. No per-session state here.
    models: Mutex<HashMap<String, String>>,
    modes: Mutex<HashMap<String, String>>,
    thoughts: Mutex<HashMap<String, String>>,
    frames: EventBus,
    seq: AtomicU64,
    log_epoch: String,
}

impl WorkspaceConfig {
    pub fn new(log_epoch: String) -> Arc<Self> {
        let frames = EventBus::new(FRAME_BUFFER);
        Arc::new(Self {
            subscriptions: Mutex::new(HashMap::new()),
            models: Mutex::new(HashMap::new()),
            modes: Mutex::new(HashMap::new()),
            thoughts: Mutex::new(HashMap::new()),
            frames,
            seq: AtomicU64::new(0),
            log_epoch,
        })
    }

    pub fn log_epoch(&self) -> &str {
        &self.log_epoch
    }

    pub fn topic(workspace_key: &str) -> String {
        format!("{TOPIC_PREFIX}{workspace_key}")
    }

    fn subscription_id(connection_id: &str, workspace_key: &str) -> String {
        format!("{connection_id}:{}", Self::topic(workspace_key))
    }

    /// Register (or re-register) the subscription. Returns the `<connectionId>:topic` id.
    pub fn subscribe(&self, workspace_key: &str, connection_id: &str) -> String {
        let id = Self::subscription_id(connection_id, workspace_key);
        if let Ok(mut guard) = self.subscriptions.lock() {
            guard.insert(
                id.clone(),
                Subscription {
                    connection_id: connection_id.to_string(),
                    workspace_key: workspace_key.to_string(),
                },
            );
        }
        id
    }

    /// Ownership check shared by resync/unsubscribe (`fault.subscription.notOwned`).
    pub fn owns(&self, subscription_id: &str, connection_id: &str) -> Result<String, ServiceError> {
        let guard = self
            .subscriptions
            .lock()
            .map_err(|_| ServiceError::new("workspace-config subscription lock poisoned"))?;
        let Some(subscription) = guard.get(subscription_id) else {
            return Err(ServiceError::named(
                "fault.subscription.notOwned",
                "subscription is not owned by this connection",
            ));
        };
        if subscription.connection_id != connection_id {
            return Err(ServiceError::named(
                "fault.subscription.notOwned",
                "subscription is not owned by this connection",
            ));
        }
        Ok(subscription.workspace_key.clone())
    }

    pub fn unsubscribe(&self, subscription_id: &str) -> bool {
        self.subscriptions
            .lock()
            .map(|mut guard| guard.remove(subscription_id).is_some())
            .unwrap_or(false)
    }

    pub fn subscribe_frames(&self) -> tokio::sync::broadcast::Receiver<WireValue> {
        self.frames.subscribe()
    }

    pub fn set_mode(&self, workspace_key: &str, mode: &str) {
        if let Ok(mut guard) = self.modes.lock() {
            guard.insert(workspace_key.to_string(), normalize_mode(mode));
        }
    }

    pub fn set_thought(&self, workspace_key: &str, thought: &str) {
        if let Ok(mut guard) = self.thoughts.lock() {
            guard.insert(workspace_key.to_string(), thought.to_string());
        }
    }

    pub fn set_model(&self, workspace_key: &str, value: String) {
        if let Ok(mut guard) = self.models.lock() {
            guard.insert(workspace_key.to_string(), value);
        }
    }

    fn current(&self, map: &Mutex<HashMap<String, String>>, workspace_key: &str) -> Option<String> {
        map.lock()
            .ok()
            .and_then(|guard| guard.get(workspace_key).cloned())
    }

    pub fn mode_of(&self, workspace_key: &str) -> String {
        self.current(&self.modes, workspace_key)
            .unwrap_or_else(|| "build".to_string())
    }

    pub fn thought_of(&self, workspace_key: &str) -> Option<String> {
        self.current(&self.thoughts, workspace_key)
    }

    pub fn model_of(&self, workspace_key: &str) -> Option<String> {
        self.current(&self.models, workspace_key)
    }

    fn next_seq(&self) -> u64 {
        self.seq.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn frame(&self, workspace_key: &str, payload: Value) -> Value {
        json!({
            "topic": Self::topic(workspace_key),
            "subscriptionId": Self::subscription_id("host", workspace_key),
            "fromSeq": 0,
            "toSeq": self.next_seq(),
            "sentAt": crate::service::now_ms(),
            "payload": payload,
        })
    }

    pub fn publish_snapshot(&self, workspace_key: &str, snapshot: Value) {
        let frame = self.frame(
            workspace_key,
            json!({"kind": "snapshot", "snapshot": snapshot}),
        );
        self.frames.send(WireValue::Json(frame));
    }

    pub fn publish_config(&self, workspace_key: &str, config: Value) {
        let frame = self.frame(
            workspace_key,
            json!({"kind": "deltas", "deltas": [{"op": "config.updated", "config": config}]}),
        );
        self.frames.send(WireValue::Json(frame));
    }
}

pub fn normalize_mode(mode: &str) -> String {
    matches!(mode, "build" | "edit" | "plan" | "yolo")
        .then(|| mode.to_string())
        .unwrap_or_else(|| "build".to_string())
}

fn mode_options() -> Value {
    json!([
        {
            "value": "build",
            "name": "Ask before changes",
            "description": "Ask before each file changes."
        },
        {
            "value": "edit",
            "name": "Edit automatically",
            "description": "Edit selected files or relevant workspace files automatically."
        },
        {
            "value": "plan",
            "name": "Plan mode",
            "description": "Inspect the code and present a plan before editing."
        },
        {
            "value": "yolo",
            "name": "Full access",
            "description": "Edit and run commands with fewer confirmations."
        }
    ])
}

fn level_values(model_config: &Value) -> Vec<String> {
    model_config
        .get("reasoningLevels")
        .and_then(Value::as_array)
        .map(|levels| {
            levels
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn default_level(model_config: &Value, levels: &[String]) -> Option<String> {
    model_config
        .get("reasoningDefaultLevel")
        .and_then(Value::as_str)
        .filter(|level| levels.iter().any(|value| value == level))
        .map(str::to_string)
        .or_else(|| levels.first().cloned())
}

/// Build `{configOptions, slashCommands}` from the real provider store and the
/// slash-command directory. Never invents a model the store does not contain.
pub async fn build_state(
    store: &ProviderStore,
    slash: Option<Arc<dyn SlashCommandDirectory>>,
    workspace_path: &str,
    workspace_key: &str,
    config: &WorkspaceConfig,
) -> Result<Value, ServiceError> {
    let snapshot = store.snapshot().await?;
    let view = build_view(&snapshot, None);
    let providers = view
        .get("providers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let preferred = view.get("preferredSelection").cloned();

    let mut model_options = Vec::new();
    for provider in &providers {
        let provider_id = provider
            .get("providerId")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let provider_name = provider
            .get("providerName")
            .and_then(Value::as_str)
            .unwrap_or(provider_id);
        let Some(models) = provider.get("models").and_then(Value::as_array) else {
            continue;
        };
        for model in models {
            let Some(model_id) = model.get("modelId").and_then(Value::as_str) else {
                continue;
            };
            let model_config = model.get("config").cloned().unwrap_or_else(|| json!({}));
            let levels = level_values(&model_config);
            let mut option = json!({
                "value": format!("{provider_id}/{model_id}"),
                "name": format!("{provider_name} / {model_id}"),
                "modelProviderId": provider_id,
                "modelProviderName": provider_name,
            });
            if !levels.is_empty() {
                let default = default_level(&model_config, &levels);
                option["modelThoughtLevels"] = json!(levels);
                if let Some(default) = default {
                    option["modelDefaultThoughtLevel"] = json!(default);
                }
            }
            model_options.push(option);
        }
    }

    let model_current = config
        .model_of(workspace_key)
        .or_else(|| {
            preferred.as_ref().and_then(|selection| {
                let provider = selection.get("providerId")?.as_str()?;
                let model = selection.get("modelId")?.as_str()?;
                let level = selection
                    .get("options")
                    .and_then(|options| options.get("reasoningLevel"))
                    .and_then(Value::as_str);
                Some(match level {
                    Some(level) => format!("{provider}/{model}${level}"),
                    None => format!("{provider}/{model}"),
                })
            })
        })
        .unwrap_or_default();

    let mut config_options = vec![
        json!({
            "id": MODEL_CONFIG_ID,
            "name": "Model",
            "category": "model",
            "type": "select",
            "currentValue": model_current,
            "options": model_options,
        }),
        json!({
            "id": MODE_CONFIG_ID,
            "name": "Mode",
            "category": "mode",
            "type": "select",
            "currentValue": config.mode_of(workspace_key),
            "options": mode_options(),
        }),
    ];

    // Thought level: enabled only when the current model advertises levels.
    let selected_levels = preferred
        .as_ref()
        .and_then(|selection| {
            let provider_id = selection.get("providerId")?.as_str()?;
            let model_id = selection.get("modelId")?.as_str()?;
            providers.iter().find_map(|provider| {
                if provider.get("providerId")?.as_str()? != provider_id {
                    return None;
                }
                provider
                    .get("models")?
                    .as_array()?
                    .iter()
                    .find(|model| model.get("modelId").and_then(Value::as_str) == Some(model_id))
                    .map(|model| {
                        let model_config =
                            model.get("config").cloned().unwrap_or_else(|| json!({}));
                        let levels = level_values(&model_config);
                        let default = default_level(&model_config, &levels);
                        (levels, default)
                    })
            })
        })
        .unwrap_or_default();
    let (levels, default) = selected_levels;
    if !levels.is_empty() {
        let current = config
            .thought_of(workspace_key)
            .or(default)
            .unwrap_or_else(|| levels[0].clone());
        config_options.push(json!({
            "id": THOUGHT_LEVEL_CONFIG_ID,
            "name": "Thought Level",
            "category": "thought_level",
            "type": "select",
            "currentValue": current,
            "options": levels
                .iter()
                .map(|level| json!({"value": level, "name": level}))
                .collect::<Vec<_>>(),
        }));
    }

    let slash_commands = match slash {
        Some(directory) => directory.protocol_slash_commands(workspace_path).await?,
        None => json!([]),
    };

    Ok(json!({
        "configOptions": config_options,
        "slashCommands": slash_commands,
    }))
}

/// Full snapshot payload (the frame's `snapshot`).
pub async fn build_snapshot(
    store: &ProviderStore,
    slash: Option<Arc<dyn SlashCommandDirectory>>,
    workspace_path: &str,
    workspace_key: &str,
    config: &WorkspaceConfig,
) -> Result<Value, ServiceError> {
    let state = build_state(store, slash, workspace_path, workspace_key, config).await?;
    Ok(json!({
        "protocolVersion": 1,
        "workspaceId": workspace_key,
        "logEpoch": config.log_epoch(),
        "config": state,
    }))
}
