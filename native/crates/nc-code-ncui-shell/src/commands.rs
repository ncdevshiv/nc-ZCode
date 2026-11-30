//! The small native command surface this shell owns.
//!
//! Everything else the page needs is translated to NC-UI built-in commands in
//! `packages/web/src/main.tsx`. This module registers only commands that need
//! host state the page cannot obtain on its own.

use std::sync::{Arc, Mutex};

use ncui_core::error::validation;
use ncui_core::{CapabilitySet, Result as NcuiResult};
use ncui_native::dialog::{validate_options, DialogBackend, DialogKind, DialogOptions};
use ncui_native::RfdDialogs;
use ncui_runtime::{commands::CommandRegistration, Runtime};
use ncui_webview::SeamError;
use serde_json::{json, Value};

// ZCorp 组织状态的唯一 I/O 实现（Tauri shell 通过 #[path] 复用同一文件，避免两套 schema 漂移）。
#[path = "org_state.rs"]
mod org_state;

/// Every native command this crate registers. Kept as one list so the parity
/// test can detect an accidental rename without a running window.
pub const COMMANDS: &[&str] = &[
    "zcode.backend_origin",
    "app_version",
    "platform_info",
    "save_file",
    "system_locale",
    "get_device_id",
    "zcode.zcorp_get_state",
    "zcode.zcorp_save_state",
];

fn origin_handler(origin: String) -> impl Fn(Value) -> Result<Value, SeamError> {
    move |_| Ok(Value::String(origin.clone()))
}

fn version_handler() -> impl Fn(Value) -> Result<Value, SeamError> {
    |_| Ok(Value::String(env!("CARGO_PKG_VERSION").to_owned()))
}

fn platform_handler() -> impl Fn(Value) -> Result<Value, SeamError> {
    |_| {
        Ok(json!({
            "platform": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "version": env!("CARGO_PKG_VERSION"),
            "runtime": "ncui",
        }))
    }
}

fn locale_handler() -> impl Fn(Value) -> Result<Value, SeamError> {
    |_| {
        let locale = std::env::var("ZCODE_LOCALE")
            .ok()
            .or_else(sys_locale::get_locale)
            .unwrap_or_else(|| "en".to_owned());
        Ok(Value::String(locale))
    }
}

fn device_id_handler(device_id: String) -> impl Fn(Value) -> Result<Value, SeamError> {
    move |_| Ok(Value::String(device_id.clone()))
}

/// NC-UI bridge wraps the page arguments under `payload`. Accept the bare
/// object too so the contract is unambiguous for both call shapes.
fn command_payload(payload: &Value) -> &Value {
    payload.get("payload").unwrap_or(payload)
}

fn workspace_path_from(payload: &Value) -> Option<&str> {
    command_payload(payload)
        .get("workspacePath")
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
}

/// Read the workspace's real `.nc-tools/org` state. Missing state or an IO
/// failure is an honest `{available: false, error}` result, never an empty
/// settings object that would look healthy in the UI.
fn zcorp_get_state_handler() -> impl Fn(Value) -> Result<Value, SeamError> {
    move |payload| {
        let workspace = workspace_path_from(&payload).ok_or_else(|| {
            SeamError::new("invalid_params", "`workspacePath` must be a non-empty string")
        })?;
        Ok(match org_state::read_state(std::path::Path::new(workspace)) {
            Ok(state) => state,
            Err(error) => json!({ "available": false, "error": error }),
        })
    }
}

/// Save through the same owner logic as the Tauri shell, with a `.bak` backup
/// and an atomic replace. A failure to save must surface as `available: false`
/// so the UI keeps its honest `saveFailed` state.
fn zcorp_save_state_handler() -> impl Fn(Value) -> Result<Value, SeamError> {
    move |payload| {
        let request = command_payload(&payload);
        let workspace = request
            .get("workspacePath")
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty())
            .ok_or_else(|| {
                SeamError::new("invalid_params", "`workspacePath` must be a non-empty string")
            })?;
        let settings = request.get("settings").ok_or_else(|| {
            SeamError::new("invalid_params", "`settings` must be a JSON object")
        })?;
        Ok(
            match org_state::save_state(std::path::Path::new(workspace), settings) {
                Ok(state) => state,
                Err(error) => json!({ "available": false, "error": error }),
            },
        )
    }
}

/// The most bytes one `save_file` call may write, bounded so a caller cannot
/// hand the host an unbounded buffer behind one dialog click.
const MAX_SAVE_BYTES: usize = 64 * 1024 * 1024;
/// The longest `suggestedName` accepted; the dialog option bounds it the same way.
const MAX_SUGGESTED_NAME_BYTES: usize = 256;

/// Opens the platform's save dialog and writes the supplied bytes to the path
/// the person chose.
///
/// NC-UI's `dialog.save_file` returns the path; the write is ZCode's contract
/// (the Tauri shell's `save_file` wrote the bytes), so the shell owns the write
/// here. The path the person chose is the authority: nothing else constrains
/// where it lands. A cancel is a result, not an error.
fn save_file_handler(
    backend: Arc<dyn DialogBackend>,
) -> impl Fn(Value) -> Result<Value, SeamError> {
    move |payload| {
        let request = payload
            .get("payload")
            .ok_or_else(|| SeamError::new("invalid_params", "`payload` must be an object"))?;
        let suggested = request
            .get("suggestedName")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if suggested.len() > MAX_SUGGESTED_NAME_BYTES {
            return Err(SeamError::new(
                "invalid_params",
                "`suggestedName` must be at most 256 bytes",
            ));
        }
        let bytes = request
            .get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| SeamError::new("invalid_params", "`data` must be an array of bytes"))?;
        if bytes.len() > MAX_SAVE_BYTES {
            return Err(SeamError::new(
                "invalid_params",
                "`data` exceeds the 64 MiB limit",
            ));
        }
        let mut buffer = Vec::with_capacity(bytes.len());
        for byte in bytes {
            let value = byte.as_u64().ok_or_else(|| {
                SeamError::new("invalid_params", "`data` must be an array of bytes")
            })?;
            if value > 255 {
                return Err(SeamError::new(
                    "invalid_params",
                    "a `data` byte must be between 0 and 255",
                ));
            }
            buffer.push(value as u8);
        }
        let options = DialogOptions {
            title: Some("Save file".to_owned()),
            default_path: if suggested.is_empty() {
                None
            } else {
                Some(suggested)
            },
            filters: None,
        };
        validate_options(DialogKind::SaveFile, &options)
            .map_err(|error| SeamError::new(error.code(), error.to_string()))?;
        match backend.show(DialogKind::SaveFile, &options) {
            Ok(outcome) => {
                let path = outcome.paths.first().ok_or_else(|| {
                    SeamError::new("dialog_failed", "the dialog returned no path")
                })?;
                std::fs::write(path, &buffer).map_err(|error| {
                    SeamError::new("write_failed", format!("cannot write {path}: {error}"))
                })?;
                Ok(json!({ "success": true, "path": path }))
            }
            Err(error) if error.is_cancelled() => Ok(json!({ "success": true, "canceled": true })),
            Err(error) => Err(SeamError::new(error.code(), error.to_string())),
        }
    }
}

/// Register every command before the window opens.
pub fn register(
    runtime: &Runtime,
    origin: &str,
    device_id: &str,
    registrations: &Arc<Mutex<Vec<CommandRegistration>>>,
) -> NcuiResult<()> {
    let mut keep = registrations
        .lock()
        .map_err(|_| validation("command_registrations", "registration mutex poisoned"))?;

    keep.push(
        runtime
            .register_page_command(
                "zcode.backend_origin",
                CapabilitySet::empty(),
                "The loopback origin of the embedded ZCode backend",
                origin_handler(origin.to_owned()),
            )
            .map_err(|error| validation("zcode.backend_origin", error.to_string()))?,
    );
    keep.push(
        runtime
            .register_page_command(
                "app_version",
                CapabilitySet::empty(),
                "The desktop shell version",
                version_handler(),
            )
            .map_err(|error| validation("app_version", error.to_string()))?,
    );
    keep.push(
        runtime
            .register_page_command(
                "platform_info",
                CapabilitySet::empty(),
                "Platform, architecture and runtime identity",
                platform_handler(),
            )
            .map_err(|error| validation("platform_info", error.to_string()))?,
    );
    keep.push(
        runtime
            .register_page_command(
                "system_locale",
                CapabilitySet::empty(),
                "The machine locale as a BCP-47 tag",
                locale_handler(),
            )
            .map_err(|error| validation("system_locale", error.to_string()))?,
    );
    keep.push(
        runtime
            .register_page_command(
                "get_device_id",
                CapabilitySet::empty(),
                "A stable per-installation device identifier",
                device_id_handler(device_id.to_owned()),
            )
            .map_err(|error| validation("get_device_id", error.to_string()))?,
    );
    keep.push(
        runtime
            .register_page_command(
                "zcode.zcorp_get_state",
                CapabilitySet::empty(),
                "Read the workspace's real ZCorp org state (.nc-tools/org)",
                zcorp_get_state_handler(),
            )
            .map_err(|error| validation("zcode.zcorp_get_state", error.to_string()))?,
    );
    keep.push(
        runtime
            .register_page_command(
                "zcode.zcorp_save_state",
                CapabilitySet::empty(),
                "Save ZCorp org settings to the workspace with a .bak backup",
                zcorp_save_state_handler(),
            )
            .map_err(|error| validation("zcode.zcorp_save_state", error.to_string()))?,
    );
    let dialogs: Arc<dyn DialogBackend> = Arc::new(RfdDialogs::new());
    keep.push(
        runtime
            .register_page_command(
                "save_file",
                CapabilitySet::empty(),
                "Show the platform save dialog and write the supplied bytes to the path the person chose",
                save_file_handler(dialogs),
            )
            .map_err(|error| validation("save_file", error.to_string()))?,
    );
    debug_assert_eq!(keep.len(), COMMANDS.len());
    Ok(())
}

/// A stable identifier persisted beside the generated application directory.
pub fn device_id(app_dir: &std::path::Path) -> Result<String, String> {
    let path = app_dir.join("device-id.txt");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_owned());
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    std::fs::write(&path, &id).map_err(|error| {
        format!(
            "cannot persist the device id at {}: {error}",
            path.display()
        )
    })?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncui_native::dialog::{DialogError, DialogOutcome};

    #[test]
    fn command_names_are_unique_and_expected() {
        let mut unique = std::collections::BTreeSet::new();
        for name in COMMANDS {
            assert!(unique.insert(*name), "duplicate command name: {name}");
        }
        assert!(unique.contains("zcode.backend_origin"));
        assert!(unique.contains("get_device_id"));
        assert!(unique.contains("save_file"));
        assert!(unique.contains("zcode.zcorp_get_state"));
        assert!(unique.contains("zcode.zcorp_save_state"));
        assert_eq!(unique.len(), 8);
    }

    #[test]
    fn handlers_return_their_own_facts() {
        let origin = origin_handler("http://127.0.0.1:43117/".to_owned());
        assert_eq!(
            origin(Value::Null).expect("origin result"),
            Value::String("http://127.0.0.1:43117/".to_owned())
        );
        let version = version_handler();
        assert_eq!(
            version(Value::Null).expect("version result"),
            Value::String(env!("CARGO_PKG_VERSION").to_owned())
        );
        let platform = platform_handler()(Value::Null).expect("platform result");
        assert_eq!(platform["runtime"], "ncui");
    }

    #[test]
    fn device_id_is_stable_across_reads() {
        let root = std::env::temp_dir().join(format!("zcode-ncui-device-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create temp dir");
        let first = device_id(&root).expect("first id");
        let second = device_id(&root).expect("second id");
        assert_eq!(first, second);
        assert!(!first.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A dialog backend that answers from a canned outcome and records what it
    /// was asked, so the save path is tested without a display.
    #[derive(Debug)]
    struct AnsweringDialogs {
        outcome: Result<DialogOutcome, DialogError>,
        shown: std::sync::atomic::AtomicUsize,
        last_default_path: std::sync::Mutex<Option<String>>,
    }

    impl AnsweringDialogs {
        fn new(outcome: Result<DialogOutcome, DialogError>) -> Self {
            Self {
                outcome,
                shown: std::sync::atomic::AtomicUsize::new(0),
                last_default_path: std::sync::Mutex::new(None),
            }
        }
    }

    impl DialogBackend for AnsweringDialogs {
        fn show(
            &self,
            _kind: DialogKind,
            options: &DialogOptions,
        ) -> Result<DialogOutcome, DialogError> {
            self.shown.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            *self.last_default_path.lock().expect("dialog options lock") =
                options.default_path.clone();
            self.outcome.clone()
        }
    }

    #[test]
    fn save_file_writes_the_bytes_the_page_sent_to_the_chosen_path() {
        let root = std::env::temp_dir().join(format!("zcode-ncui-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create temp dir");
        let path = root.join("hi.txt");
        let dialogs = Arc::new(AnsweringDialogs::new(Ok(DialogOutcome {
            paths: vec![path.to_string_lossy().to_string()],
        })));
        let result = save_file_handler(dialogs)(json!({
            "payload": { "data": [72, 105], "suggestedName": "hi.txt" }
        }))
        .expect("save succeeds");
        assert_eq!(result["success"], Value::Bool(true));
        assert_eq!(
            result["path"],
            Value::String(path.to_string_lossy().to_string())
        );
        assert_eq!(std::fs::read(&path).expect("file written"), vec![72u8, 105]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn save_file_passes_the_suggested_name_to_the_platform_dialog() {
        let root =
            std::env::temp_dir().join(format!("zcode-ncui-save-name-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create temp dir");
        let path = root.join("z.txt");
        let dialogs = Arc::new(AnsweringDialogs::new(Ok(DialogOutcome {
            paths: vec![path.to_string_lossy().to_string()],
        })));
        let backend = Arc::clone(&dialogs) as Arc<dyn DialogBackend>;
        let _ = save_file_handler(backend)(json!({
            "payload": { "data": [1], "suggestedName": "note.md" }
        }))
        .expect("save succeeds");
        assert_eq!(
            *dialogs.last_default_path.lock().expect("options lock"),
            Some("note.md".to_owned())
        );
        assert_eq!(std::fs::read(&path).expect("file written"), vec![1u8]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn save_file_treats_a_cancelled_dialog_as_a_cancellation_not_an_error() {
        let dialogs = Arc::new(AnsweringDialogs::new(Err(DialogError::Cancelled)));
        let result = save_file_handler(dialogs)(json!({
            "payload": { "data": [1], "suggestedName": "x.txt" }
        }))
        .expect("cancel is a result, not a refusal");
        assert_eq!(result["canceled"], Value::Bool(true));
        assert_eq!(result["success"], Value::Bool(true));
    }

    #[test]
    fn save_file_reports_a_backend_failure_under_its_own_code() {
        let dialogs = Arc::new(AnsweringDialogs::new(Err(DialogError::Failed {
            reason: "the platform refused".to_owned(),
        })));
        let error = save_file_handler(dialogs)(json!({
            "payload": { "data": [1], "suggestedName": "x.txt" }
        }))
        .expect_err("backend failure is reported");
        assert_eq!(error.code, "dialog_failed");
    }

    #[test]
    fn save_file_refuses_a_malformed_request_before_asking_the_person() {
        let dialogs = Arc::new(AnsweringDialogs::new(Ok(DialogOutcome { paths: vec![] })));
        for payload in [
            json!({}),
            json!({ "payload": { "suggestedName": "x.txt" } }),
            json!({ "payload": { "data": [256], "suggestedName": "x.txt" } }),
            json!({ "payload": { "data": "not-an-array", "suggestedName": "x.txt" } }),
            json!({ "payload": { "data": [1], "suggestedName": "x".repeat(300) } }),
        ] {
            let backend = Arc::clone(&dialogs) as Arc<dyn DialogBackend>;
            let error = save_file_handler(backend)(payload.clone())
                .expect_err("malformed request is refused");
            assert_eq!(error.code, "invalid_params", "payload: {payload}");
        }
        assert_eq!(
            dialogs.shown.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "no dialog for a malformed request"
        );
    }

    fn zcorp_workspace(tag: &str, with_org: bool) -> std::path::PathBuf {
        let root =
            std::env::temp_dir().join(format!("zcode-ncui-zcorp-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        if with_org {
            std::fs::create_dir_all(root.join(".nc-tools").join("org")).expect("create org dir");
        } else {
            std::fs::create_dir_all(&root).expect("create temp dir");
        }
        root
    }

    #[test]
    fn zcorp_get_state_reads_real_org_state_with_an_array_of_claims() {
        let root = zcorp_workspace("get", true);
        let org = root.join(".nc-tools").join("org");
        std::fs::write(
            org.join("org-settings.json"),
            json!({
                "timing": { "knockWindowSec": 77 },
                "guardrails": { "reportOnly": true },
            })
            .to_string(),
        )
        .expect("write real settings");
        std::fs::write(
            org.join("board.jsonl"),
            [
                json!({
                    "type": "claim", "taskId": "task-1", "owner": "agent-2",
                    "department": "eng-core", "claimedPaths": ["src/a/**"],
                    "status": "running", "at": "2026-11-22T00:00:00Z",
                }),
                json!({ "type": "progress", "taskId": "task-1", "progress": 55 }),
                json!({ "type": "agreement", "taskId": "task-1", "mode": "parallel" }),
                json!({ "type": "knock", "from": "agent-3", "to": "agent-2" }),
            ]
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
        )
        .expect("write real board events");

        let result = zcorp_get_state_handler()(json!({
            "payload": { "workspacePath": root.to_string_lossy().into_owned() }
        }))
        .expect("state is an honest result");
        assert_eq!(result["available"], Value::Bool(true));
        assert_eq!(result["settings"]["timing"]["knockWindowSec"], json!(77));
        assert_eq!(result["settings"]["timing"]["heartbeatSec"], json!(60)); // DEFAULT_SETTINGS merged
        assert_eq!(result["settings"]["guardrails"]["reportOnly"], Value::Bool(true));
        let claims = result["board"]["claims"]
            .as_array()
            .expect("board.claims must be an array, never a keyed object");
        assert_eq!(claims.len(), 1);
        assert_eq!(claims[0]["taskId"], json!("task-1"));
        assert_eq!(claims[0]["progress"], json!(55));
        assert_eq!(result["board"]["agreements"].as_array().expect("agreements").len(), 1);
        assert_eq!(result["board"]["knocks"].as_array().expect("knocks").len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn zcorp_save_state_writes_real_settings_with_a_bak_backup() {
        let root = zcorp_workspace("save", true);
        let org = root.join(".nc-tools").join("org");
        let path = org.join("org-settings.json");
        std::fs::write(
            &path,
            json!({ "general": { "defaultModel": "first" } }).to_string(),
        )
        .expect("write original settings");
        let next = json!({ "general": { "defaultModel": "second" } });

        let result = zcorp_save_state_handler()(json!({
            "payload": {
                "workspacePath": root.to_string_lossy().into_owned(),
                "settings": next.clone(),
            }
        }))
        .expect("save is an honest result");
        assert_eq!(result["available"], Value::Bool(true));
        let written: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("read saved file"))
                .expect("parse saved file");
        assert_eq!(written["general"]["defaultModel"], json!("second"));
        let backup: Value = serde_json::from_str(
            &std::fs::read_to_string(org.join("org-settings.json.bak")).expect("read .bak"),
        )
        .expect("parse .bak");
        assert_eq!(backup["general"]["defaultModel"], json!("first"));
        assert!(result["board"]["claims"].as_array().is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn zcorp_commands_fail_closed_for_a_workspace_without_org_state() {
        let root = zcorp_workspace("missing", false);
        let payload = json!({ "payload": { "workspacePath": root.to_string_lossy().into_owned() } });
        let read = zcorp_get_state_handler()(payload.clone()).expect("honest read result");
        assert_eq!(read["available"], Value::Bool(false));
        assert!(read["error"]
            .as_str()
            .is_some_and(|error| error.contains("no ZCorp org state")));
        assert!(read.get("settings").is_none());
        let write = zcorp_save_state_handler()(json!({
            "payload": {
                "workspacePath": root.to_string_lossy().into_owned(),
                "settings": { "general": { "defaultModel": "x" } },
            }
        }))
        .expect("honest write result");
        assert_eq!(write["available"], Value::Bool(false));
        assert!(write["error"].as_str().is_some());
        let _ = std::fs::remove_dir_all(&root);
    }
}
