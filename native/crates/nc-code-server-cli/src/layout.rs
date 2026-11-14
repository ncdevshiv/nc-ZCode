//! Data-root layout, endpoint id and install ownership marker.
//!
//! Mirrors `packages/zcode-server-cli/src/runtime/{paths,installationOwnership}.ts`.
//! The endpoint id is the same 32-bit FNV-1a over UTF-16 units, so a TS client
//! and this supervisor compute the same named pipe / socket name.

use std::path::{Component, Path, PathBuf};

use rand::rngs::OsRng;
use rand::RngCore;
use serde_json::{json, Value};

/// Control endpoint. A string because Windows named pipes are not paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlEndpoint(pub String);

impl ControlEndpoint {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone)]
pub struct ServerLayout {
    pub data_base_dir: PathBuf,
    pub server_root: PathBuf,
    pub releases_dir: PathBuf,
    pub run_dir: PathBuf,
    pub current_file: PathBuf,
    pub pending_file: PathBuf,
    pub install_file: PathBuf,
    pub status_file: PathBuf,
    pub lock_file: PathBuf,
    pub control_endpoint: ControlEndpoint,
    pub uninstalled_file: PathBuf,
    pub update_transaction_file: PathBuf,
    pub service_dir: PathBuf,
    pub stable_bin_dir: PathBuf,
    pub components_cache_dir: PathBuf,
}

pub fn resolve_layout(server_root: Option<PathBuf>) -> ServerLayout {
    let root = normalize_absolute(server_root.unwrap_or_else(default_server_root));
    let run_dir = root.join("run");
    let id = stable_path_id(&root);
    let control_endpoint = if cfg!(windows) {
        ControlEndpoint(format!("\\\\.\\pipe\\zcode-server-{id}"))
    } else {
        ControlEndpoint(run_dir.join("control.sock").to_string_lossy().to_string())
    };
    ServerLayout {
        data_base_dir: infer_data_base_dir(&root),
        releases_dir: root.join("releases"),
        current_file: root.join("current.json"),
        pending_file: root.join("pending.json"),
        install_file: root.join("install.json"),
        status_file: run_dir.join("status.json"),
        lock_file: run_dir.join("server.lock"),
        uninstalled_file: root.join("uninstalled.json"),
        update_transaction_file: root.join("update-transaction.json"),
        service_dir: root.join("service"),
        stable_bin_dir: root.join("bin"),
        components_cache_dir: root.join("cache").join("components"),
        run_dir,
        server_root: root,
        control_endpoint,
    }
}

fn default_server_root() -> PathBuf {
    if let Some(configured) = std::env::var_os("ZCODE_DATA_BASE_DIR") {
        let configured = PathBuf::from(configured);
        if !configured.as_os_str().is_empty() {
            return configured.join(".zcode").join("server");
        }
    }
    home_dir().join(".zcode").join("server")
}

fn home_dir() -> PathBuf {
    for key in ["USERPROFILE", "HOME"] {
        if let Ok(value) = std::env::var(key) {
            if !value.trim().is_empty() {
                return PathBuf::from(value);
            }
        }
    }
    PathBuf::from(".")
}

fn infer_data_base_dir(server_root: &Path) -> PathBuf {
    let Some(parent) = server_root.parent() else {
        return server_root.to_path_buf();
    };
    if server_root.file_name().is_some_and(|name| name == "server")
        && parent.file_name().is_some_and(|name| name == ".zcode")
    {
        return parent.parent().unwrap_or(parent).to_path_buf();
    }
    server_root.to_path_buf()
}

/// `path.resolve` equivalent: absolute + lexical `.`/`..` cleanup.
pub fn normalize_absolute(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Path::new(std::path::MAIN_SEPARATOR_STR)),
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push("..");
                }
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    normalized
}

/// 32-bit FNV-1a over UTF-16 units (TS `charCodeAt`), rendered as 8 hex chars.
pub fn stable_path_id(path: impl AsRef<Path>) -> String {
    let resolved = normalize_absolute(path);
    let text = resolved.to_string_lossy();
    format!("{:08x}", fnv_utf16(&text))
}

fn fnv_utf16(text: &str) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for unit in text.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

/// Create/validate `<server-root>/install.json` and return `installationId`.
///
/// Mirrors the TS ownership marker: the canonical root must match, the marker is
/// created exclusively (hard link) and an existing valid marker wins.
pub fn ensure_install_ownership(layout: &ServerLayout) -> std::io::Result<String> {
    std::fs::create_dir_all(&layout.server_root)?;
    std::fs::create_dir_all(&layout.run_dir)?;
    if layout.install_file.is_file() {
        return validate_install_ownership(layout);
    }
    let canonical = std::fs::canonicalize(&layout.server_root)?;
    let installation_id = random_uuid();
    let marker = json!({
        "product": "zcode-server",
        "schemaVersion": 1,
        "canonicalServerRoot": canonical.to_string_lossy(),
        "installationId": installation_id,
        "installedAt": now_ms(),
    });
    let temporary = layout.run_dir.join(format!(
        "install-{}-{}.tmp",
        std::process::id(),
        random_hex(8)
    ));
    std::fs::write(
        &temporary,
        format!("{}\n", serde_json::to_string_pretty(&marker)?),
    )?;
    set_private_file(&temporary)?;
    let linked = std::fs::hard_link(&temporary, &layout.install_file);
    let result = match linked {
        Ok(()) => Ok(installation_id),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            validate_install_ownership(layout)
        }
        Err(error) => Err(error),
    };
    let _ = std::fs::remove_file(&temporary);
    result
}

pub fn validate_install_ownership(layout: &ServerLayout) -> std::io::Result<String> {
    let text = std::fs::read_to_string(&layout.install_file).map_err(|error| {
        std::io::Error::other(format!(
            "ZCode Server ownership marker is missing or invalid: {} ({error})",
            layout.install_file.display()
        ))
    })?;
    let value: Value = serde_json::from_str(&text).map_err(|error| {
        std::io::Error::other(format!(
            "ZCode Server ownership marker is invalid: {} ({error})",
            layout.install_file.display()
        ))
    })?;
    let product = value.get("product").and_then(Value::as_str);
    let schema = value.get("schemaVersion").and_then(Value::as_u64);
    let installation_id = value.get("installationId").and_then(Value::as_str);
    let canonical = value.get("canonicalServerRoot").and_then(Value::as_str);
    let (Some(installation_id), Some(canonical)) = (installation_id, canonical) else {
        return Err(std::io::Error::other(format!(
            "ZCode Server ownership marker is invalid: {}",
            layout.install_file.display()
        )));
    };
    if product != Some("zcode-server") || schema != Some(1) || !is_uuid(installation_id) {
        return Err(std::io::Error::other(format!(
            "ZCode Server ownership marker is invalid: {}",
            layout.install_file.display()
        )));
    }
    let expected = std::fs::canonicalize(canonical).map_err(|error| {
        std::io::Error::other(format!(
            "ZCode Server ownership root cannot be resolved: {canonical} ({error})"
        ))
    })?;
    let actual = std::fs::canonicalize(&layout.server_root).map_err(|error| {
        std::io::Error::other(format!(
            "ZCode Server ownership root cannot be resolved: {} ({error})",
            layout.server_root.display()
        ))
    })?;
    if expected != actual {
        return Err(std::io::Error::other(format!(
            "ZCode Server ownership root mismatch: expected {}, received {}",
            expected.display(),
            actual.display()
        )));
    }
    Ok(installation_id.to_string())
}

/// Atomic JSON write (temp file + rename) with the same retry window as TS on
/// Windows sharing violations.
pub fn atomic_write_json(path: &Path, value: &Value) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_file_name(format!(
        "{}.{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id(),
        random_hex(8)
    ));
    std::fs::write(
        &temporary,
        format!("{}\n", serde_json::to_string_pretty(value)?),
    )?;
    set_private_file(&temporary)?;
    let mut attempts = if cfg!(windows) { 5 } else { 1 };
    loop {
        match std::fs::rename(&temporary, path) {
            Ok(()) => return Ok(()),
            Err(error) if attempts > 1 && matches!(error.raw_os_error(), Some(5) | Some(32)) => {
                attempts -= 1;
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temporary);
                return Err(error);
            }
        }
    }
}

/// Write a small private file atomically (mode 600 on Unix).
pub async fn atomically_write_private(path: &Path, contents: String) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let temporary = path.with_file_name(format!(
        "{}.{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id(),
        random_hex(6)
    ));
    tokio::fs::write(&temporary, contents).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600));
    }
    tokio::fs::rename(&temporary, path).await
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub fn random_hex(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    OsRng.fill_bytes(&mut buffer);
    buffer.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn random_uuid() -> String {
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

pub fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

fn set_private_file(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(path)?.permissions();
        permissions.set_mode(0o600);
        std::fs::set_permissions(path, permissions)?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_matches_the_typescript_char_code_loop() {
        assert_eq!(format!("{:08x}", fnv_utf16("abc")), "1a47e90b");
    }

    #[test]
    fn endpoint_id_is_stable_and_short() {
        let id = stable_path_id(std::env::temp_dir());
        assert_eq!(id.len(), 8);
        assert!(id.chars().all(|ch| ch.is_ascii_hexdigit()));
        assert_eq!(id, stable_path_id(std::env::temp_dir()));
    }

    #[test]
    fn layout_derives_the_database_root_like_ts() {
        let root = if cfg!(windows) {
            PathBuf::from("C:\\Users\\tester\\.zcode\\server")
        } else {
            PathBuf::from("/home/tester/.zcode/server")
        };
        let layout = resolve_layout(Some(root));
        let expected_base = if cfg!(windows) {
            PathBuf::from("C:\\Users\\tester")
        } else {
            PathBuf::from("/home/tester")
        };
        assert_eq!(layout.data_base_dir, expected_base);
        assert!(layout.status_file.ends_with("run/status.json"));
    }

    #[test]
    fn install_ownership_is_created_once_and_validated() {
        let root = std::env::temp_dir().join(format!(
            "nc-cli-ownership-{}-{}",
            std::process::id(),
            random_hex(6)
        ));
        std::fs::create_dir_all(&root).expect("root");
        let layout = resolve_layout(Some(root.clone()));
        let first = ensure_install_ownership(&layout).expect("create");
        let second = ensure_install_ownership(&layout).expect("reuse");
        assert_eq!(first, second);
        assert!(is_uuid(&first));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn install_ownership_rejects_a_mismatched_root() {
        let root = std::env::temp_dir().join(format!(
            "nc-cli-ownership-bad-{}-{}",
            std::process::id(),
            random_hex(6)
        ));
        std::fs::create_dir_all(root.join("run")).expect("root");
        let layout = resolve_layout(Some(root.clone()));
        let marker = json!({
            "product": "zcode-server",
            "schemaVersion": 1,
            "canonicalServerRoot": std::env::temp_dir().to_string_lossy(),
            "installationId": random_uuid(),
            "installedAt": 1,
        });
        std::fs::write(&layout.install_file, marker.to_string()).expect("marker");
        let error = validate_install_ownership(&layout).expect_err("must reject");
        assert!(error.to_string().contains("mismatch"), "{error}");
        let _ = std::fs::remove_dir_all(root);
    }
}
