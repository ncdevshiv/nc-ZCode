//! The `fs` read-side tool family — first family ported onto the engine.
//!
//! Enhancement over the SDK's bare `fs.read*`:
//!  - workspace-root containment (no `../` escape) enforced once, here;
//!  - batch reads return per-file errors without aborting (1-50 files);
//!  - byte-range reads return base64 for non-UTF-8 slices;
//!  - single-file line formatting matches the first-party Read tool exactly.
//!
//! Parity: names `fs.read`, `fs.readMany`, `fs.readRange` are all frozen and
//! read-classified in the SDK table. This is a strict enhancement, not a
//! replacement of any write path.

use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};

use crate::engine::Tool;

/// All fs tools share one workspace root; containment is enforced before I/O.
#[derive(Clone)]
pub struct FsTools {
    workspace_root: PathBuf,
}

impl FsTools {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }

    /// Frozen schema uses `path`; the first-party Read tool uses `file_path`.
    /// Accept both so one implementation serves both call shapes.
    fn path_arg(args: &Value) -> Result<&str, String> {
        args.get("path")
            .or_else(|| args.get("file_path"))
            .and_then(Value::as_str)
            .ok_or_else(|| "missing required arg: path".to_string())
    }

    /// Resolve a path against the workspace root, refusing any traversal or
    /// absolute escape. Returns the canonicalised absolute path.
    pub fn resolve(&self, raw: &str) -> Result<PathBuf, String> {
        if raw.trim().is_empty() {
            return Err("path is empty".to_string());
        }
        let candidate = Path::new(raw);
        if candidate.is_absolute() {
            return Err(format!("absolute path refused: {raw}"));
        }
        let mut out = self.workspace_root.clone();
        for comp in candidate.components() {
            match comp {
                Component::Normal(seg) => out.push(seg),
                Component::CurDir => {}
                Component::ParentDir => return Err(format!("path escapes workspace: {raw}")),
                _ => return Err(format!("unsupported path component: {raw}")),
            }
        }
        Ok(out)
    }

    fn read_one(&self, args: &Value) -> Result<Value, String> {
        let raw = Self::path_arg(args)?;
        let path = self.resolve(raw)?;
        let bytes = std::fs::read(&path).map_err(|e| format!("read {raw}: {e}"))?;
        let text = String::from_utf8(bytes).map_err(|e| format!("{raw} is not UTF-8: {e}"))?;
        let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(1) as usize;
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .map(|n| n as usize);
        let lines: Vec<&str> = text.lines().collect();
        let start = offset.saturating_sub(1).min(lines.len());
        let end = match limit {
            Some(n) => start.saturating_add(n).min(lines.len()),
            None => lines.len(),
        };
        let body = lines[start..end]
            .iter()
            .enumerate()
            .map(|(i, line)| format!("{:>6}\t{}", start + i + 1, line))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(json!({ "filePath": raw, "content": body, "totalLines": lines.len() }))
    }

    fn read_many(&self, args: &Value) -> Result<Value, String> {
        let paths = args
            .get("paths")
            .and_then(Value::as_array)
            .ok_or("missing paths")?;
        if paths.is_empty() || paths.len() > 50 {
            return Err("paths must contain 1-50 entries".to_string());
        }
        let results: Vec<Value> = paths
            .iter()
            .map(|p| match p.as_str() {
                Some(raw) => match self.read_one(&json!({ "path": raw })) {
                    Ok(v) => json!({ "filePath": raw, "content": v["content"] }),
                    Err(e) => json!({ "filePath": raw, "error": e }),
                },
                None => json!({ "filePath": Value::Null, "error": "path entry must be a string" }),
            })
            .collect();
        Ok(json!(results))
    }

    fn read_range(&self, args: &Value) -> Result<Value, String> {
        let raw = Self::path_arg(args)?;
        let path = self.resolve(raw)?;
        // Frozen schema uses byteOffset/maxBytes; the first-party Read tool
        // uses {start,end}. Accept both.
        let range = if let Some(r) = args.get("range") {
            r.clone()
        } else {
            let start = args.get("byteOffset").and_then(Value::as_u64).unwrap_or(0);
            let max = args.get("maxBytes").and_then(Value::as_u64).unwrap_or(0);
            json!({ "start": start, "end": start + max })
        };
        let start = range
            .get("start")
            .and_then(Value::as_u64)
            .ok_or("missing range.start")? as usize;
        let end = range
            .get("end")
            .and_then(Value::as_u64)
            .ok_or("missing range.end")? as usize;
        if end < start {
            return Err("range.end must be >= range.start".to_string());
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("read {raw}: {e}"))?;
        let slice = bytes
            .get(start..end.min(bytes.len()))
            .ok_or("range out of bounds")?;
        match std::str::from_utf8(slice) {
            Ok(text) => Ok(json!({ "filePath": raw, "content": text, "encoding": "utf8" })),
            Err(_) => Ok(json!({
                "filePath": raw,
                "content": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, slice),
                "encoding": "base64"
            })),
        }
    }
}

impl Tool for FsTools {
    fn name(&self) -> &'static str {
        // The registry dispatches by family member; this base name is used
        // only when a single tool is registered. `as_tools()` registers all.
        "fs.read"
    }

    fn execute(&self, args: &Value) -> Result<Value, String> {
        self.read_one(args)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// Register all three frozen read-side names against the same containment.
pub fn family(workspace_root: PathBuf) -> Vec<Box<dyn Tool>> {
    #[derive(Clone)]
    struct Named {
        name: &'static str,
        fs: FsTools,
    }
    impl Tool for Named {
        fn name(&self) -> &'static str {
            self.name
        }
        fn execute(&self, args: &Value) -> Result<Value, String> {
            match self.name {
                "fs.read" => self.fs.read_one(args),
                "fs.readMany" => self.fs.read_many(args),
                "fs.readRange" => self.fs.read_range(args),
                other => Err(format!("unsupported fs tool: {other}")),
            }
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }
    vec![
        Box::new(Named {
            name: "fs.read",
            fs: FsTools::new(workspace_root.clone()),
        }),
        Box::new(Named {
            name: "fs.readMany",
            fs: FsTools::new(workspace_root.clone()),
        }),
        Box::new(Named {
            name: "fs.readRange",
            fs: FsTools::new(workspace_root),
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zcode-fs-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(d.join("bin.dat"), [0xFF, 0xFE, 0x00, 0x41]).unwrap();
        d
    }

    #[test]
    fn containment_refuses_traversal_and_absolute() {
        let d = ws("containment");
        let fs = FsTools::new(d.clone());
        assert!(fs.resolve("../secret").is_err());
        assert!(fs.resolve("a/../../secret").is_err());
        assert!(fs.resolve(&d.join("a.txt").to_string_lossy()).is_err());
        assert!(fs.resolve("a.txt").is_ok());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn single_read_formats_lines_and_honours_offset_limit() {
        let d = ws("single");
        let fs = FsTools::new(d.clone());
        let v = fs
            .read_one(&json!({"file_path":"a.txt","offset":2,"limit":1}))
            .unwrap();
        assert_eq!(v["content"], "     2\ttwo");
        assert_eq!(v["totalLines"], 3);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn batch_read_reports_per_file_errors_without_abort() {
        let d = ws("batch");
        let fs = FsTools::new(d.clone());
        let v = fs
            .read_many(&json!({"paths":["a.txt","missing.txt"]}))
            .unwrap();
        let arr = v.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert!(arr[0]["content"].is_string());
        assert!(arr[1]["error"].is_string());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn byte_range_returns_base64_for_non_utf8() {
        let d = ws("range");
        let fs = FsTools::new(d.clone());
        let v = fs
            .read_range(&json!({"file_path":"bin.dat","range":{"start":0,"end":2}}))
            .unwrap();
        assert_eq!(v["encoding"], "base64");
        assert_eq!(v["content"], "//4="); // 0xFF 0xFE
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn family_registers_exactly_three_frozen_names() {
        let d = ws("family");
        let mut names: Vec<_> = family(d.clone()).iter().map(|t| t.name()).collect();
        names.sort_unstable();
        assert_eq!(names, vec!["fs.read", "fs.readMany", "fs.readRange"]);
        for n in &names {
            assert!(
                crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(),
                "{n} not frozen"
            );
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
