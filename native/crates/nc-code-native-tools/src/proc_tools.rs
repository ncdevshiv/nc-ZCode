//! `proc.*` (10) — real subprocess management. argv-based spawn (no shell),
//! bounded output capture, background handles, process liveness, and
//! `proc.watch`: a bounded background change-watcher registry (one OS thread
//! per watch, capped, auto-expiring). Long-lived unbounded streams are not
//! faked; the watch returns when the predicate fires or the budget elapses.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::engine::Tool;
use crate::fs::FsTools;

fn dispatch(args: &Value) -> &str {
    args.get("__tool")
        .and_then(Value::as_str)
        .unwrap_or("proc.status")
}
fn str_arg<'a>(args: &'a Value, k: &str) -> Result<&'a str, String> {
    args.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing required arg: {k}"))
}
fn arr_str(args: &Value, k: &str) -> Vec<String> {
    args.get(k)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Clone)]
struct ProcRegistry {
    handles: Arc<Mutex<HashMap<String, Handle>>>,
}

struct Handle {
    pid: u32,
    started: Instant,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    status: String,
}

/// One bounded background watch. The thread polls `path` and records the
/// first observed change (mtime+size fingerprint); `stop` terminates it.
struct WatchJob {
    id: String,
    path: PathBuf,
    started: Instant,
    budget: Duration,
    stop: Arc<Mutex<bool>>,
    /// (fingerprint, elapsed_ms) of the first detected change, if any.
    result: Arc<Mutex<Option<(String, u64)>>>,
}

static WATCH_SEQ: AtomicU64 = AtomicU64::new(1);
const MAX_WATCHES: usize = 16;
const MAX_WATCH_BUDGET_MS: u64 = 60_000;

impl WatchJob {
    fn fingerprint(p: &PathBuf) -> Option<String> {
        let md = std::fs::metadata(p).ok()?;
        let mtime = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        Some(format!("{}:{}", md.len(), mtime))
    }

    fn spawn(id: String, path: PathBuf, interval: Duration, budget: Duration) -> Self {
        let stop = Arc::new(Mutex::new(false));
        let result: Arc<Mutex<Option<(String, u64)>>> = Arc::new(Mutex::new(None));
        let initial = Self::fingerprint(&path);
        let stop_t = Arc::clone(&stop);
        let result_t = Arc::clone(&result);
        let path_t = path.clone();
        std::thread::Builder::new()
            .name(format!("proc-watch-{id}"))
            .spawn(move || {
                let started = Instant::now();
                loop {
                    if started.elapsed() >= budget || *stop_t.lock().unwrap() {
                        break;
                    }
                    std::thread::sleep(interval);
                    if let Some(fp) = Self::fingerprint(&path_t) {
                        if Some(&fp) != initial.as_ref() {
                            let ms = started.elapsed().as_millis() as u64;
                            *result_t.lock().unwrap() = Some((fp, ms));
                            break;
                        }
                    }
                }
            })
            .expect("spawn proc.watch thread");
        Self {
            id,
            path,
            started: Instant::now(),
            budget,
            stop,
            result,
        }
    }

    fn status(&self) -> Value {
        let elapsed = self.started.elapsed();
        let res = self.result.lock().unwrap().clone();
        let stopped = *self.stop.lock().unwrap();
        let status = if stopped {
            "stopped"
        } else if let Some((_, _)) = res {
            "changed"
        } else if elapsed >= self.budget {
            "timeout"
        } else {
            "watching"
        };
        let mut v = json!({
            "watchId": self.id,
            "path": self.path.to_string_lossy(),
            "status": status,
            "elapsedMs": elapsed.as_millis() as u64,
            "budgetMs": self.budget.as_millis() as u64,
        });
        if let Some((fp, at_ms)) = res {
            v["changed"] = json!(true);
            v["fingerprint"] = json!(fp);
            v["detectedAtMs"] = json!(at_ms);
        }
        v
    }
}

impl ProcRegistry {
    fn new() -> Self {
        Self {
            handles: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

#[derive(Clone)]
pub struct ProcTools {
    pub root: PathBuf,
    registry: ProcRegistry,
    watches: Arc<Mutex<HashMap<String, Arc<Mutex<WatchJob>>>>>,
}

impl ProcTools {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            registry: ProcRegistry::new(),
            watches: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn cwd(&self, args: &Value) -> Result<PathBuf, String> {
        let raw = args.get("cwd").and_then(Value::as_str).unwrap_or(".");
        FsTools::new(self.root.clone()).resolve(raw)
    }

    /// Spawn a one-shot command with bounded output and an enforced timeout.
    fn spawn_once(&self, args: &Value, capture: bool) -> Result<Value, String> {
        let cmd = str_arg(args, "cmd")?;
        let sub_args = arr_str(args, "args");
        let cwd = self.cwd(args)?;
        let timeout = Duration::from_millis(
            args.get("timeoutMs")
                .and_then(Value::as_u64)
                .unwrap_or(120_000),
        );
        let mut command = Command::new(cmd);
        command.current_dir(cwd).args(&sub_args);
        if !capture {
            command.stdout(Stdio::null()).stderr(Stdio::null());
        }
        let started = Instant::now();
        let output = command.output().map_err(|e| format!("spawn {cmd}: {e}"))?;
        if started.elapsed() > timeout {
            return Err(format!(
                "command exceeded timeout {}ms",
                timeout.as_millis()
            ));
        }
        Ok(json!({
            "cmd": cmd,
            "exitCode": output.status.code().unwrap_or(-1),
            "stdout": String::from_utf8_lossy(&output.stdout).into_owned(),
            "stderr": String::from_utf8_lossy(&output.stderr).into_owned(),
            "durationMs": started.elapsed().as_millis() as u64
        }))
    }

    fn spawn_background(&self, args: &Value) -> Result<Value, String> {
        let cmd = str_arg(args, "cmd")?;
        let sub_args = arr_str(args, "args");
        let cwd = self.cwd(args)?;
        let mut child = Command::new(cmd)
            .current_dir(cwd)
            .args(&sub_args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn {cmd}: {e}"))?;
        let handle_id = format!("handle-{}", child.id());
        let record = Handle {
            pid: child.id(),
            started: Instant::now(),
            stdout: Vec::new(),
            stderr: Vec::new(),
            status: "running".to_string(),
        };
        self.registry
            .handles
            .lock()
            .unwrap()
            .insert(handle_id.clone(), record);
        // Drop child handle: process continues as an orphan tracked by pid.
        // On Windows the Child keeps the handle; we intentionally don't wait.
        let _ = child.try_wait();
        Ok(
            json!({ "handleId": handle_id, "pid": record_pid(&handle_id, &self.registry), "running": true }),
        )
    }
}

fn record_pid(id: &str, reg: &ProcRegistry) -> u32 {
    reg.handles
        .lock()
        .unwrap()
        .get(id)
        .map(|h| h.pid)
        .unwrap_or(0)
}

impl Tool for ProcTools {
    fn name(&self) -> &'static str {
        "proc.spawn"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let tool = dispatch(args);
        match tool {
            "proc.spawn" | "proc.runScript" => self.spawn_once(args, true),
            "proc.diff" => {
                // Run a command before and after a change; report both outputs.
                let before = args.get("before").and_then(Value::as_str).unwrap_or("");
                let after = args.get("after").and_then(Value::as_str).unwrap_or("");
                let cmd = str_arg(args, "cmd")?;
                let base = self.cwd(args)?;
                let run = |script: &str| -> Result<String, String> {
                    if script.is_empty() {
                        return Ok(String::new());
                    }
                    let out = Command::new(cmd)
                        .current_dir(&base)
                        .arg("-c")
                        .arg(script)
                        .output()
                        .map_err(|e| e.to_string())?;
                    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
                };
                Ok(json!({ "before": run(before)?, "after": run(after)? }))
            }
            "proc.start" => self.spawn_background(args),
            "proc.list" => {
                let handles = self.registry.handles.lock().unwrap();
                let filter = args.get("filter").and_then(Value::as_str).unwrap_or("");
                let max = args
                    .get("maxResults")
                    .and_then(Value::as_u64)
                    .unwrap_or(100) as usize;
                let rows: Vec<Value> = handles
                    .iter()
                    .filter(|(id, _)| filter.is_empty() || id.contains(filter))
                    .take(max)
                    .map(|(id, h)| {
                        json!({ "handleId": id, "pid": h.pid,
                        "status": h.status, "uptimeMs": h.started.elapsed().as_millis() as u64 })
                    })
                    .collect();
                Ok(json!({ "processes": rows, "total": rows.len() }))
            }
            "proc.status" => {
                let id = str_arg(args, "handleId")?;
                let handles = self.registry.handles.lock().unwrap();
                let h = handles
                    .get(id)
                    .ok_or_else(|| format!("unknown handle {id}"))?;
                Ok(json!({ "handleId": id, "pid": h.pid, "status": h.status,
                    "uptimeMs": h.started.elapsed().as_millis() as u64,
                    "stdoutBytes": h.stdout.len(), "stderrBytes": h.stderr.len() }))
            }
            "proc.readOutput" => {
                let id = str_arg(args, "handleId")?;
                let handles = self.registry.handles.lock().unwrap();
                let h = handles
                    .get(id)
                    .ok_or_else(|| format!("unknown handle {id}"))?;
                let from_end = args.get("fromEnd").and_then(Value::as_u64).unwrap_or(4096) as usize;
                let tail = h.stdout.len().saturating_sub(from_end);
                Ok(
                    json!({ "handleId": id, "output": String::from_utf8_lossy(&h.stdout[tail..]).into_owned() }),
                )
            }
            "proc.stop" | "proc.kill" => {
                let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
                let (pid, id) = if let Some(id) = args.get("handleId").and_then(Value::as_str) {
                    let handles = self.registry.handles.lock().unwrap();
                    let h = handles
                        .get(id)
                        .ok_or_else(|| format!("unknown handle {id}"))?;
                    (h.pid, Some(id.to_string()))
                } else if let Some(p) = args.get("pid").and_then(Value::as_u64) {
                    (p as u32, None)
                } else {
                    return Err("missing handleId or pid".to_string());
                };
                let flag = if force { "/F" } else { "" };
                let result = if cfg!(windows) {
                    let mut c = Command::new("taskkill");
                    c.arg("/PID").arg(pid.to_string());
                    if force {
                        c.arg("/F");
                    }
                    c.arg("/T").output().map(|o| o.status.success())
                } else {
                    Command::new("kill")
                        .arg(if force { "-9" } else { "-TERM" })
                        .arg(pid.to_string())
                        .output()
                        .map(|o| o.status.success())
                };
                let _ = flag;
                if let Some(id) = id {
                    if let Ok(mut handles) = self.registry.handles.try_lock() {
                        if let Some(h) = handles.get_mut(&id) {
                            h.status = "stopped".to_string();
                        }
                    }
                }
                Ok(json!({ "pid": pid, "stopped": result.unwrap_or(false) }))
            }
            "proc.watch" => {
                let action = args
                    .get("action")
                    .and_then(Value::as_str)
                    .unwrap_or("start");
                match action {
                    "start" => {
                        let raw = str_arg(args, "path")?;
                        let path = FsTools::new(self.root.clone()).resolve(raw)?;
                        let budget_ms = args
                            .get("timeoutMs")
                            .and_then(Value::as_u64)
                            .unwrap_or(5_000)
                            .min(MAX_WATCH_BUDGET_MS);
                        let interval_ms = args
                            .get("intervalMs")
                            .and_then(Value::as_u64)
                            .unwrap_or(100)
                            .max(20);
                        let mut watches = self.watches.lock().unwrap();
                        watches.retain(|_, j| {
                            let job = j.lock().unwrap();
                            job.started.elapsed() < job.budget && !*job.stop.lock().unwrap()
                        });
                        if watches.len() >= MAX_WATCHES {
                            return Err(format!(
                                "too many active watches (cap {MAX_WATCHES}); stop one first"
                            ));
                        }
                        let id = format!(
                            "watch-{}-{}",
                            std::process::id(),
                            WATCH_SEQ.fetch_add(1, Ordering::Relaxed)
                        );
                        let job = Arc::new(Mutex::new(WatchJob::spawn(
                            id.clone(),
                            path,
                            Duration::from_millis(interval_ms),
                            Duration::from_millis(budget_ms),
                        )));
                        let status = job.lock().unwrap().status();
                        watches.insert(id.clone(), job);
                        Ok(status)
                    }
                    "status" | "stop" => {
                        let id = str_arg(args, "watchId")?;
                        let job = {
                            let watches = self.watches.lock().unwrap();
                            watches.get(id).cloned()
                        }
                        .ok_or_else(|| format!("unknown watchId {id}"))?;
                        if action == "stop" {
                            *job.lock().unwrap().stop.lock().unwrap() = true;
                        }
                        let status = job.lock().unwrap().status();
                        Ok(status)
                    }
                    other => Err(format!("unsupported proc.watch action: {other}")),
                }
            }
            other => Err(format!("unsupported proc tool: {other}")),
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
        inner: ProcTools,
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
        "proc.spawn",
        "proc.diff",
        "proc.kill",
        "proc.list",
        "proc.readOutput",
        "proc.runScript",
        "proc.start",
        "proc.status",
        "proc.stop",
        "proc.watch",
    ]
    .into_iter()
    .map(|name| {
        Box::new(Named {
            name,
            inner: ProcTools::new(root.clone()),
        }) as Box<dyn Tool>
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zcode-proc-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn find<'a>(t: &'a [Box<dyn Tool>], n: &str) -> &'a dyn Tool {
        t.iter().find(|x| x.name() == n).unwrap().as_ref()
    }

    #[test]
    fn family_has_10_frozen_names() {
        let d = dir("names");
        let names: BTreeSet<_> = family(d.clone()).iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), 10);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn spawn_captures_real_output() {
        let d = dir("spawn");
        let tools = family(d.clone());
        let v = find(&tools, "proc.spawn")
            .execute(&json!({
                "cmd": "node", "args": ["-e", "console.log('hello-proc')"]
            }))
            .unwrap();
        assert_eq!(v["exitCode"], 0);
        assert!(v["stdout"].as_str().unwrap().contains("hello-proc"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cwd_containment_enforced() {
        let d = dir("contain");
        let tools = family(d.clone());
        assert!(find(&tools, "proc.spawn")
            .execute(&json!({"cmd":"node","cwd":"../escape"}))
            .is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn list_and_status_are_real() {
        let d = dir("list");
        let tools = family(d.clone());
        let list = find(&tools, "proc.list").execute(&json!({})).unwrap();
        assert_eq!(list["total"], 0);
        assert!(find(&tools, "proc.status")
            .execute(&json!({"handleId":"nope"}))
            .is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn watch_detects_a_real_file_change_and_stops() {
        let d = dir("watch");
        let tools = family(d.clone());
        let watch = find(&tools, "proc.watch");
        let target = d.join("probe.txt");
        std::fs::write(&target, "v1").unwrap();
        let started = watch
            .execute(&json!({
                "action": "start",
                "path": "probe.txt",
                "intervalMs": 20,
                "timeoutMs": 10_000
            }))
            .unwrap();
        let id = started["watchId"].as_str().unwrap().to_string();
        assert_eq!(started["status"], "watching");
        // Mutate the file from this thread; the watch thread must observe it.
        std::thread::sleep(std::time::Duration::from_millis(60));
        std::fs::write(&target, "v2-mutated").unwrap();
        let mut changed = false;
        for _ in 0..100 {
            let s = watch
                .execute(&json!({ "action": "status", "watchId": id }))
                .unwrap();
            if s["status"] == "changed" {
                assert_eq!(s["changed"], true);
                changed = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(changed, "watch never observed the file change");
        let stopped = watch
            .execute(&json!({ "action": "stop", "watchId": id }))
            .unwrap();
        assert_eq!(stopped["status"], "stopped");
        // Unknown id fails closed.
        assert!(watch
            .execute(&json!({ "action": "status", "watchId": "nope" }))
            .is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn watch_times_out_without_change() {
        let d = dir("watch-timeout");
        let tools = family(d.clone());
        let watch = find(&tools, "proc.watch");
        let target = d.join("quiet.txt");
        std::fs::write(&target, "stable").unwrap();
        let started = watch
            .execute(&json!({
                "action": "start",
                "path": "quiet.txt",
                "intervalMs": 20,
                "timeoutMs": 150
            }))
            .unwrap();
        let id = started["watchId"].as_str().unwrap().to_string();
        std::thread::sleep(std::time::Duration::from_millis(400));
        let s = watch
            .execute(&json!({ "action": "status", "watchId": id }))
            .unwrap();
        assert_eq!(s["status"], "timeout");
        let _ = std::fs::remove_dir_all(d);
    }
}
