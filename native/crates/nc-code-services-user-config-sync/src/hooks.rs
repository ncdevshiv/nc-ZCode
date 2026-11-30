//! Hooks category — port of the reference `hookDataSync.ts`.
//!
//! Hooks live in the user-level `config.json` under a `hooks` key:
//! `hooks.events[<EventName>]` is an array of matcher groups, each `{ matcher?, hooks: [definition] }`.
//! A definition is a `process` or `command` object with passthrough (unknown) fields preserved.
//!
//! Sync semantics mirrored from the reference:
//! - **key** = sha256 of `[event, matcher ?? null, type, command, variant ?? null]` where variant
//!   is `args` (process) or `shell` (command). Changing the command yields a new key.
//! - **contentHash** = sha256 of the stable (key-sorted) JSON of the definition minus `enabled`.
//! - **import** merges selected definitions into the target `hooks`: `createOnly` appends to the
//!   group with the same matcher (or creates one) and flags a `conflict` if the key already exists;
//!   `overwrite` replaces in place only when `expectedTargetHash` matches, preserving the target's
//!   `enabled`. Other hooks/groups/fields are untouched. Root `enabled` is only turned on, never off.

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::base64_encode;

/// Fixed, canonical event order used both for enumeration and for validation.
pub const WORKSPACE_HOOK_EVENT_NAMES: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "PostToolUseFailure",
    "Stop",
];

pub fn is_valid_event(event: &str) -> bool {
    WORKSPACE_HOOK_EVENT_NAMES.contains(&event)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Stable JSON serialization: object keys sorted recursively so hashes are order-independent
/// (mirrors the reference `stableStringify`).
pub fn stable_json(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let inner: Vec<String> = keys
                .iter()
                .map(|key| {
                    format!(
                        "{}:{}",
                        serde_json::to_string(key).unwrap_or_default(),
                        stable_json(&map[*key])
                    )
                })
                .collect();
            format!("{{{}}}", inner.join(","))
        }
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(stable_json).collect();
            format!("[{}]", inner.join(","))
        }
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

/// A definition is a JSON object; we read the fields the key/hash need and preserve the rest.
type Definition = Map<String, Value>;

fn definition_type(definition: &Definition) -> String {
    definition
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn definition_command(definition: &Definition) -> String {
    definition
        .get("command")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The keying variant: `args` for process hooks, `shell` for command hooks (null otherwise).
fn key_variant(definition: &Definition) -> Value {
    match definition.get("type").and_then(Value::as_str) {
        Some("process") => definition.get("args").cloned().unwrap_or(Value::Null),
        Some("command") => definition.get("shell").cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

/// Sync key: sha256 of `[event, matcher ?? null, type, command, variant ?? null]`.
pub fn to_hook_key(event: &str, matcher: Option<&str>, definition: &Definition) -> String {
    let matcher_value = match matcher {
        Some(matcher) => Value::String(matcher.to_string()),
        None => Value::Null,
    };
    let array = json!([
        event,
        matcher_value,
        definition_type(definition),
        definition_command(definition),
        key_variant(definition),
    ]);
    sha256_hex(array.to_string().as_bytes())
}

/// Content hash: stable JSON of the definition with `enabled` removed.
pub fn hash_hook_definition(definition: &Definition) -> String {
    let mut comparable = definition.clone();
    comparable.remove("enabled");
    sha256_hex(stable_json(&Value::Object(comparable)).as_bytes())
}

/// Inline description: full command; process args appended (quoted when they contain whitespace
/// or quotes).
pub fn describe_command(definition: &Definition) -> String {
    let command = definition_command(definition);
    if definition_type(definition) != "process" {
        return command;
    }
    let Some(args) = definition.get("args").and_then(Value::as_array) else {
        return command;
    };
    if args.is_empty() {
        return command;
    }
    let mut parts = vec![command];
    for arg in args {
        let Some(arg_str) = arg.as_str() else {
            parts.push(arg.to_string());
            continue;
        };
        if arg_str.is_empty() || arg_str.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'')
        {
            parts.push(serde_json::to_string(arg_str).unwrap_or_default());
        } else {
            parts.push(arg_str.to_string());
        }
    }
    parts.join(" ")
}

// ---------------------------------------------------------------------------
// Parsing + entry expansion
// ---------------------------------------------------------------------------

/// Parse the `hooks` object. Missing ⇒ empty; a structurally invalid `hooks` is an error (never
/// silently treated as empty — reads and writes must not corrupt config).
pub fn parse_raw_hooks(value: Option<&Value>) -> Result<Map<String, Value>, String> {
    let Some(value) = value else {
        return Ok(Map::new());
    };
    if !value.is_object() {
        return Err("hooks are invalid: expected an object".to_string());
    }
    let map = value.as_object().expect("checked object").clone();
    if let Some(events) = map.get("events") {
        let Some(events_obj) = events.as_object() else {
            return Err("hooks are invalid: events must be an object".to_string());
        };
        for (event, groups) in events_obj {
            if !is_valid_event(event) {
                return Err(format!("hooks are invalid: unknown event {event}"));
            }
            let Some(groups_arr) = groups.as_array() else {
                return Err(format!("hooks are invalid: {event} groups must be an array"));
            };
            for group in groups_arr {
                let Some(group_obj) = group.as_object() else {
                    return Err(format!("hooks are invalid: {event} group must be an object"));
                };
                let Some(hooks) = group_obj.get("hooks").and_then(Value::as_array) else {
                    return Err(format!(
                        "hooks are invalid: {event} group.hooks must be an array"
                    ));
                };
                if hooks.is_empty() {
                    return Err(format!(
                        "hooks are invalid: {event} group.hooks must not be empty"
                    ));
                }
                for definition in hooks {
                    if !definition.is_object() {
                        return Err(format!(
                            "hooks are invalid: {event} definition must be an object"
                        ));
                    }
                    let d = definition.as_object().expect("checked object");
                    let d_type = definition_type(d);
                    if d_type != "process" && d_type != "command" {
                        return Err(format!(
                            "hooks are invalid: {event} definition.type must be process|command"
                        ));
                    }
                    if definition_command(d).is_empty() {
                        return Err(format!(
                            "hooks are invalid: {event} definition.command must be non-empty"
                        ));
                    }
                }
            }
        }
    }
    Ok(map)
}

/// One expanded, deduplicated hook entry (mirrors the reference `HookEntry`).
#[derive(Clone, Debug)]
pub struct HookEntry {
    pub key: String,
    pub event: String,
    pub matcher: Option<String>,
    pub group_index: usize,
    pub definition_index: usize,
}

/// Expand `events` in canonical event order, then groups and definitions in appearance order,
/// dedup by key (first occurrence wins).
pub fn collect_hook_entries(hooks: &Map<String, Value>) -> Vec<HookEntry> {
    let mut entries: Vec<HookEntry> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let Some(events) = hooks.get("events").and_then(Value::as_object) else {
        return entries;
    };
    for event in WORKSPACE_HOOK_EVENT_NAMES {
        let Some(groups) = events.get(*event).and_then(Value::as_array) else {
            continue;
        };
        for (group_index, group) in groups.iter().enumerate() {
            let Some(group_obj) = group.as_object() else {
                continue;
            };
            let matcher = group_obj
                .get("matcher")
                .and_then(Value::as_str)
                .map(str::to_string);
            let Some(definitions) = group_obj.get("hooks").and_then(Value::as_array) else {
                continue;
            };
            for (definition_index, definition) in definitions.iter().enumerate() {
                let Some(def_obj) = definition.as_object() else {
                    continue;
                };
                let key = to_hook_key(event, matcher.as_deref(), def_obj);
                if seen.contains(&key) {
                    continue;
                }
                seen.insert(key.clone());
                entries.push(HookEntry {
                    key,
                    event: (*event).to_string(),
                    matcher: matcher.clone(),
                    group_index,
                    definition_index,
                });
            }
        }
    }
    entries
}

fn group_matcher(group: &Map<String, Value>) -> Option<String> {
    group
        .get("matcher")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn entry_definition<'a>(
    hooks: &'a Map<String, Value>,
    entry: &HookEntry,
) -> Option<&'a Map<String, Value>> {
    hooks
        .get("events")?
        .get(&entry.event)?
        .get(entry.group_index)?
        .get("hooks")?
        .get(entry.definition_index)?
        .as_object()
}

// ---------------------------------------------------------------------------
// Import planning (merge engine)
// ---------------------------------------------------------------------------

/// One item to import: `createOnly` appends (conflict if the key exists); `overwrite` replaces in
/// place when `expectedTargetHash` matches.
#[derive(Clone, Debug)]
pub struct ImportItem {
    pub key: String,
    pub mode: ImportMode,
    pub expected_target_hash: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ImportMode {
    CreateOnly,
    Overwrite,
}

impl ImportMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "createOnly" => Some(Self::CreateOnly),
            "overwrite" => Some(Self::Overwrite),
            _ => None,
        }
    }
}

/// One payload item (source side): the event/matcher/definition addressed by `key`.
#[derive(Clone, Debug)]
pub struct PayloadItem {
    pub key: String,
    pub event: String,
    pub matcher: Option<String>,
    pub definition: Definition,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ImportStatus {
    Created,
    Updated,
    Conflict,
    Failed,
}

impl ImportStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ImportStatus::Created => "created",
            ImportStatus::Updated => "updated",
            ImportStatus::Conflict => "conflict",
            ImportStatus::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ImportResultItem {
    pub key: String,
    pub status: ImportStatus,
    pub error: Option<String>,
}

fn validate_payload_item(
    key: &str,
    payload: Option<&PayloadItem>,
) -> Result<(), String> {
    let Some(item) = payload else {
        return Err("hook is missing from the sync payload".to_string());
    };
    if !is_valid_event(&item.event) {
        return Err(format!("invalid hook event: {}", item.event));
    }
    if item.definition.get("hooks").is_some() {
        // guard against a group being passed where a definition is expected
        return Err("invalid hook definition".to_string());
    }
    if to_hook_key(&item.event, item.matcher.as_deref(), &item.definition) != key {
        return Err("hook definition does not match the sync key".to_string());
    }
    Ok(())
}

/// Apply one import item onto `hooks` (mutated in place). Mirrors the reference `applyImportItem`.
fn apply_import_item(
    hooks: &mut Map<String, Value>,
    item: &ImportItem,
    payload: Option<&PayloadItem>,
) -> ImportResultItem {
    if let Err(error) = validate_payload_item(&item.key, payload) {
        return ImportResultItem {
            key: item.key.clone(),
            status: ImportStatus::Failed,
            error: Some(error),
        };
    }
    let payload = payload.expect("validated present");
    let mut definition = payload.definition.clone();

    let entries = collect_hook_entries(hooks);
    let existing = entries.iter().find(|entry| entry.key == item.key).cloned();

    match item.mode {
        ImportMode::CreateOnly => {
            if existing.is_some() {
                // A same-key definition appeared on the target after listing: don't write.
                return ImportResultItem {
                    key: item.key.clone(),
                    status: ImportStatus::Conflict,
                    error: None,
                };
            }
            let events = hooks
                .entry("events")
                .or_insert_with(|| Value::Object(Map::new()));
            let events_obj = events.as_object_mut().expect("events object");
            let groups = events_obj
                .entry(payload.event.clone())
                .or_insert_with(|| Value::Array(Vec::new()));
            let groups_arr = groups.as_array_mut().expect("groups array");
            // Find a group with the same matcher, else create one.
            let matcher_matches = |group: &Value| -> bool {
                group.as_object().and_then(group_matcher) == payload.matcher
            };
            let existing_group = groups_arr
                .iter()
                .position(matcher_matches);
            let created_value = Value::Object(definition.clone());
            match existing_group {
                Some(index) => {
                    groups_arr[index]
                        .as_object_mut()
                        .expect("group object")
                        .get_mut("hooks")
                        .and_then(Value::as_array_mut)
                        .expect("hooks array")
                        .push(created_value);
                }
                None => {
                    let mut new_group = Map::new();
                    if let Some(matcher) = &payload.matcher {
                        new_group.insert("matcher".to_string(), Value::String(matcher.clone()));
                    }
                    new_group.insert("hooks".to_string(), Value::Array(vec![created_value]));
                    groups_arr.push(Value::Object(new_group));
                }
            }
            ImportResultItem {
                key: item.key.clone(),
                status: ImportStatus::Created,
                error: None,
            }
        }
        ImportMode::Overwrite => {
            let Some(existing) = existing else {
                return ImportResultItem {
                    key: item.key.clone(),
                    status: ImportStatus::Conflict,
                    error: None,
                };
            };
            let current_hash = entry_definition(hooks, &existing)
                .map(hash_hook_definition)
                .unwrap_or_default();
            let matches_hash = item
                .expected_target_hash
                .as_deref()
                .map(|expected| expected == current_hash)
                .unwrap_or(false);
            if !matches_hash {
                return ImportResultItem {
                    key: item.key.clone(),
                    status: ImportStatus::Conflict,
                    error: None,
                };
            }
            // Replace the rest of the definition from source; preserve the target's `enabled`.
            let target_enabled = entry_definition(hooks, &existing)
                .and_then(|d| d.get("enabled").cloned());
            let source_enabled = definition.remove("enabled");
            if let Some(enabled) = target_enabled {
                definition.insert("enabled".to_string(), enabled);
            } else {
                let _ = source_enabled; // target had no enabled: don't write one
            }
            let replacement = Value::Object(definition);
            let slot = hooks
                .get_mut("events")
                .and_then(Value::as_object_mut)
                .and_then(|events| events.get_mut(&existing.event))
                .and_then(Value::as_array_mut)
                .and_then(|groups| groups.get_mut(existing.group_index))
                .and_then(Value::as_object_mut)
                .and_then(|group| group.get_mut("hooks"))
                .and_then(Value::as_array_mut)
                .and_then(|defs| defs.get_mut(existing.definition_index));
            if let Some(slot) = slot {
                *slot = replacement;
            }
            ImportResultItem {
                key: item.key.clone(),
                status: ImportStatus::Updated,
                error: None,
            }
        }
    }
}

/// Plan an import onto `config` (the whole config.json object). Returns the next config, the
/// per-item results, and whether anything changed. When nothing changed the config is returned
/// untouched (no write). Root `enabled` is only turned on, never off.
pub fn plan_import(
    config: &Map<String, Value>,
    params: &ImportParams,
) -> (Map<String, Value>, Vec<ImportResultItem>, bool) {
    let hooks_value = config.get("hooks").cloned().unwrap_or(Value::Object(Map::new()));
    let mut hooks = parse_raw_hooks(Some(&hooks_value)).unwrap_or_else(|_| Map::new());
    let payload_by_key: std::collections::HashMap<&str, &PayloadItem> = params
        .payload
        .iter()
        .map(|item| (item.key.as_str(), item))
        .collect();
    let results: Vec<ImportResultItem> = params
        .items
        .iter()
        .map(|item| apply_import_item(&mut hooks, item, payload_by_key.get(item.key.as_str()).copied()))
        .collect();
    let changed = results
        .iter()
        .any(|result| matches!(result.status, ImportStatus::Created | ImportStatus::Updated));
    let mut next = config.clone();
    if changed {
        if params.root_enabled {
            hooks.insert("enabled".to_string(), Value::Bool(true));
        }
        next.insert("hooks".to_string(), Value::Object(hooks));
    }
    (next, results, changed)
}

/// Import parameters: the payload items available from the source and the selected items to apply.
pub struct ImportParams {
    pub payload: Vec<PayloadItem>,
    pub items: Vec<ImportItem>,
    pub root_enabled: bool,
}

// ---------------------------------------------------------------------------
// Collection: list + export from a local config.json
// ---------------------------------------------------------------------------

/// List sync items from a `config.json` (the `hooks` section): key, display name, inline
/// description, content hash, enabled.
pub fn list_hook_items(config: &Map<String, Value>) -> Result<Vec<Value>, String> {
    let hooks = parse_raw_hooks(config.get("hooks"))?;
    let entries = collect_hook_entries(&hooks);
    Ok(entries
        .iter()
        .map(|entry| {
            let definition = entry_definition(&hooks, entry).expect("entry present");
            let name = match &entry.matcher {
                Some(matcher) => format!("{} · {matcher}", entry.event),
                None => entry.event.clone(),
            };
            json!({
                "key": entry.key,
                "name": name,
                "description": describe_command(definition),
                "contentHash": hash_hook_definition(definition),
                "enabled": definition.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            })
        })
        .collect())
}

/// Export payload items for the given keys from a `config.json`.
pub fn export_hook_items(
    config: &Map<String, Value>,
    keys: &[String],
) -> Result<(bool, Vec<PayloadItem>), String> {
    let hooks = parse_raw_hooks(config.get("hooks"))?;
    let entries = collect_hook_entries(&hooks);
    let root_enabled = hooks.get("enabled").and_then(Value::as_bool) == Some(true);
    let mut items = Vec::new();
    for key in keys {
        let entry = entries
            .iter()
            .find(|entry| &entry.key == key)
            .ok_or_else(|| format!("hook sync item not found: {key}"))?;
        let definition = entry_definition(&hooks, entry)
            .expect("entry present")
            .clone();
        items.push(PayloadItem {
            key: key.clone(),
            event: entry.event.clone(),
            matcher: entry.matcher.clone(),
            definition,
        });
    }
    Ok((root_enabled, items))
}

/// Convenience: parse a `config.json` byte slice into its top-level object.
pub fn parse_config_object(bytes: &[u8]) -> Result<Map<String, Value>, String> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|error| format!("config.json is not valid JSON: {error}"))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err("config.json is not a JSON object".to_string()),
    }
}

/// Encode a config object for transfer (canonical base64 payload for the remote write).
pub fn encode_config_for_remote(config: &Map<String, Value>) -> String {
    let bytes = serde_json::to_vec_pretty(&Value::Object(config.clone())).unwrap_or_default();
    base64_encode(&bytes)
}
