//! Uninstall deletion (`runtime/{uninstallGuard,shutdownWait}.ts` parity).
//!
//! The CLI stops the server and unregisters the OS service first; this module
//! owns the allowlisted data-root deletion, the uninstalled marker and the
//! uninstall lock.

use std::path::Path;

use serde_json::json;

use crate::layout::{atomically_write_private, validate_install_ownership, ServerLayout};
use crate::lock::{DataRootLock, LockInspection};
use crate::status::{read_status_detailed, StatusRead};

const UNINSTALL_ENTRIES: [&str; 10] = [
    "releases",
    "run",
    "cache",
    "bin",
    "service",
    "current.json",
    "pending.json",
    "install.json",
    "uninstalled.json",
    "update-transaction.json",
];

pub fn describe_lock(inspection: &LockInspection) -> String {
    match inspection {
        LockInspection::Active { pid } => format!("active pid {pid}"),
        LockInspection::Stale { pid } => format!("stale pid {pid}"),
        LockInspection::Unreadable { error } => format!("lock file is unreadable ({error})"),
        LockInspection::Invalid => "lock state is invalid".to_string(),
        LockInspection::Missing => "lock state is missing".to_string(),
    }
}

/// Wait until the supervisor has stopped and released the lock (6 s budget).
pub async fn wait_for_server_stopped(
    layout: &ServerLayout,
    min_updated_at: u64,
    require_fresh_snapshot: bool,
) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(6);
    let lock = DataRootLock::new(layout.lock_file.clone());
    while tokio::time::Instant::now() < deadline {
        let persisted = read_status_detailed(layout).await;
        if matches!(
            persisted,
            StatusRead::Invalid(_) | StatusRead::Unreadable(_)
        ) {
            return Err("Cannot verify Server shutdown status".to_string());
        }
        let inspection = lock.inspect().await;
        if matches!(
            inspection,
            LockInspection::Invalid | LockInspection::Unreadable { .. }
        ) {
            return Err(format!(
                "Cannot verify Server shutdown ({})",
                describe_lock(&inspection)
            ));
        }
        let lock_released = matches!(
            inspection,
            LockInspection::Missing | LockInspection::Stale { .. }
        );
        let status = match &persisted {
            StatusRead::Valid(status) => Some(status),
            _ => None,
        };
        let stopped = status.is_some_and(|status| {
            matches!(
                status.state,
                crate::contracts::LifecycleState::Stopped
                    | crate::contracts::LifecycleState::Uninstalled
            )
        });
        let fresh = status.is_some_and(|status| status.updated_at > min_updated_at);
        if lock_released
            && ((stopped && (!require_fresh_snapshot || fresh))
                || (!require_fresh_snapshot && matches!(persisted, StatusRead::Missing)))
        {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    Err(format!(
        "Timed out waiting for Server shutdown ({})",
        layout.status_file.display()
    ))
}

pub fn validate_uninstall_target(server_root: &Path, target: &Path) -> Result<(), String> {
    let root = crate::layout::normalize_absolute(server_root);
    let candidate = crate::layout::normalize_absolute(target);
    let relative = candidate
        .strip_prefix(&root)
        .map_err(|_| format!("outside-server-root: {}", candidate.display()))?;
    if relative
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(format!("outside-server-root: {}", candidate.display()));
    }
    Ok(())
}

#[derive(Debug)]
pub struct UninstallOutcome {
    pub preserved_paths: Vec<String>,
}

/// Delete the allowlisted data-root contents, then write `uninstalled.json`.
///
/// Caller must have stopped the server and unregistered the OS service.
pub async fn uninstall(layout: &ServerLayout, version: &str) -> Result<UninstallOutcome, String> {
    let canonical_root = std::fs::canonicalize(&layout.server_root)
        .map_err(|error| format!("ZCode Server ownership root cannot be resolved: {error}"))?;
    validate_install_ownership(layout).map_err(|error| error.to_string())?;
    let lock = DataRootLock::new(layout.lock_file.clone());
    let inspection = lock.inspect().await;
    match inspection {
        LockInspection::Active { pid } => {
            return Err(format!(
                "Cannot uninstall while Server lock is held by pid {pid}"
            ))
        }
        LockInspection::Invalid | LockInspection::Unreadable { .. } => {
            return Err(format!(
                "Cannot acquire uninstall lock ({})",
                describe_lock(&inspection)
            ))
        }
        _ => {}
    }
    lock.acquire()
        .await
        .map_err(|error| format!("Cannot acquire uninstall lock: {error}"))?;
    let result = async {
        for entry in UNINSTALL_ENTRIES {
            let target = canonical_root.join(entry);
            validate_uninstall_target(&canonical_root, &target)?;
            if entry == "run" {
                remove_run_contents_except_lock(layout).await?;
            } else if target.is_dir() {
                tokio::fs::remove_dir_all(&target)
                    .await
                    .map_err(|error| format!("remove {}: {error}", target.display()))?;
            } else if target.exists() {
                tokio::fs::remove_file(&target)
                    .await
                    .map_err(|error| format!("remove {}: {error}", target.display()))?;
            }
        }
        let mut preserved_paths: Vec<String> = Vec::new();
        if let Ok(mut entries) = tokio::fs::read_dir(&canonical_root).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                let name = entry.file_name().to_string_lossy().to_string();
                if name != "run" {
                    preserved_paths.push(name);
                }
            }
        }
        preserved_paths.sort();
        let marker = json!({
            "uninstalled": true,
            "uninstalledAt": crate::layout::now_ms(),
            "version": version,
            "preservedPaths": preserved_paths,
        });
        atomically_write_private(
            &layout.uninstalled_file,
            format!(
                "{}\n",
                serde_json::to_string_pretty(&marker).unwrap_or_default()
            ),
        )
        .await
        .map_err(|error| format!("write uninstalled marker: {error}"))?;
        Ok::<Vec<String>, String>(preserved_paths)
    }
    .await;
    lock.release().await;
    match result {
        Ok(preserved_paths) => {
            let _ = tokio::fs::remove_dir_all(&layout.run_dir).await;
            Ok(UninstallOutcome { preserved_paths })
        }
        Err(error) => Err(error),
    }
}

async fn remove_run_contents_except_lock(layout: &ServerLayout) -> Result<(), String> {
    let mut entries = match tokio::fs::read_dir(&layout.run_dir).await {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        if entry.file_name().to_string_lossy() == "server.lock" {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            tokio::fs::remove_dir_all(&path)
                .await
                .map_err(|error| format!("remove {}: {error}", path.display()))?;
        } else {
            tokio::fs::remove_file(&path)
                .await
                .map_err(|error| format!("remove {}: {error}", path.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{ensure_install_ownership, random_hex, resolve_layout};

    fn layout(tag: &str) -> ServerLayout {
        let root = std::env::temp_dir().join(format!(
            "nc-cli-uninstall-{}-{tag}-{}",
            std::process::id(),
            random_hex(6)
        ));
        std::fs::create_dir_all(&root).expect("root");
        let layout = resolve_layout(Some(root));
        ensure_install_ownership(&layout).expect("ownership");
        layout
    }

    #[tokio::test]
    async fn uninstall_removes_allowlisted_paths_and_marks_the_root() {
        let layout = layout("ok");
        std::fs::create_dir_all(layout.releases_dir.join("1.0.0")).expect("release");
        std::fs::write(layout.current_file.clone(), "{}").expect("current");
        std::fs::create_dir_all(layout.server_root.join("user-file")).expect("user");
        let outcome = uninstall(&layout, "9.9.9").await.expect("uninstall");
        assert!(!layout.releases_dir.exists());
        assert!(!layout.current_file.exists());
        assert!(layout.server_root.join("user-file").is_dir());
        assert!(layout.uninstalled_file.is_file());
        assert!(outcome.preserved_paths.contains(&"user-file".to_string()));
        let marker: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&layout.uninstalled_file).expect("read"))
                .expect("json");
        assert_eq!(marker["uninstalled"], serde_json::json!(true));
        assert_eq!(marker["version"], serde_json::json!("9.9.9"));
        let _ = std::fs::remove_dir_all(&layout.server_root);
    }

    #[tokio::test]
    async fn active_lock_blocks_uninstall() {
        let layout = layout("locked");
        let lock = DataRootLock::new(layout.lock_file.clone());
        lock.acquire().await.expect("lock");
        let error = uninstall(&layout, "9.9.9").await.expect_err("must fail");
        assert!(error.contains("lock"), "{error}");
        lock.release().await;
        let _ = std::fs::remove_dir_all(&layout.server_root);
    }

    #[test]
    fn uninstall_target_must_stay_inside_the_root() {
        let root = std::env::temp_dir().join("nc-cli-uninstall-root");
        assert!(validate_uninstall_target(&root, &root.join("releases")).is_ok());
        assert!(validate_uninstall_target(&root, &root.join("..").join("escape")).is_err());
    }
}
