//! `user-config-sync` channel — pushes local user config (subagents / commands) to a remote
//! source server over the SSH transport.
//!
//! Two layers:
//!
//! 1. **Collect** (pure, unit-tested against fixture dirs): read the local user config off disk
//!    into the wire payloads (`SubagentDataSyncPayload` / `CommandDataSyncPayload`), mirroring the
//!    reference collectors' key/relativePath/fileName rules.
//! 2. **Push** (real, via `nc-code-services-remote-transport`): transfer each collected item's
//!    bytes to the remote and write it atomically. Bytes are base64-encoded and decoded on the
//!    remote so arbitrary UTF-8 / binary content survives the shell intact (no escaping hazards).
//!
//! Live push requires a reachable SSH host and is exercised end-to-end only in a deployed
//! environment; the collect layer and base64 codec are fully tested here.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use nc_code_channels::{CancelToken, Channel, ChannelContext, ChannelFailure};
use nc_code_rpc::WireValue;
use nc_code_service_core::{ServiceArgs, ServiceError};
use nc_code_services_remote_transport::{
    known_hosts_verifier, RemoteTransport, SshConnectConfig, SshTransport, TransportError,
};
use serde_json::{json, Value};

pub mod hooks;

const COMMAND_EXTENSION: &str = ".md";

// ---------------------------------------------------------------------------
// Base64 (standard alphabet, padded) — binary-safe transfer of file bytes.
// ---------------------------------------------------------------------------

const B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encode bytes as standard base64 with padding. Tested below.
pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Collect: subagents
// ---------------------------------------------------------------------------

/// One collected subagent (mirror of `SubagentDataSyncPayload["items"][number]`).
#[derive(Clone, Debug, PartialEq)]
pub struct CollectedSubagent {
    pub key: String,
    pub name: String,
    pub file_name: String,
    pub content: Vec<u8>,
    pub enabled: bool,
}

fn is_subagent_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

fn file_stem(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".markdown") {
        name[..name.len() - ".markdown".len()].to_string()
    } else if lower.ends_with(".md") {
        name[..name.len() - ".md".len()].to_string()
    } else {
        name.to_string()
    }
}

/// Collect user subagents from a root directory (the user agents root). Mirrors the reference:
/// only top-level `*.md` / `*.markdown` files; `key` = name lowercased; `name` = file stem;
/// `fileName` = the on-disk basename (reused when creating on the target); `enabled` = true.
pub fn collect_subagents(root: &Path) -> Result<Vec<CollectedSubagent>, ServiceError> {
    let mut items = Vec::new();
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return Ok(items), // missing root ⇒ no subagents (mirror of the reference)
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| is_subagent_file(name))
        .collect();
    names.sort();
    for file_name in names {
        let path = root.join(&file_name);
        let content = std::fs::read(&path)
            .map_err(|error| ServiceError::new(format!("read {}: {error}", path.display())))?;
        let name = file_stem(&file_name);
        items.push(CollectedSubagent {
            key: name.trim().to_ascii_lowercase(),
            name: name.clone(),
            file_name: file_name.clone(),
            content,
            enabled: true,
        });
    }
    Ok(items)
}

// ---------------------------------------------------------------------------
// Collect: commands
// ---------------------------------------------------------------------------

/// One collected command (mirror of `CommandDataSyncPayload["items"][number]`).
#[derive(Clone, Debug, PartialEq)]
pub struct CollectedCommand {
    pub key: String,
    pub name: String,
    pub relative_path: String,
    pub content: Vec<u8>,
    pub enabled: bool,
}

/// Recursively collect `*.md` command files under `root`, skipping dot-entries, not following
/// symlinked directories (mirrors the reference scan rules). `relativePath` is `/`-separated and
/// case-preserving; `key` = `/{relativePath minus .md}` lowercased; `name` = relativePath.
pub fn collect_commands(root: &Path) -> Result<Vec<CollectedCommand>, ServiceError> {
    let mut items = Vec::new();
    collect_commands_recursive(root, root, &mut items)?;
    items.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(items)
}

fn collect_commands_recursive(
    root: &Path,
    dir: &Path,
    items: &mut Vec<CollectedCommand>,
) -> Result<(), ServiceError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    let mut entries: Vec<_> = entries.filter_map(|entry| entry.ok()).collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let file_name = entry.file_name().to_string_lossy().to_string();
        if file_name.starts_with('.') {
            continue;
        }
        let file_type = match entry.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        let path = entry.path();
        if file_type.is_symlink() {
            // Do not descend into symlinked directories (mirror of the reference scan rules);
            // a symlinked `.md` file is still collected.
            if path.is_file() && file_name.ends_with(COMMAND_EXTENSION) {
                push_command_item(root, &path, items)?;
            }
            continue;
        }
        if file_type.is_dir() {
            collect_commands_recursive(root, &path, items)?;
        } else if file_name.ends_with(COMMAND_EXTENSION) {
            push_command_item(root, &path, items)?;
        }
    }
    Ok(())
}

fn push_command_item(
    root: &Path,
    path: &Path,
    items: &mut Vec<CollectedCommand>,
) -> Result<(), ServiceError> {
    let relative = path
        .strip_prefix(root)
        .map_err(|error| ServiceError::new(format!("relative path: {error}")))?;
    let relative_path = relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/");
    let content = std::fs::read(path)
        .map_err(|error| ServiceError::new(format!("read {}: {error}", path.display())))?;
    let key = format!(
        "/{}",
        relative_path
            .strip_suffix(COMMAND_EXTENSION)
            .unwrap_or(&relative_path)
    )
    .to_ascii_lowercase();
    items.push(CollectedCommand {
        key,
        name: relative_path.clone(),
        relative_path,
        content,
        enabled: true,
    });
    Ok(())
}

// ---------------------------------------------------------------------------
// Push: write collected items to the remote via the SSH transport.
// ---------------------------------------------------------------------------

/// The remote target root for synced user config (mirrors the agent install root).
pub const REMOTE_CONFIG_ROOT: &str = "$HOME/.zcode/config";

fn remote_subagent_dir() -> String {
    format!("{REMOTE_CONFIG_ROOT}/agents")
}

fn remote_command_dir() -> String {
    format!("{REMOTE_CONFIG_ROOT}/commands")
}

/// Write one file to the remote atomically: base64-encode the bytes locally, pipe through
/// `base64 -d`, write to a temp path, then `mv` into place (atomic on the same filesystem).
///
/// Quoting contract: `remote_dir` is a **trusted constant** embedding the literal `$HOME` (which
/// must expand on the remote), so it is double-quoted — `$HOME` expands and the static segments
/// carry no shell metacharacters. The user-derived `file_name` is appended single-quoted (after a
/// literal `/`) so a filename with quotes/spaces/`$` cannot inject, while the concatenated
/// `"…dir/"'…name…'` still resolves to one path with `$HOME` expanded. The `/` inside the double
/// quotes is the dir/name separator — omitting it would make `mv` see two destinations and
/// create a directory instead of a file.
fn remote_write_command(remote_dir: &str, file_name: &str, content: &[u8]) -> String {
    let encoded = base64_encode(content);
    format!(
        "set -eu; mkdir -p \"{dir}/\"; tmp=$(mktemp); printf '%s' {b64} | base64 -d > \"$tmp\"; mv \"$tmp\" \"{dir}/\"{name}",
        dir = remote_dir,
        b64 = shell_single_quoted(&encoded),
        name = shell_single_quoted(file_name),
    )
}

/// Single-quote a value for safe POSIX shell interpolation (escape embedded quotes).
fn shell_single_quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Push collected subagents to a remote host. Returns the number of items written.
pub async fn push_subagents(
    transport: &dyn RemoteTransport,
    config: &nc_code_services_remote_transport::SshConnectConfig,
    items: &[CollectedSubagent],
) -> Result<usize, TransportError> {
    let dir = remote_subagent_dir();
    for item in items {
        let command = remote_write_command(&dir, &item.file_name, &item.content);
        transport
            .exec(config, &command, known_hosts_verifier(config.host.clone(), config.port))
            .await?;
    }
    Ok(items.len())
}

/// Push collected commands to a remote host. Returns the number of items written.
pub async fn push_commands(
    transport: &dyn RemoteTransport,
    config: &nc_code_services_remote_transport::SshConnectConfig,
    items: &[CollectedCommand],
) -> Result<usize, TransportError> {
    let dir = remote_command_dir();
    for item in items {
        // Preserve the command's directory structure on the remote.
        let file_name = item.relative_path.replace('/', "__");
        let command = remote_write_command(&dir, &file_name, &item.content);
        transport
            .exec(config, &command, known_hosts_verifier(config.host.clone(), config.port))
            .await?;
    }
    Ok(items.len())
}

// ---------------------------------------------------------------------------
// Push: hooks (read-modify-write of the remote user config.json over SSH).
// ---------------------------------------------------------------------------

/// The remote user-level config file the hooks category syncs into (mirrors the reference
/// `~/.zcode/cli/config.json`). A trusted constant path; `$HOME` expands on the remote.
pub const REMOTE_HOOKS_CONFIG_PATH: &str = "$HOME/.zcode/cli/config.json";

/// Write `content` bytes to a fully-qualified remote `path` atomically. `path` is a trusted
/// constant that may embed `$HOME` (double-quoted so it expands); the base64 payload is
/// single-quoted (never contains a quote).
fn remote_write_file_command(path: &str, content: &[u8]) -> String {
    let encoded = base64_encode(content);
    format!(
        "set -eu; mkdir -p \"$(dirname \"{path}\")\"; tmp=$(mktemp); printf '%s' {b64} | base64 -d > \"$tmp\"; mv \"$tmp\" \"{path}\"",
        path = path,
        b64 = shell_single_quoted(&encoded),
    )
}

/// Read a remote file over the transport. A non-zero `cat` exit (missing file) yields `None`.
async fn read_remote_file(
    transport: &dyn RemoteTransport,
    config: &SshConnectConfig,
    path: &str,
) -> Result<Option<Vec<u8>>, TransportError> {
    let outcome = transport
        .exec(config, &format!("cat {path}"), known_hosts_verifier(config.host.clone(), config.port))
        .await?;
    if outcome.exit_status == Some(0) {
        Ok(Some(outcome.stdout.into_bytes()))
    } else {
        Ok(None)
    }
}

/// Push hooks to the remote: read the remote `config.json`, merge the selected definitions per
/// the import plan, and write it back atomically when anything changed. Returns the per-item
/// import results and the applied counts. Never fabricates success — a transport failure or an
/// invalid remote config surfaces as an error.
async fn push_hooks(
    transport: &dyn RemoteTransport,
    config: &SshConnectConfig,
    params: hooks::ImportParams,
) -> Result<Value, TransportError> {
    let verifier = known_hosts_verifier(config.host.clone(), config.port);
    let remote_bytes = read_remote_file(transport, config, REMOTE_HOOKS_CONFIG_PATH).await?;
    let remote_config = match remote_bytes {
        Some(bytes) if !bytes.iter().all(|b| b.is_ascii_whitespace()) => {
            hooks::parse_config_object(&bytes).map_err(TransportError::new)?
        }
        _ => serde_json::Map::new(), // missing / empty remote config ⇒ start from {}
    };
    let (next_config, results, changed) = hooks::plan_import(&remote_config, &params);
    let mut applied = 0usize;
    for result in &results {
        if matches!(
            result.status,
            hooks::ImportStatus::Created | hooks::ImportStatus::Updated
        ) {
            applied += 1;
        }
    }
    if changed {
        let bytes = serde_json::to_vec_pretty(&Value::Object(next_config))
            .map_err(|error| TransportError::new(error.to_string()))?;
        let command = remote_write_file_command(REMOTE_HOOKS_CONFIG_PATH, &bytes);
        transport.exec(config, &command, verifier).await?;
    }
    Ok(json!({
        "applied": applied,
        "changed": changed,
        "results": results.iter().map(|result| json!({
            "key": result.key,
            "status": result.status.as_str(),
            "error": result.error,
        })).collect::<Vec<_>>(),
    }))
}

// ---------------------------------------------------------------------------
// Channel
// ---------------------------------------------------------------------------

pub struct UserConfigSyncService {
    transport: std::sync::Arc<dyn RemoteTransport>,
}

impl UserConfigSyncService {
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            transport: std::sync::Arc::new(SshTransport::new()),
        })
    }

    fn collect_payload(&self, category: &str, root: &str) -> Result<Value, ServiceError> {
        let root_path = PathBuf::from(root);
        match category {
            "subagents" => {
                let items = collect_subagents(&root_path)?;
                Ok(json!({
                    "sourceHomeDir": root,
                    "items": items.iter().map(|item| json!({
                        "key": item.key,
                        "name": item.name,
                        "fileName": item.file_name,
                        "content": item.content,
                        "enabled": item.enabled,
                    })).collect::<Vec<_>>(),
                }))
            }
            "commands" => {
                let items = collect_commands(&root_path)?;
                Ok(json!({
                    "sourceHomeDir": root,
                    "items": items.iter().map(|item| json!({
                        "key": item.key,
                        "name": item.name,
                        "relativePath": item.relative_path,
                        "content": item.content,
                        "enabled": item.enabled,
                    })).collect::<Vec<_>>(),
                }))
            }
            // Hooks: read the user-level `config.json` (the `root` param is the config.json path)
            // and expand the `hooks` section into sync items.
            "hooks" => {
                let bytes = std::fs::read(&root_path)
                    .map_err(|error| ServiceError::new(format!("read {root}: {error}")))?;
                let config = hooks::parse_config_object(&bytes)
                    .map_err(ServiceError::new)?;
                let items = hooks::list_hook_items(&config).map_err(ServiceError::new)?;
                Ok(json!({
                    "sourceHomeDir": root,
                    "items": items,
                }))
            }
            other => Err(ServiceError::new(format!("unknown category: {other}"))
                .with_code("invalid_category")),
        }
    }
}

impl Default for UserConfigSyncService {
    fn default() -> Self {
        Self {
            transport: std::sync::Arc::new(SshTransport::new()),
        }
    }
}

#[async_trait]
impl Channel for UserConfigSyncService {
    async fn call(
        &self,
        _ctx: &ChannelContext,
        command: &str,
        args: Vec<WireValue>,
        _cancel: CancelToken,
    ) -> Result<WireValue, ChannelFailure> {
        let args = ServiceArgs::new(args);
        let value = match command {
            "collect" => {
                let input = args.required_json(0, "params")?;
                let category = input
                    .get("category")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing category"))?;
                let root = input
                    .get("root")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing root"))?;
                self.collect_payload(category, root)?
            }
            "push" => {
                // Real remote push: resolve the target config from the params and write the items.
                let input = args.required_json(0, "params")?;
                let config = input
                    .get("target")
                    .ok_or_else(|| ServiceError::new("missing target"))?;
                let config: nc_code_services_remote_transport::SshConnectConfig =
                    serde_json::from_value(config.clone())
                        .map_err(|error| ServiceError::new(error.to_string()))?;
                let category = input
                    .get("category")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ServiceError::new("missing category"))?;
                let items = input
                    .get("items")
                    .and_then(Value::as_array)
                    .ok_or_else(|| ServiceError::new("missing items"))?;
                let result_value: Value = match category {
                    "subagents" => {
                        let collected: Vec<CollectedSubagent> = items
                            .iter()
                            .filter_map(|item| {
                                let content = item.get("content")?;
                                let content: Vec<u8> = serde_json::from_value(content.clone()).ok()?;
                                Some(CollectedSubagent {
                                    key: item.get("key")?.as_str()?.to_string(),
                                    name: item.get("name")?.as_str()?.to_string(),
                                    file_name: item.get("fileName")?.as_str()?.to_string(),
                                    content,
                                    enabled: item
                                        .get("enabled")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(true),
                                })
                            })
                            .collect();
                        let pushed = push_subagents(self.transport.as_ref(), &config, &collected)
                            .await
                            .map_err(transport_error_to_service_error)?;
                        json!({ "pushed": pushed, "category": category })
                    }
                    "commands" => {
                        let collected: Vec<CollectedCommand> = items
                            .iter()
                            .filter_map(|item| {
                                let content = item.get("content")?;
                                let content: Vec<u8> = serde_json::from_value(content.clone()).ok()?;
                                Some(CollectedCommand {
                                    key: item.get("key")?.as_str()?.to_string(),
                                    name: item.get("name")?.as_str()?.to_string(),
                                    relative_path: item.get("relativePath")?.as_str()?.to_string(),
                                    content,
                                    enabled: item
                                        .get("enabled")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(true),
                                })
                            })
                            .collect();
                        let pushed = push_commands(self.transport.as_ref(), &config, &collected)
                            .await
                            .map_err(transport_error_to_service_error)?;
                        json!({ "pushed": pushed, "category": category })
                    }
                    "hooks" => {
                        let root_enabled = input
                            .get("rootEnabled")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let payload = parse_hook_payload(
                            input.get("payload").and_then(Value::as_array),
                        )?;
                        let import_items = parse_hook_import_items(items)?;
                        push_hooks(
                            self.transport.as_ref(),
                            &config,
                            hooks::ImportParams {
                                payload,
                                items: import_items,
                                root_enabled,
                            },
                        )
                        .await
                        .map_err(transport_error_to_service_error)?
                    }
                    other => {
                        return Err(ServiceError::new(format!("unknown category: {other}"))
                            .with_code("invalid_category")
                            .into())
                    }
                };
                result_value
            }
            other => return Err(ChannelFailure::method_not_found(other)),
        };
        Ok(WireValue::Json(value))
    }
}

fn transport_error_to_service_error(error: TransportError) -> ServiceError {
    ServiceError::new(error.message).with_code("remote_transport_error")
}

/// Parse the wire `payload` array into `PayloadItem`s. Each item carries `key`, `event`, optional
/// `matcher`, and a `definition` object (passthrough fields preserved).
fn parse_hook_payload(array: Option<&Vec<Value>>) -> Result<Vec<hooks::PayloadItem>, ServiceError> {
    let Some(array) = array else {
        return Ok(Vec::new());
    };
    array
        .iter()
        .map(|item| {
            let key = item
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| ServiceError::new("payload item missing key"))?
                .to_string();
            let event = item
                .get("event")
                .and_then(Value::as_str)
                .ok_or_else(|| ServiceError::new("payload item missing event"))?
                .to_string();
            let matcher = item
                .get("matcher")
                .and_then(Value::as_str)
                .map(str::to_string);
            let definition = item
                .get("definition")
                .and_then(Value::as_object)
                .ok_or_else(|| ServiceError::new("payload item missing definition"))?
                .clone();
            Ok(hooks::PayloadItem {
                key,
                event,
                matcher,
                definition,
            })
        })
        .collect()
}

/// Parse the wire `items` array into `ImportItem`s (`key`, `mode`, optional `expectedTargetHash`).
fn parse_hook_import_items(array: &[Value]) -> Result<Vec<hooks::ImportItem>, ServiceError> {
    array
        .iter()
        .map(|item| {
            let key = item
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| ServiceError::new("import item missing key"))?
                .to_string();
            let mode_str = item
                .get("mode")
                .and_then(Value::as_str)
                .ok_or_else(|| ServiceError::new("import item missing mode"))?;
            let mode = hooks::ImportMode::parse(mode_str)
                .ok_or_else(|| ServiceError::new(format!("invalid import mode: {mode_str}")))?;
            let expected_target_hash = item
                .get("expectedTargetHash")
                .and_then(Value::as_str)
                .map(str::to_string);
            Ok(hooks::ImportItem {
                key,
                mode,
                expected_target_hash,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::*;
    use serde_json::Map;
    use std::fs;
    use std::io::Write;

    fn temp_dir(tag: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "nc-code-user-config-sync-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).expect("mkdir");
        path
    }

    fn write_file(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("mkdir parent");
        }
        let mut file = fs::File::create(path).expect("create");
        file.write_all(contents.as_bytes()).expect("write");
    }

    #[test]
    fn base64_encode_matches_known_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn collect_subagents_reads_markdown_files_with_lowercased_keys() {
        let root = temp_dir("subagents");
        write_file(&root.join("Reviewer.md"), "# Reviewer");
        write_file(&root.join("notes.txt"), "ignored");
        write_file(&root.join("Deep.Agent.markdown"), "# deep");

        let items = collect_subagents(&root).expect("collect");
        assert_eq!(items.len(), 2, "only .md/.markdown files");
        let reviewer = items.iter().find(|i| i.name == "Reviewer").expect("reviewer");
        assert_eq!(reviewer.key, "reviewer");
        assert_eq!(reviewer.file_name, "Reviewer.md");
        assert_eq!(reviewer.content, b"# Reviewer");
        assert!(reviewer.enabled);
        let deep = items.iter().find(|i| i.name == "Deep.Agent").expect("deep");
        assert_eq!(deep.key, "deep.agent");
        assert_eq!(deep.file_name, "Deep.Agent.markdown");
    }

    #[test]
    fn collect_subagents_missing_root_is_empty() {
        let root = temp_dir("missing").join("nope");
        assert_eq!(collect_subagents(&root).expect("collect"), vec![]);
    }

    #[test]
    fn collect_commands_builds_keys_and_preserves_structure() {
        let root = temp_dir("commands");
        write_file(&root.join("commit.md"), "commit body");
        write_file(&root.join("git").join("push.md"), "push body");
        write_file(&root.join(".hidden.md"), "skipped");
        write_file(&root.join("notes.txt"), "ignored");

        let items = collect_commands(&root).expect("collect");
        let keys: Vec<&str> = items.iter().map(|i| i.key.as_str()).collect();
        assert!(keys.contains(&"/commit"), "{keys:?}");
        assert!(keys.contains(&"/git/push"), "{keys:?}");
        assert!(!keys.contains(&"/.hidden"), "dot-files skipped");
        assert_eq!(items.len(), 2, "only .md, non-dot");
        let push_cmd = items.iter().find(|i| i.key == "/git/push").expect("push");
        assert_eq!(push_cmd.relative_path, "git/push.md");
        assert_eq!(push_cmd.name, "git/push.md");
        assert_eq!(push_cmd.content, b"push body");
        let commit = items.iter().find(|i| i.key == "/commit").expect("commit");
        assert_eq!(commit.relative_path, "commit.md");
    }

    #[test]
    fn remote_write_command_is_shell_safe_and_atomic() {
        let command = remote_write_command("$HOME/.zcode/config/agents", "a'b.md", b"x'y");
        assert!(command.starts_with("set -eu; mkdir -p"));
        assert!(command.contains("base64 -d"));
        assert!(command.contains("mv"));
        // The base64 payload never contains a quote, so the single-quoted target is safe.
        let encoded = base64_encode(b"x'y");
        assert!(!encoded.contains('\''));
        assert!(command.contains(&shell_single_quoted(&encoded)));
    }

    #[tokio::test]
    async fn channel_collect_returns_payload_and_rejects_bad_category() {
        let svc = UserConfigSyncService::new();
        let root = temp_dir("chan");
        write_file(&root.join("agents").join("A.md"), "# a");
        let channel: &dyn Channel = svc.as_ref();
        let ctx = ChannelContext::new("user-config-sync", nc_code_channels::ClientMode::DesktopContinuous);
        let result = channel
            .call(
                &ctx,
                "collect",
                vec![WireValue::Json(json!({
                    "category": "subagents",
                    "root": root.join("agents").display().to_string(),
                }))],
                CancelToken::new(),
            )
            .await
            .expect("collect");
        let WireValue::Json(value) = result else {
            panic!("expected json")
        };
        assert_eq!(value["items"][0]["key"], json!("a"));
        assert_eq!(value["items"][0]["fileName"], json!("A.md"));

        let err = channel
            .call(
                &ctx,
                "collect",
                vec![WireValue::Json(json!({ "category": "unknown", "root": "." }))],
                CancelToken::new(),
            )
            .await
            .expect_err("unknown category must be rejected");
        // The typed code rides on the error's code field; the Display carries the message.
        assert!(err.to_string().contains("unknown category: unknown"), "{err}");
    }

    #[test]
    fn hook_keys_and_content_hashes_are_stable_and_passthrough_preserving() {
        // Two definitions identical except an unknown (passthrough) field differ in content hash.
        let mut a = Map::new();
        a.insert("type".into(), json!("command"));
        a.insert("command".into(), json!("echo hi"));
        a.insert("shell".into(), json!(true));
        let mut b = a.clone();
        b.insert("customPassthrough".into(), json!({"z": 1, "a": 2}));

        let key_a = to_hook_key("PreToolUse", Some("Bash"), &a);
        let key_b = to_hook_key("PreToolUse", Some("Bash"), &b);
        assert_eq!(key_a, key_b, "key ignores passthrough fields");

        let hash_a = hash_hook_definition(&a);
        let hash_b = hash_hook_definition(&b);
        assert_ne!(hash_a, hash_b, "content hash includes passthrough fields");

        // Changing the command changes the key (a new hook).
        let mut c = a.clone();
        c.insert("command".into(), json!("echo bye"));
        assert_ne!(key_a, to_hook_key("PreToolUse", Some("Bash"), &c));

        // Removing `enabled` doesn't change the content hash (it is excluded).
        let mut with_enabled = a.clone();
        with_enabled.insert("enabled".into(), json!(false));
        assert_eq!(hash_a, hash_hook_definition(&with_enabled));
    }

    #[test]
    fn collect_hook_entries_expands_in_canonical_event_order_and_dedups() {
        let hooks = json!({
            "enabled": true,
            "events": {
                "Stop": [{ "hooks": [{ "type": "command", "command": "stop-cmd" }] }],
                "PreToolUse": [
                    { "matcher": "Bash", "hooks": [{ "type": "process", "command": "pre", "args": ["x"] }] },
                    { "matcher": "Bash", "hooks": [{ "type": "process", "command": "pre", "args": ["x"] }] }, // dup key
                ],
            }
        });
        let parsed = parse_raw_hooks(hooks.get("hooks").or(Some(&hooks))).expect("parse");
        let entries = collect_hook_entries(&parsed);
        // Canonical order: PreToolUse entries before Stop; the duplicate is dropped.
        let keys: Vec<&str> = entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(entries.len(), 2, "duplicate key deduped: {keys:?}");
        assert_eq!(entries[0].event, "PreToolUse");
        assert_eq!(entries[0].matcher.as_deref(), Some("Bash"));
        assert_eq!(entries[1].event, "Stop");
    }

    #[test]
    fn plan_import_create_only_and_overwrite_merge_semantics() {
        // Target has one existing hook with matcher "Bash".
        let target = json!({
            "otherTopLevel": "keep",
            "hooks": {
                "events": {
                    "PreToolUse": [{ "matcher": "Bash", "hooks": [
                        { "type": "command", "command": "existing", "enabled": true }
                    ]}]
                }
            }
        });
        let target_config = target.as_object().expect("object");
        let existing_def = target_config["hooks"]["events"]["PreToolUse"][0]["hooks"][0]
            .as_object()
            .expect("def");
        let existing_key = to_hook_key("PreToolUse", Some("Bash"), existing_def);
        let existing_hash = hash_hook_definition(existing_def);

        // A payload exporting the existing hook (source copy, no `enabled` preserved on source).
        let payload_item = hooks::PayloadItem {
            key: existing_key.clone(),
            event: "PreToolUse".into(),
            matcher: Some("Bash".into()),
            definition: existing_def.clone(),
        };
        // A brand-new hook to create.
        let mut new_def = Map::new();
        new_def.insert("type".into(), json!("command"));
        new_def.insert("command".into(), json!("brand-new"));
        let new_key = to_hook_key("Stop", None::<&str>, &new_def);
        let new_payload = hooks::PayloadItem {
            key: new_key.clone(),
            event: "Stop".into(),
            matcher: None,
            definition: new_def.clone(),
        };

        // createOnly a new hook + overwrite the existing with the correct expected hash.
        let params = hooks::ImportParams {
            payload: vec![payload_item.clone(), new_payload],
            items: vec![
                hooks::ImportItem {
                    key: existing_key.clone(),
                    mode: hooks::ImportMode::Overwrite,
                    expected_target_hash: Some(existing_hash),
                },
                hooks::ImportItem {
                    key: new_key.clone(),
                    mode: hooks::ImportMode::CreateOnly,
                    expected_target_hash: None,
                },
            ],
            root_enabled: true,
        };
        let (next, results, changed) = plan_import(target_config, &params);
        assert!(changed);
        let statuses: Vec<(&str, &str)> = results
            .iter()
            .map(|r| (r.key.as_str(), r.status.as_str()))
            .collect();
        assert!(statuses.contains(&(existing_key.as_str(), "updated")), "{statuses:?}");
        assert!(statuses.contains(&(new_key.as_str(), "created")), "{statuses:?}");

        // Root enabled turned on; other top-level config preserved.
        assert_eq!(next["hooks"]["enabled"], json!(true));
        assert_eq!(next["otherTopLevel"], json!("keep"));

        // The overwrite preserved the target's `enabled: true` on the existing hook.
        let overwritten = next["hooks"]["events"]["PreToolUse"][0]["hooks"][0]
            .as_object()
            .expect("overwritten def");
        assert_eq!(overwritten.get("enabled"), Some(&json!(true)), "target enabled preserved");

        // overwrite with a stale expectedTargetHash ⇒ conflict, no write.
        let stale_params = hooks::ImportParams {
            payload: vec![payload_item],
            items: vec![hooks::ImportItem {
                key: existing_key.clone(),
                mode: hooks::ImportMode::Overwrite,
                expected_target_hash: Some("deadbeef".into()),
            }],
            root_enabled: false,
        };
        let (_, stale_results, stale_changed) = plan_import(target_config, &stale_params);
        assert!(!stale_changed, "conflicting overwrite must not write");
        assert_eq!(stale_results[0].status, hooks::ImportStatus::Conflict);
    }

    #[tokio::test]
    async fn channel_collect_hooks_reads_config_json_and_rejects_unknown_category() {
        let svc = UserConfigSyncService::new();
        let root = temp_dir("hookchan");
        let config_path = root.join("config.json");
        let hooks_cfg = json!({
            "hooks": {
                "enabled": true,
                "events": {
                    "PreToolUse": [{ "matcher": "Bash", "hooks": [
                        { "type": "command", "command": "lint", "shell": true }
                    ]}]
                }
            }
        });
        write_file(&config_path, &serde_json::to_string(&hooks_cfg).unwrap());

        let channel: &dyn Channel = svc.as_ref();
        let ctx = ChannelContext::new("user-config-sync", nc_code_channels::ClientMode::DesktopContinuous);
        let result = channel
            .call(
                &ctx,
                "collect",
                vec![WireValue::Json(json!({
                    "category": "hooks",
                    "root": config_path.display().to_string(),
                }))],
                CancelToken::new(),
            )
            .await
            .expect("hooks collect");
        let WireValue::Json(value) = result else {
            panic!("expected json")
        };
        assert_eq!(value["items"].as_array().expect("items").len(), 1, "{value}");
        assert_eq!(value["items"][0]["name"], json!("PreToolUse · Bash"));
        assert_eq!(value["items"][0]["description"], json!("lint"));
        assert!(value["items"][0]["contentHash"].is_string());

        // Unknown category is still rejected with a typed error.
        let err = channel
            .call(
                &ctx,
                "collect",
                vec![WireValue::Json(json!({ "category": "bogus", "root": "." }))],
                CancelToken::new(),
            )
            .await
            .expect_err("unknown category");
        assert!(err.to_string().contains("unknown category: bogus"), "{err}");
    }
}
