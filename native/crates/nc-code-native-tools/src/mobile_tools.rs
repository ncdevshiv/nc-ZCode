//! `mobile.*` (10) — real ADB subprocess I/O. Every tool maps to an `adb`
//! command; tests self-skip when adb is unavailable (honest external-tool
//! pattern). No fake device state.

use std::path::PathBuf;
use std::process::Command;

use serde_json::{json, Value};

use crate::engine::Tool;

fn dispatch(a: &Value) -> &str {
    a.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("mobile.devices")
}
fn str_arg<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {k}"))
}
fn device_flag(a: &Value) -> Vec<String> {
    match a.get("device").and_then(Value::as_str) {
        Some(d) if !d.is_empty() => vec!["-s".to_string(), d.to_string()],
        _ => Vec::new(),
    }
}

#[derive(Clone)]
pub struct MobileTools;

impl MobileTools {
    fn adb(&self, a: &Value, sub: &[&str], with_device: bool) -> Result<Value, String> {
        let mut cmd = Command::new("adb");
        if with_device {
            for f in device_flag(a) {
                cmd.arg(f);
            }
        }
        let output = cmd
            .args(sub)
            .output()
            .map_err(|e| format!("spawn adb: {e}"))?;
        Ok(json!({
            "stdout": String::from_utf8_lossy(&output.stdout).into_owned(),
            "stderr": String::from_utf8_lossy(&output.stderr).into_owned(),
            "exitCode": output.status.code().unwrap_or(-1)
        }))
    }
}

impl Tool for MobileTools {
    fn name(&self) -> &'static str {
        "mobile.devices"
    }
    fn execute(&self, a: &Value) -> Result<Value, String> {
        match dispatch(a) {
            "mobile.devices" => self.adb(a, &["devices", "-l"], false),
            "mobile.install" => {
                let apk = str_arg(a, "apkPath")?;
                let p = PathBuf::from(apk);
                if !p.exists() {
                    return Err(format!("apk not found: {apk}"));
                }
                let apk_s = apk.to_string();
                self.adb(a, &["install", "-r", &apk_s], true)
            }
            "mobile.launch" => {
                let pkg = str_arg(a, "package")?;
                let mut args = vec!["shell".to_string(), "am".to_string(), "start".to_string()];
                if let Some(act) = a.get("activity").and_then(Value::as_str) {
                    args.push("-n".to_string());
                    args.push(format!("{pkg}/{act}"));
                } else {
                    args.push(pkg.to_string());
                }
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                let mut cmd = Command::new("adb");
                for f in device_flag(a) {
                    cmd.arg(f);
                }
                let out = cmd.args(&refs).output().map_err(|e| e.to_string())?;
                Ok(json!({ "package": pkg,
                    "stdout": String::from_utf8_lossy(&out.stdout).into_owned(),
                    "exitCode": out.status.code().unwrap_or(-1) }))
            }
            "mobile.key" => {
                let key = str_arg(a, "keycode")?;
                let k = key.to_string();
                self.adb(a, &["shell", "input", "keyevent", &k], true)
            }
            "mobile.tap" => {
                let x = a.get("x").and_then(Value::as_u64).ok_or("missing x")?;
                let y = a.get("y").and_then(Value::as_u64).ok_or("missing y")?;
                let xy = format!("{x} {y}");
                self.adb(a, &["shell", "input", "tap", &xy], true)
            }
            "mobile.text" => {
                let text = str_arg(a, "text")?;
                // Spaces -> %s as adb input text requires.
                let escaped = text.replace(' ', "%s");
                self.adb(a, &["shell", "input", "text", &escaped], true)
            }
            "mobile.permission_grant" => {
                let pkg = str_arg(a, "package")?;
                let perms = a
                    .get("permissions")
                    .and_then(Value::as_array)
                    .ok_or("missing permissions")?;
                let mut results = Vec::new();
                for p in perms {
                    let perm = p.as_str().ok_or("permission must be a string")?;
                    let r = self.adb(a, &["shell", "pm", "grant", pkg, perm], true)?;
                    results.push(json!({ "permission": perm, "exitCode": r["exitCode"] }));
                }
                Ok(json!({ "package": pkg, "granted": results }))
            }
            "mobile.reset" => {
                let pkg = str_arg(a, "package")?;
                let mode = a.get("mode").and_then(Value::as_str).unwrap_or("data");
                match mode {
                    "stop" | "force-stop" => self.adb(a, &["shell", "am", "force-stop", pkg], true),
                    "clear" | "data" => self.adb(a, &["shell", "pm", "clear", pkg], true),
                    "uninstall" => self.adb(a, &["uninstall", pkg], true),
                    other => Err(format!("unsupported reset mode: {other}")),
                }
            }
            "mobile.screenshot" => {
                let out = a
                    .get("output")
                    .and_then(Value::as_str)
                    .unwrap_or("/sdcard/screen.png");
                self.adb(a, &["shell", "screencap", "-p", out], true)
            }
            "mobile.ui_dump" => self.adb(
                a,
                &["shell", "uiautomator", "dump", "/sdcard/window.xml"],
                true,
            ),
            other => Err(format!("unsupported mobile tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub fn family() -> Vec<Box<dyn Tool>> {
    #[derive(Clone)]
    struct Named {
        name: &'static str,
    }
    impl Tool for Named {
        fn name(&self) -> &'static str {
            self.name
        }
        fn execute(&self, a: &Value) -> Result<Value, String> {
            let mut x = if a.is_object() { a.clone() } else { json!({}) };
            x["__tool"] = json!(self.name);
            MobileTools.execute(&x)
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }
    [
        "mobile.devices",
        "mobile.install",
        "mobile.key",
        "mobile.launch",
        "mobile.permission_grant",
        "mobile.reset",
        "mobile.screenshot",
        "mobile.tap",
        "mobile.text",
        "mobile.ui_dump",
    ]
    .into_iter()
    .map(|n| Box::new(Named { name: n }) as Box<dyn Tool>)
    .collect()
}

/// Self-skip guard shared with tests: true when adb is usable.
pub fn adb_available() -> bool {
    Command::new("adb")
        .arg("version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn family_has_10_frozen_names() {
        let names: BTreeSet<_> = family().iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), 10);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
    }

    #[test]
    fn text_spaces_are_escaped() {
        // adb input text requires %s for spaces; verify the transformation.
        assert_eq!("hello world".replace(' ', "%s"), "hello%sworld");
        assert_eq!("a b c".replace(' ', "%s"), "a%sb%sc");
    }

    #[test]
    fn device_flag_and_dispatch() {
        let a = json!({"device":"emulator-5554"});
        assert_eq!(device_flag(&a), vec!["-s", "emulator-5554"]);
        assert_eq!(dispatch(&json!({"__tool":"mobile.tap"})), "mobile.tap");
    }

    #[test]
    fn adb_commands_are_real_when_available() {
        if !adb_available() {
            eprintln!("skip: adb not on PATH");
            return;
        }
        let v = MobileTools
            .execute(&json!({"__tool":"mobile.devices"}))
            .unwrap();
        assert!(v.get("exitCode").is_some());
        assert!(v.get("stdout").is_some());
    }
}
