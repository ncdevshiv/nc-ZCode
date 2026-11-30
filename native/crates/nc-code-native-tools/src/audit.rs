//! Append-only audit log with cross-process safety, rotation, and per-call
//! correlation. Reimplementation of the SDK journal inside this workspace,
//! with `correlation` added so a policy decision and its outcome can be joined.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AuditError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("lock timeout after {0}ms")]
    LockTimeout(u64),
}

/// Keys that let a decision event and its outcome event be joined.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Correlation {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditEvent {
    pub ts: String,
    pub seq: u64,
    pub kind: String,
    pub correlation: Correlation,
    #[serde(flatten)]
    pub fields: Value,
}

pub struct AuditLog {
    pub file_path: PathBuf,
    seq: Arc<Mutex<u64>>,
    lock_path: PathBuf,
    sync: bool,
    inproc: Arc<Mutex<()>>,
    last_written_size: Arc<Mutex<u64>>,
    last_written_seq: Arc<Mutex<u64>>,
    max_bytes: u64,
    keep: usize,
}

impl Clone for AuditLog {
    /// A shared-handle clone: both instances append to the same file with the
    /// same lock path and shared monotonic sequence counters (the counters are
    /// already Arc-Mutex in the original).
    fn clone(&self) -> Self {
        Self {
            file_path: self.file_path.clone(),
            seq: Arc::clone(&self.seq),
            lock_path: self.lock_path.clone(),
            sync: self.sync,
            inproc: Arc::clone(&self.inproc),
            last_written_size: Arc::clone(&self.last_written_size),
            last_written_seq: Arc::clone(&self.last_written_seq),
            max_bytes: self.max_bytes,
            keep: self.keep,
        }
    }
}

impl AuditLog {
    pub fn new(path: PathBuf) -> Result<Self, AuditError> {
        Self::with_rotation(path, false, 0, 1)
    }

    pub fn with_rotation(
        path: PathBuf,
        sync: bool,
        max_bytes: u64,
        keep: usize,
    ) -> Result<Self, AuditError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let keep = keep.max(1);
        let seq = newest_seq(&path, keep);
        let lock_path = path.parent().unwrap_or(Path::new(".")).join(".audit.lock");
        let size_now = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Ok(Self {
            file_path: path,
            seq: Arc::new(Mutex::new(seq)),
            lock_path,
            sync,
            inproc: Arc::new(Mutex::new(())),
            last_written_size: Arc::new(Mutex::new(size_now)),
            last_written_seq: Arc::new(Mutex::new(seq)),
            max_bytes,
            keep,
        })
    }

    /// Append one event. Returns the event as written.
    pub fn append(
        &self,
        kind: &str,
        fields: Value,
        correlation: Correlation,
    ) -> Result<AuditEvent, AuditError> {
        let _inproc = self.inproc.lock().unwrap();
        let _lock = FileLock::acquire(&self.lock_path, 5000)?;
        let current = std::fs::metadata(&self.file_path)
            .map(|m| m.len())
            .unwrap_or(0);
        let cached = *self.last_written_size.lock().unwrap();
        let seq = if cached > 0 && current == cached {
            self.last_written_seq.lock().unwrap().saturating_add(1)
        } else {
            last_seq_in_file(&self.file_path)
                .unwrap_or_else(|| newest_segment_seq(&self.file_path, self.keep))
                .saturating_add(1)
        };
        let event = AuditEvent {
            ts: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            seq,
            kind: kind.to_string(),
            correlation,
            fields,
        };
        let line = serde_json::to_string(&event)? + "\n";
        self.truncate_torn_tail_locked()?;
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file_path)?;
        f.write_all(line.as_bytes())?;
        if self.sync {
            f.sync_data()?;
        }
        drop(f);
        self.rotate_if_full_locked()?;
        let new_size = std::fs::metadata(&self.file_path)
            .map(|m| m.len())
            .unwrap_or(0);
        *self.last_written_size.lock().unwrap() = new_size;
        *self.last_written_seq.lock().unwrap() = seq;
        *self.seq.lock().unwrap() = seq;
        Ok(event)
    }

    /// All parsed events across live file and rotated segments, newest last.
    pub fn events(&self) -> Vec<Value> {
        let mut lines = Vec::new();
        for i in (1..=self.keep).rev() {
            lines.extend(read_lines(&self.segment(i)));
        }
        lines.extend(read_lines(&self.file_path));
        lines
            .iter()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect()
    }

    /// Events sharing a call_id — joins decision + outcome.
    pub fn events_for(&self, call_id: &str) -> Vec<Value> {
        self.events()
            .into_iter()
            .filter(|e| e["correlation"]["callId"].as_str() == Some(call_id))
            .collect()
    }

    /// Last n events via a bounded tail window (256 KiB), with whole-file
    /// fallback when one event is larger than the window.
    pub fn tail(&self, n: usize) -> Vec<Value> {
        let Ok(mut f) = File::open(&self.file_path) else {
            return Vec::new();
        };
        let Ok(len) = f.metadata().map(|m| m.len()) else {
            return Vec::new();
        };
        if len == 0 {
            return Vec::new();
        }
        let window = len.min(256 * 1024);
        let start = len - window;
        if f.seek(SeekFrom::Start(start)).is_err() {
            return Vec::new();
        }
        let mut buf = vec![0u8; window as usize];
        if f.read_exact(&mut buf).is_err() {
            return Vec::new();
        }
        // Lossy conversion survives a window that starts mid-UTF-8 character.
        let text = String::from_utf8_lossy(&buf);
        let mut lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
        if start > 0 && !lines.is_empty() {
            lines.remove(0); // partial first line
        }
        let from = lines.len().saturating_sub(n);
        let recent: Vec<Value> = lines[from..]
            .iter()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .collect();
        if recent.len() >= n {
            return recent;
        }
        let mut all = self.events();
        if all.len() > n {
            all.drain(..all.len() - n);
        }
        all
    }

    fn segment(&self, i: usize) -> PathBuf {
        let mut name = self.file_path.clone().into_os_string();
        name.push(format!(".{i}"));
        PathBuf::from(name)
    }

    fn rotate_if_full_locked(&self) -> Result<(), AuditError> {
        if self.max_bytes == 0 {
            return Ok(());
        }
        let len = match std::fs::metadata(&self.file_path) {
            Ok(m) => m.len(),
            Err(_) => return Ok(()),
        };
        if len < self.max_bytes {
            return Ok(());
        }
        let _ = std::fs::remove_file(self.segment(self.keep));
        for i in (1..self.keep).rev() {
            let from = self.segment(i);
            if from.exists() {
                let _ = std::fs::rename(&from, self.segment(i + 1));
            }
        }
        std::fs::rename(&self.file_path, self.segment(1))?;
        File::create(&self.file_path)?;
        Ok(())
    }

    fn truncate_torn_tail_locked(&self) -> Result<(), AuditError> {
        let Ok(mut f) = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.file_path)
        else {
            return Ok(());
        };
        let len = f.metadata()?.len();
        if len == 0 {
            return Ok(());
        }
        let mut tail = [0u8; 1];
        f.seek(SeekFrom::End(-1))?;
        if f.read_exact(&mut tail).is_err() || tail[0] == b'\n' {
            return Ok(());
        }
        let mut pos = len;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let start = pos.saturating_sub(buf.len() as u64);
            let n = (len - start) as usize;
            f.seek(SeekFrom::Start(start))?;
            if f.read_exact(&mut buf[..n]).is_err() {
                return Ok(());
            }
            if let Some(idx) = buf[..n].iter().rposition(|b| *b == b'\n') {
                f.set_len(start + idx as u64 + 1)?;
                return Ok(());
            }
            if start == 0 {
                f.set_len(0)?;
                return Ok(());
            }
            pos = start;
        }
    }
}

/// Minimal cross-process exclusive lock via O_CREAT|O_EXCL on a lock file.
struct FileLock {
    path: PathBuf,
}

impl FileLock {
    fn acquire(path: &Path, timeout_ms: u64) -> Result<Self, AuditError> {
        let started = Instant::now();
        loop {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(_) => {
                    return Ok(Self {
                        path: path.to_path_buf(),
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // A crashed process can leave a stale lock; reclaim it
                    // after the timeout window.
                    if let Ok(meta) = std::fs::metadata(path) {
                        if let Ok(age) = meta.modified()?.elapsed() {
                            if age > Duration::from_millis(timeout_ms) {
                                let _ = std::fs::remove_file(path);
                            }
                        }
                    }
                    if started.elapsed() >= Duration::from_millis(timeout_ms) {
                        return Err(AuditError::LockTimeout(timeout_ms));
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn read_lines(path: &Path) -> Vec<String> {
    let Ok(mut f) = File::open(path) else {
        return Vec::new();
    };
    let mut buf = String::new();
    if f.read_to_string(&mut buf).is_err() {
        return Vec::new();
    }
    buf.lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

fn last_seq_in_file(path: &Path) -> Option<u64> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    if len == 0 {
        return None;
    }
    let mut window = 64 * 1024u64;
    loop {
        let start = len.saturating_sub(window);
        let mut buf = vec![0u8; (len - start) as usize];
        f.seek(SeekFrom::Start(start)).ok()?;
        f.read_exact(&mut buf).ok()?;
        if let Some(seq) = last_complete_seq(&buf) {
            return Some(seq);
        }
        if start == 0 {
            return None;
        }
        window = (window * 2).min(len);
    }
}

fn newest_segment_seq(path: &Path, keep: usize) -> u64 {
    for i in 1..=keep {
        let mut name = path.to_path_buf().into_os_string();
        name.push(format!(".{i}"));
        if let Some(s) = last_seq_in_file(&PathBuf::from(name)) {
            return s;
        }
    }
    0
}

fn newest_seq(path: &Path, keep: usize) -> u64 {
    last_seq_in_file(path).unwrap_or_else(|| newest_segment_seq(path, keep))
}

fn last_complete_seq(buf: &[u8]) -> Option<u64> {
    let s = String::from_utf8_lossy(buf);
    for line in s.rsplit('\n') {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(line) {
            if let Some(seq) = map.get("seq").and_then(Value::as_u64) {
                return Some(seq);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_path(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("zcode-native-audit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("audit.jsonl")
    }

    #[test]
    fn concurrent_instances_never_collide() {
        let path = temp_path("race");
        let a = AuditLog::new(path.clone()).unwrap();
        let b = AuditLog::new(path.clone()).unwrap();
        let mut seqs = Vec::new();
        for i in 0..8 {
            let log = if i % 2 == 0 { &a } else { &b };
            seqs.push(
                log.append("tool.call", json!({"tool":"t"}), Correlation::default())
                    .unwrap()
                    .seq,
            );
        }
        assert!(seqs.windows(2).all(|w| w[0] < w[1]), "seqs: {seqs:?}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn correlation_joins_decision_and_outcome() {
        let path = temp_path("corr");
        let log = AuditLog::new(path.clone()).unwrap();
        let c = Correlation {
            session_id: Some("s1".into()),
            turn_id: Some("t1".into()),
            call_id: Some("c1".into()),
        };
        log.append("policy.denied", json!({"reason":"mutating"}), c.clone())
            .unwrap();
        log.append("tool.outcome", json!({"ok":false}), c).unwrap();
        let joined = log.events_for("c1");
        assert_eq!(joined.len(), 2);
        assert_eq!(joined[0]["kind"], "policy.denied");
        assert_eq!(joined[1]["kind"], "tool.outcome");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn tail_survives_mid_line_and_mid_character_window() {
        let path = temp_path("tail");
        let mut body = String::new();
        for i in 0..3000u64 {
            body.push_str(&format!("{{\"ts\":\"t\",\"seq\":{i},\"kind\":\"tool.call\",\"correlation\":{{}},\"tool\":\"t\"}}\n"));
        }
        body.push_str(
            "{\"ts\":\"t\",\"seq\":3000,\"kind\":\"tool.call\",\"correlation\":{},\"note\":\"",
        );
        body.push_str(&"é".repeat(300_000));
        body.push_str("\"}\n");
        for i in 3001..3011u64 {
            body.push_str(&format!("{{\"ts\":\"t\",\"seq\":{i},\"kind\":\"tool.call\",\"correlation\":{{}},\"tool\":\"t\"}}\n"));
        }
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, body).unwrap();
        let log = AuditLog::new(path.clone()).unwrap();
        let tail = log.tail(10);
        assert_eq!(tail.len(), 10, "tail: {tail:?}");
        assert_eq!(tail[9]["seq"], json!(3010));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn restart_and_torn_tail_continue_numbering() {
        let path = temp_path("restart");
        {
            let log = AuditLog::new(path.clone()).unwrap();
            log.append("tool.call", json!({}), Correlation::default())
                .unwrap();
        }
        OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"{\"ts\":\"x\",\"seq\":")
            .unwrap();
        let log = AuditLog::new(path.clone()).unwrap();
        let ev = log
            .append("tool.call", json!({}), Correlation::default())
            .unwrap();
        assert_eq!(ev.seq, 2);
        let raw = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<_> = raw.lines().collect();
        assert_eq!(lines.len(), 2, "torn fragment must be gone");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn rotation_bounds_file_and_keeps_sequence_continuity() {
        let path = temp_path("rotate");
        let log = AuditLog::with_rotation(path.clone(), false, 512, 2).unwrap();
        for _ in 0..40 {
            log.append(
                "tool.call",
                json!({"pad":"x".repeat(80)}),
                Correlation::default(),
            )
            .unwrap();
        }
        assert!(std::fs::metadata(&path).unwrap().len() < 512);
        let seqs: Vec<u64> = log
            .events()
            .iter()
            .filter_map(|e| e["seq"].as_u64())
            .collect();
        assert!(seqs.len() < 40, "retention must drop older events");
        assert!(seqs.windows(2).all(|w| w[0] < w[1]), "monotonic: {seqs:?}");
        assert_eq!(*seqs.last().unwrap(), 40);
        let reopened = AuditLog::with_rotation(path.clone(), false, 512, 2).unwrap();
        let next = reopened
            .append("tool.call", json!({}), Correlation::default())
            .unwrap()
            .seq;
        assert!(next > 40, "restart must continue: {next}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
