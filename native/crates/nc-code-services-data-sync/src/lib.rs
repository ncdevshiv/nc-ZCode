//! `device-sync-state` channel — the local Host's record of the last data-sync push per
//! remote source server: `{sourceServerId → {lastSyncAt, lastResult}}`.
//!
//! Port of the reference `packages/services/src/data-sync/deviceSyncStateService.ts`. It is
//! the single source of truth for the device row's "last synced" display. It does NOT write
//! `setting.json`, does NOT touch the Source device records, and is never synced remote.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use nc_code_channels::{CancelToken, Channel, ChannelContext, ChannelFailure};
use nc_code_rpc::WireValue;
use nc_code_service_core::atomic::{atomic_write_text, read_text_if_exists};
use nc_code_service_core::{ServiceArgs, ServiceError};
use serde_json::{json, Map, Value};
use tokio::sync::Mutex;

const STATE_FILE_VERSION: i64 = 1;
const VALID_RESULTS: [&str; 3] = ["success", "partial", "failed"];

fn system_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// Validate + project the on-disk `devices` map into `Record<sourceServerId, DeviceSyncState>`.
/// Corrupt / invalid entries are dropped (mirror of the reference `parseStates`), so a missing
/// or damaged file degrades to "never synced" instead of erroring a read-only display path.
fn parse_states(value: &Value) -> Value {
    let mut states = Map::new();
    let Some(devices) = value.get("devices").and_then(Value::as_object) else {
        return Value::Object(states);
    };
    for (source_server_id, raw) in devices {
        let Some(last_sync_at) = raw.get("lastSyncAt").and_then(Value::as_i64) else {
            continue;
        };
        let Some(last_result) = raw.get("lastResult").and_then(Value::as_str) else {
            continue;
        };
        if !VALID_RESULTS.contains(&last_result) {
            continue;
        }
        states.insert(
            source_server_id.clone(),
            json!({ "lastSyncAt": last_sync_at, "lastResult": last_result }),
        );
    }
    Value::Object(states)
}

pub struct DeviceSyncStateService {
    file_path: PathBuf,
    now_ms: Box<dyn Fn() -> i64 + Send + Sync>,
    /// Serializes read-modify-write within one Host (the reference uses a write queue;
    /// a mutex around the whole critical section is the async equivalent).
    write_lock: Mutex<()>,
}

impl DeviceSyncStateService {
    pub fn new(file_path: PathBuf) -> Arc<Self> {
        Self::with_clock(file_path, Box::new(system_now_ms))
    }

    pub fn with_clock(
        file_path: PathBuf,
        now_ms: Box<dyn Fn() -> i64 + Send + Sync>,
    ) -> Arc<Self> {
        Arc::new(Self {
            file_path,
            now_ms,
            write_lock: Mutex::new(()),
        })
    }

    /// `Record<sourceServerId, DeviceSyncState>`. Missing or corrupt file → `{}` ("never synced").
    pub async fn get_device_sync_states(&self) -> Result<Value, ServiceError> {
        let Some(text) = self.read_text().await? else {
            return Ok(json!({}));
        };
        let parsed: Value = serde_json::from_str(&text).map_err(|error| ServiceError::new(error.to_string()))?;
        Ok(parse_states(&parsed))
    }

    /// Record the outcome of a push to `source_server_id` and return the written state.
    /// Read-modify-write under the write lock; normalizes any previously-corrupt entries.
    pub async fn record_device_sync_result(
        &self,
        source_server_id: &str,
        result: &str,
    ) -> Result<Value, ServiceError> {
        if !VALID_RESULTS.contains(&result) {
            return Err(ServiceError::new(format!(
                "invalid device sync result: {result}"
            ))
            .with_code("invalid_device_sync_result"));
        }
        let _guard = self.write_lock.lock().await;
        let current = match self.read_text().await? {
            Some(text) => serde_json::from_str::<Value>(&text)
                .map_err(|error| ServiceError::new(error.to_string()))?,
            None => json!({}),
        };
        let normalized = parse_states(&current);
        let mut devices = normalized.as_object().cloned().unwrap_or_default();
        let state = json!({ "lastSyncAt": (self.now_ms)(), "lastResult": result });
        devices.insert(source_server_id.to_string(), state.clone());
        let next = json!({ "version": STATE_FILE_VERSION, "devices": devices });
        let contents = format!(
            "{}\n",
            serde_json::to_string_pretty(&next).map_err(|error| ServiceError::new(error.to_string()))?
        );
        atomic_write_text(&self.file_path, &contents)
            .await
            .map_err(|error| ServiceError::new(error.to_string()))?;
        Ok(state)
    }

    async fn read_text(&self) -> Result<Option<String>, ServiceError> {
        read_text_if_exists(&self.file_path)
            .await
            .map_err(|error| ServiceError::new(error.to_string()))
    }
}

#[async_trait]
impl Channel for DeviceSyncStateService {
    async fn call(
        &self,
        _ctx: &ChannelContext,
        command: &str,
        args: Vec<WireValue>,
        _cancel: CancelToken,
    ) -> Result<WireValue, ChannelFailure> {
        let args = ServiceArgs::new(args);
        match command {
            "getDeviceSyncStates" => Ok(WireValue::Json(self.get_device_sync_states().await?)),
            "recordDeviceSyncResult" => {
                let input = args.required_json(0, "params")?;
                let source_server_id = input
                    .get("sourceServerId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing sourceServerId"))?;
                let result = input
                    .get("result")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing result"))?;
                let state = self
                    .record_device_sync_result(source_server_id, result)
                    .await?;
                Ok(WireValue::Json(state))
            }
            other => Err(ChannelFailure::method_not_found(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_state_file(tag: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "nc-code-device-sync-test-{}-{}-{}.json",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        path
    }

    #[tokio::test]
    async fn get_states_on_missing_file_is_empty() {
        let service = DeviceSyncStateService::new(temp_state_file("missing"));
        assert_eq!(service.get_device_sync_states().await.expect("get"), json!({}));
    }

    #[tokio::test]
    async fn record_then_get_round_trips_the_state() {
        let file = temp_state_file("roundtrip");
        let service = DeviceSyncStateService::with_clock(file, Box::new(|| 1_700_000_000_000));
        let recorded = service
            .record_device_sync_result("srv-1", "success")
            .await
            .expect("record");
        assert_eq!(
            recorded,
            json!({ "lastSyncAt": 1_700_000_000_000i64, "lastResult": "success" })
        );
        let states = service.get_device_sync_states().await.expect("get");
        assert_eq!(
            states,
            json!({ "srv-1": { "lastSyncAt": 1_700_000_000_000i64, "lastResult": "success" } })
        );
        // A second device is added without clobbering the first; the file carries a version.
        service
            .record_device_sync_result("srv-2", "partial")
            .await
            .expect("record 2");
        let states = service.get_device_sync_states().await.expect("get 2");
        assert_eq!(states["srv-1"]["lastResult"], json!("success"));
        assert_eq!(states["srv-2"]["lastResult"], json!("partial"));
        let raw = serde_json::from_str::<Value>(
            &std::fs::read_to_string(service.file_path.clone()).expect("read raw"),
        )
        .expect("parse raw");
        assert_eq!(raw["version"], json!(STATE_FILE_VERSION));
    }

    #[tokio::test]
    async fn record_rejects_invalid_result_with_a_typed_code() {
        let service = DeviceSyncStateService::new(temp_state_file("invalid"));
        let error = service
            .record_device_sync_result("srv-1", "catastrophic")
            .await
            .expect_err("invalid result must fail");
        assert_eq!(
            error.code.as_deref(),
            Some(&json!("invalid_device_sync_result"))
        );
        // Nothing was written.
        assert_eq!(service.get_device_sync_states().await.expect("get"), json!({}));
    }

    #[tokio::test]
    async fn corrupt_entries_are_dropped_and_normalized_on_next_write() {
        let file = temp_state_file("corrupt");
        // Seed a corrupt file: one valid entry, one with a bad result, one with a bad timestamp.
        std::fs::write(
            &file,
            serde_json::to_string_pretty(&json!({
                "version": 1,
                "devices": {
                    "good": { "lastSyncAt": 111, "lastResult": "success" },
                    "bad-result": { "lastSyncAt": 222, "lastResult": "nope" },
                    "bad-time": { "lastSyncAt": "not-a-number", "lastResult": "failed" }
                }
            }))
            .expect("serialize seed"),
        )
        .expect("write seed");
        let service = DeviceSyncStateService::new(file);
        // Read drops the two invalid entries.
        assert_eq!(
            service.get_device_sync_states().await.expect("get"),
            json!({ "good": { "lastSyncAt": 111, "lastResult": "success" } })
        );
        // A subsequent write keeps only normalized entries.
        service
            .record_device_sync_result("new", "failed")
            .await
            .expect("record");
        let states = service.get_device_sync_states().await.expect("get 2");
        assert_eq!(
            states,
            json!({
                "good": { "lastSyncAt": 111, "lastResult": "success" },
                "new": states["new"].clone()
            })
        );
        assert!(states.get("bad-result").is_none());
        assert!(states.get("bad-time").is_none());
    }
}
