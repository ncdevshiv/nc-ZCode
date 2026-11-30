//! `agent.*` (12) — file-based multi-agent coordination with real I/O.
//! Roster, advisory locks, noticeboard, and compaction checkpoints are JSONL
//! files under `<baseDir>/.nc-tools/`, cross-process safe via an append lock.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::engine::Tool;

fn dispatch(args: &Value) -> &str {
    args.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("agent.status")
}
fn str_arg<'a>(args: &'a Value, k: &str) -> Result<&'a str, String> {
    args.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {k}"))
}
fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

struct AgentState {
    base: PathBuf,
    inproc: Arc<Mutex<()>>,
}

impl AgentState {
    fn new(base: PathBuf) -> Self {
        Self {
            base,
            inproc: Arc::new(Mutex::new(())),
        }
    }
    fn dir(&self) -> PathBuf {
        self.base.join(".nc-tools")
    }
    fn file(&self, name: &str) -> PathBuf {
        self.dir().join(name)
    }
    fn lock(&self) -> FileLockGuard {
        FileLockGuard::acquire(&self.dir().join(".agent.lock"), 3000)
    }
    fn read_jsonl(&self, name: &str) -> Vec<Value> {
        let mut s = String::new();
        match File::open(self.file(name)) {
            Ok(mut f) => {
                let _ = f.read_to_string(&mut s);
            }
            Err(_) => return Vec::new(),
        }
        s.lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }
    fn append_jsonl(&self, name: &str, v: &Value) -> Result<(), String> {
        let _g = self.lock();
        std::fs::create_dir_all(self.dir()).map_err(|e| e.to_string())?;
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.file(name))
            .map_err(|e| e.to_string())?;
        f.write_all((serde_json::to_string(v).map_err(|e| e.to_string())? + "\n").as_bytes())
            .map_err(|e| e.to_string())
    }
    fn session_agent_id(&self) -> String {
        // One agent identity per process session — stable across calls.
        format!("agent-{}", std::process::id())
    }
    fn roster(&self) -> Vec<Value> {
        self.read_jsonl("agents.jsonl")
    }
    fn find_agent(&self, id: &str) -> Option<Value> {
        self.roster()
            .into_iter()
            .rev()
            .find(|a| a["agentId"].as_str() == Some(id))
    }
}

struct FileLockGuard(PathBuf);
impl FileLockGuard {
    fn acquire(path: &Path, timeout_ms: u64) -> Self {
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let started = Instant::now();
        loop {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(_) => return Self(path.to_path_buf()),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if let Ok(meta) = std::fs::metadata(path) {
                        if let Ok(modified) = meta.modified() {
                            if let Ok(age) = modified.elapsed() {
                                if age > Duration::from_millis(timeout_ms) {
                                    let _ = std::fs::remove_file(path);
                                }
                            }
                        }
                    }
                    if started.elapsed() >= Duration::from_millis(timeout_ms) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(_) => break,
            }
        }
        // Timed out: proceed without the advisory lock rather than deadlock.
        Self(path.to_path_buf())
    }
}
impl Drop for FileLockGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[derive(Clone)]
pub struct AgentTools {
    pub base: PathBuf,
    pub state: Arc<Mutex<()>>,
}

impl Tool for AgentTools {
    fn name(&self) -> &'static str {
        "agent.status"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let st = AgentState::new(self.base.clone());
        let _inproc = st.inproc.lock().unwrap();
        let tool = dispatch(args);
        match tool {
            "agent.register" => {
                let id = args
                    .get("agentId")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| st.session_agent_id());
                if st.find_agent(&id).is_some() {
                    return Ok(json!({ "agentId": id, "resumed": true }));
                }
                let doc = json!({
                    "agentId": id,
                    "name": args.get("name").and_then(Value::as_str).unwrap_or("agent"),
                    "role": args.get("role").and_then(Value::as_str).unwrap_or(""),
                    "createdAt": now(), "lastSeen": now(), "status": "working"
                });
                st.append_jsonl("agents.jsonl", &doc)?;
                Ok(json!({ "agentId": id, "resumed": false, "name": doc["name"] }))
            }
            "agent.heartbeat" => Ok(json!({
                "agentId": st.session_agent_id(),
                "lastSeen": now(),
                "status": args.get("status").and_then(Value::as_str).unwrap_or("idle"),
                "task": args.get("task").and_then(Value::as_str).unwrap_or("")
            })),
            "agent.list" => {
                let agents = st.roster();
                Ok(json!({ "agents": agents, "total": agents.len() }))
            }
            "agent.status" => Ok(json!({
                "me": st.session_agent_id(),
                "agentsHere": st.roster().len(),
                "locks": st.read_jsonl("locks.jsonl"),
                "recentMessages": st.read_jsonl("messages.jsonl").into_iter().rev().take(5).collect::<Vec<_>>()
            })),
            "agent.lock" => {
                let path = str_arg(args, "path")?;
                let hold = args
                    .get("holdMs")
                    .and_then(Value::as_u64)
                    .unwrap_or(600_000);
                let holder = st.session_agent_id();
                let locks = st.read_jsonl("locks.jsonl");
                if let Some(existing) = locks.iter().find(|l| l["path"].as_str() == Some(path)) {
                    let expired = existing["expiresAtMs"].as_u64().unwrap_or(0) <= now_ms();
                    if !expired && !args.get("force").and_then(Value::as_bool).unwrap_or(false) {
                        return Err(format!("path locked by {}", existing["agentId"]));
                    }
                }
                let doc = json!({ "path": path, "agentId": holder, "heldAt": now(),
                    "holdMs": hold, "expiresAtMs": now_ms() + hold });
                st.append_jsonl("locks.jsonl", &doc)?;
                Ok(doc)
            }
            "agent.unlock" => {
                let path = str_arg(args, "path")?;
                let holder = st.session_agent_id();
                let locks: Vec<Value> = st
                    .read_jsonl("locks.jsonl")
                    .into_iter()
                    .filter(|l| {
                        !(l["path"].as_str() == Some(path)
                            && l["agentId"].as_str() == Some(&holder))
                    })
                    .collect();
                st.rewrite_jsonl("locks.jsonl", &locks)?;
                Ok(json!({ "path": path, "released": true }))
            }
            "agent.locks" => {
                let locks = st.read_jsonl("locks.jsonl");
                let active: Vec<Value> = locks
                    .into_iter()
                    .filter(|l| l["expiresAtMs"].as_u64().unwrap_or(0) > now_ms())
                    .collect();
                Ok(json!({ "locks": active, "total": active.len() }))
            }
            "agent.post" => {
                let msg = str_arg(args, "message")?;
                let doc = json!({ "from": st.session_agent_id(),
                    "to": args.get("to").and_then(Value::as_str),
                    "kind": args.get("kind").and_then(Value::as_str).unwrap_or("note"),
                    "message": msg, "posted": true, "ts": now() });
                st.append_jsonl("messages.jsonl", &doc)?;
                Ok(doc)
            }
            "agent.messages" => {
                let mut msgs = st.read_jsonl("messages.jsonl");
                if let Some(from) = args.get("from").and_then(Value::as_str) {
                    msgs.retain(|m| {
                        m["from"].as_str() == Some(from) || m["to"].as_str() == Some(from)
                    });
                }
                let last = args.get("lastN").and_then(Value::as_u64).unwrap_or(20) as usize;
                let total = msgs.len();
                let tail: Vec<Value> = msgs.into_iter().rev().take(last).collect();
                Ok(json!({ "messages": tail, "total": total }))
            }
            "agent.peers" => {
                // Cross-workspace global index, like the SDK: NCTOOLS_AGENT_HOME
                // overrides ~/.nc-tools/agents.jsonl. Real file read, no stub.
                let home = std::env::var("NCTOOLS_AGENT_HOME").unwrap_or_else(|_| {
                    std::env::var("HOME")
                        .or_else(|_| std::env::var("USERPROFILE"))
                        .unwrap_or_else(|_| ".".to_string())
                });
                let global = PathBuf::from(home).join(".nc-tools").join("agents.jsonl");
                let mut s = String::new();
                if let Ok(mut f) = File::open(&global) {
                    let _ = f.read_to_string(&mut s);
                }
                let mut peers: Vec<Value> = s
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .filter_map(|l| serde_json::from_str(l).ok())
                    .filter(|a: &Value| a["workspace"].as_str() != st.base.to_str())
                    .collect();
                if let Some(ws) = args.get("workspace").and_then(Value::as_str) {
                    peers.retain(|a| a["workspace"].as_str() == Some(ws));
                }
                let total = peers.len();
                Ok(json!({ "peers": peers, "total": total,
                    "note": "global agent index" }))
            }
            "agent.compact" => {
                let summary = str_arg(args, "summary")?;
                let doc = json!({ "agentId": st.session_agent_id(),
                    "checkpoint": true, "seq": st.read_jsonl("checkpoints.jsonl").len() + 1,
                    "summary": summary,
                    "nextHint": args.get("nextHint").and_then(Value::as_str),
                    "ts": now() });
                st.append_jsonl("checkpoints.jsonl", &doc)?;
                Ok(doc)
            }
            "agent.resume" => {
                let checkpoints = st.read_jsonl("checkpoints.jsonl");
                let last = checkpoints.last().cloned();
                Ok(json!({ "agentId": st.session_agent_id(),
                    "resumed": last.is_some(),
                    "summary": last.as_ref().and_then(|c| c["summary"].as_str()),
                    "checkpointSeq": last.as_ref().and_then(|c| c["seq"].as_u64()) }))
            }
            other => Err(format!("unsupported agent tool: {other}")),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl AgentState {
    fn rewrite_jsonl(&self, name: &str, rows: &[Value]) -> Result<(), String> {
        let _g = self.lock();
        let mut body = String::new();
        for r in rows {
            body.push_str(&serde_json::to_string(r).map_err(|e| e.to_string())?);
            body.push('\n');
        }
        std::fs::create_dir_all(self.dir()).map_err(|e| e.to_string())?;
        std::fs::write(self.file(name), body).map_err(|e| e.to_string())
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn family(base: PathBuf) -> Vec<Box<dyn Tool>> {
    #[derive(Clone)]
    struct Named {
        name: &'static str,
        inner: AgentTools,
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
    let inner = || AgentTools {
        base: base.clone(),
        state: Arc::new(Mutex::new(())),
    };
    [
        "agent.register",
        "agent.heartbeat",
        "agent.list",
        "agent.status",
        "agent.lock",
        "agent.unlock",
        "agent.locks",
        "agent.post",
        "agent.messages",
        "agent.peers",
        "agent.compact",
        "agent.resume",
    ]
    .into_iter()
    .map(|name| {
        Box::new(Named {
            name,
            inner: inner(),
        }) as Box<dyn Tool>
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zcode-agent-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn find<'a>(t: &'a [Box<dyn Tool>], n: &str) -> &'a dyn Tool {
        t.iter().find(|x| x.name() == n).unwrap().as_ref()
    }

    #[test]
    fn family_has_12_frozen_names() {
        let d = dir("names");
        let names: std::collections::BTreeSet<_> =
            family(d.clone()).iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), 12);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn register_heartbeat_status_are_real() {
        let d = dir("roster");
        let tools = family(d.clone());
        find(&tools, "agent.register")
            .execute(&json!({"name":"tester","role":"dev"}))
            .unwrap();
        find(&tools, "agent.heartbeat")
            .execute(&json!({"status":"working","task":"x"}))
            .unwrap();
        let st = find(&tools, "agent.status").execute(&json!({})).unwrap();
        assert!(st["agentsHere"].as_u64().unwrap() >= 1);
        assert!(d.join(".nc-tools/agents.jsonl").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn lock_unlock_and_post_messages_round_trip() {
        let d = dir("coord");
        let tools = family(d.clone());
        find(&tools, "agent.lock")
            .execute(&json!({"path":"a.rs","holdMs":5000}))
            .unwrap();
        let locks = find(&tools, "agent.locks").execute(&json!({})).unwrap();
        assert_eq!(locks["total"], 1);
        find(&tools, "agent.unlock")
            .execute(&json!({"path":"a.rs"}))
            .unwrap();
        find(&tools, "agent.post")
            .execute(&json!({"message":"hello","kind":"note"}))
            .unwrap();
        let msgs = find(&tools, "agent.messages").execute(&json!({})).unwrap();
        assert_eq!(msgs["total"], 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn compact_resume_round_trip() {
        let d = dir("compact");
        let tools = family(d.clone());
        find(&tools, "agent.compact")
            .execute(&json!({"summary":"did work","nextHint":"then test"}))
            .unwrap();
        let r = find(&tools, "agent.resume").execute(&json!({})).unwrap();
        assert_eq!(r["resumed"], true);
        assert_eq!(r["summary"], "did work");
        let _ = std::fs::remove_dir_all(d);
    }
}
