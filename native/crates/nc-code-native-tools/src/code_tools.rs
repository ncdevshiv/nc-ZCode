//! `code.symbols` + `code.graph` — real lexical symbol scan (no language
//! server needed). Enhancement: line spans + kind from a single pass; `graph`
//! records word-boundary references from each symbol body to other symbols.
//! `code.lsp` stays Pending (needs a real language server binary).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use regex::Regex;
use serde_json::{json, Value};
use walkdir::WalkDir;

use crate::engine::Tool;
use crate::fs::FsTools;

fn dispatch(args: &Value) -> &str {
    args.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("code.symbols")
}

#[derive(Clone)]
struct Symbol {
    name: String,
    kind: String,
    file: String,
    line: usize,
    end_line: usize,
    body: String,
}

fn scan_file(path: &PathBuf, root: &PathBuf) -> Vec<Symbol> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let pattern = match ext {
        "rs" => {
            r"^\s*(?:pub\s+)?(?:async\s+)?(fn|struct|enum|trait|impl|mod|const|static)\s+([A-Za-z_][A-Za-z0-9_]*)"
        }
        "ts" | "tsx" | "js" | "jsx" => {
            r"^\s*(?:export\s+)?(?:default\s+)?(async\s+)?(function|class|interface|type|const|enum)\s+([A-Za-z_$][A-Za-z0-9_$]*)"
        }
        "py" => r"^\s*(?:async\s+)?(def|class)\s+([A-Za-z_][A-Za-z0-9_]*)",
        _ => return Vec::new(),
    };
    let Ok(re) = Regex::new(pattern) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some(caps) = re.captures(line) {
            let (kind, name) = if ext == "rs" {
                (
                    caps.get(1).map(|m| m.as_str()).unwrap_or("fn"),
                    caps.get(2).map(|m| m.as_str()).unwrap_or(""),
                )
            } else if ext == "py" {
                (
                    caps.get(1).map(|m| m.as_str()).unwrap_or("def"),
                    caps.get(2).map(|m| m.as_str()).unwrap_or(""),
                )
            } else {
                (
                    caps.get(2).map(|m| m.as_str()).unwrap_or("fn"),
                    caps.get(3).map(|m| m.as_str()).unwrap_or(""),
                )
            };
            if name.is_empty() {
                continue;
            }
            // Extend the span by brace/indent tracking (bounded heuristic).
            let mut end = i + 1;
            let base_indent = line.len() - line.trim_start().len();
            while end < lines.len() && end < i + 200 {
                let l = lines[end];
                if !l.trim().is_empty()
                    && l.len() - l.trim_start().len() <= base_indent
                    && !l.trim_start().starts_with('}')
                {
                    break;
                }
                end += 1;
            }
            out.push(Symbol {
                name: name.to_string(),
                kind: kind.to_string(),
                file: path
                    .strip_prefix(root)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .into_owned(),
                line: i + 1,
                end_line: end,
                body: lines[i..end.min(lines.len())].join("\n"),
            });
        }
    }
    out
}

fn collect_symbols(root: &PathBuf) -> Vec<Symbol> {
    let mut out = Vec::new();
    for entry in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() {
            out.extend(scan_file(&entry.path().to_path_buf(), root));
        }
    }
    out
}

#[derive(Clone)]
pub struct CodeTools {
    pub root: PathBuf,
}

impl Tool for CodeTools {
    fn name(&self) -> &'static str {
        "code.symbols"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let tool = dispatch(args);
        let base = match args.get("path").and_then(Value::as_str) {
            Some(p) => FsTools::new(self.root.clone()).resolve(p)?,
            None => self.root.clone(),
        };
        let max = args
            .get("maxResults")
            .and_then(Value::as_u64)
            .unwrap_or(200) as usize;
        let symbols = collect_symbols(&base);
        match tool {
            "code.symbols" => {
                let kind_filter: BTreeSet<String> = args
                    .get("kinds")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                let with_body = args
                    .get("withBody")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let rows: Vec<Value> = symbols
                    .into_iter()
                    .filter(|s| kind_filter.is_empty() || kind_filter.contains(&s.kind))
                    .take(max)
                    .map(|s| {
                        let mut v = json!({ "name": s.name, "kind": s.kind, "file": s.file,
                            "line": s.line, "endLine": s.end_line });
                        if with_body {
                            v["body"] = json!(s.body);
                        }
                        v
                    })
                    .collect();
                Ok(json!({ "symbols": rows, "total": rows.len() }))
            }
            "code.graph" => {
                let max_nodes =
                    args.get("maxNodes").and_then(Value::as_u64).unwrap_or(100) as usize;
                let names: BTreeSet<String> = symbols.iter().map(|s| s.name.clone()).collect();
                let by_name: BTreeMap<&str, &Symbol> =
                    symbols.iter().map(|s| (s.name.as_str(), s)).collect();
                let mut edges = Vec::new();
                for s in symbols.iter().take(max_nodes) {
                    // A reference is a word-boundary occurrence of another
                    // symbol's name inside this symbol's body (excluding self).
                    for other in &names {
                        if other == &s.name {
                            continue;
                        }
                        let re = Regex::new(&format!(r"\b{}\b", regex::escape(other))).ok();
                        if re.is_some_and(|r| r.is_match(&s.body)) {
                            edges.push(json!({ "caller": s.name, "callee": other }));
                        }
                    }
                }
                let nodes: Vec<Value> = by_name
                    .values()
                    .take(max_nodes)
                    .map(|s| {
                        json!({
                            "name": s.name, "kind": s.kind, "file": s.file, "line": s.line
                        })
                    })
                    .collect();
                Ok(json!({ "nodes": nodes, "edges": edges, "nodesTotal": by_name.len() }))
            }
            "code.lsp" => {
                let path = FsTools::new(self.root.clone()).resolve(
                    args.get("path")
                        .and_then(Value::as_str)
                        .ok_or("missing path")?,
                )?;
                let actions: Vec<String> = args
                    .get("actions")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_else(|| vec!["hover".to_string(), "documentSymbol".to_string()]);
                let server = match args.get("server").and_then(Value::as_str) {
                    Some(s) => s.to_string(),
                    None => crate::lsp_client::detect_server(&path)
                        .ok_or_else(|| {
                            "no language server installed for this file type".to_string()
                        })?
                        .to_string(),
                };
                let line = args.get("line").and_then(Value::as_u64).unwrap_or(1) as usize;
                let col = args.get("column").and_then(Value::as_u64).unwrap_or(1) as usize;
                crate::lsp_client::run_lsp(&server, &self.root, &path, &actions, line, col)
            }
            other => Err(format!("unsupported code tool: {other}")),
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
        inner: CodeTools,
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
    ["code.symbols", "code.graph", "code.lsp"]
        .into_iter()
        .map(|name| {
            Box::new(Named {
                name,
                inner: CodeTools { root: root.clone() },
            }) as Box<dyn Tool>
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zcode-code-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("m.rs"),
            "pub fn alpha() {}\nfn beta() { alpha(); }\n",
        )
        .unwrap();
        d
    }
    fn find<'a>(t: &'a [Box<dyn Tool>], n: &str) -> &'a dyn Tool {
        t.iter().find(|x| x.name() == n).unwrap().as_ref()
    }

    #[test]
    fn symbols_finds_real_functions_with_spans() {
        let d = dir("symbols");
        let tools = family(d.clone());
        let v = find(&tools, "code.symbols").execute(&json!({})).unwrap();
        let syms = v["symbols"].as_array().unwrap();
        assert!(syms
            .iter()
            .any(|s| s["name"] == "alpha" && s["kind"] == "fn"));
        assert!(syms.iter().any(|s| s["name"] == "beta"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn graph_records_caller_to_callee_reference() {
        let d = dir("graph");
        let tools = family(d.clone());
        let v = find(&tools, "code.graph").execute(&json!({})).unwrap();
        let edges = v["edges"].as_array().unwrap();
        assert!(edges
            .iter()
            .any(|e| e["caller"] == "beta" && e["callee"] == "alpha"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn path_containment_enforced() {
        let d = dir("contain");
        let tools = family(d.clone());
        assert!(find(&tools, "code.symbols")
            .execute(&json!({"path":"../escape"}))
            .is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
