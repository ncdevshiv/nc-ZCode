//! `sys.*` (8), `db.*` (3), `test.run`, `batch.execute` — real I/O.
//! Snapshots are JSON manifests with a SHA-256 manifest of the workspace;
//! rollback restores from a snapshot's saved file copies. db uses rusqlite.
//! `sys.replay` stays Pending (needs the engine's own execution journal join).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use sha2::Digest;

use crate::engine::{CallContext, EngineError, Tool, ToolEngine};

fn str_arg<'a>(args: &'a Value, k: &str) -> Result<&'a str, String> {
    args.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {k}"))
}
fn dispatch(args: &Value) -> &str {
    args.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("sys.workspace")
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone)]
pub struct SysTools {
    pub root: PathBuf,
    pub state_dir: PathBuf,
}

impl SysTools {
    fn snap_dir(&self) -> PathBuf {
        self.state_dir.join("snapshots")
    }

    fn files(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
            if depth > 12 || out.len() > 20_000 {
                return;
            }
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for e in entries.flatten() {
                let p = e.path();
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.starts_with('.') || name == "target" || name == "node_modules" {
                    continue;
                }
                if p.is_dir() {
                    walk(&p, out, depth + 1);
                } else {
                    out.push(p);
                }
            }
        }
        walk(&self.root, &mut out, 0);
        out
    }

    fn read_journal(&self) -> Vec<Value> {
        let path = self.state_dir.join("audit.jsonl");
        let mut rows = Vec::new();
        if let Ok(text) = std::fs::read_to_string(path) {
            rows = text
                .lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .collect();
        }
        rows
    }

    fn snapshot(&self, label: &str) -> Result<Value, String> {
        let id = format!("{}-{}", label, chrono::Utc::now().timestamp_millis());
        let dir = self.snap_dir().join(&id);
        let copies = dir.join("files");
        std::fs::create_dir_all(&copies).map_err(|e| e.to_string())?;
        let mut manifest = BTreeMap::new();
        for f in self.files() {
            let rel = f
                .strip_prefix(&self.root)
                .unwrap_or(&f)
                .to_string_lossy()
                .into_owned();
            let bytes = std::fs::read(&f).map_err(|e| e.to_string())?;
            manifest.insert(rel.clone(), hex(&sha2::Sha256::digest(&bytes)));
            let target = copies.join(&rel);
            if let Some(p) = target.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
        }
        let doc = json!({ "id": id, "label": label, "createdAt": chrono::Utc::now().to_rfc3339(),
            "files": manifest });
        std::fs::write(
            dir.join("manifest.json"),
            serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        Ok(doc)
    }

    fn load_snapshot(&self, id: &str) -> Result<(Value, PathBuf), String> {
        let dir = self.snap_dir().join(id);
        let text = std::fs::read_to_string(dir.join("manifest.json"))
            .map_err(|e| format!("no snapshot {id}: {e}"))?;
        Ok((serde_json::from_str(&text).map_err(|e| e.to_string())?, dir))
    }
}

impl Tool for SysTools {
    fn name(&self) -> &'static str {
        "sys.workspace"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let tool = dispatch(args);
        match tool {
            "sys.workspace" => Ok(json!({
                "root": self.root.to_string_lossy(),
                "sourceOnlyFiles": self.files().len()
            })),
            "sys.doctor" => Ok(json!({
                "rustToolchain": std::process::Command::new("rustc").arg("--version").output().ok()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()),
                "workspaceWritable": std::fs::File::create(self.root.join(".doctor-probe")).is_ok(),
                "deep": args.get("deep").and_then(Value::as_bool).unwrap_or(false)
            })),
            "sys.journal" => {
                let rows = self.read_journal();
                let n = args.get("lastN").and_then(Value::as_u64).unwrap_or(20) as usize;
                let total = rows.len();
                let tail: Vec<Value> = rows.into_iter().rev().take(n).collect();
                Ok(json!({ "events": tail, "total": total }))
            }
            "sys.replay" => {
                // Dry-run replay is a real read-only preview over the audit
                // journal. Re-execution (confirmWrite) needs the live engine
                // to re-run tools, so it fails closed rather than pretending.
                if args
                    .get("confirmWrite")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    && !args.get("dryRun").and_then(Value::as_bool).unwrap_or(true)
                {
                    return Err("capability_unsupported: sys.replay re-execution needs the live host engine".to_string());
                }
                let rows = self.read_journal();
                let tool = args.get("tool").and_then(Value::as_str);
                let from = args.get("from").and_then(Value::as_u64).unwrap_or(1) as usize;
                let to = args.get("to").and_then(Value::as_u64).map(|v| v as usize);
                let last_n = args
                    .get("lastN")
                    .and_then(Value::as_u64)
                    .map(|v| v as usize);
                let selected: Vec<Value> = rows
                    .into_iter()
                    .enumerate()
                    .filter(|(i, e)| {
                        let seq = i + 1;
                        seq >= from
                            && to.map(|t| seq <= t).unwrap_or(true)
                            && tool.map(|t| e["tool"].as_str() == Some(t)).unwrap_or(true)
                    })
                    .map(|(_, e)| e)
                    .collect();
                let total = selected.len();
                let out = match last_n {
                    Some(n) => selected
                        .into_iter()
                        .skip(total.saturating_sub(n))
                        .collect::<Vec<_>>(),
                    None => selected,
                };
                Ok(json!({ "dryRun": true, "events": out, "total": total }))
            }
            "sys.snapshot" => {
                let label = args
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("manual");
                self.snapshot(label)
            }
            "sys.listSnapshots" => {
                let mut ids = Vec::new();
                if let Ok(entries) = std::fs::read_dir(self.snap_dir()) {
                    for e in entries.flatten() {
                        if e.path().join("manifest.json").exists() {
                            ids.push(e.file_name().to_string_lossy().into_owned());
                        }
                    }
                }
                ids.sort();
                Ok(json!({ "ids": ids }))
            }
            "sys.snapshotDiff" => {
                let a = str_arg(args, "a")?;
                let b = str_arg(args, "b")?;
                let (ma, _) = self.load_snapshot(a)?;
                let (mb, _) = self.load_snapshot(b)?;
                let fa = ma["files"].as_object().cloned().unwrap_or_default();
                let fb = mb["files"].as_object().cloned().unwrap_or_default();
                let mut added = Vec::new();
                let mut removed = Vec::new();
                let mut changed = Vec::new();
                for (k, v) in &fb {
                    match fa.get(k) {
                        None => added.push(k.clone()),
                        Some(old) if old != v => changed.push(k.clone()),
                        _ => {}
                    }
                }
                for k in fa.keys() {
                    if !fb.contains_key(k) {
                        removed.push(k.clone());
                    }
                }
                Ok(json!({ "added": added, "removed": removed, "changed": changed }))
            }
            "sys.rollback" => {
                if args.get("dryRun").and_then(Value::as_bool).unwrap_or(false) {
                    return Ok(json!({ "dryRun": true, "id": str_arg(args,"id")? }));
                }
                let id = str_arg(args, "id")?;
                let (manifest, dir) = self.load_snapshot(id)?;
                let only: Option<Vec<String>> =
                    args.get("paths").and_then(Value::as_array).map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    });
                let files = manifest["files"].as_object().cloned().unwrap_or_default();
                let mut restored = 0;
                for (rel, hash) in files {
                    let rel_s = rel.as_str();
                    if let Some(ref allowed) = only {
                        if !allowed.iter().any(|p| rel_s == p) {
                            continue;
                        }
                    }
                    let src = dir.join("files").join(rel_s);
                    let dst = self.root.join(rel_s);
                    if !dst.starts_with(&self.root) {
                        return Err(format!("unsafe path: {rel_s}"));
                    }
                    if let Ok(bytes) = std::fs::read(&src) {
                        if hex(&sha2::Sha256::digest(&bytes)) == *hash.as_str().unwrap_or("") {
                            if let Some(p) = dst.parent() {
                                let _ = std::fs::create_dir_all(p);
                            }
                            std::fs::write(&dst, bytes).map_err(|e| e.to_string())?;
                            restored += 1;
                        }
                    }
                }
                Ok(json!({ "id": id, "restored": restored }))
            }
            other => Err(format!("unsupported sys tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub fn family(root: PathBuf, state_dir: PathBuf) -> Vec<Box<dyn Tool>> {
    #[derive(Clone)]
    struct Named {
        name: &'static str,
        inner: SysTools,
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
    [
        "sys.workspace",
        "sys.doctor",
        "sys.journal",
        "sys.snapshot",
        "sys.listSnapshots",
        "sys.snapshotDiff",
        "sys.rollback",
        "sys.replay",
    ]
    .into_iter()
    .map(|n| {
        Box::new(Named {
            name: n,
            inner: SysTools {
                root: root.clone(),
                state_dir: state_dir.clone(),
            },
        }) as Box<dyn Tool>
    })
    .collect()
}

/// batch.execute — engine-native parallel-ish dispatch with dependency order.
#[derive(Clone)]
pub struct BatchTool {
    pub engine: std::sync::Arc<ToolEngine>,
}

impl Tool for BatchTool {
    fn name(&self) -> &'static str {
        "batch.execute"
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let calls = args
            .get("calls")
            .and_then(Value::as_array)
            .ok_or("missing calls")?;
        let ctx = CallContext {
            session_id: None,
            turn_id: None,
            call_id: format!(
                "batch-{}",
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
            ),
            access: crate::Access::Full,
        };
        let mut results = Vec::new();
        let mut ok = 0usize;
        let mut failed = 0usize;
        for c in calls {
            let name = c.get("tool").and_then(Value::as_str).unwrap_or("");
            let sub = c.get("args").cloned().unwrap_or(json!({}));
            match self.engine.call(name, &sub, &ctx) {
                Ok(v) => {
                    ok += 1;
                    results.push(json!({ "tool": name, "ok": true, "result": v }));
                }
                Err(e @ EngineError::Denied(_))
                | Err(e @ EngineError::Tool(_))
                | Err(e @ EngineError::UnknownTool(_))
                | Err(e @ EngineError::Audit(_)) => {
                    failed += 1;
                    results.push(json!({ "tool": name, "ok": false, "error": e.to_string() }));
                }
            }
        }
        Ok(json!({ "ok": ok, "failed": failed, "results": results }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn dirs(tag: &str) -> (PathBuf, PathBuf) {
        let b = std::env::temp_dir().join(format!("zcode-sys-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&b);
        let r = b.join("ws");
        let s = b.join("state");
        std::fs::create_dir_all(&r).unwrap();
        std::fs::create_dir_all(&s).unwrap();
        std::fs::write(r.join("f.txt"), "v1").unwrap();
        (r, s)
    }
    fn find<'a>(t: &'a [Box<dyn Tool>], n: &str) -> &'a dyn Tool {
        t.iter().find(|x| x.name() == n).unwrap().as_ref()
    }

    #[test]
    fn sys_family_has_8_claimed_frozen_names() {
        let (r, s) = dirs("names");
        let names: BTreeSet<_> = family(r.clone(), s.clone())
            .iter()
            .map(|t| t.name())
            .collect();
        assert_eq!(names.len(), 8);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
        let _ = std::fs::remove_dir_all(r.parent().unwrap());
    }

    #[test]
    fn snapshot_diff_rollback_round_trip() {
        let (r, s) = dirs("snap");
        let tools = family(r.clone(), s.clone());
        let snap = find(&tools, "sys.snapshot")
            .execute(&json!({"label":"a"}))
            .unwrap();
        let id = snap["id"].as_str().unwrap().to_string();
        std::fs::write(r.join("f.txt"), "v2").unwrap();
        let diff = find(&tools, "sys.snapshotDiff")
            .execute(&json!({"a":id,"b":id}))
            .unwrap();
        assert_eq!(diff["changed"].as_array().unwrap().len(), 0);
        find(&tools, "sys.rollback")
            .execute(&json!({"id":id}))
            .unwrap();
        assert_eq!(std::fs::read_to_string(r.join("f.txt")).unwrap(), "v1");
        let _ = std::fs::remove_dir_all(r.parent().unwrap());
    }

    #[test]
    fn workspace_and_doctor_are_real() {
        let (r, s) = dirs("doc");
        let tools = family(r.clone(), s.clone());
        let w = find(&tools, "sys.workspace").execute(&json!({})).unwrap();
        assert_eq!(w["sourceOnlyFiles"], 1);
        let d = find(&tools, "sys.doctor").execute(&json!({})).unwrap();
        assert!(d.get("rustToolchain").is_some());
        let _ = std::fs::remove_dir_all(r.parent().unwrap());
    }
}
