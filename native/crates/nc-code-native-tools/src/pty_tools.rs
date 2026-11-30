//! `pty.*` (6) — real PTY via portable-pty (ConPTY on Windows).
//! Sessions are held in a process-wide registry with a bounded output buffer;
//! writes/resizes are synchronous and reads are cursor-based, matching the
//! first-party terminal service's blocking-pool lesson.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde_json::{json, Value};

use crate::engine::Tool;
use crate::fs::FsTools;

struct Session {
    master: Box<dyn portable_pty::MasterPty + Send>,
    _child: Box<dyn portable_pty::Child + Send + Sync>,
    writer: Box<dyn Write + Send>,
    output: Arc<Mutex<Vec<u8>>>,
    cols: u16,
    rows: u16,
}

fn dispatch(a: &Value) -> &str {
    a.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("pty.list")
}
fn str_arg<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {k}"))
}

#[derive(Clone)]
pub struct PtyTools {
    pub root: PathBuf,
    sessions: Arc<Mutex<HashMap<String, Session>>>,
}

impl PtyTools {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn open(&self, a: &Value) -> Result<Value, String> {
        let cmd = str_arg(a, "cmd")?;
        let cols = a.get("cols").and_then(Value::as_u64).unwrap_or(120) as u16;
        let rows = a.get("rows").and_then(Value::as_u64).unwrap_or(32) as u16;
        let cwd = match a.get("cwd").and_then(Value::as_str) {
            Some(p) => FsTools::new(self.root.clone()).resolve(p)?,
            None => self.root.clone(),
        };
        let mut builder = CommandBuilder::new(cmd);
        builder.cwd(cwd);
        if let Some(args) = a.get("args").and_then(Value::as_array) {
            for arg in args {
                if let Some(s) = arg.as_str() {
                    builder.arg(s);
                }
            }
        }
        if let Some(env) = a.get("env").and_then(Value::as_object) {
            for (k, v) in env {
                if let Some(s) = v.as_str() {
                    builder.env(k, s);
                }
            }
        }
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("openpty: {e}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("take_writer: {e}"))?;
        let output = Arc::new(Mutex::new(Vec::new()));
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("clone_reader: {e}"))?;
        {
            let output = Arc::clone(&output);
            std::thread::spawn(move || {
                let mut reader = reader;
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let mut out = output.lock().unwrap();
                            out.extend_from_slice(&buf[..n]);
                            if out.len() > 4 * 1024 * 1024 {
                                let drop = out.len() - 4 * 1024 * 1024;
                                out.drain(..drop);
                            }
                        }
                    }
                }
            });
        }
        let child = pair
            .slave
            .spawn_command(builder)
            .map_err(|e| format!("spawn: {e}"))?;
        let id = format!(
            "pty-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        );
        let session = Session {
            master: pair.master,
            _child: child,
            writer,
            output,
            cols,
            rows,
        };
        self.sessions.lock().unwrap().insert(id.clone(), session);
        Ok(json!({ "ptyId": id, "cols": cols, "rows": rows, "running": true }))
    }
}

impl Tool for PtyTools {
    fn name(&self) -> &'static str {
        "pty.list"
    }
    fn execute(&self, a: &Value) -> Result<Value, String> {
        match dispatch(a) {
            "pty.open" => self.open(a),
            "pty.list" => {
                let sessions = self.sessions.lock().unwrap();
                let list: Vec<Value> = sessions
                    .iter()
                    .map(|(id, s)| {
                        json!({
                            "ptyId": id, "cols": s.cols, "rows": s.rows
                        })
                    })
                    .collect();
                Ok(json!({ "sessions": list, "total": list.len() }))
            }
            "pty.write" => {
                let id = str_arg(a, "ptyId")?;
                let data = str_arg(a, "data")?;
                let mut sessions = self.sessions.lock().unwrap();
                let s = sessions
                    .get_mut(id)
                    .ok_or_else(|| format!("unknown pty {id}"))?;
                s.writer
                    .write_all(data.as_bytes())
                    .map_err(|e| e.to_string())?;
                s.writer.flush().map_err(|e| e.to_string())?;
                Ok(json!({ "ptyId": id, "written": data.len() }))
            }
            "pty.read" => {
                let id = str_arg(a, "ptyId")?;
                let sessions = self.sessions.lock().unwrap();
                let s = sessions
                    .get(id)
                    .ok_or_else(|| format!("unknown pty {id}"))?;
                let cursor = a.get("cursor").and_then(Value::as_u64).unwrap_or(0) as usize;
                let max = a.get("maxBytes").and_then(Value::as_u64).unwrap_or(65536) as usize;
                let out = s.output.lock().unwrap();
                let start = cursor.min(out.len());
                let end = start.saturating_add(max).min(out.len());
                let text = String::from_utf8_lossy(&out[start..end]).into_owned();
                let strip = a.get("stripAnsi").and_then(Value::as_bool).unwrap_or(true);
                let value = if strip { strip_ansi(&text) } else { text };
                Ok(json!({ "ptyId": id, "text": value,
                    "nextByteOffset": end, "eof": end >= out.len() }))
            }
            "pty.resize" => {
                let id = str_arg(a, "ptyId")?;
                let cols = a
                    .get("cols")
                    .and_then(Value::as_u64)
                    .ok_or("missing cols")? as u16;
                let rows = a
                    .get("rows")
                    .and_then(Value::as_u64)
                    .ok_or("missing rows")? as u16;
                let mut sessions = self.sessions.lock().unwrap();
                let s = sessions
                    .get_mut(id)
                    .ok_or_else(|| format!("unknown pty {id}"))?;
                s.master
                    .resize(PtySize {
                        rows,
                        cols,
                        pixel_width: 0,
                        pixel_height: 0,
                    })
                    .map_err(|e| e.to_string())?;
                s.cols = cols;
                s.rows = rows;
                Ok(json!({ "ptyId": id, "cols": cols, "rows": rows }))
            }
            "pty.close" => {
                let id = str_arg(a, "ptyId")?;
                let mut sessions = self.sessions.lock().unwrap();
                sessions
                    .remove(id)
                    .ok_or_else(|| format!("unknown pty {id}"))?;
                Ok(json!({ "ptyId": id, "closed": true }))
            }
            other => Err(format!("unsupported pty tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(&x) = chars.peek() {
                    chars.next();
                    if ('@'..='~').contains(&x) {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn family(root: PathBuf) -> Vec<Box<dyn Tool>> {
    #[derive(Clone)]
    struct Named {
        name: &'static str,
        inner: PtyTools,
    }
    impl Tool for Named {
        fn name(&self) -> &'static str {
            self.name
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn execute(&self, a: &Value) -> Result<Value, String> {
            let mut x = if a.is_object() { a.clone() } else { json!({}) };
            x["__tool"] = json!(self.name);
            self.inner.execute(&x)
        }
    }
    [
        "pty.open",
        "pty.list",
        "pty.write",
        "pty.read",
        "pty.resize",
        "pty.close",
    ]
    .into_iter()
    .map(|n| {
        Box::new(Named {
            name: n,
            inner: PtyTools::new(root.clone()),
        }) as Box<dyn Tool>
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_has_6_frozen_names() {
        let d = std::env::temp_dir().join(format!("zcode-pty-{}", std::process::id()));
        let names: std::collections::BTreeSet<_> =
            family(d.clone()).iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), 6);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
    }

    #[test]
    fn ansi_stripping_removes_sequences() {
        assert_eq!(strip_ansi("\x1b[31mred\x1b[0m"), "red");
        assert_eq!(strip_ansi("plain"), "plain");
    }

    #[test]
    fn pty_list_is_real() {
        let d = std::env::temp_dir().join(format!("zcode-pty-list-{}", std::process::id()));
        let tools = family(d);
        let v = tools[1].execute(&json!({})).unwrap();
        assert_eq!(v["total"], 0);
    }
}
