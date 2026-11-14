//! Persisted `status.json` observation (`runtime/statusSnapshot.ts` parity).

use std::path::Path;

use crate::contracts::ServerStatus;
use crate::layout::{atomic_write_json, ServerLayout};
use serde_json::Value;

#[derive(Debug, Clone)]
pub enum StatusRead {
    Valid(ServerStatus),
    Missing,
    Invalid(String),
    Unreadable(String),
}

pub async fn read_status_detailed(layout: &ServerLayout) -> StatusRead {
    match tokio::fs::read_to_string(&layout.status_file).await {
        Ok(raw) => match serde_json::from_str::<ServerStatus>(&raw) {
            Ok(status) => StatusRead::Valid(status),
            Err(error) => StatusRead::Invalid(error.to_string()),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => StatusRead::Missing,
        Err(error) => StatusRead::Unreadable(error.to_string()),
    }
}

pub async fn read_status(layout: &ServerLayout) -> Option<ServerStatus> {
    match read_status_detailed(layout).await {
        StatusRead::Valid(status) => Some(status),
        _ => None,
    }
}

pub fn write_status(layout: &ServerLayout, status: &ServerStatus) -> std::io::Result<()> {
    let value = serde_json::to_value(status).map_err(std::io::Error::other)?;
    atomic_write_json(&layout.status_file, &value)
}

/// A `stopped` snapshot for a missing/unreadable status file.
pub fn stopped_status(version: &str, service_registered: bool) -> Value {
    serde_json::to_value(ServerStatus::stopped(
        version,
        service_registered,
        crate::layout::now_ms(),
    ))
    .unwrap_or_else(|_| Value::Null)
}

/// Guard against a status file that a different version wrote with fields this
/// binary does not know; it still parses because serde ignores extras.
pub fn status_path(layout: &ServerLayout) -> &Path {
    &layout.status_file
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::LifecycleState;
    use crate::layout::resolve_layout;

    #[tokio::test]
    async fn round_trips_a_status_snapshot() {
        let root = std::env::temp_dir().join(format!(
            "nc-cli-status-{}-{}",
            std::process::id(),
            crate::layout::random_hex(6)
        ));
        std::fs::create_dir_all(root.join("run")).expect("run dir");
        let layout = resolve_layout(Some(root.clone()));
        assert!(matches!(
            read_status_detailed(&layout).await,
            StatusRead::Missing
        ));
        let mut status = ServerStatus::stopped("3.14.0", true, 7);
        status.state = LifecycleState::Ready;
        status.pid = Some(42);
        status.port = Some(3030);
        status.host = Some("127.0.0.1".to_string());
        write_status(&layout, &status).expect("write");
        let read = match read_status_detailed(&layout).await {
            StatusRead::Valid(status) => status,
            other => panic!("unexpected: {other:?}"),
        };
        assert_eq!(read.state, LifecycleState::Ready);
        assert_eq!(read.pid, Some(42));
        assert_eq!(read.updated_at, 7);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn corrupt_status_is_reported_invalid_not_missing() {
        let root = std::env::temp_dir().join(format!(
            "nc-cli-status-bad-{}-{}",
            std::process::id(),
            crate::layout::random_hex(6)
        ));
        std::fs::create_dir_all(root.join("run")).expect("run dir");
        let layout = resolve_layout(Some(root.clone()));
        std::fs::write(&layout.status_file, "not json").expect("write");
        assert!(matches!(
            read_status_detailed(&layout).await,
            StatusRead::Invalid(_)
        ));
        let _ = std::fs::remove_dir_all(root);
    }
}
