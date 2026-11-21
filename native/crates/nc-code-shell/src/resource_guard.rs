//! Active resource-leak guard for the ZCode desktop shell.
//!
//! The Electron-era resource manager was read-only: it showed what was already
//! leaking. This module closes the loop. Every `intervalSec` it:
//!   1. scans the OS process table for headless browser roots whose command line
//!      points at an `nc-bws-*` profile (the `nc-tools` browser fleet),
//!   2. finds `nc-bws-*` temp profiles with no live process,
//!   3. finds idle `app-server --stdio` ZCode hosts with no children,
//!   4. writes a JSONL trace and optionally reaps the stale process trees.
//!
//! Defaults are conservative: browser profiles idle for 30 minutes and hosts
//! idle for 60 minutes. `ZCODE_RESOURCE_GUARD=0` disables the guard;
//! `ZCODE_RESOURCE_GUARD_REAP_HOSTS=1` additionally reaps idle app-servers.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sysinfo::System;
use tauri::{AppHandle, Manager};

const DEFAULT_INTERVAL_SEC: u64 = 60;
const DEFAULT_BROWSER_IDLE_MIN: u64 = 30;
const DEFAULT_HOST_IDLE_MIN: u64 = 60;
const DEFAULT_LOG_FILE: &str = "resource-guard.jsonl";
const TEMP_PREFIX: &str = "nc-bws-";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GuardConfig {
    pub enabled: bool,
    pub interval_sec: u64,
    pub browser_idle_min: u64,
    pub host_idle_min: u64,
    pub reap_browsers: bool,
    pub reap_hosts: bool,
    pub log_file: String,
}

impl Default for GuardConfig {
    fn default() -> Self {
        Self {
            enabled: env_bool("ZCODE_RESOURCE_GUARD", true),
            interval_sec: env_u64("ZCODE_RESOURCE_GUARD_INTERVAL_SEC", DEFAULT_INTERVAL_SEC)
                .max(10),
            browser_idle_min: env_u64(
                "ZCODE_RESOURCE_GUARD_BROWSER_IDLE_MIN",
                DEFAULT_BROWSER_IDLE_MIN,
            ),
            host_idle_min: env_u64("ZCODE_RESOURCE_GUARD_HOST_IDLE_MIN", DEFAULT_HOST_IDLE_MIN),
            reap_browsers: env_bool("ZCODE_RESOURCE_GUARD_REAP_BROWSERS", true),
            reap_hosts: env_bool("ZCODE_RESOURCE_GUARD_REAP_HOSTS", false),
            log_file: std::env::var("ZCODE_RESOURCE_GUARD_LOG")
                .unwrap_or_else(|_| DEFAULT_LOG_FILE.to_string()),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LeakCandidate {
    /// None for a temp-profile candidate (no process to kill).
    pub pid: Option<u32>,
    pub name: String,
    /// `headless-browser`, `temp-profile`, or `idle-host`.
    pub kind: String,
    pub age_min: u64,
    pub memory_bytes: u64,
    pub command_line: String,
    /// `reap`, `delete`, or `trace`.
    pub action: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GuardSnapshot {
    pub at: String,
    pub candidates: Vec<LeakCandidate>,
    pub reaped: usize,
    pub deleted: usize,
    pub config: GuardConfig,
}

#[derive(Default)]
pub struct ResourceGuardState {
    last_scan: Mutex<Option<GuardSnapshot>>,
}

impl ResourceGuardState {
    pub fn snapshot(&self) -> GuardSnapshot {
        self.last_scan
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
            .unwrap_or_default()
    }
}

fn env_bool(name: &str, default: bool) -> bool {
    match std::env::var(name) {
        Ok(value) => !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "no" | "off"
        ),
        Err(_) => default,
    }
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(default)
}

fn now_iso() -> String {
    chrono::Local::now().to_rfc3339()
}

fn process_cmdline(process: &sysinfo::Process) -> String {
    process
        .cmd()
        .iter()
        .map(|arg| arg.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A headless browser root is an Edge/Chrome process whose command line points
/// at an `nc-bws-*` profile. Normal user Edge/Chrome never has that prefix.
pub fn is_headless_browser(name: &str, cmd: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    (lower.contains("msedge") || lower.contains("chrome") || lower.contains("chromium"))
        && cmd.contains(TEMP_PREFIX)
}

/// ZCode app-server child processes: `ZCode.exe ... app-server --stdio`.
pub fn is_zcode_app_server(name: &str, cmd: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    (lower.contains("zcode") || lower.contains("nc-code"))
        && cmd.contains("app-server")
        && cmd.contains("--stdio")
}

/// Extract `--user-data-dir=<path>` from a command line. The value ends at a
/// quote or whitespace, whichever comes first.
pub fn extract_profile(cmd: &str) -> Option<PathBuf> {
    let marker = "--user-data-dir=";
    let start = cmd.find(marker)? + marker.len();
    let rest = &cmd[start..];
    let end = rest
        .find(|ch: char| ch == '"' || ch.is_whitespace())
        .unwrap_or(rest.len());
    let value = rest[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(PathBuf::from(value))
    }
}

fn age_min(start_time_secs: u64, now_secs: u64) -> u64 {
    now_secs.saturating_sub(start_time_secs) / 60
}

fn path_age_min(path: &Path) -> Option<u64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let elapsed = modified.elapsed().ok()?;
    Some(elapsed.as_secs() / 60)
}

/// Pure scan: returns candidates without reaping. The caller decides whether to
/// act, which keeps the policy testable and the trace auditable.
pub fn scan(system: &System, cfg: &GuardConfig, self_pid: u32) -> Vec<LeakCandidate> {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut candidates = Vec::new();

    for process in system.processes().values() {
        let pid = process.pid().as_u32();
        if pid == self_pid {
            continue;
        }
        let name = process.name().to_string_lossy().to_string();
        let cmd = process_cmdline(process);
        let started = age_min(process.start_time(), now_secs);

        if is_headless_browser(&name, &cmd) {
            let profile = extract_profile(&cmd);
            let stale = profile
                .as_ref()
                .and_then(|path| path_age_min(path))
                .map(|minutes| minutes >= cfg.browser_idle_min)
                .unwrap_or_else(|| started >= cfg.browser_idle_min);
            if stale {
                candidates.push(LeakCandidate {
                    pid: Some(pid),
                    name,
                    kind: "headless-browser".to_string(),
                    age_min: started,
                    memory_bytes: process.memory(),
                    command_line: cmd,
                    action: if cfg.reap_browsers {
                        "reap".to_string()
                    } else {
                        "trace".to_string()
                    },
                    detail: format!(
                        "profile {}",
                        profile
                            .as_ref()
                            .map(|path| path.display().to_string())
                            .unwrap_or_default()
                    ),
                });
            }
            continue;
        }

        if is_zcode_app_server(&name, &cmd) {
            let process_pid = process.pid();
            let has_children = system
                .processes()
                .values()
                .any(|candidate| candidate.parent() == Some(process_pid));
            if !has_children && started >= cfg.host_idle_min {
                candidates.push(LeakCandidate {
                    pid: Some(pid),
                    name,
                    kind: "idle-host".to_string(),
                    age_min: started,
                    memory_bytes: process.memory(),
                    command_line: cmd,
                    action: if cfg.reap_hosts {
                        "reap".to_string()
                    } else {
                        "trace".to_string()
                    },
                    detail: "no child processes".to_string(),
                });
            }
        }
    }

    if let Ok(entries) = fs::read_dir(std::env::temp_dir()) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with(TEMP_PREFIX) {
                continue;
            }
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let live = system.processes().values().any(|process| {
                process
                    .cmd()
                    .iter()
                    .any(|arg| arg.to_string_lossy().contains(&name))
            });
            if live {
                continue;
            }
            let Some(minutes) = path_age_min(&path) else {
                continue;
            };
            if minutes < cfg.browser_idle_min {
                continue;
            }
            candidates.push(LeakCandidate {
                pid: None,
                name,
                kind: "temp-profile".to_string(),
                age_min: minutes,
                memory_bytes: 0,
                command_line: path.display().to_string(),
                action: if cfg.reap_browsers {
                    "delete".to_string()
                } else {
                    "trace".to_string()
                },
                detail: path.display().to_string(),
            });
        }
    }

    candidates.sort_by(|left, right| {
        right
            .memory_bytes
            .cmp(&left.memory_bytes)
            .then_with(|| left.pid.cmp(&right.pid))
    });
    candidates
}

fn reap_pid(pid: u32) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill")
            .arg("-TERM")
            .arg(pid.to_string())
            .status();
        std::process::Command::new("kill")
            .arg("-KILL")
            .arg(pid.to_string())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
}

fn delete_profile(path: &Path) -> bool {
    fs::remove_dir_all(path).is_ok()
}

fn append_jsonl(path: &Path, snapshot: &GuardSnapshot) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    if let Ok(line) = serde_json::to_string(snapshot) {
        let _ = writeln!(file, "{line}");
    }
}

fn log_path(app: &AppHandle, cfg: &GuardConfig) -> PathBuf {
    let configured = PathBuf::from(&cfg.log_file);
    if configured.is_absolute() {
        return configured;
    }
    app.path()
        .app_data_dir()
        .map(|dir| dir.join(&configured))
        .unwrap_or_else(|_| std::env::temp_dir().join(configured))
}

/// One scan for `--resource-guard-selftest`; does not reap or write a log.
pub fn selftest() -> GuardSnapshot {
    let cfg = GuardConfig::default();
    let mut system = System::new();
    system.refresh_all();
    let candidates = scan(&system, &cfg, std::process::id());
    GuardSnapshot {
        at: now_iso(),
        candidates,
        reaped: 0,
        deleted: 0,
        config: cfg,
    }
}

/// Start the periodic guard. The first scan runs immediately, then every
/// `intervalSec`. The task is intentionally best-effort: a scan error is
/// logged and the next tick tries again.
pub fn start(app: AppHandle) {
    let cfg = GuardConfig::default();
    if !cfg.enabled {
        eprintln!("[resource-guard] disabled");
        return;
    }
    let log_path = log_path(&app, &cfg);
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut system = System::new();
        loop {
            system.refresh_all();
            let candidates = scan(&system, &cfg, std::process::id());
            let mut reaped = 0;
            let mut deleted = 0;
            for candidate in &candidates {
                match candidate.action.as_str() {
                    "reap" => {
                        if let Some(pid) = candidate.pid {
                            if reap_pid(pid) {
                                reaped += 1;
                            }
                        }
                    }
                    "delete" => {
                        if candidate.pid.is_none()
                            && delete_profile(Path::new(&candidate.command_line))
                        {
                            deleted += 1;
                        }
                    }
                    _ => {}
                }
            }
            let snapshot = GuardSnapshot {
                at: now_iso(),
                candidates,
                reaped,
                deleted,
                config: cfg.clone(),
            };
            if let Some(state) = handle.try_state::<ResourceGuardState>() {
                if let Ok(mut guard) = state.inner().last_scan.lock() {
                    *guard = Some(snapshot.clone());
                }
            }
            append_jsonl(&log_path, &snapshot);
            if !snapshot.candidates.is_empty() || snapshot.reaped > 0 || snapshot.deleted > 0 {
                eprintln!(
                    "[resource-guard] candidates={} reaped={} deleted={} log={}",
                    snapshot.candidates.len(),
                    snapshot.reaped,
                    snapshot.deleted,
                    log_path.display()
                );
            }
            tokio::time::sleep(Duration::from_secs(cfg.interval_sec)).await;
        }
    });
}

#[tauri::command]
pub fn resource_guard_snapshot(state: tauri::State<'_, ResourceGuardState>) -> GuardSnapshot {
    state.snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_leaked_headless_edge_but_not_normal_edge() {
        assert!(is_headless_browser(
            "msedge.exe",
            "--remote-debugging-port=59600 --user-data-dir=C:\\Temp\\nc-bws-70184-5 --headless=new"
        ));
        assert!(!is_headless_browser(
            "msedge.exe",
            "--no-startup-window /prefetch:5"
        ));
        assert!(!is_headless_browser(
            "chrome.exe",
            "--user-data-dir=C:\\Users\\me\\AppData\\Local\\Google\\Chrome\\User Data"
        ));
    }

    #[test]
    fn detects_zcode_app_server_only() {
        assert!(is_zcode_app_server(
            "ZCode.exe",
            "ZCode.exe ... app-server --stdio"
        ));
        assert!(!is_zcode_app_server("zcode-shell.exe", "zcode-shell.exe"));
        assert!(!is_zcode_app_server(
            "zcode-host.exe",
            "zcode-host.exe --workspace G:\\repo"
        ));
    }

    #[test]
    fn extracts_profile_path() {
        let cmd = "--remote-debugging-port=59600 --user-data-dir=C:\\Temp\\nc-bws-70184-5 --window-size=1280,800";
        assert_eq!(
            extract_profile(cmd),
            Some(PathBuf::from("C:\\Temp\\nc-bws-70184-5"))
        );
        assert_eq!(extract_profile("--headless=new"), None);
    }
}
