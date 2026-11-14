//! Service registration + stable launcher (`platform/serviceManager.ts`,
//! `runtime/serviceInstallation.ts`, `runtime/stableLauncher.ts` parity).
//!
//! Descriptor generation is pure and tested on all three platforms. Execution is
//! behind [`ServiceExecutor`] so the command sequences can be asserted without
//! touching the host's service manager.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::layout::{now_ms, random_hex, stable_path_id, ServerLayout};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServicePlatform {
    Darwin,
    Linux,
    Windows,
}

impl ServicePlatform {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Darwin
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Windows
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Darwin => "darwin",
            Self::Linux => "linux",
            Self::Windows => "win32",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceKind {
    Launchd,
    Systemd,
    TaskScheduler,
}

impl ServiceKind {
    fn for_platform(platform: ServicePlatform) -> Self {
        match platform {
            ServicePlatform::Darwin => Self::Launchd,
            ServicePlatform::Linux => Self::Systemd,
            ServicePlatform::Windows => Self::TaskScheduler,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Launchd => "launchd",
            Self::Systemd => "systemd",
            Self::TaskScheduler => "task-scheduler",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Launchd => "plist",
            Self::Systemd => "service",
            Self::TaskScheduler => "json",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ServiceDescriptor {
    pub kind: ServiceKind,
    pub name: String,
    pub content: String,
}

pub fn stable_bin(layout: &ServerLayout, platform: ServicePlatform) -> PathBuf {
    layout
        .stable_bin_dir
        .join(if platform == ServicePlatform::Windows {
            "zcode.cmd"
        } else {
            "zcode"
        })
}

pub fn create_daemon_service_descriptor(
    platform: ServicePlatform,
    layout: &ServerLayout,
) -> ServiceDescriptor {
    create_service_descriptor(
        platform,
        stable_bin(layout, platform),
        vec![
            "serve".to_string(),
            "--supervisor".to_string(),
            "--service-entry".to_string(),
            "--server-root".to_string(),
            layout.server_root.to_string_lossy().to_string(),
        ],
        format!(
            "com.zhipu.zcode.server.{}",
            stable_path_id(&layout.server_root)
        ),
    )
}

pub fn create_service_descriptor(
    platform: ServicePlatform,
    command: PathBuf,
    args: Vec<String>,
    name: String,
) -> ServiceDescriptor {
    let command_text = command.to_string_lossy().to_string();
    let mut all = vec![command_text.clone()];
    all.extend(args.iter().cloned());
    let content = match platform {
        ServicePlatform::Darwin => format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>Label</key><string>{name}</string><key>ProgramArguments</key><array>{}</array><key>RunAtLoad</key><true/><key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict></dict></plist>",
            all.iter()
                .map(|value| format!("<string>{}</string>", escape_xml(value)))
                .collect::<String>()
        ),
        ServicePlatform::Linux => format!(
            "[Unit]\nDescription=ZCode Server\n[Service]\nExecStart={} {}\nRestart=on-failure\n[Install]\nWantedBy=default.target\n",
            quote_shell(&command_text),
            args.iter()
                .map(|value| quote_shell(value))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        ServicePlatform::Windows => json!({
            "taskName": name,
            "command": command_text,
            "args": args,
            "trigger": "logon",
            "runLevel": "leastPrivilege",
        })
        .to_string(),
    };
    ServiceDescriptor {
        kind: ServiceKind::for_platform(platform),
        name,
        content,
    }
}

pub fn descriptor_path(layout: &ServerLayout, descriptor: &ServiceDescriptor) -> PathBuf {
    layout.service_dir.join(format!(
        "{}.{}",
        descriptor.name,
        descriptor.kind.extension()
    ))
}

pub fn quote_shell(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn quote_batch(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn quote_task_arg(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\\\""))
}

pub struct LauncherBootstrap {
    pub command: String,
    /// Optional script/entry passed after the command (dev checkout fallback).
    pub entry: Option<String>,
}

pub fn stable_launcher_content(
    platform: ServicePlatform,
    bootstrap: Option<&LauncherBootstrap>,
) -> String {
    if platform == ServicePlatform::Windows {
        let fallback = match bootstrap {
            Some(bootstrap) => match &bootstrap.entry {
                Some(entry) => format!(
                    "{} {} %*\r\n",
                    quote_batch(&bootstrap.command),
                    quote_batch(entry)
                ),
                None => format!("{} %*\r\n", quote_batch(&bootstrap.command)),
            },
            None => "echo No current ZCode Server release 1>&2\r\nexit /b 1\r\n".to_string(),
        };
        return format!(
            "@echo off\r\nset \"ROOT=%~dp0..\"\r\nset \"ZCODE_SERVER_ROOT=%ROOT%\"\r\npowershell -NoProfile -NonInteractive -Command \"$root=[IO.Path]::GetFullPath($env:ZCODE_SERVER_ROOT); $current=Join-Path $root 'current.json'; if (Test-Path -LiteralPath $current) {{ $j=Get-Content -Raw -LiteralPath $current ^| ConvertFrom-Json; if ($j.releaseDir) {{ $release=[IO.Path]::GetFullPath([string]$j.releaseDir); $releases=[IO.Path]::GetFullPath((Join-Path $root 'releases')); if (-not $release.StartsWith($releases + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {{ exit 1 }} }} }}\"\r\nif errorlevel 1 (\r\n  echo Invalid current ZCode Server release 1>&2\r\n  exit /b 1\r\n)\r\nfor /f \"delims=\" %%I in ('powershell -NoProfile -Command \"$path=Join-Path $env:ZCODE_SERVER_ROOT 'current.json'; if (Test-Path -LiteralPath $path) {{ $j=Get-Content -Raw -LiteralPath $path ^| ConvertFrom-Json; $j.releaseDir }}\"') do set \"RELEASE_DIR=%%I\"\r\nif not \"%RELEASE_DIR%\"==\"\" (\r\n  if exist \"%RELEASE_DIR%\\runtime\\server-cli.exe\" (\r\n    \"%RELEASE_DIR%\\runtime\\server-cli.exe\" %*\r\n    exit /b %ERRORLEVEL%\r\n  )\r\n  \"%RELEASE_DIR%\\runtime\\node.exe\" \"%RELEASE_DIR%\\runtime\\server-cli.js\" %*\r\n  exit /b %ERRORLEVEL%\r\n)\r\n{fallback}"
        );
    }
    let fallback = match bootstrap {
        Some(bootstrap) => match &bootstrap.entry {
            Some(entry) => format!(
                "exec {} {} \"$@\"",
                quote_shell(&bootstrap.command),
                quote_shell(entry)
            ),
            None => format!("exec {} \"$@\"", quote_shell(&bootstrap.command)),
        },
        None => "echo \"No current ZCode Server release\" >&2; exit 1".to_string(),
    };
    format!(
        "#!/bin/sh\nROOT=$(CDPATH= cd -- \"$(dirname -- \"$0\")/..\" && pwd)\nRELEASE_DIR=$(sed -n 's/.*\"releaseDir\"[[:space:]]*:[[:space:]]*\"\\([^\"\\\\]*\\)\".*/\\1/p' \"$ROOT/current.json\")\nif [ -n \"$RELEASE_DIR\" ]; then\n  case \"$RELEASE_DIR\" in\n    \"$ROOT/releases\"/*) ;;\n    *) echo \"Invalid current ZCode Server release\" >&2; exit 1 ;;\n  esac\n  if [ -x \"$RELEASE_DIR/runtime/server-cli\" ]; then\n    exec \"$RELEASE_DIR/runtime/server-cli\" \"$@\"\n  fi\n  exec \"$RELEASE_DIR/runtime/node\" \"$RELEASE_DIR/runtime/server-cli.js\" \"$@\"\nfi\n{fallback}\n"
    )
}

pub async fn write_stable_launcher(
    layout: &ServerLayout,
    platform: ServicePlatform,
    bootstrap: Option<&LauncherBootstrap>,
) -> std::io::Result<PathBuf> {
    tokio::fs::create_dir_all(&layout.stable_bin_dir).await?;
    let path = stable_bin(layout, platform);
    let temporary = path.with_file_name(format!(
        "{}.{}.{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id(),
        random_hex(6)
    ));
    tokio::fs::write(&temporary, stable_launcher_content(platform, bootstrap)).await?;
    #[cfg(unix)]
    if platform != ServicePlatform::Windows {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o755));
    }
    tokio::fs::rename(&temporary, &path).await?;
    Ok(path)
}

#[derive(Debug, Clone)]
pub struct ServiceCommandResult {
    pub exit_code: i32,
    pub stderr: String,
}

#[derive(Debug, Clone)]
pub struct ServiceCommandError {
    pub exit_code: Option<i32>,
    pub message: String,
}

impl std::fmt::Display for ServiceCommandError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.message)
    }
}

impl std::error::Error for ServiceCommandError {}

#[async_trait]
pub trait ServiceExecutor: Send + Sync {
    async fn run(&self, command: &str, args: &[String]) -> Result<(), ServiceCommandError>;
    async fn run_result(
        &self,
        command: &str,
        args: &[String],
    ) -> Result<ServiceCommandResult, ServiceCommandError>;
}

pub struct ProcessServiceExecutor;

#[async_trait]
impl ServiceExecutor for ProcessServiceExecutor {
    async fn run(&self, command: &str, args: &[String]) -> Result<(), ServiceCommandError> {
        let result = self.run_result(command, args).await?;
        if result.exit_code != 0 {
            return Err(ServiceCommandError {
                exit_code: Some(result.exit_code),
                message: format!(
                    "{} {} failed ({}): {}",
                    command,
                    args.join(" "),
                    result.exit_code,
                    result.stderr
                ),
            });
        }
        Ok(())
    }

    async fn run_result(
        &self,
        command: &str,
        args: &[String],
    ) -> Result<ServiceCommandResult, ServiceCommandError> {
        let output = tokio::process::Command::new(command)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .output()
            .await
            .map_err(|error| ServiceCommandError {
                exit_code: None,
                message: format!("{command} could not run: {error}"),
            })?;
        Ok(ServiceCommandResult {
            exit_code: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        })
    }
}

pub async fn register_service(
    descriptor: &ServiceDescriptor,
    descriptor_path: &Path,
    executor: &Arc<dyn ServiceExecutor>,
) -> Result<(), ServiceCommandError> {
    let path = descriptor_path.to_string_lossy().to_string();
    let result: Result<(), ServiceCommandError> = async {
        match descriptor.kind {
            ServiceKind::Launchd => {
                if let Err(error) = executor
                    .run("launchctl", &["unload".into(), "-w".into(), path.clone()])
                    .await
                {
                    if !is_service_missing_error(&error, false) {
                        return Err(error);
                    }
                }
                executor
                    .run("launchctl", &["load".into(), "-w".into(), path.clone()])
                    .await?;
                executor
                    .run("launchctl", &["start".into(), descriptor.name.clone()])
                    .await?;
            }
            ServiceKind::Systemd => {
                executor
                    .run("systemctl", &["--user".into(), "daemon-reload".into()])
                    .await?;
                executor
                    .run(
                        "systemctl",
                        &[
                            "--user".into(),
                            "enable".into(),
                            "--now".into(),
                            path.clone(),
                        ],
                    )
                    .await?;
            }
            ServiceKind::TaskScheduler => {
                let parsed: Value = serde_json::from_str(&descriptor.content).map_err(|error| {
                    ServiceCommandError {
                        exit_code: None,
                        message: format!("invalid task descriptor: {error}"),
                    }
                })?;
                let task_name =
                    parsed
                        .get("taskName")
                        .and_then(Value::as_str)
                        .ok_or_else(|| ServiceCommandError {
                            exit_code: None,
                            message: "invalid task descriptor: taskName".to_string(),
                        })?;
                let command = parsed.get("command").and_then(Value::as_str).unwrap_or("");
                let args: Vec<String> = parsed
                    .get("args")
                    .and_then(Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let task_run = std::iter::once(command.to_string())
                    .chain(args)
                    .map(|value| quote_task_arg(&value))
                    .collect::<Vec<_>>()
                    .join(" ");
                executor
                    .run(
                        "schtasks",
                        &[
                            "/Create".into(),
                            "/TN".into(),
                            task_name.to_string(),
                            "/TR".into(),
                            task_run,
                            "/SC".into(),
                            "ONLOGON".into(),
                            "/F".into(),
                        ],
                    )
                    .await?;
                executor
                    .run(
                        "schtasks",
                        &["/Run".into(), "/TN".into(), task_name.to_string()],
                    )
                    .await?;
            }
        }
        Ok(())
    }
    .await;
    result.map_err(|error| ServiceCommandError {
        exit_code: error.exit_code,
        message: format!(
            "Failed to register service {} ({}): {}",
            descriptor.name,
            descriptor_path.display(),
            error.message
        ),
    })
}

pub async fn unregister_service(
    descriptor: &ServiceDescriptor,
    descriptor_path: &Path,
    executor: &Arc<dyn ServiceExecutor>,
) -> Result<(), ServiceCommandError> {
    let path = descriptor_path.to_string_lossy().to_string();
    let result: Result<(), ServiceCommandError> = async {
        match descriptor.kind {
            ServiceKind::Launchd => {
                executor
                    .run("launchctl", &["unload".into(), "-w".into(), path.clone()])
                    .await?;
            }
            ServiceKind::Systemd => {
                executor
                    .run(
                        "systemctl",
                        &[
                            "--user".into(),
                            "disable".into(),
                            "--now".into(),
                            path.clone(),
                        ],
                    )
                    .await?;
            }
            ServiceKind::TaskScheduler => {
                if is_missing_windows_task(descriptor, executor).await? {
                    return Ok(());
                }
                executor
                    .run(
                        "schtasks",
                        &[
                            "/Delete".into(),
                            "/TN".into(),
                            descriptor.name.clone(),
                            "/F".into(),
                        ],
                    )
                    .await?;
            }
        }
        Ok(())
    }
    .await;
    match result {
        Ok(()) => Ok(()),
        Err(error)
            if is_service_missing_error(&error, descriptor.kind == ServiceKind::TaskScheduler) =>
        {
            Ok(())
        }
        Err(error) => Err(error),
    }
}

fn is_service_missing_error(
    error: &ServiceCommandError,
    allow_windows_file_not_found: bool,
) -> bool {
    let message = error.message.to_lowercase();
    let common = message.contains("could not find specified service")
        || message.contains("not loaded")
        || message.contains("does not exist")
        || message.contains("not found")
        || (message.contains("specified service") && message.contains("not exist"))
        || (message.contains("specified task") && message.contains("not exist"));
    let windows = message.contains("cannot find the file specified");
    common
        || (allow_windows_file_not_found
            && (error.exit_code == Some(2)
                || error.exit_code == Some(0x8007_0002u32 as i32)
                || error.exit_code == Some(-2_147_024_894)
                || windows))
}

async fn is_missing_windows_task(
    descriptor: &ServiceDescriptor,
    executor: &Arc<dyn ServiceExecutor>,
) -> Result<bool, ServiceCommandError> {
    let result = executor
        .run_result(
            "schtasks",
            &[
                "/Query".into(),
                "/TN".into(),
                descriptor.name.clone(),
                "/HResult".into(),
            ],
        )
        .await?;
    if result.exit_code == 0 {
        return Ok(false);
    }
    if result.exit_code == 2
        || result.exit_code == 0x8007_0002u32 as i32
        || result.exit_code == -2_147_024_894
    {
        return Ok(true);
    }
    Err(ServiceCommandError {
        exit_code: Some(result.exit_code),
        message: format!(
            "schtasks /Query /TN {} failed ({}): {}",
            descriptor.name, result.exit_code, result.stderr
        ),
    })
}

/// Write launcher+descriptor and register the OS service, removing the legacy
/// root-less descriptor first (TS `serve --daemon` service path).
pub async fn register_daemon_service(
    layout: &ServerLayout,
    platform: ServicePlatform,
    bootstrap: Option<&LauncherBootstrap>,
    executor: &Arc<dyn ServiceExecutor>,
) -> Result<(ServiceDescriptor, PathBuf, PathBuf), ServiceCommandError> {
    let launcher = write_stable_launcher(layout, platform, bootstrap)
        .await
        .map_err(|error| ServiceCommandError {
            exit_code: None,
            message: format!("write stable launcher: {error}"),
        })?;
    let descriptor = create_daemon_service_descriptor(platform, layout);
    let path = descriptor_path(layout, &descriptor);
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| ServiceCommandError {
                exit_code: None,
                message: format!("create service dir: {error}"),
            })?;
    }
    tokio::fs::write(&path, &descriptor.content)
        .await
        .map_err(|error| ServiceCommandError {
            exit_code: None,
            message: format!("write service descriptor: {error}"),
        })?;
    unregister_legacy_service_for_root_with(layout, platform, executor).await?;
    register_service(&descriptor, &path, executor).await?;
    Ok((descriptor, path, launcher))
}

pub async fn unregister_installed_service(
    layout: &ServerLayout,
    platform: ServicePlatform,
    executor: &Arc<dyn ServiceExecutor>,
) -> Result<(), ServiceCommandError> {
    let descriptor = create_daemon_service_descriptor(platform, layout);
    let path = descriptor_path(layout, &descriptor);
    if tokio::fs::try_exists(&path).await.unwrap_or(false) {
        unregister_service(&descriptor, &path, executor).await?;
    }
    unregister_root_scoped_alias_services(layout, platform, &path, executor).await?;
    unregister_legacy_service_for_root_with(layout, platform, executor).await?;
    Ok(())
}

pub async fn has_legacy_service_registration(
    layout: &ServerLayout,
    platform: ServicePlatform,
) -> bool {
    resolve_legacy_service_registration(layout, platform)
        .await
        .is_some()
}

pub async fn unregister_legacy_service_for_root(
    layout: &ServerLayout,
    platform: ServicePlatform,
    executor: &Arc<dyn ServiceExecutor>,
) -> Result<bool, ServiceCommandError> {
    unregister_legacy_service_for_root_with(layout, platform, executor).await?;
    Ok(true)
}

async fn unregister_legacy_service_for_root_with(
    layout: &ServerLayout,
    platform: ServicePlatform,
    executor: &Arc<dyn ServiceExecutor>,
) -> Result<(), ServiceCommandError> {
    let Some((descriptor, path)) = resolve_legacy_service_registration(layout, platform).await
    else {
        return Ok(());
    };
    unregister_service(&descriptor, &path, executor).await?;
    let _ = tokio::fs::remove_file(&path).await;
    Ok(())
}

async fn resolve_legacy_service_registration(
    layout: &ServerLayout,
    platform: ServicePlatform,
) -> Option<(ServiceDescriptor, PathBuf)> {
    let kind = ServiceKind::for_platform(platform);
    let path = layout
        .service_dir
        .join(format!("{}.service", kind.as_str()));
    if !legacy_descriptor_belongs_to_root(&path, platform, &layout.server_root).await {
        return None;
    }
    let descriptor = create_service_descriptor(
        platform,
        stable_bin(layout, platform),
        vec![
            "serve".to_string(),
            "--supervisor".to_string(),
            "--server-root".to_string(),
            layout.server_root.to_string_lossy().to_string(),
        ],
        "com.zhipu.zcode.server".to_string(),
    );
    Some((descriptor, path))
}

async fn legacy_descriptor_belongs_to_root(
    path: &Path,
    platform: ServicePlatform,
    server_root: &Path,
) -> bool {
    let Ok(content) = tokio::fs::read_to_string(path).await else {
        return false;
    };
    if descriptor_belongs_to_root(&content, platform, server_root) {
        return true;
    }
    let Some(declared) = extract_server_root(&content, platform) else {
        return false;
    };
    match canonical_root(&declared) {
        Ok(declared) => {
            declared == canonical_root(server_root).unwrap_or(server_root.to_path_buf())
        }
        Err(_) => false,
    }
}

async fn unregister_root_scoped_alias_services(
    layout: &ServerLayout,
    platform: ServicePlatform,
    current: &Path,
    executor: &Arc<dyn ServiceExecutor>,
) -> Result<(), ServiceCommandError> {
    let extension = match platform {
        ServicePlatform::Darwin => ".plist",
        ServicePlatform::Linux => ".service",
        _ => ".json",
    };
    let legacy_entry = match platform {
        ServicePlatform::Darwin => "launchd.service",
        ServicePlatform::Linux => "systemd.service",
        _ => "task-scheduler.service",
    };
    let mut entries = match tokio::fs::read_dir(&layout.service_dir).await {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path == current || name == legacy_entry || !name.ends_with(extension) {
            continue;
        }
        let Ok(content) = tokio::fs::read_to_string(&path).await else {
            continue;
        };
        let Some(declared) = extract_server_root(&content, platform) else {
            continue;
        };
        let Ok(declared) = canonical_root(&declared) else {
            continue;
        };
        if declared != canonical_root(&layout.server_root).unwrap_or(layout.server_root.clone()) {
            continue;
        }
        let Some(name) = descriptor_name_from_content(&content, platform, &name) else {
            continue;
        };
        let descriptor = ServiceDescriptor {
            kind: ServiceKind::for_platform(platform),
            name,
            content,
        };
        unregister_service(&descriptor, &path, executor).await?;
        let _ = tokio::fs::remove_file(&path).await;
    }
    Ok(())
}

pub fn extract_server_root(content: &str, platform: ServicePlatform) -> Option<String> {
    match platform {
        ServicePlatform::Windows => {
            let parsed: Value = serde_json::from_str(content).ok()?;
            let args = parsed.get("args")?.as_array()?;
            let index = args
                .iter()
                .position(|value| value.as_str() == Some("--server-root"))?;
            args.get(index + 1)?.as_str().map(str::to_string)
        }
        ServicePlatform::Darwin => {
            let marker = "<string>--server-root</string><string>";
            let start = content.find(marker)? + marker.len();
            let end = content[start..].find("</string>")? + start;
            Some(content[start..end].to_string())
        }
        ServicePlatform::Linux => {
            let marker = "'--server-root'";
            let start = content.find(marker)? + marker.len();
            let rest = content[start..].trim_start();
            let quoted = rest.strip_prefix('\'')?;
            let mut value = String::new();
            let mut chars = quoted.char_indices();
            while let Some((index, ch)) = chars.next() {
                if ch == '\'' {
                    if quoted[index + 1..].starts_with("\\''") {
                        value.push('\'');
                        for _ in 0..3 {
                            chars.next();
                        }
                        continue;
                    }
                    return Some(value);
                }
                value.push(ch);
            }
            None
        }
    }
}

fn descriptor_name_from_content(
    content: &str,
    platform: ServicePlatform,
    entry: &str,
) -> Option<String> {
    match platform {
        ServicePlatform::Darwin => {
            let marker = "<key>Label</key><string>";
            let start = content.find(marker)? + marker.len();
            let end = content[start..].find("</string>")? + start;
            Some(content[start..end].to_string())
        }
        ServicePlatform::Windows => serde_json::from_str::<Value>(content)
            .ok()?
            .get("taskName")?
            .as_str()
            .map(str::to_string),
        ServicePlatform::Linux => entry.strip_suffix(".service").map(str::to_string),
    }
}

fn descriptor_belongs_to_root(
    content: &str,
    platform: ServicePlatform,
    server_root: &Path,
) -> bool {
    let root = server_root.to_string_lossy();
    match platform {
        ServicePlatform::Windows => {
            extract_server_root(content, platform).is_some_and(|declared| declared == root)
        }
        ServicePlatform::Darwin => content.contains(&format!(
            "<string>--server-root</string><string>{}</string>",
            escape_xml(&root)
        )),
        ServicePlatform::Linux => {
            content.contains(&format!("'--server-root' {}", quote_shell(&root)))
        }
    }
}

fn canonical_root(path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    let path = path.as_ref();
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return Ok(canonical);
    }
    // Recreate the TS `resolveCanonicalServerRoot` behavior for missing tails:
    // canonicalize the nearest existing ancestor and append the missing parts.
    let mut missing: Vec<std::ffi::OsString> = Vec::new();
    let mut current = path.to_path_buf();
    loop {
        if let Ok(canonical) = std::fs::canonicalize(&current) {
            let mut result = canonical;
            for part in missing.iter().rev() {
                result.push(part);
            }
            return Ok(result);
        }
        let Some(name) = current.file_name().map(|name| name.to_os_string()) else {
            return Err(std::io::Error::other(format!(
                "cannot resolve {}",
                path.display()
            )));
        };
        missing.push(name);
        if !current.pop() {
            return Err(std::io::Error::other(format!(
                "cannot resolve {}",
                path.display()
            )));
        }
    }
}

/// Timestamped fact for the CLI JSON output of `service register`.
pub fn registration_summary(
    descriptor: &ServiceDescriptor,
    descriptor_path: &Path,
    launcher: &Path,
) -> Value {
    json!({
        "registered": true,
        "kind": descriptor.kind.as_str(),
        "name": descriptor.name,
        "descriptorPath": descriptor_path.to_string_lossy(),
        "launcherPath": launcher.to_string_lossy(),
        "registeredAt": now_ms(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::resolve_layout;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeExecutor {
        calls: Mutex<Vec<(String, Vec<String>)>>,
        result_code: Mutex<Option<i32>>,
        result_stderr: Mutex<String>,
    }

    #[async_trait]
    impl ServiceExecutor for FakeExecutor {
        async fn run(&self, command: &str, args: &[String]) -> Result<(), ServiceCommandError> {
            self.calls
                .lock()
                .unwrap()
                .push((command.to_string(), args.to_vec()));
            let code = self.result_code.lock().unwrap().unwrap_or(0);
            if code == 0 {
                return Ok(());
            }
            Err(ServiceCommandError {
                exit_code: Some(code),
                message: format!(
                    "{} {} failed ({}): {}",
                    command,
                    args.join(" "),
                    code,
                    self.result_stderr.lock().unwrap()
                ),
            })
        }

        async fn run_result(
            &self,
            command: &str,
            args: &[String],
        ) -> Result<ServiceCommandResult, ServiceCommandError> {
            self.calls
                .lock()
                .unwrap()
                .push((command.to_string(), args.to_vec()));
            Ok(ServiceCommandResult {
                exit_code: self.result_code.lock().unwrap().unwrap_or(0),
                stderr: self.result_stderr.lock().unwrap().clone(),
            })
        }
    }

    fn layout(tag: &str) -> ServerLayout {
        let root = std::env::temp_dir().join(format!(
            "nc-cli-service-{}-{tag}-{}",
            std::process::id(),
            random_hex(6)
        ));
        std::fs::create_dir_all(&root).expect("root");
        resolve_layout(Some(root))
    }

    fn recorder() -> (Arc<dyn ServiceExecutor>, Arc<FakeExecutor>) {
        let fake = Arc::new(FakeExecutor::default());
        (fake.clone(), fake)
    }

    fn calls(fake: &FakeExecutor) -> Vec<(String, Vec<String>)> {
        fake.calls.lock().unwrap().clone()
    }

    #[test]
    fn descriptors_match_the_ts_shapes() {
        let layout = layout("descriptors");
        let darwin = create_daemon_service_descriptor(ServicePlatform::Darwin, &layout);
        assert_eq!(darwin.kind, ServiceKind::Launchd);
        assert!(darwin.content.contains("<key>Label</key>"));
        assert!(darwin.content.contains("<string>--server-root</string>"));
        assert!(darwin.content.contains("<key>SuccessfulExit</key><false/>"));
        let linux = create_daemon_service_descriptor(ServicePlatform::Linux, &layout);
        assert_eq!(linux.kind, ServiceKind::Systemd);
        assert!(linux.content.contains("Restart=on-failure"));
        assert!(linux.content.contains("ExecStart='"));
        let windows = create_daemon_service_descriptor(ServicePlatform::Windows, &layout);
        let parsed: Value = serde_json::from_str(&windows.content).expect("json");
        assert_eq!(parsed["trigger"], "logon");
        assert_eq!(parsed["runLevel"], "leastPrivilege");
        assert_eq!(
            descriptor_path(&layout, &windows).extension().unwrap(),
            "json"
        );
        let _ = std::fs::remove_dir_all(&layout.server_root);
    }

    #[tokio::test]
    async fn stable_launcher_contains_the_current_pointer_guard() {
        let layout = layout("launcher");
        let bootstrap = LauncherBootstrap {
            command: "/usr/bin/node".to_string(),
            entry: Some("/opt/zcode/server-cli.js".to_string()),
        };
        let path = write_stable_launcher(&layout, ServicePlatform::Linux, Some(&bootstrap))
            .await
            .expect("launcher");
        let content = std::fs::read_to_string(&path).expect("read");
        assert!(content.starts_with("#!/bin/sh"));
        assert!(content.contains("current.json"));
        assert!(content.contains("exec '/usr/bin/node' '/opt/zcode/server-cli.js' \"$@\""));
        assert!(content.contains("\"$ROOT/releases\"/*"));
        let windows = write_stable_launcher(&layout, ServicePlatform::Windows, Some(&bootstrap))
            .await
            .expect("launcher");
        let content = std::fs::read_to_string(&windows).expect("read");
        assert!(content.contains("current.json"));
        assert!(content.contains("node.exe"));
        let _ = std::fs::remove_dir_all(&layout.server_root);
    }

    #[tokio::test]
    async fn register_runs_the_platform_command_sequence() {
        let layout = layout("register");
        let (executor, fake) = recorder();
        let (descriptor, path, launcher) = register_daemon_service(
            &layout,
            ServicePlatform::Linux,
            Some(&LauncherBootstrap {
                command: "node".to_string(),
                entry: Some("server-cli.js".to_string()),
            }),
            &executor,
        )
        .await
        .expect("register");
        assert!(path.exists());
        assert!(launcher.exists());
        let names: Vec<String> = calls(&fake).into_iter().map(|(name, _)| name).collect();
        assert_eq!(
            names,
            vec!["systemctl", "systemctl"],
            "descriptor write must be followed by daemon-reload + enable"
        );
        let last_args = calls(&fake).last().unwrap().1.clone();
        assert_eq!(last_args[0], "--user");
        assert_eq!(last_args[1], "enable");
        assert_eq!(last_args[2], "--now");
        assert!(last_args[3].ends_with(".service"));
        assert!(descriptor.content.contains("--server-root"));
        let _ = std::fs::remove_dir_all(&layout.server_root);
    }

    #[tokio::test]
    async fn unregister_tolerates_a_missing_service() {
        let layout = layout("unregister-missing");
        let (executor, fake) = recorder();
        *fake.result_code.lock().unwrap() = Some(5);
        *fake.result_stderr.lock().unwrap() = "Unit zcode.service not loaded.".to_string();
        unregister_installed_service(&layout, ServicePlatform::Linux, &executor)
            .await
            .expect("missing service is idempotent");
        let _ = std::fs::remove_dir_all(&layout.server_root);
    }

    #[tokio::test]
    async fn legacy_registration_is_detected_and_removed() {
        let layout = layout("legacy");
        std::fs::create_dir_all(&layout.service_dir).expect("service dir");
        let legacy_path = layout.service_dir.join("systemd.service");
        let content = format!(
            "[Unit]\nDescription=ZCode Server\n[Service]\nExecStart='{}' 'serve' '--supervisor' '--server-root' {}",
            stable_bin(&layout, ServicePlatform::Linux).display(),
            quote_shell(&layout.server_root.to_string_lossy())
        );
        std::fs::write(&legacy_path, &content).expect("legacy");
        assert!(has_legacy_service_registration(&layout, ServicePlatform::Linux).await);
        let (executor, fake) = recorder();
        assert!(
            unregister_legacy_service_for_root(&layout, ServicePlatform::Linux, &executor)
                .await
                .expect("unregister")
        );
        assert!(!legacy_path.exists());
        assert_eq!(calls(&fake)[0].0, "systemctl");
        let _ = std::fs::remove_dir_all(&layout.server_root);
    }

    #[test]
    fn server_root_extraction_handles_quoted_paths() {
        let windows = json!({
            "taskName": "t",
            "command": "c",
            "args": ["serve", "--server-root", "C:\\Users\\a b\\server"],
        })
        .to_string();
        assert_eq!(
            extract_server_root(&windows, ServicePlatform::Windows).as_deref(),
            Some("C:\\Users\\a b\\server")
        );
        let linux = "'--server-root' '/home/a'\\''b/server'";
        assert_eq!(
            extract_server_root(linux, ServicePlatform::Linux).as_deref(),
            Some("/home/a'b/server")
        );
    }
}
