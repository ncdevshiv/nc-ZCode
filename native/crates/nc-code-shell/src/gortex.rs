//! Gortex lifecycle management for the desktop shell.
//!
//! Gortex is ZCode's native code-intelligence layer (spec: specs/gortex-integration.md).
//! The shell owns detection, auto-install, daemon control and workspace tracking for
//! the local machine. All operations are best-effort: failures surface as structured
//! error strings for the dashboard and must never break the app.

use serde::Serialize;
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::Command;

const STATUS_TIMEOUT: Duration = Duration::from_secs(15);
const ACTION_TIMEOUT: Duration = Duration::from_secs(30);
const INSTALL_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Serialize, Clone)]
pub struct GortexRepoStatus {
    pub name: String,
    pub nodes: Option<u64>,
    pub edges: Option<u64>,
}

#[derive(Serialize)]
pub struct GortexStatus {
    /// "installed" | "missing" | "installing" | "unsupported"
    pub state: String,
    pub version: Option<String>,
    pub binary_path: Option<String>,
    pub daemon_running: bool,
    pub daemon_state: Option<String>,
    pub repos: Vec<GortexRepoStatus>,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct GortexActionResult {
    pub ok: bool,
    pub detail: String,
}

fn well_known_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            paths.push(PathBuf::from(local).join("Programs").join("gortex").join("gortex.exe"));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(home) = std::env::var("HOME") {
            let home = PathBuf::from(home);
            paths.push(home.join(".local").join("bin").join("gortex"));
        }
        paths.push(PathBuf::from("/usr/local/bin/gortex"));
        #[cfg(target_os = "macos")]
        paths.push(PathBuf::from("/opt/homebrew/bin/gortex"));
    }
    paths
}

/// Resolve the gortex binary: well-known install locations first, then PATH.
async fn resolve_binary() -> Option<PathBuf> {
    for path in well_known_paths() {
        if path.is_file() {
            return Some(path);
        }
    }
    let (shell, flag, probe) = if cfg!(target_os = "windows") {
        ("cmd", "/C", "where gortex")
    } else {
        ("sh", "-c", "which gortex")
    };
    let output = Command::new(shell)
        .args([flag, probe])
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let first = stdout.lines().next()?.trim().to_string();
    if first.is_empty() {
        return None;
    }
    let path = PathBuf::from(first);
    if path.is_file() {
        Some(path)
    } else {
        None
    }
}

async fn run_gortex(binary: &PathBuf, args: &[&str], timeout: Duration) -> Result<String, String> {
    let child = Command::new(binary)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn failed: {e}"))?;
    let output = match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(output)) => output,
        Ok(Err(e)) => return Err(format!("wait failed: {e}")),
        Err(_) => return Err(format!("timed out after {}s", timeout.as_secs())),
    };
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if output.status.success() {
        Ok(stdout)
    } else {
        Err(format!("exit {:?}: {}", output.status.code(), stderr.trim()))
    }
}

async fn binary_version(binary: &PathBuf) -> Option<String> {
    let out = run_gortex(binary, &["--version"], STATUS_TIMEOUT).await.ok()?;
    // Accept either "gortex v0.64.11" or bare version strings.
    let line = out.lines().next()?.trim().to_string();
    if line.is_empty() {
        None
    } else {
        Some(line)
    }
}

fn parse_daemon_state(status_out: &str) -> Option<String> {
    for line in status_out.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("state") {
            let value = rest.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// 解析 `gortex daemon status` 的 tracked-repos 表格。表格式输出没有 JSON 变体，
/// 但表格是唯一同时携带 per-repo files/nodes/edges 和路径的来源；逐单元格容错解析，
/// 格式漂移时返回空表而不是错误数据或崩溃。
fn parse_repos_table(status_out: &str) -> Vec<GortexRepoStatus> {
    let mut repos = Vec::new();
    let mut in_table = false;
    for line in status_out.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("tracked repos") {
            in_table = true;
            continue;
        }
        if !in_table {
            continue;
        }
        if !trimmed.starts_with('│') {
            // 表头/分隔线/表尾跳过；表格结束后内容不属于本表。
            if in_table && !trimmed.starts_with('┌') && !trimmed.starts_with('├') && !trimmed.starts_with('└') && !trimmed.is_empty() {
                break;
            }
            continue;
        }
        let cells: Vec<String> = trimmed
            .split('│')
            .map(|cell| cell.trim().to_string())
            .filter(|cell| !cell.is_empty())
            .collect();
        // 表头行（repo/total/files…）跳过；数据行：repo total files nodes edges …
        if cells.len() < 5 || cells[0] == "repo" {
            continue;
        }
        let parse_num = |s: &str| s.replace([',', ' '], "").parse::<u64>().ok();
        repos.push(GortexRepoStatus {
            name: cells[0].clone(),
            nodes: cells.get(3).and_then(|c| parse_num(c)),
            edges: cells.get(4).and_then(|c| parse_num(c)),
        });
    }
    repos
}

#[tauri::command]
pub async fn gortex_get_status() -> Result<GortexStatus, String> {
    let Some(binary) = resolve_binary().await else {
        return Ok(GortexStatus {
            state: "missing".into(),
            version: None,
            binary_path: None,
            daemon_running: false,
            daemon_state: None,
            repos: Vec::new(),
            error: None,
        });
    };
    let version = binary_version(&binary).await;
    let daemon = run_gortex(&binary, &["daemon", "status"], STATUS_TIMEOUT).await;
    let daemon_running = daemon.is_ok();
    let daemon_state = daemon.as_deref().ok().and_then(parse_daemon_state);
    let repos = daemon.as_deref().ok().map(parse_repos_table).unwrap_or_default();
    Ok(GortexStatus {
        state: "installed".into(),
        version,
        binary_path: Some(binary.to_string_lossy().to_string()),
        daemon_running,
        daemon_state,
        repos,
        error: daemon.err().map(|e| e.chars().take(200).collect()),
    })
}

#[tauri::command]
pub async fn gortex_install() -> Result<GortexActionResult, String> {
    if resolve_binary().await.is_some() {
        return Ok(GortexActionResult { ok: true, detail: "already installed".into() });
    }
    // 官方安装脚本：Windows 走 PowerShell，其他平台走 sh。与手动安装路径一致，
    // 由 gortex 项目自身维护升级逻辑。
    let result = if cfg!(target_os = "windows") {
        let child = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                "irm https://get.gortex.dev/install.ps1 | iex",
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn failed: {e}"))?;
        tokio::time::timeout(INSTALL_TIMEOUT, child.wait_with_output()).await
    } else {
        let child = Command::new("sh")
            .args(["-c", "curl -fsSL https://get.gortex.dev/install.sh | sh"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn failed: {e}"))?;
        tokio::time::timeout(INSTALL_TIMEOUT, child.wait_with_output()).await
    };
    match result {
        Ok(Ok(output)) if output.status.success() => {
            // 安装后做机器级初始化（适配器/技能注册），幂等。
            if let Some(binary) = resolve_binary().await {
                let _ = run_gortex(&binary, &["install", "--agents", "auto"], ACTION_TIMEOUT).await;
                let _ = run_gortex(&binary, &["daemon", "start"], ACTION_TIMEOUT).await;
                Ok(GortexActionResult { ok: true, detail: "installed".into() })
            } else {
                Ok(GortexActionResult {
                    ok: false,
                    detail: "installer ran but binary not found afterwards".into(),
                })
            }
        }
        Ok(Ok(output)) => Ok(GortexActionResult {
            ok: false,
            detail: format!(
                "installer exited {:?}: {}",
                output.status.code(),
                String::from_utf8_lossy(&output.stderr).trim().chars().take(200).collect::<String>()
            ),
        }),
        Ok(Err(e)) => Err(format!("install failed: {e}")),
        Err(_) => Ok(GortexActionResult { ok: false, detail: "installer timed out".into() }),
    }
}

#[tauri::command]
pub async fn gortex_daemon(action: String) -> Result<GortexActionResult, String> {
    let Some(binary) = resolve_binary().await else {
        return Ok(GortexActionResult { ok: false, detail: "gortex not installed".into() });
    };
    let verb = match action.as_str() {
        "start" | "stop" | "restart" => action.as_str(),
        other => return Err(format!("unknown daemon action: {other}")),
    };
    match run_gortex(&binary, &["daemon", verb], ACTION_TIMEOUT).await {
        Ok(out) => Ok(GortexActionResult { ok: true, detail: out.trim().chars().take(200).collect() }),
        Err(e) => Ok(GortexActionResult { ok: false, detail: e.chars().take(200).collect() }),
    }
}

#[tauri::command]
pub async fn gortex_track(path: String) -> Result<GortexActionResult, String> {
    let Some(binary) = resolve_binary().await else {
        return Ok(GortexActionResult { ok: false, detail: "gortex not installed".into() });
    };
    match run_gortex(&binary, &["track", &path], ACTION_TIMEOUT).await {
        Ok(out) => Ok(GortexActionResult { ok: true, detail: out.trim().chars().take(200).collect() }),
        Err(e) => Ok(GortexActionResult { ok: false, detail: e.chars().take(200).collect() }),
    }
}

#[tauri::command]
pub async fn gortex_untrack(path: String) -> Result<GortexActionResult, String> {
    let Some(binary) = resolve_binary().await else {
        return Ok(GortexActionResult { ok: false, detail: "gortex not installed".into() });
    };
    match run_gortex(&binary, &["untrack", &path], ACTION_TIMEOUT).await {
        Ok(out) => Ok(GortexActionResult { ok: true, detail: out.trim().chars().take(200).collect() }),
        Err(e) => Ok(GortexActionResult { ok: false, detail: e.chars().take(200).collect() }),
    }
}

/// Background auto-install used at app startup: missing binary → silent install.
/// Best-effort; the dashboard reflects the outcome on next refresh.
pub fn auto_install_if_missing() {
    tauri::async_runtime::spawn(async {
        if resolve_binary().await.is_none() {
            let _ = gortex_install().await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::parse_repos_table;

    #[test]
    fn parses_tracked_repos_table_rows() {
        let sample = " daemon    v0.64.11\n state     ready (warmup 2m10s)\n\ntracked repos:\n┌────────────┬───────┐\n│ repo       │ total │ files │  nodes │  edges │ path            │\n├────────────┼───────┤\n│ ZCode-main │   0 B │  8148 │ 222611 │ 954429 │ G:/ZCode-main   │\n└────────────┴───────┘\n";
        let repos = parse_repos_table(sample);
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0].name, "ZCode-main");
        assert_eq!(repos[0].nodes, Some(222611));
        assert_eq!(repos[0].edges, Some(954429));
    }

    #[test]
    fn table_format_drift_yields_empty_not_garbage() {
        assert!(parse_repos_table("no table here").is_empty());
        assert!(parse_repos_table("").is_empty());
    }
}
