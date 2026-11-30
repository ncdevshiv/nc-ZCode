//! ZCorp org state I/O, shared by the NC-UI shell and the Tauri shell.
//!
//! This module is the single source of truth for the on-disk schema and the
//! `ZcorpStateResult` shape. `nc-code-shell/src/main.rs` includes this same file
//! via `#[path = ...]`, so the two native command surfaces cannot drift apart.
//!
//! The schema mirrors `scripts/corp/lib/org.mjs` exactly:
//! - `<workspace>/.nc-tools/org/org-settings.json` (DEFAULT_SETTINGS deep merge)
//! - `<workspace>/.nc-tools/org/board.jsonl` (append-only events, reduced here)
//! - `org-settings.json.bak` backup before an atomic replacement

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// Mirror of `DEFAULT_SETTINGS` in `scripts/corp/lib/org.mjs:10-16`.
const DEFAULT_SETTINGS: &str = r#"{
  "general": { "defaultModel": "", "autonomy": "full", "discoveryScope": "workspace" },
  "timing": { "heartbeatSec": 60, "watcherSec": 60, "knockWindowSec": 120, "leadWindowSec": 180, "leaseTtlSec": 300 },
  "employment": { "defaultType": "rental", "warnQuotaPct": 80 },
  "guardrails": { "maxActiveAgents": 0, "dailyBudget": 0, "reportOnly": false },
  "memory": { "pruningEnabled": true, "retentionDays": 90 }
}"#;

const SETTINGS_FILE: &str = "org-settings.json";
const BOARD_FILE: &str = "board.jsonl";

/// Mirror of `orgDir()` in `scripts/corp/lib/org.mjs:43-45`.
pub fn org_dir(workspace: &Path) -> PathBuf {
    workspace.join(".nc-tools").join("org")
}

/// Mirror of `deepMerge()` in `scripts/corp/lib/org.mjs:86-92`: only plain
/// objects merge recursively; arrays and scalars replace the default.
fn deep_merge(base: &mut Value, over: &Value) {
    let Some(base_map) = base.as_object_mut() else {
        return;
    };
    let Some(over_map) = over.as_object() else {
        return;
    };
    for (key, value) in over_map {
        if let Some(slot) = base_map.get_mut(key) {
            if slot.is_object() && value.is_object() {
                deep_merge(slot, value);
                continue;
            }
        }
        base_map.insert(key.clone(), value.clone());
    }
}

fn empty_board() -> Value {
    json!({ "claims": [], "agreements": [], "escalations": [], "knocks": [] })
}

fn claim_task_id(event: &Value) -> Option<String> {
    event
        .get("taskId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}

fn update_claim(claims: &mut Map<String, Value>, task_id: &str, mutate: impl FnOnce(&mut Value)) {
    if let Some(claim) = claims.get_mut(task_id) {
        mutate(claim);
    }
}

/// Mirror of `projectBoard()` in `scripts/corp/lib/org.mjs:119-152`.
///
/// The org board is append-only JSONL and the JS side keeps claims in a `Map`.
/// `Object.values(...)` is applied here, in the native producer, so every
/// consumer receives `board.claims` as an array (the `ZcorpStateResult`
/// invariant). Corrupt/unknown lines are skipped, matching JS's default arm.
fn read_board(dir: &Path) -> Value {
    let path = dir.join(BOARD_FILE);
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        // A freshly created org may not have the board file yet; that is an
        // empty board, not a failure of the authoritative settings store.
        Err(_) => return empty_board(),
    };

    let mut claims: Map<String, Value> = Map::new();
    let mut agreements: Vec<Value> = Vec::new();
    let mut escalations: Vec<Value> = Vec::new();
    let mut knocks: Vec<Value> = Vec::new();

    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let event_type = event.get("type").and_then(Value::as_str).unwrap_or_default();
        match event_type {
            "claim" => {
                let Some(task_id) = claim_task_id(&event) else {
                    continue;
                };
                let mut claim = claims
                    .remove(&task_id)
                    .unwrap_or_else(|| Value::Object(Map::new()));
                if let (Some(claim_map), Some(event_map)) =
                    (claim.as_object_mut(), event.as_object())
                {
                    for (key, value) in event_map {
                        claim_map.insert(key.clone(), value.clone());
                    }
                }
                let status = event
                    .get("status")
                    .and_then(Value::as_str)
                    .or_else(|| claim.get("status").and_then(Value::as_str))
                    .unwrap_or("claimed")
                    .to_owned();
                claim["status"] = Value::String(status);
                claims.insert(task_id, claim);
            }
            "progress" => {
                if let Some(task_id) = claim_task_id(&event) {
                    update_claim(&mut claims, &task_id, |claim| {
                        if let Some(progress) = event.get("progress") {
                            claim["progress"] = progress.clone();
                        }
                        if let Some(note) = event.get("note") {
                            claim["note"] = note.clone();
                        }
                    });
                }
            }
            "heartbeat" => {
                if let Some(task_id) = claim_task_id(&event) {
                    update_claim(&mut claims, &task_id, |claim| {
                        if let Some(at) = event.get("at") {
                            claim["lastHeartbeat"] = at.clone();
                        }
                        if let Some(lease) = event.get("leaseUntil") {
                            claim["leaseUntil"] = lease.clone();
                        }
                    });
                }
            }
            "close" => {
                if let Some(task_id) = claim_task_id(&event) {
                    update_claim(&mut claims, &task_id, |claim| {
                        claim["status"] = Value::String("closed".to_owned());
                        if let Some(outcome) = event.get("outcome") {
                            claim["outcome"] = outcome.clone();
                        }
                        if let Some(at) = event.get("at") {
                            claim["closedAt"] = at.clone();
                        }
                    });
                }
            }
            "agreement" => agreements.push(event),
            "escalation" => escalations.push(event),
            "knock" => knocks.push(event),
            // "watch", "corrupt" and unknown types have no home in the result
            // shape; JS's reducer ignores them for these four buckets too.
            _ => {}
        }
    }

    // Object.values(board.claims): never hand the UI a keyed object here.
    let claim_values: Vec<Value> = claims.into_iter().map(|(_, value)| value).collect();
    json!({
        "claims": claim_values,
        "agreements": agreements,
        "escalations": escalations,
        "knocks": knocks,
    })
}

/// Read the real workspace org state. `Err` is an honest "unavailable" answer
/// (no state or IO failure), never an invitation to fabricate empty settings.
pub fn read_state(workspace: &Path) -> Result<Value, String> {
    let dir = org_dir(workspace);
    let settings_path = dir.join(SETTINGS_FILE);
    if !dir.is_dir() || !settings_path.is_file() {
        return Err(format!(
            "workspace has no ZCorp org state at {}",
            settings_path.display()
        ));
    }
    let raw = std::fs::read_to_string(&settings_path)
        .map_err(|error| format!("cannot read {}: {error}", settings_path.display()))?;
    let parsed = if raw.trim().is_empty() {
        Value::Object(Map::new())
    } else {
        serde_json::from_str::<Value>(&raw)
            .map_err(|error| format!("invalid {}: {error}", settings_path.display()))?
    };
    if !parsed.is_object() {
        return Err(format!("{} must contain a JSON object", settings_path.display()));
    }
    let mut settings: Value = serde_json::from_str(DEFAULT_SETTINGS)
        .expect("DEFAULT_SETTINGS is a valid JSON constant");
    deep_merge(&mut settings, &parsed);

    Ok(json!({
        "available": true,
        "workspacePath": workspace.to_string_lossy().into_owned(),
        "settings": settings,
        "board": read_board(&dir),
    }))
}

/// Write settings through the single native path. Matches `saveSettings()` in
/// `scripts/corp/lib/org.mjs:75-84`: keep a `.bak` of the previous content,
/// then replace the main file atomically (temp file + rename on the same dir).
pub fn save_state(workspace: &Path, settings: &Value) -> Result<Value, String> {
    let dir = org_dir(workspace);
    let path = dir.join(SETTINGS_FILE);
    if !dir.is_dir() || !path.is_file() {
        return Err(format!(
            "workspace has no ZCorp org state at {}",
            path.display()
        ));
    }
    if !settings.is_object() {
        return Err("settings must be a JSON object".to_owned());
    }
    let previous = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let rendered = serde_json::to_string_pretty(settings)
        .map_err(|error| format!("cannot serialise settings: {error}"))?;

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temp = dir.join(format!(
        "{SETTINGS_FILE}.tmp-{}-{nanos}",
        std::process::id()
    ));
    let backup = dir.join(format!("{SETTINGS_FILE}.bak"));

    if let Err(error) = std::fs::write(&temp, rendered) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("cannot write {}: {error}", temp.display()));
    }
    if let Err(error) = std::fs::write(&backup, previous) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("cannot back up {}: {error}", backup.display()));
    }
    if let Err(error) = std::fs::rename(&temp, &path) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("cannot replace {}: {error}", path.display()));
    }

    // Re-read through the same producer so the returned result has exactly the
    // shape the UI already consumes (settings + board.claims as an array).
    read_state(workspace)
}
