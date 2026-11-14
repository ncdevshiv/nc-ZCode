//! `zcode-server-cli` â€” standalone server supervisor.
//!
//! Commands are intentionally thin: the TS CLI keeps install/update download
//! preparation and delegates lifecycle to this binary (`run`, `status`, `stop`,
//! `restart`, and the control shortcuts used by update/uninstall).

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use clap::{Parser, Subcommand};
use nc_code_server_cli::contracts::LifecycleState;
use nc_code_server_cli::control::{request, request_value};
use nc_code_server_cli::layout::resolve_layout;
use nc_code_server_cli::status::read_status_detailed;
use nc_code_server_cli::supervisor::persisted_or_stopped;
use nc_code_server_cli::{
    discard_prepared_update, has_legacy_service_registration, prepare_online_update, prepared_json,
    refresh_launcher, register_daemon_service, registration_summary, uninstall,
    unregister_installed_service, unregister_legacy_service_for_root, validate_install_ownership,
    wait_for_server_stopped, DataRootLock, LauncherBootstrap, LockInspection, Preparation,
    ProcessServiceExecutor, ServerStatus, ServiceExecutor, ServicePlatform, StatusRead, Supervisor,
    SupervisorOptions,
};
use serde_json::{json, Value};
use tokio::process::Command as TokioCommand;

#[derive(Parser, Debug)]
#[command(
    name = "zcode-server-cli",
    about = "ZCode standalone server supervisor"
)]
struct Args {
    /// Server data root (`~/.zcode/server` by default).
    #[arg(long, global = true)]
    server_root: Option<PathBuf>,

    /// Product version reported in status (TS `ZCODE_VERSION`).
    #[arg(long, global = true)]
    version: Option<String>,

    /// Explicit `zcode-server` binary.
    #[arg(long)]
    server: Option<PathBuf>,

    /// Set when launched by an OS service registration.
    #[arg(long)]
    service_registered: bool,

    /// Emit machine-readable JSON (accepted for CLI parity).
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Run the supervisor in the foreground (spawns `zcode-server`).
    Run,
    /// Serve in the foreground, or start/attach the daemon with `--daemon`.
    Serve {
        #[arg(long)]
        daemon: bool,
        #[arg(long)]
        supervisor: bool,
        #[arg(long)]
        service_entry: bool,
    },
    Status,
    Stop,
    Restart,
    Ping,
    PrepareUpdate,
    ApplyUpdate {
        #[arg(long)]
        force: bool,
    },
    PrepareUninstall,
    ConfirmUninstall {
        #[arg(long, default_value = "DELETE")]
        confirmation: String,
    },
    /// Download/prepare the newest release and apply it through the supervisor.
    Update {
        #[arg(long)]
        force: bool,
    },
    /// Stop/unregister the server and delete the allowlisted data root.
    Uninstall {
        /// Skip the interactive DELETE prompts (the TS shell prompts first).
        #[arg(long)]
        confirmation: Option<String>,
    },
    /// OS service registration (launchd / systemd user unit / Task Scheduler).
    Service {
        #[command(subcommand)]
        action: ServiceAction,
    },
    /// Unknown command: delegate to the bundled TUI (`zcode.cjs`).
    #[command(external_subcommand)]
    External(Vec<String>),
}

#[derive(Subcommand, Debug)]
enum ServiceAction {
    /// Write the stable launcher + descriptor and register the service.
    Register {
        #[arg(long)]
        bootstrap_command: Option<String>,
        #[arg(long)]
        bootstrap_entry: Option<String>,
    },
    /// Refresh only the stable launcher (used after a release is promoted).
    Launcher {
        #[arg(long)]
        bootstrap_command: Option<String>,
        #[arg(long)]
        bootstrap_entry: Option<String>,
    },
    /// Remove the installed service (and legacy/alias descriptors).
    Unregister,
    /// Whether a legacy root-less descriptor exists for this server root.
    LegacyCheck,
    /// Remove only the legacy root-less descriptor.
    UnregisterLegacy,
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args = Args::parse();
    let layout = resolve_layout(args.server_root.clone());
    match run(args, layout).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("[zcode-server-cli] {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run(args: Args, layout: nc_code_server_cli::ServerLayout) -> Result<(), String> {
    let version = args
        .version
        .clone()
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    let Some(command) = args.command else {
        return delegate_tui(&[]).await;
    };
    match command {
        Command::Run => {
            let supervisor = Supervisor::start(SupervisorOptions {
                layout,
                version,
                service_registered: args.service_registered,
                server_binary: args.server,
                core_ready_timeout: Duration::from_secs(15),
            })
            .await?;
            let status = supervisor.wait_ready(Duration::from_secs(15)).await?;
            println!(
                "ZCODE-READY {}",
                serde_json::to_string(&status).unwrap_or_else(|_| "{}".to_string())
            );
            use std::io::Write;
            let _ = std::io::stdout().flush();
            tokio::select! {
                _ = supervisor.wait_stopped() => {}
                _ = shutdown_signal() => {
                    let _ = supervisor.stop("signal").await;
                }
            }
            Ok(())
        }
        Command::Serve {
            daemon,
            supervisor,
            service_entry,
        } => {
            run_serve(
                &layout,
                daemon,
                supervisor,
                service_entry,
                args.json,
                &version,
                args.server.clone(),
            )
            .await
        }
        Command::External(raw) => {
            delegate_tui(&raw).await?;
            Ok(())
        }
        Command::Status => match request_layout(&layout, "status", "status", json!({}), 10).await {
            Ok(result) => {
                print_json(&result);
                Ok(())
            }
            Err(error) => {
                if error.is_unavailable() {
                    print_json(&persisted_or_stopped(&layout, &version, false).await);
                    Ok(())
                } else {
                    Err(error.to_string())
                }
            }
        },
        Command::Stop => match request_layout(&layout, "stop", "stop", json!({}), 10).await {
            Ok(result) => {
                print_json(&result);
                Ok(())
            }
            Err(error) if error.is_unavailable() => {
                let persisted = read_status_detailed(&layout).await;
                let can_report_stopped = match &persisted {
                    nc_code_server_cli::StatusRead::Valid(status) => matches!(
                        status.state,
                        LifecycleState::Stopped | LifecycleState::Uninstalled
                    ),
                    nc_code_server_cli::StatusRead::Missing => true,
                    _ => false,
                };
                if can_report_stopped {
                    print_json(&persisted_or_stopped(&layout, &version, false).await);
                    Ok(())
                } else {
                    Err(error.to_string())
                }
            }
            Err(error) => Err(error.to_string()),
        },
        Command::Restart => control_and_print(&layout, "restart", "restart", json!({}), 10).await,
        Command::Ping => control_and_print(&layout, "ping", "ping", json!({}), 10).await,
        Command::PrepareUpdate => {
            control_and_print(&layout, "prepare-update", "prepare-update", json!({}), 10).await
        }
        Command::ApplyUpdate { force } => {
            control_and_print(
                &layout,
                "apply-update",
                "apply-update",
                json!({ "force": force }),
                90,
            )
            .await
        }
        Command::PrepareUninstall => {
            control_and_print(
                &layout,
                "prepare-uninstall",
                "prepare-uninstall",
                json!({}),
                10,
            )
            .await
        }
        Command::ConfirmUninstall { confirmation } => {
            control_and_print(
                &layout,
                "confirm-uninstall",
                "confirm-uninstall",
                json!({ "confirmation": confirmation }),
                10,
            )
            .await
        }
        Command::Update { force } => run_update(&layout, force, args.json, &version).await,
        Command::Uninstall { confirmation } => {
            run_uninstall(&layout, confirmation, &version, args.json).await
        }
        Command::Service { action } => run_service(action, layout).await,
    }
}

async fn run_serve(
    layout: &nc_code_server_cli::ServerLayout,
    daemon: bool,
    supervisor_flag: bool,
    service_entry: bool,
    json_output: bool,
    version: &str,
    server_binary: Option<PathBuf>,
) -> Result<(), String> {
    if daemon && !supervisor_flag {
        let service_mode = std::env::var("ZCODE_SERVER_SKIP_SERVICE_REGISTRATION")
            .map(|value| value.trim() != "1")
            .unwrap_or(true);
        let legacy = service_mode
            && has_legacy_service_registration(layout, ServicePlatform::current()).await;
        if let Some(existing) = read_control_status(layout, 2).await {
            if matches!(
                existing.state,
                LifecycleState::Ready | LifecycleState::Starting
            ) {
                if (existing.service_registered && !legacy) || !service_mode {
                    emit_status(&existing, json_output);
                    return Ok(());
                }
                if existing.running_task_count > 0 {
                    return Err(format!(
                        "Cannot replace fallback daemon while {} task(s) are running; stop the server first",
                        existing.running_task_count
                    ));
                }
                let persisted = read_status_detailed(layout).await;
                if matches!(
                    persisted,
                    StatusRead::Invalid(_) | StatusRead::Unreadable(_)
                ) {
                    return Err("Cannot verify fallback Server status before migration".to_string());
                }
                let stop_baseline = match &persisted {
                    StatusRead::Valid(status) => status.updated_at,
                    _ => 0,
                };
                let _ = request_layout(layout, "cli", "stop", json!({}), 10).await;
                wait_for_server_stopped(layout, stop_baseline, true).await?;
            }
        }
        let baseline = match read_status_detailed(layout).await {
            StatusRead::Valid(status) => status.updated_at,
            _ => 0,
        };
        let mut detached_child: Option<tokio::process::Child> = None;
        if service_mode {
            let command = std::env::current_exe()
                .map_err(|error| format!("resolve current executable: {error}"))?
                .to_string_lossy()
                .to_string();
            let executor: std::sync::Arc<dyn ServiceExecutor> =
                std::sync::Arc::new(ProcessServiceExecutor);
            register_daemon_service(
                layout,
                ServicePlatform::current(),
                Some(&LauncherBootstrap {
                    command,
                    entry: None,
                }),
                &executor,
            )
            .await
            .map_err(|error| error.to_string())?;
        } else {
            let executable = std::env::current_exe()
                .map_err(|error| format!("resolve current executable: {error}"))?;
            let mut command = TokioCommand::new(executable);
            command
                .arg("run")
                .arg("--server-root")
                .arg(&layout.server_root)
                .arg("--version")
                .arg(version)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                command.creation_flags(0x0000_0008 | 0x0800_0000);
            }
            detached_child = Some(
                command
                    .spawn()
                    .map_err(|error| format!("start daemon: {error}"))?,
            );
        }
        let status =
            wait_persisted_ready(layout, baseline, service_mode, detached_child.as_mut()).await?;
        emit_status(&status, json_output);
        return Ok(());
    }

    let supervisor = Supervisor::start(SupervisorOptions {
        layout: layout.clone(),
        version: version.to_string(),
        service_registered: service_entry,
        server_binary,
        core_ready_timeout: Duration::from_secs(15),
    })
    .await?;
    let status = supervisor.wait_ready(Duration::from_secs(15)).await?;
    emit_status(&status, json_output);
    tokio::select! {
        _ = supervisor.wait_stopped() => {}
        _ = shutdown_signal() => {
            let _ = supervisor.stop("signal").await;
        }
    }
    Ok(())
}

fn emit_status(status: &ServerStatus, json_output: bool) {
    if json_output {
        print_json(&serde_json::to_value(status).unwrap_or(Value::Null));
        return;
    }
    let state = serde_json::to_value(status.state)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default();
    println!(
        "ZCode Server {state} at {}:{}",
        status.host.clone().unwrap_or_default(),
        status.port.map(|port| port.to_string()).unwrap_or_default()
    );
}

async fn read_control_status(
    layout: &nc_code_server_cli::ServerLayout,
    timeout_secs: u64,
) -> Option<ServerStatus> {
    request_layout(layout, "cli", "status", json!({}), timeout_secs)
        .await
        .ok()
        .and_then(|value| serde_json::from_value(value).ok())
}

async fn wait_persisted_ready(
    layout: &nc_code_server_cli::ServerLayout,
    min_updated_at: u64,
    expect_service: bool,
    mut child: Option<&mut tokio::process::Child>,
) -> Result<ServerStatus, String> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while tokio::time::Instant::now() < deadline {
        if let Some(child) = child.as_deref_mut() {
            if let Some(status) = child
                .try_wait()
                .map_err(|error| format!("wait for daemon: {error}"))?
            {
                return Err(format!(
                    "ZCode Server daemon exited before ready (code={}); check the supervisor log for details",
                    status.code().unwrap_or(-1)
                ));
            }
        }
        if let StatusRead::Valid(status) = read_status_detailed(layout).await {
            if status.state == LifecycleState::Ready
                && status.updated_at > min_updated_at
                && status.service_registered == expect_service
            {
                return Ok(status);
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Err("Timed out waiting for Server ready".to_string())
}

async fn delegate_tui(args: &[String]) -> Result<(), String> {
    let executable_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|parent| parent.to_path_buf()));
    let entry = std::env::var("ZCODE_LEGACY_CLI_ENTRY")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .or_else(|| {
            executable_dir
                .as_ref()
                .map(|dir| dir.join("zcode.cjs"))
                .filter(|path| path.is_file())
        });
    let Some(entry) = entry else {
        if args.is_empty() {
            println!("ZCode TUI");
            return Ok(());
        }
        return Err(format!("Unknown command: {}", args[0]));
    };
    let node = std::env::var("ZCODE_NODE_PATH")
        .ok()
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .or_else(|| {
            let name = if cfg!(windows) { "node.exe" } else { "node" };
            executable_dir
                .as_ref()
                .map(|dir| dir.join(name))
                .filter(|path| path.is_file())
        })
        .unwrap_or_else(|| PathBuf::from("node"));
    let status = TokioCommand::new(node)
        .arg(entry)
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .await
        .map_err(|error| format!("start the ZCode TUI: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "ZCode TUI exited with code {}",
            status.code().unwrap_or(1)
        ))
    }
}

async fn run_update(
    layout: &nc_code_server_cli::ServerLayout,
    force: bool,
    json_output: bool,
    _version: &str,
) -> Result<(), String> {
    if !force {
        ensure_update_guard(layout).await?;
    }
    let preparation = prepare_online_update(layout).await?;
    match preparation {
        Preparation::Prepared(update) => {
            if !force {
                if let Err(error) = ensure_update_guard(layout).await {
                    discard_prepared_update(layout, &update).await?;
                    return Err(error);
                }
            }
            refresh_launcher(layout).await?;
            let result =
                request_layout(layout, "cli", "apply-update", json!({ "force": force }), 90)
                    .await
                    .map_err(|error| error.to_string())?;
            if json_output {
                print_json(&result);
            } else {
                println!(
                    "ZCode Server {} applied",
                    result
                        .get("version")
                        .and_then(Value::as_str)
                        .unwrap_or(&update.version)
                );
            }
            Ok(())
        }
        other => {
            let value = prepared_json(&other);
            if json_output {
                print_json(&value);
            } else {
                match &other {
                    Preparation::UpToDate { version } => {
                        println!("ZCode Server {version} is already up to date")
                    }
                    Preparation::PreparedOffline { version } => {
                        println!("ZCode Server {version} is prepared offline")
                    }
                    Preparation::Prepared(_) => unreachable!(),
                }
            }
            Ok(())
        }
    }
}

async fn ensure_update_guard(layout: &nc_code_server_cli::ServerLayout) -> Result<(), String> {
    let result = request_layout(layout, "cli", "prepare-update", json!({}), 10)
        .await
        .map_err(|error| error.to_string())?;
    if result.get("status").and_then(Value::as_str) == Some("blocked") {
        return Err("Running tasks require --force for update".to_string());
    }
    Ok(())
}

async fn run_uninstall(
    layout: &nc_code_server_cli::ServerLayout,
    confirmation: Option<String>,
    version: &str,
    json_output: bool,
) -> Result<(), String> {
    let confirmation = match confirmation {
        Some(value) => value,
        None => confirm_delete_twice().await?,
    };
    if confirmation != "DELETE" {
        return Err("Uninstall cancelled".to_string());
    }
    validate_install_ownership(layout).map_err(|error| error.to_string())?;
    let baseline = match read_status_detailed(layout).await {
        StatusRead::Valid(status) => status.updated_at,
        _ => 0,
    };
    match request_layout(
        layout,
        "cli",
        "confirm-uninstall",
        json!({ "confirmation": "DELETE" }),
        10,
    )
    .await
    {
        Ok(_) => {}
        Err(error) if error.is_unavailable() => {
            let persisted = read_status_detailed(layout).await;
            let stopped = matches!(&persisted, StatusRead::Valid(status) if matches!(
                status.state,
                LifecycleState::Stopped | LifecycleState::Uninstalled
            ));
            if !stopped {
                let inspection = DataRootLock::new(layout.lock_file.clone()).inspect().await;
                match inspection {
                    LockInspection::Active { pid } => {
                        return Err(format!(
                            "Cannot uninstall while Server lock is held by pid {pid}"
                        ))
                    }
                    LockInspection::Invalid | LockInspection::Unreadable { .. } => {
                        return Err(format!(
                            "Cannot verify Server shutdown before uninstall ({})",
                            nc_code_server_cli::uninstall::describe_lock(&inspection)
                        ))
                    }
                    _ => {}
                }
            }
        }
        Err(error) => return Err(error.to_string()),
    }
    wait_for_server_stopped(layout, baseline, false).await?;
    let platform = ServicePlatform::current();
    let executor: std::sync::Arc<dyn ServiceExecutor> = std::sync::Arc::new(ProcessServiceExecutor);
    unregister_installed_service(layout, platform, &executor)
        .await
        .map_err(|error| error.to_string())?;
    let outcome = uninstall(layout, version).await?;
    if json_output {
        print_json(&json!({
            "uninstalled": true,
            "preservedPaths": outcome.preserved_paths,
        }));
    } else {
        println!("uninstalled");
    }
    Ok(())
}

async fn confirm_delete_twice() -> Result<String, String> {
    use std::io::Write as _;
    use tokio::io::AsyncBufReadExt;
    let mut stdin = tokio::io::BufReader::new(tokio::io::stdin());
    for prompt in [
        "Type DELETE to uninstall ZCode Server: ",
        "Type DELETE again to confirm: ",
    ] {
        print!("{prompt}");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        let read = stdin
            .read_line(&mut line)
            .await
            .map_err(|error| format!("read confirmation: {error}"))?;
        if read == 0 || line.trim() != "DELETE" {
            return Err("Uninstall cancelled".to_string());
        }
    }
    Ok("DELETE".to_string())
}

async fn run_service(
    action: ServiceAction,
    layout: nc_code_server_cli::ServerLayout,
) -> Result<(), String> {
    let platform = ServicePlatform::current();
    let executor: std::sync::Arc<dyn ServiceExecutor> = std::sync::Arc::new(ProcessServiceExecutor);
    match action {
        ServiceAction::Register {
            bootstrap_command,
            bootstrap_entry,
        } => {
            let bootstrap = match (bootstrap_command, bootstrap_entry) {
                (Some(command), entry) => Some(LauncherBootstrap { command, entry }),
                _ => None,
            };
            let (descriptor, descriptor_path, launcher_path) =
                register_daemon_service(&layout, platform, bootstrap.as_ref(), &executor)
                    .await
                    .map_err(|error| error.to_string())?;
            print_json(&registration_summary(
                &descriptor,
                &descriptor_path,
                &launcher_path,
            ));
            Ok(())
        }
        ServiceAction::Launcher {
            bootstrap_command,
            bootstrap_entry,
        } => {
            let bootstrap = match (bootstrap_command, bootstrap_entry) {
                (Some(command), entry) => Some(LauncherBootstrap { command, entry }),
                _ => None,
            };
            let path = nc_code_server_cli::service::write_stable_launcher(
                &layout,
                platform,
                bootstrap.as_ref(),
            )
            .await
            .map_err(|error| error.to_string())?;
            print_json(&json!({ "launcherPath": path.to_string_lossy() }));
            Ok(())
        }
        ServiceAction::Unregister => {
            unregister_installed_service(&layout, platform, &executor)
                .await
                .map_err(|error| error.to_string())?;
            print_json(&json!({ "unregistered": true }));
            Ok(())
        }
        ServiceAction::LegacyCheck => {
            let present = has_legacy_service_registration(&layout, platform).await;
            print_json(&json!({ "present": present }));
            Ok(())
        }
        ServiceAction::UnregisterLegacy => {
            let removed = unregister_legacy_service_for_root(&layout, platform, &executor)
                .await
                .map_err(|error| error.to_string())?;
            print_json(&json!({ "unregistered": removed }));
            Ok(())
        }
    }
}

async fn request_layout(
    layout: &nc_code_server_cli::ServerLayout,
    id: &str,
    command: &str,
    extra: Value,
    timeout_secs: u64,
) -> Result<Value, nc_code_server_cli::ControlError> {
    request(
        layout.control_endpoint.as_str(),
        request_value(id, command, extra),
        Duration::from_secs(timeout_secs),
    )
    .await
}

async fn control_and_print(
    layout: &nc_code_server_cli::ServerLayout,
    id: &str,
    command: &str,
    extra: Value,
    timeout_secs: u64,
) -> Result<(), String> {
    let result = request_layout(layout, id, command, extra, timeout_secs)
        .await
        .map_err(|error| error.to_string())?;
    print_json(&result);
    Ok(())
}

fn print_json(value: &Value) {
    println!(
        "{}",
        serde_json::to_string(value).unwrap_or_else(|_| "null".to_string())
    );
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut stream) => {
                let _ = stream.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}
