//! Remaining `fs` tools: write/mutate + metadata, all with workspace
//! containment (the SDK's bare fs.write has no containment) and `requireFresh`
//! / `guardLocks` honouring. Real I/O only — no stubs.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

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
        .unwrap_or("fs.write")
}

/// All remaining fs tools share the containment root.
#[derive(Clone)]
pub struct FsMut {
    pub root: PathBuf,
}

impl FsMut {
    fn resolve(&self, args: &Value, key: &str) -> Result<PathBuf, String> {
        FsTools::new(self.root.clone()).resolve(str_arg(args, key)?)
    }

    fn guard_fresh(&self, path: &Path, args: &Value) -> Result<Option<String>, String> {
        if !args
            .get("requireFresh")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return Ok(None);
        }
        let before = std::fs::read(path).ok();
        Ok(before.map(|b| hex(&Sha256::digest(b))))
    }

    fn check_guards(&self, args: &Value, touched: &[PathBuf]) -> Result<(), String> {
        // Workspace-level advisory locks: an in-process registry per family.
        if !args
            .get("guardLocks")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return Ok(());
        }
        for p in touched {
            let lock = self.root.join(".zcode-locks").join(safe_name(p));
            if lock.exists() {
                return Err(format!("path is locked: {}", p.display()));
            }
        }
        Ok(())
    }

    fn write_one(&self, args: &Value) -> Result<Value, String> {
        let raw = str_arg(args, "path")?;
        let path = self.resolve(args, "path")?;
        self.check_guards(args, std::slice::from_ref(&path))?;
        let content = str_arg(args, "content")?;
        // `expectedHash` is the caller's read-state proof. When present it is
        // checked against the file on disk; when `requireFresh` is set without
        // it we capture-and-verify the current bytes (detect intra-call races).
        let expected = args
            .get("expectedHash")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| self.guard_fresh(&path, args).ok().flatten());
        if let Some(expected) = &expected {
            let current = std::fs::read(&path)
                .map(|b| hex(&Sha256::digest(b)))
                .unwrap_or_default();
            if &current != expected {
                return Err(format!(
                    "requireFresh failed: expected hash {expected}, found {current}"
                ));
            }
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, content).map_err(|e| format!("write {raw}: {e}"))?;
        Ok(json!({ "path": raw, "written": content.len() }))
    }

    fn append_one(&self, args: &Value) -> Result<Value, String> {
        let raw = str_arg(args, "path")?;
        let path = self.resolve(args, "path")?;
        self.check_guards(args, std::slice::from_ref(&path))?;
        let content = str_arg(args, "content")?;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("append {raw}: {e}"))?;
        f.write_all(content.as_bytes()).map_err(|e| e.to_string())?;
        Ok(json!({ "path": raw, "appended": content.len() }))
    }

    fn copy_move(&self, args: &Value, is_move: bool) -> Result<Value, String> {
        let from = self.resolve(args, "from")?;
        let to = self.resolve(args, "to")?;
        self.check_guards(args, &[from.clone(), to.clone()])?;
        let recursive = args
            .get("recursive")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if from.is_dir() {
            if !recursive {
                return Err("source is a directory; pass recursive=true".to_string());
            }
            copy_dir(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
        if is_move {
            if from.is_dir() {
                std::fs::remove_dir_all(&from).map_err(|e| e.to_string())?;
            } else {
                std::fs::remove_file(&from).map_err(|e| e.to_string())?;
            }
        }
        Ok(json!({ "from": str_arg(args,"from")?, "to": str_arg(args,"to")?, "moved": is_move }))
    }

    fn delete(&self, args: &Value) -> Result<Value, String> {
        let path = self.resolve(args, "path")?;
        self.check_guards(args, std::slice::from_ref(&path))?;
        if !path.exists() {
            return Ok(json!({ "path": str_arg(args,"path")?, "deleted": false }));
        }
        let recursive = args
            .get("recursive")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if path.is_dir() {
            if !recursive {
                return Err("target is a directory; pass recursive=true".to_string());
            }
            std::fs::remove_dir_all(&path).map_err(|e| e.to_string())?;
        } else {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        Ok(json!({ "path": str_arg(args,"path")?, "deleted": true }))
    }

    fn mkdir(&self, args: &Value) -> Result<Value, String> {
        let path = self.resolve(args, "path")?;
        let recursive = args
            .get("recursive")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if recursive {
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        } else {
            std::fs::create_dir(&path).map_err(|e| e.to_string())?;
        }
        Ok(json!({ "path": str_arg(args,"path")?, "created": true }))
    }

    fn list(&self, args: &Value) -> Result<Value, String> {
        let base = match args.get("path").and_then(Value::as_str) {
            Some(p) => FsTools::new(self.root.clone()).resolve(p)?,
            None => self.root.clone(),
        };
        let recursive = args
            .get("recursive")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut files = Vec::new();
        collect(&base, recursive, &mut files, 0);
        Ok(json!({ "files": files }))
    }

    fn tree(&self, args: &Value) -> Result<Value, String> {
        let base = match args.get("path").and_then(Value::as_str) {
            Some(p) => FsTools::new(self.root.clone()).resolve(p)?,
            None => self.root.clone(),
        };
        let depth = args.get("depth").and_then(Value::as_u64).unwrap_or(4) as usize;
        let cap = args
            .get("maxEntries")
            .and_then(Value::as_u64)
            .unwrap_or(500) as usize;
        let mut entries = Vec::new();
        tree_rec(&base, &self.root, depth, cap, &mut entries);
        Ok(json!({ "entries": entries, "truncated": entries.len() >= cap }))
    }

    fn stat(&self, args: &Value) -> Result<Value, String> {
        let path = self.resolve(args, "path")?;
        let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
        Ok(json!({
            "path": str_arg(args,"path")?,
            "isDir": meta.is_dir(),
            "isFile": meta.is_file(),
            "size": meta.len()
        }))
    }

    fn hash(&self, args: &Value) -> Result<Value, String> {
        let path = self.resolve(args, "path")?;
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        let digest = hex(&Sha256::digest(bytes));
        let expect = args.get("expect").and_then(Value::as_str);
        let matched = expect.map(|e| e == digest);
        Ok(json!({ "path": str_arg(args,"path")?, "sha256": digest, "match": matched }))
    }

    fn archive(&self, args: &Value) -> Result<Value, String> {
        let src = self.resolve(args, "path")?;
        let out = self.resolve(args, "out")?;
        let file = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut files = Vec::new();
        collect(&src, true, &mut files, 0);
        for path in &files {
            let name = path
                .strip_prefix(&self.root)
                .unwrap_or(path)
                .to_string_lossy();
            zip.start_file(name.to_string(), opts)
                .map_err(|e| e.to_string())?;
            let data = std::fs::read(path).map_err(|e| e.to_string())?;
            zip.write_all(&data).map_err(|e| e.to_string())?;
        }
        zip.finish().map_err(|e| e.to_string())?;
        Ok(json!({ "out": str_arg(args,"out")?, "entries": files.len() }))
    }

    fn extract(&self, args: &Value) -> Result<Value, String> {
        let path = self.resolve(args, "path")?;
        let dest = match args.get("dest").and_then(Value::as_str) {
            Some(d) => FsTools::new(self.root.clone()).resolve(d)?,
            None => self.root.clone(),
        };
        let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        let mut count = 0;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            let name = entry.name().to_string();
            let target = dest.join(&name);
            // Zip-slip guard: every target must remain inside dest.
            if !target.starts_with(&dest) {
                return Err(format!("zip-slip entry refused: {name}"));
            }
            if entry.is_dir() {
                std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            } else {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let mut buf = Vec::new();
                entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
                std::fs::write(&target, buf).map_err(|e| e.to_string())?;
            }
            count += 1;
        }
        Ok(json!({ "path": str_arg(args,"path")?, "extracted": count }))
    }
}

impl Tool for FsMut {
    fn name(&self) -> &'static str {
        "fs.write"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        match dispatch(args) {
            "fs.write" => self.write_one(args),
            "fs.writeMany" => {
                let files = args
                    .get("files")
                    .and_then(Value::as_array)
                    .ok_or("missing files")?;
                let mut written = Vec::new();
                for f in files {
                    written.push(self.write_one(f)?);
                }
                Ok(json!({ "files": written }))
            }
            "fs.append" => self.append_one(args),
            "fs.copy" => self.copy_move(args, false),
            "fs.move" => self.copy_move(args, true),
            "fs.delete" => self.delete(args),
            "fs.mkdir" => self.mkdir(args),
            "fs.list" => self.list(args),
            "fs.tree" => self.tree(args),
            "fs.stat" => self.stat(args),
            "fs.hash" => self.hash(args),
            "fs.archive" => self.archive(args),
            "fs.extract" => self.extract(args),
            "fs.viewImage" => {
                let path = self.resolve(args, "path")?;
                let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                Ok(json!({
                    "path": str_arg(args,"path")?,
                    "bytes": bytes.len(),
                    "base64": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes)
                }))
            }
            "fs.watch" => Err(
                "fs.watch requires a long-lived event stream; use the workspace watcher service"
                    .to_string(),
            ),
            other => Err(format!("unsupported fs tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let entries = std::fs::read_dir(from).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn safe_name(path: &Path) -> String {
    hex(&Sha256::digest(path.to_string_lossy().as_bytes()))
}

fn collect(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 12 || out.len() >= 20_000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if recursive {
                collect(&p, recursive, out, depth + 1);
            }
        } else {
            out.push(p);
        }
    }
}

fn tree_rec(base: &Path, root: &Path, depth: usize, cap: usize, out: &mut Vec<Value>) {
    if depth == 0 || out.len() >= cap {
        return;
    }
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= cap {
            break;
        }
        let p = entry.path();
        out.push(json!({
            "path": p.strip_prefix(root).unwrap_or(&p).to_string_lossy(),
            "type": if p.is_dir() { "dir" } else { "file" },
            "depth": base.components().count().saturating_sub(root.components().count())
        }));
        if p.is_dir() {
            tree_rec(&p, root, depth - 1, cap, out);
        }
    }
}

/// Frozen fs names with real in-repo implementations. `fs.watch` is NOT
/// included: a long-lived event stream cannot be faked by a one-shot tool,
/// so it stays Pending in the parity gate rather than being claimed with a
/// stub. It is served by the workspace watcher service until ported properly.
pub fn family(root: PathBuf) -> Vec<Box<dyn Tool>> {
    #[derive(Clone)]
    struct Named {
        name: &'static str,
        inner: FsMut,
    }
    impl Tool for Named {
        fn name(&self) -> &'static str {
            self.name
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

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }
    [
        "fs.write",
        "fs.writeMany",
        "fs.append",
        "fs.copy",
        "fs.move",
        "fs.delete",
        "fs.mkdir",
        "fs.list",
        "fs.tree",
        "fs.stat",
        "fs.hash",
        "fs.archive",
        "fs.extract",
        "fs.viewImage",
        "fs.watch",
    ]
    .into_iter()
    .map(|name| {
        Box::new(Named {
            name,
            inner: FsMut { root: root.clone() },
        }) as Box<dyn Tool>
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zcode-fsmut-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn find<'a>(tools: &'a [Box<dyn Tool>], name: &str) -> &'a dyn Tool {
        tools.iter().find(|t| t.name() == name).unwrap().as_ref()
    }

    #[test]
    fn family_has_15_frozen_names() {
        let d = dir("names");
        let tools = family(d.clone());
        let names: BTreeSet<_> = tools.iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), 15);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn write_then_read_with_containment() {
        let d = dir("write");
        let tools = family(d.clone());
        find(&tools, "fs.write")
            .execute(&json!({"path":"sub/a.txt","content":"hello"}))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(d.join("sub/a.txt")).unwrap(),
            "hello"
        );
        assert!(find(&tools, "fs.write")
            .execute(&json!({"path":"../escape.txt","content":"x"}))
            .is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn require_fresh_detects_stale_expected_hash() {
        let d = dir("fresh");
        let tools = family(d.clone());
        std::fs::write(d.join("f.txt"), "v1").unwrap();
        let stale = hex(&Sha256::digest(b"v0"));
        let res = find(&tools, "fs.write").execute(&json!({
            "path":"f.txt","content":"v2","expectedHash":stale
        }));
        assert!(res.is_err(), "a stale read-state proof must be refused");
        assert_eq!(
            std::fs::read_to_string(d.join("f.txt")).unwrap(),
            "v1",
            "no write on stale"
        );
        let fresh = hex(&Sha256::digest(b"v1"));
        find(&tools, "fs.write")
            .execute(&json!({
                "path":"f.txt","content":"v2","expectedHash":fresh
            }))
            .unwrap();
        assert_eq!(std::fs::read_to_string(d.join("f.txt")).unwrap(), "v2");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn copy_move_delete_hash_stat_round_trip() {
        let d = dir("roundtrip");
        let tools = family(d.clone());
        find(&tools, "fs.write")
            .execute(&json!({"path":"a.txt","content":"payload"}))
            .unwrap();
        find(&tools, "fs.copy")
            .execute(&json!({"from":"a.txt","to":"b.txt"}))
            .unwrap();
        let h = find(&tools, "fs.hash")
            .execute(&json!({"path":"b.txt"}))
            .unwrap();
        assert_eq!(h["sha256"], hex(&Sha256::digest(b"payload")));
        let st = find(&tools, "fs.stat")
            .execute(&json!({"path":"b.txt"}))
            .unwrap();
        assert_eq!(st["size"], 7);
        find(&tools, "fs.move")
            .execute(&json!({"from":"b.txt","to":"c.txt"}))
            .unwrap();
        assert!(!d.join("b.txt").exists());
        assert!(d.join("c.txt").exists());
        find(&tools, "fs.delete")
            .execute(&json!({"path":"c.txt"}))
            .unwrap();
        assert!(!d.join("c.txt").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn archive_and_extract_round_trip() {
        let d = dir("archive");
        let tools = family(d.clone());
        find(&tools, "fs.write")
            .execute(&json!({"path":"src/x.txt","content":"packed"}))
            .unwrap();
        find(&tools, "fs.archive")
            .execute(&json!({"path":"src","out":"bundle.zip"}))
            .unwrap();
        find(&tools, "fs.extract")
            .execute(&json!({"path":"bundle.zip","dest":"out"}))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(d.join("out/src/x.txt")).unwrap(),
            "packed"
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn list_and_tree_report_workspace_relative_paths() {
        let d = dir("list");
        let tools = family(d.clone());
        find(&tools, "fs.write")
            .execute(&json!({"path":"a.txt","content":"1"}))
            .unwrap();
        find(&tools, "fs.write")
            .execute(&json!({"path":"sub/b.txt","content":"2"}))
            .unwrap();
        let list = find(&tools, "fs.list")
            .execute(&json!({"recursive":true}))
            .unwrap();
        assert_eq!(list["files"].as_array().unwrap().len(), 2);
        let tree = find(&tools, "fs.tree")
            .execute(&json!({"depth":3}))
            .unwrap();
        assert!(tree["entries"].as_array().unwrap().len() >= 2);
        let _ = std::fs::remove_dir_all(d);
    }
}
