//! Auto-updater integration for Tauri shell.
//!
//! Provides update checking, downloading, and installation with state events
//! matching the platform interface expectations.

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum UpdateState {
    #[serde(rename = "idle")]
    Idle { enabled: bool },
    #[serde(rename = "checking")]
    Checking { enabled: bool },
    #[serde(rename = "update-available")]
    UpdateAvailable {
        enabled: bool,
        version: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        channel: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        release_notes: Option<serde_json::Value>,
    },
    #[serde(rename = "download-progress")]
    DownloadProgress {
        enabled: bool,
        progress: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        transferred_bytes: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        total_bytes: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        version: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        channel: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        release_notes: Option<serde_json::Value>,
    },
    #[serde(rename = "update-downloaded")]
    UpdateDownloaded {
        enabled: bool,
        version: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        channel: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        release_notes: Option<serde_json::Value>,
    },
}

#[derive(Clone)]
pub struct UpdaterState {
    pub inner: Arc<Mutex<UpdateState>>,
}

impl Default for UpdaterState {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(UpdateState::Idle { enabled: true })),
        }
    }
}

const PENDING_NOTES_FILE: &str = "post-update-release-notes.json";

/// `IPlatformService.onPostUpdateReleaseNotes` payload
/// (`PostUpdateReleaseNotesPayload` in `packages/client/src/globals.d.ts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostUpdateReleaseNotesPayload {
    pub version: String,
    pub title: String,
    pub markdown: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_date: Option<String>,
}

fn pending_notes_path() -> std::path::PathBuf {
    nc_code_service_core::AppPaths::from_env()
        .app_config_dir()
        .join(PENDING_NOTES_FILE)
}

/// `deriveReleaseNotesTitle` (autoUpdater.ts:590): the first `# ` heading, else
/// `Release v<version>`.
pub fn derive_release_notes_title(markdown: &str, version: &str) -> String {
    markdown
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("# ") && line.len() > 2)
        .map(|line| line[2..].trim().to_string())
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| format!("Release v{version}"))
}

/// Build the post-update payload from the updater's release body. An empty body
/// produces `None` (nothing to show), matching the TS `normalizeReleaseNotesMarkdown`.
pub fn post_update_payload(
    version: &str,
    body: Option<&str>,
) -> Option<PostUpdateReleaseNotesPayload> {
    let markdown = body.map(str::trim).filter(|body| !body.is_empty())?;
    Some(PostUpdateReleaseNotesPayload {
        version: version.to_string(),
        title: derive_release_notes_title(markdown, version),
        markdown: markdown.to_string(),
        release_date: None,
    })
}

fn write_pending_notes(path: &std::path::Path, payload: &PostUpdateReleaseNotesPayload) {
    let Ok(content) = serde_json::to_vec_pretty(payload) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    if std::fs::write(&temp, content).is_ok() {
        let _ = std::fs::rename(&temp, path);
    }
}

/// Read the persisted pending payload. Returns `None` (and removes the file)
/// when it was written for a different version: stale notes are never shown.
fn take_pending_notes(
    path: &std::path::Path,
    running_version: &str,
) -> Option<PostUpdateReleaseNotesPayload> {
    let raw = std::fs::read(path).ok()?;
    let payload: PostUpdateReleaseNotesPayload = match serde_json::from_slice(&raw) {
        Ok(payload) => payload,
        Err(_) => {
            let _ = std::fs::remove_file(path);
            return None;
        }
    };
    if payload.version.trim() != running_version {
        let _ = std::fs::remove_file(path);
        return None;
    }
    Some(payload)
}

impl UpdaterState {
    pub fn get(&self) -> UpdateState {
        self.inner.lock().unwrap().clone()
    }

    pub fn set(&self, state: UpdateState) {
        *self.inner.lock().unwrap() = state;
    }
}

pub fn emit_update_state(app: &AppHandle, state: &UpdateState) {
    let _ = app.emit("zcode:update-state-changed", state);
}

#[tauri::command]
pub async fn get_update_state(app: AppHandle) -> Result<UpdateState, String> {
    let state = app.state::<UpdaterState>();
    Ok(state.get())
}

#[tauri::command]
pub async fn check_for_updates(app: AppHandle) -> Result<(), String> {
    let updater_state = app.state::<UpdaterState>();
    updater_state.set(UpdateState::Checking { enabled: true });
    emit_update_state(&app, &updater_state.get());

    #[cfg(desktop)]
    {
        use tauri_plugin_updater::UpdaterExt;
        if let Ok(updater) = app.updater() {
            match updater.check().await {
                Ok(Some(update)) => {
                    let state = UpdateState::UpdateAvailable {
                        enabled: true,
                        version: update.version.clone(),
                        channel: None,
                        release_notes: post_update_payload(&update.version, update.body.as_deref())
                            .and_then(|notes| serde_json::to_value(notes).ok()),
                    };
                    updater_state.set(state.clone());
                    emit_update_state(&app, &state);
                    let _ = app.emit(
                        "zcode:update-check-result",
                        serde_json::json!({
                            "kind": "available",
                            "version": update.version
                        }),
                    );
                    return Ok(());
                }
                Ok(None) => {
                    let state = UpdateState::Idle { enabled: true };
                    updater_state.set(state.clone());
                    emit_update_state(&app, &state);
                    let _ = app.emit(
                        "zcode:update-check-result",
                        serde_json::json!({
                            "kind": "up-to-date",
                            "currentVersion": env!("CARGO_PKG_VERSION")
                        }),
                    );
                    return Ok(());
                }
                Err(e) => {
                    let state = UpdateState::Idle { enabled: true };
                    updater_state.set(state.clone());
                    emit_update_state(&app, &state);
                    let _ = app.emit(
                        "zcode:update-check-result",
                        serde_json::json!({
                            "kind": "error",
                            "message": e.to_string()
                        }),
                    );
                    return Err(e.to_string());
                }
            }
        }
    }

    let state = UpdateState::Idle { enabled: true };
    updater_state.set(state.clone());
    emit_update_state(&app, &state);
    let _ = app.emit(
        "zcode:update-check-result",
        serde_json::json!({
            "kind": "up-to-date",
            "currentVersion": env!("CARGO_PKG_VERSION")
        }),
    );
    Ok(())
}

#[tauri::command]
pub async fn download_update(app: AppHandle) -> Result<(), String> {
    let updater_state = app.state::<UpdaterState>();

    #[cfg(desktop)]
    {
        use tauri_plugin_updater::UpdaterExt;
        if let Ok(updater) = app.updater() {
            if let Ok(Some(update)) = updater.check().await {
                let version = update.version.clone();
                let state = UpdateState::DownloadProgress {
                    enabled: true,
                    progress: "0%".to_string(),
                    transferred_bytes: Some(0),
                    total_bytes: None,
                    version: Some(version.clone()),
                    channel: None,
                    release_notes: post_update_payload(&version, update.body.as_deref())
                        .and_then(|notes| serde_json::to_value(notes).ok()),
                };
                updater_state.set(state.clone());
                emit_update_state(&app, &state);

                let pending_notes = post_update_payload(&version, update.body.as_deref());
                match update.download_and_install(|_, _| {}, || {}).await {
                    Ok(_) => {
                        if let Some(notes) = &pending_notes {
                            // Post-update notes are shown on the next launch (after the
                            // installed version is running), not before the restart.
                            write_pending_notes(&pending_notes_path(), notes);
                        }
                        let downloaded_state = UpdateState::UpdateDownloaded {
                            enabled: true,
                            version: version.clone(),
                            channel: None,
                            release_notes: pending_notes
                                .as_ref()
                                .and_then(|notes| serde_json::to_value(notes).ok()),
                        };
                        updater_state.set(downloaded_state.clone());
                        emit_update_state(&app, &downloaded_state);
                        // `IPlatformService.onUpdateReady(version: string)` â€” an empty
                        // object makes the renderer display "undefined".
                        let _ = app.emit("zcode:update-ready", version);
                        return Ok(());
                    }
                    Err(e) => {
                        let state = UpdateState::Idle { enabled: true };
                        updater_state.set(state.clone());
                        emit_update_state(&app, &state);
                        return Err(e.to_string());
                    }
                }
            }
        }
    }

    Err("No update available".to_string())
}

#[tauri::command]
pub async fn cancel_update_download(_app: AppHandle) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub async fn quit_and_install_update(app: AppHandle) -> Result<(), String> {
    // `download_and_install` stages the update; the renderer's explicit
    // `quitAndInstallUpdate` is the restart point.
    app.restart();
}

#[tauri::command]
pub async fn skip_update_version(_app: AppHandle, _version: String) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub async fn get_post_update_release_notes() -> Result<Option<PostUpdateReleaseNotesPayload>, String>
{
    Ok(take_pending_notes(
        &pending_notes_path(),
        env!("CARGO_PKG_VERSION"),
    ))
}

/// `IPlatformService.acknowledgePostUpdateReleaseNotes(version)`: only the
/// payload for that exact version is cleared.
#[tauri::command]
pub async fn acknowledge_post_update_release_notes(
    _app: AppHandle,
    version: String,
) -> Result<(), String> {
    let path = pending_notes_path();
    let matches = std::fs::read(&path)
        .ok()
        .and_then(|raw| serde_json::from_slice::<PostUpdateReleaseNotesPayload>(&raw).ok())
        .map(|payload| payload.version.trim() == version.trim())
        .unwrap_or(false);
    if matches {
        let _ = std::fs::remove_file(&path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_notes_payload_uses_the_first_heading() {
        let payload = post_update_payload("1.2.3", Some("# What's new\n\n- a")).expect("payload");
        assert_eq!(payload.version, "1.2.3");
        assert_eq!(payload.title, "What's new");
        assert_eq!(payload.markdown, "# What's new\n\n- a");
        assert!(post_update_payload("1.2.3", Some("   ")).is_none());
        assert!(post_update_payload("1.2.3", None).is_none());
        assert_eq!(
            derive_release_notes_title("- no heading", "1.2.3"),
            "Release v1.2.3"
        );
    }

    #[test]
    fn pending_notes_are_version_scoped() {
        let dir = std::env::temp_dir().join(format!(
            "zcode-post-update-notes-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join(PENDING_NOTES_FILE);
        let payload = post_update_payload("1.2.3", Some("# Notes")).expect("payload");

        write_pending_notes(&path, &payload);
        assert_eq!(take_pending_notes(&path, "1.2.2"), None);
        assert!(!path.exists(), "stale notes are removed");

        write_pending_notes(&path, &payload);
        assert_eq!(take_pending_notes(&path, "1.2.3"), Some(payload));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn updater_state_default_is_idle() {
        let state = UpdaterState::default();
        match state.get() {
            UpdateState::Idle { enabled } => assert!(enabled),
            _ => panic!("expected idle state"),
        }
    }

    #[test]
    fn updater_state_set_and_get() {
        let state = UpdaterState::default();
        state.set(UpdateState::Checking { enabled: true });
        match state.get() {
            UpdateState::Checking { enabled } => assert!(enabled),
            _ => panic!("expected checking state"),
        }
    }

    #[test]
    fn updater_state_can_set_update_available() {
        let state = UpdaterState::default();
        state.set(UpdateState::UpdateAvailable {
            enabled: true,
            version: "1.2.3".to_string(),
            channel: None,
            release_notes: None,
        });
        match state.get() {
            UpdateState::UpdateAvailable { version, .. } => assert_eq!(version, "1.2.3"),
            _ => panic!("expected update-available state"),
        }
    }
}
