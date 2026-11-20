//! The small native command surface this shell owns.
//!
//! Everything else the page needs is translated to NC-UI built-in commands in
//! `packages/web/src/main.tsx`. This module registers only commands that need
//! host state the page cannot obtain on its own.

use std::sync::{Arc, Mutex};

use ncui_core::error::validation;
use ncui_core::{CapabilitySet, Result as NcuiResult};
use ncui_runtime::{commands::CommandRegistration, Runtime};
use ncui_webview::SeamError;
use serde_json::{json, Value};

/// Every native command this crate registers. Kept as one list so the parity
/// test can detect an accidental rename without a running window.
pub const COMMANDS: &[&str] = &[
    "zcode.backend_origin",
    "app_version",
    "platform_info",
    "system_locale",
    "get_device_id",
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
            .or_else(|| sys_locale::get_locale())
            .unwrap_or_else(|| "en".to_owned());
        Ok(Value::String(locale))
    }
}

fn device_id_handler(device_id: String) -> impl Fn(Value) -> Result<Value, SeamError> {
    move |_| Ok(Value::String(device_id.clone()))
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
    std::fs::write(&path, &id)
        .map_err(|error| format!("cannot persist the device id at {}: {error}", path.display()))?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_names_are_unique_and_expected() {
        let mut unique = std::collections::BTreeSet::new();
        for name in COMMANDS {
            assert!(unique.insert(*name), "duplicate command name: {name}");
        }
        assert!(unique.contains("zcode.backend_origin"));
        assert!(unique.contains("get_device_id"));
        assert_eq!(unique.len(), 5);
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
}
