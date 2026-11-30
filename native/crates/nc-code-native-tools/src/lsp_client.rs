//! A minimal stdio LSP client (JSON-RPC with Content-Length framing), used by
//! `code.lsp` to talk to a real language server (rust-analyzer,
//! typescript-language-server, …). Servers are spawned per call and shut down
//! afterwards; tests self-skip when no server is installed.

use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::{json, Value};

pub struct LspClient {
    _child: Child,
    stdin: Box<dyn Write + Send>,
    reader: BufReader<Box<dyn Read + Send>>,
    next_id: u64,
}

fn path_to_uri(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix('/').unwrap_or(&s);
    format!("file:///{s}")
}

impl LspClient {
    pub fn start(server: &str, root: &Path) -> Result<Self, String> {
        let mut child = Command::new(server)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("lsp spawn {server}: {e}"))?;
        let stdin = child.stdin.take().ok_or("lsp: no stdin")?;
        let stdout = child.stdout.take().ok_or("lsp: no stdout")?;
        let mut c = LspClient {
            _child: child,
            stdin: Box::new(stdin),
            reader: BufReader::new(Box::new(stdout)),
            next_id: 1,
        };
        c.request(
            "initialize",
            json!({
                "processId": std::process::id(),
                "rootUri": path_to_uri(root),
                "capabilities": {}
            }),
        )?;
        c.notify("initialized", json!({}))?;
        Ok(c)
    }

    fn write_framed(&mut self, msg: &Value) -> Result<(), String> {
        let body = serde_json::to_string(msg).map_err(|e| e.to_string())?;
        self.stdin
            .write_all(format!("Content-Length: {}\r\n\r\n{}", body.len(), body).as_bytes())
            .map_err(|e| e.to_string())?;
        self.stdin.flush().map_err(|e| e.to_string())
    }

    pub fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        self.write_framed(&json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params
        }))?;
        loop {
            let msg = read_lsp_message(&mut self.reader)?;
            if msg.get("id").and_then(Value::as_u64) == Some(id) {
                if let Some(err) = msg.get("error") {
                    return Err(format!("lsp error: {err}"));
                }
                return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
            }
            // Server->client notification/request; skip it.
        }
    }

    pub fn notify(&mut self, method: &str, params: Value) -> Result<(), String> {
        self.write_framed(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    pub fn did_open(&mut self, path: &Path, text: &str) -> Result<(), String> {
        let lang = match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
            "rs" => "rust",
            "ts" => "typescript",
            "tsx" => "typescriptreact",
            "js" | "jsx" => "javascript",
            "py" => "python",
            "go" => "go",
            _ => "plaintext",
        };
        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": { "uri": path_to_uri(path), "languageId": lang,
                    "version": 1, "text": text }
            }),
        )
    }

    pub fn shutdown(&mut self) -> Result<(), String> {
        let _ = self.request("shutdown", json!({}));
        let _ = self.notify("exit", json!({}));
        Ok(())
    }
}

fn read_lsp_message(r: &mut dyn Read) -> Result<Value, String> {
    let mut header = String::new();
    loop {
        let mut line = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            let n = r.read(&mut byte).map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("lsp: server closed the stream".to_string());
            }
            if byte[0] == b'\n' {
                break;
            }
            line.push(byte[0]);
        }
        let s = String::from_utf8_lossy(&line)
            .trim_end_matches('\r')
            .to_string();
        if s.is_empty() {
            break;
        }
        header.push_str(&s);
        header.push('\n');
    }
    let len = header
        .lines()
        .find_map(|l| {
            let t = l.trim();
            t.strip_prefix("Content-Length:")
                .and_then(|v| v.trim().parse::<usize>().ok())
        })
        .ok_or_else(|| "lsp: no Content-Length header".to_string())?;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).map_err(|e| e.to_string())?;
    serde_json::from_slice(&buf).map_err(|e| e.to_string())
}

/// Run a set of LSP actions against `file` and return one result per action.
///
/// `line`/`col` are 1-based (converted to LSP's 0-based positions). Actions:
/// hover, definition, references, documentSymbol, implementation.
pub fn run_lsp(
    server: &str,
    root: &Path,
    file: &Path,
    actions: &[String],
    line: usize,
    col: usize,
) -> Result<Value, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("read file: {e}"))?;
    let mut client = LspClient::start(server, root)?;
    client.did_open(file, &text)?;
    // LSP positions are 0-based line + 0-based character.
    let position = json!({ "line": line.saturating_sub(1), "character": col.saturating_sub(1) });
    let uri = path_to_uri(file);
    let td = json!({ "uri": uri });
    let mut out = Vec::new();
    for action in actions {
        let (method, params) = match action.as_str() {
            "hover" => (
                "textDocument/hover",
                json!({ "textDocument": td, "position": position }),
            ),
            "definition" => (
                "textDocument/definition",
                json!({ "textDocument": td, "position": position }),
            ),
            "implementation" => (
                "textDocument/implementation",
                json!({ "textDocument": td, "position": position }),
            ),
            "references" => (
                "textDocument/references",
                json!({ "textDocument": td, "position": position,
                        "context": { "includeDeclaration": false } }),
            ),
            "documentSymbol" => ("textDocument/documentSymbol", json!({ "textDocument": td })),
            other => {
                out.push(json!({ "action": other, "error": "unsupported action" }));
                continue;
            }
        };
        match client.request(method, params) {
            Ok(v) => out.push(json!({ "action": action, "result": v })),
            Err(e) => out.push(json!({ "action": action, "error": e })),
        }
    }
    let _ = client.shutdown();
    Ok(json!({ "file": file.to_string_lossy(), "actions": out }))
}

/// Pick the first installed server that can handle the file's language.
pub fn detect_server(file: &Path) -> Option<&'static str> {
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
    let candidates: &[&str] = match ext {
        "rs" => &["rust-analyzer"],
        "ts" | "tsx" | "js" | "jsx" => &["typescript-language-server", "tsserver"],
        "go" => &["gopls"],
        "py" => &["pyright", "pylsp"],
        _ => &[],
    };
    candidates
        .iter()
        .find(|s| {
            Command::new(s)
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|st| st.success())
                .unwrap_or(false)
        })
        .copied()
}

/// True when the given server binary is usable (used to self-skip tests).
pub fn server_available(server: &str) -> bool {
    Command::new(server)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|st| st.success())
        .unwrap_or(false)
}

pub fn temp_ledger_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("zcode-lsp-{tag}-{}", std::process::id()))
}
