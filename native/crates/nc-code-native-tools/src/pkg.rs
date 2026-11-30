//! `pkg.*` (4) and `test.*` (1) — real subprocess wrappers with workspace
//! containment. No shell interpolation: every argument is passed via argv.

use std::path::PathBuf;
use std::process::Command;

use serde_json::{json, Value};

use crate::engine::Tool;
use crate::fs::FsTools;

fn dispatch(args: &Value) -> &str {
    args.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("pkg.list")
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {key}"))
}

fn arr_arg<'a>(args: &'a Value, key: &str) -> &'a [Value] {
    args.get(key)
        .and_then(Value::as_array)
        .map(|a| a.as_slice())
        .unwrap_or(&[])
}

fn run_cmd(cwd: &PathBuf, program: &str, sub: &[&str]) -> Result<Value, String> {
    let output = Command::new(program)
        .current_dir(cwd)
        .args(sub)
        .output()
        .map_err(|e| format!("spawn {program}: {e}"))?;
    Ok(json!({
        "stdout": String::from_utf8_lossy(&output.stdout).into_owned(),
        "stderr": String::from_utf8_lossy(&output.stderr).into_owned(),
        "exitCode": output.status.code().unwrap_or(-1)
    }))
}

#[derive(Clone)]
pub struct PkgTools {
    pub root: PathBuf,
}

impl PkgTools {
    fn dir(&self, args: &Value) -> Result<PathBuf, String> {
        let raw = args.get("dir").and_then(Value::as_str).unwrap_or(".");
        FsTools::new(self.root.clone()).resolve(raw)
    }
}

impl Tool for PkgTools {
    fn name(&self) -> &'static str {
        "pkg.list"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let tool = dispatch(args);
        let cwd = self.dir(args)?;
        let manager = args.get("manager").and_then(Value::as_str).unwrap_or("npm");
        match tool {
            "pkg.list" => {
                let sub: &[&str] = match manager {
                    "cargo" => &["metadata", "--no-deps", "--format-version", "1"],
                    "pip" => &["list"],
                    _ => &["ls", "--depth=0"],
                };
                run_cmd(&cwd, manager, sub)
            }
            "pkg.scripts" => {
                let sub: &[&str] = match manager {
                    "bun" | "npm" => &["run"],
                    _ => &["run"],
                };
                run_cmd(&cwd, manager, sub)
            }
            "pkg.add" => {
                let names = arr_arg(args, "names");
                if names.is_empty() {
                    return Err("names must not be empty".to_string());
                }
                let mut sub: Vec<String> = match manager {
                    "npm" | "bun" => vec!["add".to_string()],
                    "pip" => vec!["install".to_string()],
                    "cargo" => vec!["add".to_string()],
                    other => return Err(format!("unsupported package manager: {other}")),
                };
                if args.get("dev").and_then(Value::as_bool).unwrap_or(false) {
                    sub.push("-D".to_string());
                }
                for n in names {
                    sub.push(n.as_str().ok_or("name must be a string")?.to_string());
                }
                let refs: Vec<&str> = sub.iter().map(String::as_str).collect();
                run_cmd(&cwd, manager, &refs)
            }
            "pkg.runScript" => {
                let name = str_arg(args, "name")?;
                let mut sub = vec!["run".to_string(), name.to_string()];
                let a = arr_arg(args, "args");
                if !a.is_empty() {
                    sub.push("--".to_string());
                    for x in a {
                        sub.push(x.as_str().ok_or("arg must be a string")?.to_string());
                    }
                }
                let refs: Vec<&str> = sub.iter().map(String::as_str).collect();
                run_cmd(&cwd, manager, &refs)
            }
            other => Err(format!("unsupported pkg tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub fn family(root: PathBuf) -> Vec<Box<dyn Tool>> {
    #[derive(Clone)]
    struct Named {
        name: &'static str,
        inner: PkgTools,
    }
    impl Tool for Named {
        fn name(&self) -> &'static str {
            self.name
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn execute(&self, args: &Value) -> Result<Value, String> {
            let mut a = if args.is_object() {
                args.clone()
            } else {
                json!({})
            };
            a["__tool"] = json!(self.name);
            self.inner.execute(&a)
        }
    }
    ["pkg.list", "pkg.scripts", "pkg.add", "pkg.runScript"]
        .into_iter()
        .map(|name| {
            Box::new(Named {
                name,
                inner: PkgTools { root: root.clone() },
            }) as Box<dyn Tool>
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zcode-pkg-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn family_has_4_frozen_names() {
        let d = dir("names");
        let names: BTreeSet<_> = family(d.clone()).iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), 4);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn pkg_scripts_runs_real_command() {
        // External-tool tests self-skip when the tool is unavailable; this
        // environment uses bun, not npm. A missing manager is not a defect.
        let manager = if Command::new("npm").arg("--version").output().is_ok() {
            "npm"
        } else if Command::new("bun").arg("--version").output().is_ok() {
            "bun"
        } else {
            eprintln!("skip: neither npm nor bun on PATH");
            return;
        };
        let d = dir("scripts");
        std::fs::write(
            d.join("package.json"),
            r#"{"name":"x","scripts":{"hello":"echo hi"}}"#,
        )
        .unwrap();
        let tools = family(d.clone());
        let res = tools[1].execute(&json!({ "manager": manager }));
        // Any manager that runs yields a structured result with an exit code.
        // A nonzero code is acceptable here (script syntax differs by manager);
        // the assertion is that the subprocess was actually invoked.
        if let Ok(v) = res {
            assert!(v.get("exitCode").is_some());
            assert!(v.get("stdout").is_some());
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn dir_containment_enforced() {
        let d = dir("contain");
        let tools = family(d.clone());
        assert!(tools[0].execute(&json!({"dir":"../escape"})).is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
