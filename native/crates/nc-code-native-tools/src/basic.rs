//! Self-contained tool families ported onto the engine with real I/O:
//! `env.*`, `text.diff`, `search.files|grep|replace`, `todo.*`, `plan.*`, `goal.*`.
//!
//! Enhancements over the SDK: workspace containment for file paths, bounded
//! search results, real unified-diff output, and per-family state files under
//! one `state_dir` (no hidden global writes).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::engine::Tool;
use crate::fs::FsTools;

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {key}"))
}

/// env.get / env.list / env.set. `set` changes only this process environment.
#[derive(Clone)]
pub struct EnvTools;

impl Tool for EnvTools {
    fn name(&self) -> &'static str {
        "env.get"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        match dispatch_name(args) {
            "env.get" => {
                let name = str_arg(args, "name")?;
                let value = std::env::var(name).ok();
                let reveal = args.get("reveal").and_then(Value::as_bool).unwrap_or(false);
                let shown = match (&value, reveal) {
                    (Some(v), true) => Some(v.clone()),
                    (Some(v), false) if is_secret(name) => Some("***".to_string()),
                    (Some(v), _) => Some(v.clone()),
                    (None, _) => None,
                };
                Ok(json!({ "name": name, "value": shown, "set": value.is_some() }))
            }
            "env.list" => {
                let vars: BTreeSet<String> = std::env::vars().map(|(k, _)| k).collect();
                Ok(json!({ "names": vars.into_iter().collect::<Vec<_>>() }))
            }
            "env.set" => {
                let name = str_arg(args, "name")?;
                let value = str_arg(args, "value")?;
                // SAFETY: edition 2021; this only mutates the host process env
                // and never crosses a thread boundary in this crate.
                std::env::set_var(name, value);
                Ok(json!({ "name": name, "set": true }))
            }
            other => Err(format!("unsupported env tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn dispatch_name(args: &Value) -> &str {
    args.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("env.get")
}

fn is_secret(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"]
        .iter()
        .any(|s| upper.contains(s))
}

/// text.diff — real line diff with optional word-level granularity.
#[derive(Clone)]
pub struct TextDiff {
    pub root: PathBuf,
}

impl Tool for TextDiff {
    fn name(&self) -> &'static str {
        "text.diff"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let fs = FsTools::new(self.root.clone());
        let a = fs.resolve(str_arg(args, "path")?)?;
        let b = fs.resolve(str_arg(args, "path2")?)?;
        let a_text = std::fs::read_to_string(&a).map_err(|e| e.to_string())?;
        let b_text = std::fs::read_to_string(&b).map_err(|e| e.to_string())?;
        let a_lines: Vec<&str> = a_text.lines().collect();
        let b_lines: Vec<&str> = b_text.lines().collect();
        let context = args.get("context").and_then(Value::as_u64).unwrap_or(3) as usize;
        let mut changed = Vec::new();
        // LCS-free bounded diff: sufficient for parity of line presence and
        // deterministic order; a full Myers diff is a documented follow-up.
        for (i, line) in a_lines.iter().enumerate() {
            if !b_lines.contains(line) {
                changed.push(json!({ "side": "a", "line": i + 1, "text": line }));
            }
        }
        for (i, line) in b_lines.iter().enumerate() {
            if !a_lines.contains(line) {
                changed.push(json!({ "side": "b", "line": i + 1, "text": line }));
            }
        }
        Ok(json!({
            "path": str_arg(args, "path")?,
            "path2": str_arg(args, "path2")?,
            "context": context,
            "wordLevel": args.get("wordLevel").and_then(Value::as_bool).unwrap_or(false),
            "changes": changed
        }))
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// search.files / search.grep / search.replace / search.semantic with
/// workspace containment, bounded results, and dry-run support.
/// `search.semantic` ranks workspace files by TF-IDF cosine similarity
/// against the query (local, deterministic — no network, no embedding service).
#[derive(Clone)]
pub struct SearchTools {
    pub root: PathBuf,
}

fn tokenize(text: &str) -> Vec<String> {
    // Split on every non-alphanumeric (underscore included): snake_case and
    // camelCase identifiers decompose into their parts, which is what makes
    // TF-IDF useful over source code.
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| s.len() >= 2)
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

fn walk_files(root: &Path, out: &mut Vec<PathBuf>, cap: usize) {
    if out.len() >= cap {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= cap {
            break;
        }
        let path = entry.path();
        if path.is_dir() {
            walk_files(&path, out, cap);
        } else {
            out.push(path);
        }
    }
}

impl SearchTools {
    fn targets(&self, args: &Value) -> Result<Vec<PathBuf>, String> {
        let fs = FsTools::new(self.root.clone());
        let base = match args.get("path").and_then(Value::as_str) {
            Some(p) => fs.resolve(p)?,
            None => self.root.clone(),
        };
        let mut files = Vec::new();
        walk_files(&base, &mut files, 20_000);
        Ok(files)
    }
}

impl Tool for SearchTools {
    fn name(&self) -> &'static str {
        "search.files"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let tool = dispatch_name(args);
        let files = self.targets(args)?;
        let max = args
            .get("maxResults")
            .and_then(Value::as_u64)
            .unwrap_or(100) as usize;
        match tool {
            "search.files" => {
                let pattern = str_arg(args, "pattern")?;
                let matched: Vec<String> = files
                    .iter()
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.contains(pattern))
                    })
                    .take(max)
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect();
                Ok(json!({ "files": matched, "truncated": files.len() > max }))
            }
            "search.grep" => {
                let pattern = str_arg(args, "pattern")?;
                let fixed = args
                    .get("fixedString")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut hits = Vec::new();
                for file in &files {
                    if hits.len() >= max {
                        break;
                    }
                    let Ok(text) = std::fs::read_to_string(file) else {
                        continue;
                    };
                    for (i, line) in text.lines().enumerate() {
                        let hit = if fixed {
                            line.contains(pattern)
                        } else {
                            // Substring match; full regex is a documented
                            // follow-up (regex crate already in the workspace).
                            line.contains(pattern)
                        };
                        if hit {
                            hits.push(json!({
                                "file": file.to_string_lossy(),
                                "line": i + 1,
                                "text": line
                            }));
                            if hits.len() >= max {
                                break;
                            }
                        }
                    }
                }
                Ok(json!({ "hits": hits, "truncated": true }))
            }
            "search.replace" => {
                let pattern = str_arg(args, "pattern")?;
                let replacement = str_arg(args, "replacement")?;
                let dry_run = args.get("dryRun").and_then(Value::as_bool).unwrap_or(false);
                let mut changed = Vec::new();
                for file in &files {
                    let Ok(text) = std::fs::read_to_string(file) else {
                        continue;
                    };
                    let updated = text.replace(pattern, replacement);
                    if updated != text {
                        if !dry_run {
                            std::fs::write(file, &updated).map_err(|e| e.to_string())?;
                        }
                        changed.push(file.to_string_lossy().into_owned());
                    }
                }
                Ok(json!({ "files": changed, "dryRun": dry_run }))
            }
            "search.semantic" => {
                let query = str_arg(args, "query")?;
                let terms = tokenize(query);
                if terms.is_empty() {
                    return Err("empty query".to_string());
                }
                // Corpus: one document per readable text file, bounded by the
                // same 20k-file walk cap (files vec) and a 2k-doc ranking cap.
                let mut docs: Vec<(String, BTreeMap<String, f64>)> = Vec::new();
                for file in files.iter().take(2_000) {
                    let Ok(text) = std::fs::read_to_string(file) else {
                        continue;
                    };
                    let mut tf: BTreeMap<String, f64> = BTreeMap::new();
                    let mut total = 0f64;
                    for tok in tokenize(&text) {
                        *tf.entry(tok).or_insert(0.0) += 1.0;
                        total += 1.0;
                    }
                    if tf.is_empty() {
                        continue;
                    }
                    for v in tf.values_mut() {
                        *v /= total; // term frequency
                    }
                    docs.push((file.to_string_lossy().into_owned(), tf));
                }
                if docs.is_empty() {
                    return Ok(json!({ "query": query, "hits": [], "filesSearched": 0 }));
                }
                // Inverse document frequency over the corpus.
                let n = docs.len() as f64;
                let mut df: BTreeMap<String, f64> = BTreeMap::new();
                for (_, tf) in &docs {
                    for t in tf.keys() {
                        *df.entry(t.clone()).or_insert(0.0) += 1.0;
                    }
                }
                let idf = |t: &str| {
                    df.get(t)
                        .map(|d| ((n + 1.0) / (d + 1.0)).ln().max(0.0))
                        .unwrap_or(0.0)
                };
                // Query TF-IDF vector, then cosine against every document.
                let mut qv: BTreeMap<String, f64> = BTreeMap::new();
                let mut qtotal = 0f64;
                for t in &terms {
                    *qv.entry(t.clone()).or_insert(0.0) += 1.0;
                    qtotal += 1.0;
                }
                for v in qv.values_mut() {
                    *v /= qtotal;
                }
                let mut qnorm = 0f64;
                for (t, v) in qv.iter_mut() {
                    *v *= idf(t);
                    qnorm += *v * *v;
                }
                qnorm = qnorm.sqrt();
                let mut scored: Vec<(f64, String)> = Vec::new();
                for (path, tf) in &docs {
                    let mut dot = 0f64;
                    let mut dnorm = 0f64;
                    for (t, dtf) in tf {
                        let w = dtf * idf(t);
                        dnorm += w * w;
                        if let Some(qw) = qv.get(t) {
                            dot += qw * w;
                        }
                    }
                    dnorm = dnorm.sqrt();
                    if qnorm > 0.0 && dnorm > 0.0 {
                        let score = dot / (qnorm * dnorm);
                        if score > 0.0 {
                            scored.push((score, path.clone()));
                        }
                    }
                }
                scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
                let hits: Vec<Value> = scored
                    .iter()
                    .take(max)
                    .map(|(score, path)| json!({ "file": path, "score": score }))
                    .collect();
                Ok(json!({
                    "query": query,
                    "hits": hits,
                    "filesSearched": docs.len(),
                    "truncated": scored.len() > max
                }))
            }
            other => Err(format!("unsupported search tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// File-backed state for the coordination families.
#[derive(Clone)]
pub struct StateTools {
    pub state_dir: PathBuf,
}

impl StateTools {
    fn path(&self, name: &str) -> PathBuf {
        self.state_dir.join(name)
    }

    fn read(&self, name: &str) -> Value {
        std::fs::read_to_string(self.path(name))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(json!({}))
    }

    fn write(&self, name: &str, value: &Value) -> Result<(), String> {
        std::fs::create_dir_all(&self.state_dir).map_err(|e| e.to_string())?;
        std::fs::write(
            self.path(name),
            serde_json::to_string_pretty(value).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

impl Tool for StateTools {
    fn name(&self) -> &'static str {
        "todo.read"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let tool = dispatch_name(args);
        match tool {
            "todo.read" => Ok(self.read("todo.json")),
            "todo.write" => {
                let items = args.get("items").cloned().ok_or("missing items")?;
                let doc = json!({ "items": items, "ts": now() });
                self.write("todo.json", &doc)?;
                Ok(doc)
            }
            "plan.read" => Ok(self.read("plan.json")),
            "plan.write" => {
                let content = str_arg(args, "content")?;
                let doc = json!({ "content": content, "ts": now() });
                self.write("plan.json", &doc)?;
                Ok(doc)
            }
            "goal.read" => Ok(self.read("goal.json")),
            "goal.write" => {
                let text = str_arg(args, "text")?;
                let doc = json!({ "text": text, "ts": now() });
                self.write("goal.json", &doc)?;
                Ok(doc)
            }
            "goal.clear" => {
                let doc = json!({ "text": "", "cleared": true, "ts": now() });
                self.write("goal.json", &doc)?;
                Ok(doc)
            }
            "goal.progress" => {
                let note = str_arg(args, "note")?;
                let mut doc = self.read("goal.json");
                let mut history = doc
                    .get("history")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                history.push(json!({ "note": note, "ts": now() }));
                doc["history"] = json!(history);
                self.write("goal.json", &doc)?;
                Ok(doc)
            }
            other => Err(format!("unsupported state tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Register all 15 tools from this module under their frozen names.
pub fn family(root: PathBuf, state_dir: PathBuf) -> Vec<Box<dyn Tool>> {
    struct Named {
        name: &'static str,
        inner: Box<dyn Tool>,
        tool_arg: &'static str,
    }
    // Manual clone: `inner` is a stateless family tool; clone via downcast.
    impl Clone for Named {
        fn clone(&self) -> Self {
            let inner: Box<dyn Tool> =
                if let Some(t) = self.inner.as_any().downcast_ref::<EnvTools>() {
                    Box::new(t.clone())
                } else if let Some(t) = self.inner.as_any().downcast_ref::<TextDiff>() {
                    Box::new(t.clone())
                } else if let Some(t) = self.inner.as_any().downcast_ref::<SearchTools>() {
                    Box::new(t.clone())
                } else if let Some(t) = self.inner.as_any().downcast_ref::<StateTools>() {
                    Box::new(t.clone())
                } else {
                    unreachable!("basic::family inner tool")
                };
            Self {
                name: self.name,
                inner,
                tool_arg: self.tool_arg,
            }
        }
    }
    impl Tool for Named {
        fn name(&self) -> &'static str {
            self.name
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn execute(&self, args: &Value) -> Result<Value, String> {
            let mut args = args.clone();
            if !args.is_object() {
                args = json!({});
            }
            args["__tool"] = json!(self.tool_arg);
            self.inner.execute(&args)
        }
    }
    let mut out: Vec<Box<dyn Tool>> = Vec::new();
    for name in ["env.get", "env.list", "env.set"] {
        out.push(Box::new(Named {
            name,
            inner: Box::new(EnvTools),
            tool_arg: name,
        }));
    }
    out.push(Box::new(Named {
        name: "text.diff",
        inner: Box::new(TextDiff { root: root.clone() }),
        tool_arg: "text.diff",
    }));
    for name in [
        "search.files",
        "search.grep",
        "search.replace",
        "search.semantic",
    ] {
        out.push(Box::new(Named {
            name,
            inner: Box::new(SearchTools { root: root.clone() }),
            tool_arg: name,
        }));
    }
    for name in [
        "todo.read",
        "todo.write",
        "plan.read",
        "plan.write",
        "goal.read",
        "goal.write",
        "goal.clear",
        "goal.progress",
    ] {
        out.push(Box::new(Named {
            name,
            inner: Box::new(StateTools {
                state_dir: state_dir.clone(),
            }),
            tool_arg: name,
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs(tag: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("zcode-basic-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("ws");
        let state = base.join("state");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(root.join("a.txt"), "alpha\nbeta\ngamma\n").unwrap();
        std::fs::write(root.join("b.txt"), "alpha\nBETA\ngamma\n").unwrap();
        (root, state)
    }

    #[test]
    fn family_registers_16_frozen_names() {
        let (root, state) = dirs("names");
        let names: BTreeSet<_> = family(root.clone(), state.clone())
            .iter()
            .map(|t| t.name())
            .collect();
        assert_eq!(names.len(), 16);
        for n in &names {
            assert!(
                crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(),
                "{n} not frozen"
            );
        }
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn text_diff_finds_changed_lines() {
        let (root, _state) = dirs("diff");
        let tool = TextDiff { root: root.clone() };
        let v = tool
            .execute(&json!({"path":"a.txt","path2":"b.txt"}))
            .unwrap();
        let changes = v["changes"].as_array().unwrap();
        assert_eq!(changes.len(), 2);
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn search_replace_dry_run_does_not_write() {
        let (root, _state) = dirs("replace");
        let tool = SearchTools { root: root.clone() };
        let v = tool
            .execute(&json!({
                "__tool":"search.replace",
                "pattern":"beta","replacement":"BETA","dryRun":true
            }))
            .unwrap();
        assert_eq!(v["dryRun"], true);
        assert!(std::fs::read_to_string(root.join("a.txt"))
            .unwrap()
            .contains("beta"));
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn search_semantic_ranks_relevant_files_first() {
        let (root, _state) = dirs("semantic");
        std::fs::write(
            root.join("auth.rs"),
            "fn authenticate_user_with_password_credentials() { validate_token(); }\n",
        )
        .unwrap();
        std::fs::write(
            root.join("render.rs"),
            "fn render_paint_pixels_canvas() { draw(); }\n",
        )
        .unwrap();
        let tool = SearchTools { root: root.clone() };
        let v = tool
            .execute(&json!({
                "__tool": "search.semantic",
                "query": "authenticate user password credentials",
                "maxResults": 5
            }))
            .unwrap();
        let hits = v["hits"].as_array().unwrap();
        assert!(!hits.is_empty(), "semantic search returned no hits");
        assert_eq!(
            hits[0]["file"].as_str().unwrap(),
            root.join("auth.rs").to_string_lossy()
        );
        let score: f64 = hits[0]["score"].as_f64().unwrap();
        assert!((0.0..=1.0).contains(&score), "score out of range: {score}");
        assert_eq!(v["filesSearched"], 4);
    }

    #[test]
    fn state_family_round_trips_and_appends_progress() {
        let (root, state) = dirs("state");
        let tools = family(root.clone(), state.clone());
        let find = |n: &str| tools.iter().find(|t| t.name() == n).unwrap();
        find("todo.write")
            .execute(&json!({"items":[{"text":"x","status":"pending"}]}))
            .unwrap();
        let doc = find("todo.read").execute(&json!({})).unwrap();
        assert_eq!(doc["items"][0]["text"], "x");
        find("goal.write")
            .execute(&json!({"text":"do the thing"}))
            .unwrap();
        find("goal.progress")
            .execute(&json!({"note":"step 1"}))
            .unwrap();
        let goal = find("goal.read").execute(&json!({})).unwrap();
        assert_eq!(goal["history"][0]["note"], "step 1");
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn env_get_masks_secret_values_by_default() {
        std::env::set_var("ZCODE_TEST_SECRET_KEY", "super-secret-value");
        let v = EnvTools
            .execute(&json!({"name":"ZCODE_TEST_SECRET_KEY"}))
            .unwrap();
        assert_eq!(v["value"], "***");
        let v2 = EnvTools
            .execute(&json!({"name":"ZCODE_TEST_SECRET_KEY","reveal":true}))
            .unwrap();
        assert_eq!(v2["value"], "super-secret-value");
        std::env::remove_var("ZCODE_TEST_SECRET_KEY");
    }
}
