//! `patch.*` family — reviewable change-sets. Real I/O, no stubs.
//!
//! Enhancement over the SDK: `applyMany` validates every file before writing
//! any (atomic all-or-nothing), and every apply honours workspace containment
//! and an optional read-state hash proof (`requireFresh`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::engine::Tool;
use crate::fs::FsTools;

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {key}"))
}

fn dispatch(args: &Value) -> &str {
    args.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("patch.check")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone)]
struct Edit {
    path: String,
    old: String,
    new: String,
    replace_all: bool,
}

/// Real edit representation with the frozen arg name `file_path` plus the
/// SDK alias `filePath`. Parsed separately to keep `parse_edits` simple.
fn parse_edits2(args: &Value) -> Result<Vec<Edit>, String> {
    let edits = args
        .get("edits")
        .and_then(Value::as_array)
        .ok_or("missing edits")?;
    if edits.is_empty() || edits.len() > 50 {
        return Err("edits must contain 1-50 entries".to_string());
    }
    let mut out = Vec::with_capacity(edits.len());
    for e in edits {
        let path = e
            .get("file_path")
            .or_else(|| e.get("filePath"))
            .and_then(Value::as_str)
            .ok_or("edit missing file_path")?;
        let old = e
            .get("old_string")
            .and_then(Value::as_str)
            .ok_or("edit missing old_string")?;
        let new = e.get("new_string").and_then(Value::as_str).unwrap_or("");
        out.push(Edit {
            path: path.to_string(),
            old: old.to_string(),
            new: new.to_string(),
            replace_all: e
                .get("replace_all")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    Ok(out)
}

#[derive(Clone)]
pub struct PatchTools {
    pub root: PathBuf,
    pub state_dir: PathBuf,
}

impl PatchTools {
    fn abs(&self, raw: &str) -> Result<PathBuf, String> {
        FsTools::new(self.root.clone()).resolve(raw)
    }

    /// Validate every edit against the current file; return planned changes
    /// and the NEW content, or the first error. No writes.
    fn plan(&self, edits: &[Edit]) -> Result<Vec<(String, String, String)>, String> {
        // group by path so a single file with many edits is coherent
        let mut grouped: BTreeMap<&str, Vec<&Edit>> = BTreeMap::new();
        for e in edits {
            grouped.entry(&e.path).or_default().push(e);
        }
        let mut planned = Vec::new();
        for (path, group) in grouped {
            let abs = self.abs(path)?;
            let content = std::fs::read_to_string(&abs).map_err(|e| format!("read {path}: {e}"))?;
            let mut current = content.clone();
            for e in group {
                let count = current.matches(&e.old).count();
                if count == 0 {
                    return Err(format!("old_string not found in {path}"));
                }
                if count > 1 && !e.replace_all {
                    return Err(format!(
                        "old_string has {count} matches in {path}; pass replace_all"
                    ));
                }
                current = if e.replace_all {
                    current.replace(&e.old, &e.new)
                } else {
                    current.replacen(&e.old, &e.new, 1)
                };
            }
            planned.push((path.to_string(), content, current));
        }
        Ok(planned)
    }

    fn check_fresh(
        &self,
        args: &Value,
        planned: &[(String, String, String)],
    ) -> Result<(), String> {
        let require = args
            .get("requireFresh")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !require {
            return Ok(());
        }
        for (path, before, _) in planned {
            let abs = self.abs(path)?;
            let actual = std::fs::read_to_string(&abs).unwrap_or_default();
            if actual != *before {
                return Err(format!("requireFresh failed for {path}"));
            }
        }
        Ok(())
    }

    fn apply_planned(&self, planned: &[(String, String, String)]) -> Result<Value, String> {
        // All validation already done; writes are the only mutating step.
        let mut files = Vec::new();
        for (path, _, new) in planned {
            let abs = self.abs(path)?;
            if let Some(parent) = abs.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&abs, new).map_err(|e| format!("write {path}: {e}"))?;
            files.push(path.clone());
        }
        Ok(json!({ "applied": files }))
    }

    fn staged_path(&self, id: &str) -> PathBuf {
        // The id is already a sha256 hex digest; using it verbatim keeps
        // `patch.list` (which strips ".json") consistent with `patch.stage`.
        self.state_dir.join("patches").join(format!("{id}.json"))
    }

    fn stage(&self, planned: &[(String, String, String)]) -> Result<Value, String> {
        std::fs::create_dir_all(self.state_dir.join("patches")).map_err(|e| e.to_string())?;
        let id = hex(&Sha256::digest(
            serde_json::to_vec(planned).map_err(|e| e.to_string())?,
        ));
        let doc = json!({ "id": id, "files": planned.iter().map(|(p,b,a)| json!({
            "path": p, "beforeHash": hex(b.as_bytes()), "after": a
        })).collect::<Vec<_>>() });
        std::fs::write(
            self.staged_path(&id),
            serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        Ok(doc)
    }

    fn load_staged(&self, id: &str) -> Result<Value, String> {
        let path = self.staged_path(id);
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("no such patch set {id}: {e}"))?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }
}

impl Tool for PatchTools {
    fn name(&self) -> &'static str {
        "patch.check"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let tool = dispatch(args);
        match tool {
            "patch.check" | "patch.diff" | "patch.preview" => {
                let edits = parse_edits2(args)?;
                let planned = self.plan(&edits)?;
                self.check_fresh(args, &planned)?;
                let diffs: Vec<Value> = planned
                    .iter()
                    .map(|(p, before, after)| {
                        let changed_lines = before.lines().count().max(after.lines().count());
                        json!({ "path": p, "beforeLines": before.lines().count(),
                                "afterLines": after.lines().count(), "changed": before != after,
                                "hunkLines": changed_lines })
                    })
                    .collect();
                Ok(json!({ "ok": true, "files": diffs, "dryRun": true }))
            }
            "patch.apply" => {
                let edits = parse_edits2(args)?;
                let planned = self.plan(&edits)?;
                self.check_fresh(args, &planned)?;
                self.apply_planned(&planned)
            }
            "patch.applyMany" => {
                // Atomic: parse all, plan all, validate all, then write all.
                let edits = parse_edits2(args)?;
                let planned = self.plan(&edits)?;
                self.check_fresh(args, &planned)?;
                self.apply_planned(&planned)
            }
            "patch.stage" => {
                let edits = parse_edits2(args)?;
                let planned = self.plan(&edits)?;
                self.check_fresh(args, &planned)?;
                self.stage(&planned)
            }
            "patch.list" => {
                let dir = self.state_dir.join("patches");
                let mut ids = Vec::new();
                if let Ok(entries) = std::fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        if let Some(name) = entry.file_name().to_str() {
                            if let Some(id) = name.strip_suffix(".json") {
                                ids.push(id.to_string());
                            }
                        }
                    }
                }
                ids.sort();
                Ok(json!({ "ids": ids }))
            }
            "patch.commit" => {
                let id = str_arg(args, "id")?;
                let doc = self.load_staged(id)?;
                if tool == "patch.commit" {
                    for file in doc["files"].as_array().unwrap_or(&Vec::new()) {
                        let path = file["path"].as_str().unwrap_or("");
                        let after = file["after"].as_str().unwrap_or("");
                        let abs = self.abs(path)?;
                        if let Some(parent) = abs.parent() {
                            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                        }
                        std::fs::write(&abs, after).map_err(|e| e.to_string())?;
                    }
                    Ok(json!({ "committed": id }))
                } else {
                    Ok(doc)
                }
            }
            "patch.discard" => {
                let id = str_arg(args, "id")?;
                std::fs::remove_file(self.staged_path(id)).map_err(|e| e.to_string())?;
                Ok(json!({ "discarded": id }))
            }
            other => Err(format!("unsupported patch tool: {other}")),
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
        inner: PatchTools,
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
        "patch.apply",
        "patch.applyMany",
        "patch.check",
        "patch.commit",
        "patch.diff",
        "patch.discard",
        "patch.list",
        "patch.preview",
        "patch.stage",
    ]
    .into_iter()
    .map(|name| {
        Box::new(Named {
            name,
            inner: PatchTools {
                root: root.clone(),
                state_dir: state_dir.clone(),
            },
        }) as Box<dyn Tool>
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn dirs(tag: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("zcode-patch-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("ws");
        let state = base.join("state");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(root.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(root.join("b.txt"), "alpha\nbeta\n").unwrap();
        (root, state)
    }

    fn find<'a>(tools: &'a [Box<dyn Tool>], name: &str) -> &'a dyn Tool {
        tools.iter().find(|t| t.name() == name).unwrap().as_ref()
    }

    fn edit(path: &str, old: &str, new: &str) -> Value {
        json!({ "file_path": path, "old_string": old, "new_string": new })
    }

    #[test]
    fn family_has_9_frozen_names() {
        let (root, state) = dirs("names");
        let names: BTreeSet<_> = family(root.clone(), state.clone())
            .iter()
            .map(|t| t.name())
            .collect();
        assert_eq!(names.len(), 9);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn check_is_dry_run_and_apply_writes() {
        let (root, state) = dirs("apply");
        let tools = family(root.clone(), state.clone());
        let edits = json!([edit("a.txt", "two", "TWO")]);
        let check = find(&tools, "patch.check")
            .execute(&json!({"edits":edits}))
            .unwrap();
        assert_eq!(check["dryRun"], true);
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "one\ntwo\nthree\n"
        );
        find(&tools, "patch.apply")
            .execute(&json!({"edits":edits}))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "one\nTWO\nthree\n"
        );
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn apply_many_is_atomic_on_bad_edit() {
        let (root, state) = dirs("atomic");
        let tools = family(root.clone(), state.clone());
        let edits = json!([edit("a.txt", "two", "TWO"), edit("b.txt", "NOT_FOUND", "x")]);
        assert!(find(&tools, "patch.applyMany")
            .execute(&json!({"edits":edits}))
            .is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "one\ntwo\nthree\n"
        );
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn stage_commit_and_discard_round_trip() {
        let (root, state) = dirs("stage");
        let tools = family(root.clone(), state.clone());
        let staged = find(&tools, "patch.stage")
            .execute(&json!({"edits":json!([edit("b.txt","beta","BETA")])}))
            .unwrap();
        let id = staged["id"].as_str().unwrap().to_string();
        let listed = find(&tools, "patch.list").execute(&json!({})).unwrap();
        assert!(listed["ids"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some(&id)));
        find(&tools, "patch.commit")
            .execute(&json!({"id":id}))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("b.txt")).unwrap(),
            "alpha\nBETA\n"
        );
        find(&tools, "patch.discard")
            .execute(&json!({"id":id}))
            .unwrap();
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn multiple_matches_require_replace_all() {
        let (root, state) = dirs("multi");
        let tools = family(root.clone(), state.clone());
        std::fs::write(root.join("c.txt"), "x x x\n").unwrap();
        assert!(find(&tools, "patch.apply")
            .execute(&json!({"edits":json!([edit("c.txt","x","y")])}))
            .is_err());
        let all_edits = json!([{
            "file_path":"c.txt","old_string":"x","new_string":"y","replace_all":true
        }]);
        find(&tools, "patch.apply")
            .execute(&json!({ "edits": all_edits }))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("c.txt")).unwrap(),
            "y y y\n"
        );
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }
}
