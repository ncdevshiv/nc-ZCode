//! Core lifecycle supervisor (`supervisor/supervisor.ts` parity).
//!
//! One supervisor owns: the data-root lock, the control endpoint, the current
//! release pointer and exactly one `zcode-server` child. A child crash restarts
//! with the TS crash budget; a control `stop` stops the child, closes the
//! endpoint and releases the lock; `apply-update` swaps the pending release with
//! a transaction file and rolls back when the new core does not become ready.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{mpsc, oneshot, Mutex, Notify};
use tokio::time::Instant;

use crate::contracts::{
    ControlCommand, ControlRequest, CrashBudgetSnapshot, LifecycleState, ReleaseManifest,
    ServerStatus, CRASH_BACKOFF_MS, CRASH_WINDOW_MS, SERVER_CLI_PROTOCOL_VERSION,
};
use crate::control::{ControlError, ControlHandler, ControlServer};
use crate::layout::{atomic_write_json, ensure_install_ownership, now_ms, ServerLayout};
use crate::lock::DataRootLock;
use crate::status::write_status;

pub struct SupervisorOptions {
    pub layout: ServerLayout,
    /// Product version reported in `status.version` (TS `ZCODE_VERSION`).
    pub version: String,
    pub service_registered: bool,
    /// Explicit core binary; otherwise resolved from env / release / checkout.
    pub server_binary: Option<PathBuf>,
    pub core_ready_timeout: Duration,
}

pub struct Supervisor {
    options: SupervisorOptions,
    lock: DataRootLock,
    inner: Mutex<Inner>,
    persist_lock: Mutex<()>,
    stopped: Notify,
    events: mpsc::UnboundedSender<CoreEvent>,
}

struct Inner {
    state: LifecycleState,
    generation: u64,
    host: Option<String>,
    port: Option<u16>,
    started_at: Option<u64>,
    running_task_count: u32,
    last_exit_reason: Option<String>,
    core: Option<CoreHandle>,
    control: Option<ControlServer>,
    crash_budget: CrashBudget,
    active_release: Option<ReleaseManifest>,
}

struct CoreHandle {
    generation: u64,
    pid: u32,
    kill: Option<oneshot::Sender<String>>,
    exited: Option<oneshot::Receiver<()>>,
}

enum CoreEvent {
    Ready {
        generation: u64,
        host: String,
        port: u16,
    },
    Activity {
        generation: u64,
        running_task_count: u32,
    },
    Exited {
        generation: u64,
        reason: String,
        intentional: bool,
    },
}

impl Supervisor {
    /// Create the supervisor, lower the lock and start the control endpoint.
    pub async fn start(options: SupervisorOptions) -> Result<Arc<Self>, String> {
        let lock = DataRootLock::new(options.layout.lock_file.clone());
        let (events, event_rx) = mpsc::unbounded_channel();
        let supervisor = Arc::new(Self {
            lock,
            inner: Mutex::new(Inner {
                state: LifecycleState::Stopped,
                generation: 0,
                host: None,
                port: None,
                started_at: None,
                running_task_count: 0,
                last_exit_reason: None,
                core: None,
                control: None,
                crash_budget: CrashBudget::default(),
                active_release: None,
            }),
            options,
            persist_lock: Mutex::new(()),
            stopped: Notify::new(),
            events,
        });
        supervisor.start_inner().await?;
        Self::spawn_event_loop(Arc::clone(&supervisor), event_rx);
        Ok(supervisor)
    }

    async fn start_inner(self: &Arc<Self>) -> Result<(), String> {
        tokio::fs::create_dir_all(&self.options.layout.server_root)
            .await
            .map_err(|error| format!("create server root: {error}"))?;
        tokio::fs::create_dir_all(&self.options.layout.releases_dir)
            .await
            .map_err(|error| format!("create releases dir: {error}"))?;
        tokio::fs::create_dir_all(&self.options.layout.run_dir)
            .await
            .map_err(|error| format!("create run dir: {error}"))?;
        ensure_install_ownership(&self.options.layout)
            .map_err(|error| format!("install ownership: {error}"))?;
        self.lock
            .acquire()
            .await
            .map_err(|error| error.to_string())?;

        if let Err(error) = self.recover_interrupted_update().await {
            eprintln!("[zcode-server-cli] update recovery failed: {error}");
        }
        let active = self.read_current_for_execution().await?;

        let handler_self = Arc::clone(self);
        let handler: ControlHandler = Arc::new(move |request| {
            let supervisor = Arc::clone(&handler_self);
            Box::pin(supervisor.handle_control(request))
        });
        let control = ControlServer::start(self.options.layout.control_endpoint.0.clone(), handler)
            .await
            .map_err(|error| format!("control endpoint: {error}"))?;
        {
            let mut inner = self.inner.lock().await;
            inner.control = Some(control);
            inner.active_release = active;
            inner.state = LifecycleState::Starting;
        }
        self.persist().await;
        self.launch_core().await?;
        eprintln!(
            "[zcode-server-cli] supervisor started (root={}, version={})",
            self.options.layout.server_root.display(),
            self.options.version
        );
        Ok(())
    }

    pub async fn wait_ready(&self, timeout: Duration) -> Result<ServerStatus, String> {
        let deadline = Instant::now() + timeout;
        loop {
            let status = self.status().await;
            match status.state {
                LifecycleState::Ready => return Ok(status),
                LifecycleState::CrashLoopStopped | LifecycleState::StopFailed => {
                    return Err(format!(
                        "Server Core entered {}",
                        match status.state {
                            LifecycleState::CrashLoopStopped => "crash-loop-stopped",
                            _ => "stop-failed",
                        }
                    ))
                }
                _ if Instant::now() >= deadline => {
                    return Err("Timed out waiting for Server Core ready".to_string())
                }
                _ => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    }

    pub async fn wait_stopped(&self) {
        self.stopped.notified().await;
    }

    pub async fn status(&self) -> ServerStatus {
        let mut inner = self.inner.lock().await;
        self.snapshot(&mut inner)
    }

    /// Type-erased start used by the control `restart` path. Without the box the
    /// async-fn types form a cycle (start ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ handler future ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ restart ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ start).
    fn start_boxed(
        self: Arc<Self>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send>> {
        Box::pin(async move { self.start_inner().await })
    }

    fn snapshot(&self, inner: &mut Inner) -> ServerStatus {
        ServerStatus {
            protocol_version: SERVER_CLI_PROTOCOL_VERSION,
            state: inner.state,
            pid: inner.core.as_ref().map(|core| core.pid),
            port: inner.port,
            host: inner.host.clone(),
            version: self.options.version.clone(),
            generation: inner.generation,
            started_at: inner.started_at,
            last_exit_reason: inner.last_exit_reason.clone(),
            service_registered: self.options.service_registered,
            running_task_count: inner.running_task_count,
            crash_budget: inner.crash_budget.snapshot(now_ms()),
            updated_at: now_ms(),
        }
    }

    async fn persist(&self) {
        // Serialize snapshot+write so a slower writer cannot overwrite a newer
        // lifecycle state (stop racing the core-exit event).
        let _guard = self.persist_lock.lock().await;
        let status = self.status().await;
        if let Err(error) = write_status(&self.options.layout, &status) {
            eprintln!("[zcode-server-cli] failed to persist status: {error}");
        }
    }

    pub async fn stop(self: &Arc<Self>, reason: &str) -> Result<ServerStatus, String> {
        self.stop_inner(reason, true).await
    }

    async fn stop_inner(
        self: &Arc<Self>,
        reason: &str,
        notify: bool,
    ) -> Result<ServerStatus, String> {
        let has_core = { self.inner.lock().await.core.is_some() };
        if has_core {
            self.stop_core(reason, true).await?;
        }
        {
            let mut inner = self.inner.lock().await;
            inner.state = LifecycleState::Stopped;
            inner.host = None;
            inner.port = None;
            inner.started_at = None;
            inner.running_task_count = 0;
        }
        self.persist().await;
        let control = self.inner.lock().await.control.take();
        if let Some(control) = control {
            control.close().await;
        }
        self.lock.release().await;
        eprintln!("[zcode-server-cli] supervisor stopped (reason={reason})");
        if notify {
            self.stopped.notify_waiters();
        }
        Ok(self.status().await)
    }

    async fn stop_core(self: &Arc<Self>, reason: &str, wait: bool) -> Result<(), String> {
        let (kill, exited, pid) = {
            let mut inner = self.inner.lock().await;
            let Some(mut core) = inner.core.take() else {
                return Ok(());
            };
            inner.state = LifecycleState::Stopping;
            inner.last_exit_reason = Some(reason.to_string());
            inner.host = None;
            inner.port = None;
            inner.started_at = None;
            inner.running_task_count = 0;
            let kill = core.kill.take();
            let exited = core.exited.take();
            (kill, exited, core.pid)
        };
        self.persist().await;
        eprintln!("[zcode-server-cli] stopping core pid={pid} reason={reason}");
        if let Some(kill) = kill {
            let _ = kill.send(reason.to_string());
        }
        if wait {
            if let Some(exited) = exited {
                if tokio::time::timeout(Duration::from_secs(5), exited)
                    .await
                    .is_err()
                {
                    let mut inner = self.inner.lock().await;
                    inner.state = LifecycleState::StopFailed;
                    inner.last_exit_reason = Some(format!(
                        "Server Core pid {pid} did not terminate after kill"
                    ));
                    drop(inner);
                    self.persist().await;
                    return Err(format!("Server Core pid {pid} did not terminate"));
                }
            }
        }
        Ok(())
    }

    async fn launch_core(self: &Arc<Self>) -> Result<(), String> {
        let (generation, release) = {
            let mut inner = self.inner.lock().await;
            inner.generation += 1;
            inner.state = LifecycleState::Starting;
            inner.host = None;
            inner.port = None;
            inner.started_at = None;
            inner.running_task_count = 0;
            (inner.generation, inner.active_release.clone())
        };
        let binary = self
            .options
            .server_binary
            .clone()
            .or_else(|| resolve_server_binary(&self.options.layout, release.as_ref()))
            .ok_or_else(|| {
                "Rust server binary not found (set ZCODE_RUST_SERVER_PATH or stage it under runtime/zcode-server)"
                    .to_string()
            })?;
        let workspace = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut command = tokio::process::Command::new(&binary);
        command
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg("0")
            .arg("--workspace")
            .arg(&workspace)
            .arg("--exit-on-stdin-close")
            .env(
                "ZCODE_DATA_BASE_DIR",
                self.options.layout.data_base_dir.as_os_str(),
            )
            .env(
                "ZCODE_SERVER_ROOT",
                self.options.layout.server_root.as_os_str(),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = command
            .spawn()
            .map_err(|error| format!("spawn {}: {error}", binary.display()))?;
        let pid = child.id().unwrap_or(0);
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let (kill_tx, kill_rx) = oneshot::channel::<String>();
        let (exit_tx, exit_rx) = oneshot::channel::<()>();
        let events = self.events.clone();
        let supervisor = Arc::clone(&self);

        {
            let mut inner = self.inner.lock().await;
            inner.core = Some(CoreHandle {
                generation,
                pid,
                kill: Some(kill_tx),
                exited: Some(exit_rx),
            });
        }
        self.persist().await;
        eprintln!(
            "[zcode-server-cli] launching core generation={generation} pid={pid} binary={}",
            binary.display()
        );

        if let Some(stdout) = stdout {
            let events = events.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Some(address) = line.trim().strip_prefix("LISTENING ") {
                        if let Some((host, port)) = split_listen_address(address) {
                            let _ = events.send(CoreEvent::Ready {
                                generation,
                                host: host.clone(),
                                port,
                            });
                            spawn_activity_poll(supervisor.clone(), generation, host, port);
                        }
                    }
                }
            });
        }
        if let Some(stderr) = stderr {
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    eprintln!("[zcode-server] {line}");
                }
            });
        }
        // The wait task owns stdin so the pipe stays open for the core's
        // `--exit-on-stdin-close` watchdog; dropping this task closes it.
        let wait_events = events.clone();
        tokio::spawn(async move {
            let mut stdin = stdin;
            let reason = tokio::select! {
                status = child.wait() => format_exit(&status),
                requested = kill_rx => {
                    let _ = stdin.take();
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    requested.unwrap_or_else(|_| "requested".to_string())
                }
            };
            let _ = exit_tx.send(());
            let intentional = reason == "requested"
                || reason.starts_with("update")
                || reason == "uninstall"
                || reason == "control request";
            let _ = wait_events.send(CoreEvent::Exited {
                generation,
                reason,
                intentional,
            });
        });
        Ok(())
    }

    fn spawn_event_loop(supervisor: Arc<Self>, mut receiver: mpsc::UnboundedReceiver<CoreEvent>) {
        tokio::spawn(async move {
            while let Some(event) = receiver.recv().await {
                match event {
                    CoreEvent::Ready {
                        generation,
                        host,
                        port,
                    } => {
                        let accepted = {
                            let mut inner = supervisor.inner.lock().await;
                            let matches = inner
                                .core
                                .as_ref()
                                .is_some_and(|core| core.generation == generation);
                            if matches && inner.state == LifecycleState::Starting {
                                inner.state = LifecycleState::Ready;
                                inner.host = Some(host.clone());
                                inner.port = Some(port);
                                inner.started_at = Some(now_ms());
                                true
                            } else {
                                false
                            }
                        };
                        if accepted {
                            supervisor.persist().await;
                        }
                    }
                    CoreEvent::Activity {
                        generation,
                        running_task_count,
                    } => {
                        let accepted = {
                            let mut inner = supervisor.inner.lock().await;
                            if inner
                                .core
                                .as_ref()
                                .is_some_and(|core| core.generation == generation)
                            {
                                inner.running_task_count = running_task_count;
                                true
                            } else {
                                false
                            }
                        };
                        if accepted {
                            supervisor.persist().await;
                        }
                    }
                    CoreEvent::Exited {
                        generation,
                        reason,
                        intentional,
                    } => {
                        let should_restart = {
                            let mut inner = supervisor.inner.lock().await;
                            let matches = inner
                                .core
                                .as_ref()
                                .is_some_and(|core| core.generation == generation);
                            if !matches {
                                None
                            } else {
                                inner.core = None;
                                inner.host = None;
                                inner.port = None;
                                inner.started_at = None;
                                inner.running_task_count = 0;
                                inner.last_exit_reason = Some(reason.clone());
                                if intentional {
                                    None
                                } else if inner.state == LifecycleState::StopFailed {
                                    None
                                } else {
                                    inner.state = LifecycleState::Crashed;
                                    let decision = inner.crash_budget.record_crash(now_ms());
                                    if !decision.should_restart {
                                        inner.state = LifecycleState::CrashLoopStopped;
                                        eprintln!(
                                            "[zcode-server-cli] crash budget exhausted ({reason})"
                                        );
                                        None
                                    } else {
                                        eprintln!(
                                            "[zcode-server-cli] core crashed ({reason}); restarting in {}ms",
                                            decision.delay_ms
                                        );
                                        Some(decision.delay_ms)
                                    }
                                }
                            }
                        };
                        supervisor.persist().await;
                        if let Some(delay_ms) = should_restart {
                            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                            let restart = {
                                let inner = supervisor.inner.lock().await;
                                inner.state == LifecycleState::Crashed && inner.core.is_none()
                            };
                            if restart {
                                if let Err(error) = supervisor.launch_core().await {
                                    eprintln!("[zcode-server-cli] restart failed: {error}");
                                    let mut inner = supervisor.inner.lock().await;
                                    inner.state = LifecycleState::CrashLoopStopped;
                                    inner.last_exit_reason = Some(error);
                                    drop(inner);
                                    supervisor.persist().await;
                                }
                            }
                        }
                    }
                }
            }
        });
    }

    async fn handle_control(
        self: Arc<Self>,
        request: ControlRequest,
    ) -> Result<Value, ControlError> {
        match request.command {
            ControlCommand::Ping => Ok(json!({ "protocolVersion": SERVER_CLI_PROTOCOL_VERSION })),
            ControlCommand::Status => {
                Ok(serde_json::to_value(self.status().await).unwrap_or(Value::Null))
            }
            ControlCommand::Stop => {
                let supervisor = Arc::clone(&self);
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    let _ = supervisor.stop("control request").await;
                });
                Ok(json!({ "stopping": true }))
            }
            ControlCommand::Restart => {
                let supervisor = Arc::clone(&self);
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    if supervisor.stop_inner("restart", false).await.is_ok() {
                        if let Err(error) = Supervisor::start_boxed(Arc::clone(&supervisor)).await {
                            eprintln!("[zcode-server-cli] restart failed: {error}");
                        }
                    }
                });
                Ok(json!({ "restarting": true }))
            }
            ControlCommand::PrepareUpdate | ControlCommand::PrepareUninstall => {
                let count = self.inner.lock().await.running_task_count;
                Ok(json!({
                    "status": if count > 0 { "blocked" } else { "ready" },
                    "runningTaskCount": count,
                }))
            }
            ControlCommand::ApplyUpdate { force } => self
                .apply_update(force)
                .await
                .map_err(|error| ControlError::new("request-failed", error)),
            ControlCommand::ConfirmUninstall { confirmation } => {
                if confirmation != "DELETE" {
                    return Err(ControlError::new(
                        "request-failed",
                        "Uninstall confirmation must be DELETE",
                    ));
                }
                let count = self.inner.lock().await.running_task_count;
                if count > 0 {
                    return Err(ControlError::new(
                        "request-failed",
                        format!(
                            "Cannot uninstall while {count} task(s) are running; stop the server first"
                        ),
                    ));
                }
                let supervisor = Arc::clone(&self);
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    let _ = supervisor.stop("uninstall").await;
                });
                Ok(json!({ "uninstalled": true }))
            }
        }
    }

    async fn apply_update(self: &Arc<Self>, force: bool) -> Result<Value, String> {
        let pending = self
            .read_pending()
            .await?
            .ok_or_else(|| "No pending release is prepared".to_string())?;
        let running = self.inner.lock().await.running_task_count;
        if running > 0 && !force {
            return Err("Running tasks require --force for update".to_string());
        }
        let previous = self.read_current().await?;
        eprintln!(
            "[zcode-server-cli] applying pending release version={} force={force}",
            pending.version
        );
        self.stop_core("update", true).await?;
        {
            let mut inner = self.inner.lock().await;
            inner.state = LifecycleState::Updating;
            inner.active_release = Some(pending.clone());
        }
        self.persist().await;

        if let Err(error) = self.begin_transaction(previous.clone()).await {
            self.enter_update_rollback().await;
            return Err(error);
        }
        if let Err(error) = self
            .write_manifest(&self.options.layout.current_file, Some(&pending))
            .await
        {
            self.enter_update_rollback().await;
            return Err(error);
        }
        let _ = tokio::fs::remove_file(&self.options.layout.pending_file).await;

        let launch = self.launch_core().await;
        let ready = match launch {
            Ok(()) => self.wait_ready(self.options.core_ready_timeout).await,
            Err(error) => Err(error),
        };
        match ready {
            Ok(_) => {
                let _ = tokio::fs::remove_file(&self.options.layout.update_transaction_file).await;
                Ok(json!({ "applied": true, "version": pending.version }))
            }
            Err(error) => {
                eprintln!("[zcode-server-cli] release apply failed: {error}; rolling back");
                if let Err(stop_error) = self.stop_core("update-rollback", true).await {
                    eprintln!("[zcode-server-cli] rollback stop failed: {stop_error}");
                }
                self.enter_update_rollback().await;
                if let Err(restore_error) = self
                    .write_manifest(&self.options.layout.current_file, previous.as_ref())
                    .await
                {
                    let mut inner = self.inner.lock().await;
                    inner.state = LifecycleState::StopFailed;
                    inner.last_exit_reason =
                        Some(format!("rollback pointer restore failed: {restore_error}"));
                    drop(inner);
                    self.persist().await;
                    return Err(format!("{error}; rollback failed: {restore_error}"));
                }
                let _ = tokio::fs::remove_file(&self.options.layout.update_transaction_file).await;
                {
                    let mut inner = self.inner.lock().await;
                    inner.active_release = previous.clone();
                    inner.state = LifecycleState::Stopped;
                }
                if previous.is_some() {
                    let relaunch = self.launch_core().await;
                    if relaunch.is_ok() {
                        if let Err(rollback_error) =
                            self.wait_ready(self.options.core_ready_timeout).await
                        {
                            eprintln!(
                                "[zcode-server-cli] previous release did not become ready: {rollback_error}"
                            );
                            let _ = self.stop_core("update-rollback", true).await;
                            self.inner.lock().await.state = LifecycleState::Stopped;
                        }
                    }
                }
                self.persist().await;
                Err(error)
            }
        }
    }

    async fn enter_update_rollback(&self) {
        let mut inner = self.inner.lock().await;
        if inner.state == LifecycleState::Crashed {
            inner.state = LifecycleState::Updating;
        }
    }

    async fn begin_transaction(&self, previous: Option<ReleaseManifest>) -> Result<(), String> {
        let value = json!({ "previous": previous });
        atomic_write_json(&self.options.layout.update_transaction_file, &value)
            .map_err(|error| format!("write update transaction: {error}"))
    }

    async fn recover_interrupted_update(&self) -> Result<(), String> {
        let path = &self.options.layout.update_transaction_file;
        let raw = match tokio::fs::read_to_string(path).await {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(format!("read update transaction: {error}")),
        };
        let value: Value = serde_json::from_str(&raw)
            .map_err(|error| format!("update transaction is invalid: {error}"))?;
        let previous = match value.get("previous") {
            Some(Value::Null) | None => None,
            Some(_) => Some(
                serde_json::from_value::<ReleaseManifest>(value["previous"].clone())
                    .map_err(|error| format!("update transaction is invalid: {error}"))?,
            ),
        };
        self.write_manifest(&self.options.layout.current_file, previous.as_ref())
            .await?;
        let _ = tokio::fs::remove_file(path).await;
        Ok(())
    }

    async fn read_current_for_execution(&self) -> Result<Option<ReleaseManifest>, String> {
        let manifest = self.read_current().await?;
        if let Some(manifest) = &manifest {
            self.assert_release_dir(manifest)?;
        }
        Ok(manifest)
    }

    async fn read_current(&self) -> Result<Option<ReleaseManifest>, String> {
        self.read_manifest(&self.options.layout.current_file).await
    }

    async fn read_pending(&self) -> Result<Option<ReleaseManifest>, String> {
        self.read_manifest(&self.options.layout.pending_file).await
    }

    async fn read_manifest(&self, path: &Path) -> Result<Option<ReleaseManifest>, String> {
        let raw = match tokio::fs::read_to_string(path).await {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("read {}: {error}", path.display())),
        };
        let manifest: ReleaseManifest = serde_json::from_str(&raw)
            .map_err(|error| format!("invalid release manifest {}: {error}", path.display()))?;
        manifest.validate()?;
        Ok(Some(manifest))
    }

    async fn write_manifest(
        &self,
        path: &Path,
        manifest: Option<&ReleaseManifest>,
    ) -> Result<(), String> {
        match manifest {
            Some(manifest) => {
                self.assert_release_dir(manifest)?;
                let value = serde_json::to_value(manifest)
                    .map_err(|error| format!("serialize release manifest: {error}"))?;
                atomic_write_json(path, &value)
                    .map_err(|error| format!("write {}: {error}", path.display()))
            }
            None => {
                let _ = tokio::fs::remove_file(path).await;
                Ok(())
            }
        }
    }

    fn assert_release_dir(&self, manifest: &ReleaseManifest) -> Result<(), String> {
        let release_dir = crate::layout::normalize_absolute(&manifest.release_dir);
        let releases_dir = crate::layout::normalize_absolute(&self.options.layout.releases_dir);
        let canonical_release =
            std::fs::canonicalize(&release_dir).unwrap_or_else(|_| release_dir.clone());
        let canonical_releases =
            std::fs::canonicalize(&releases_dir).unwrap_or_else(|_| releases_dir.clone());
        if canonical_release == canonical_releases
            || canonical_release.starts_with(&canonical_releases)
        {
            Ok(())
        } else {
            Err(format!(
                "releaseDir {} is outside the server releases directory {}",
                release_dir.display(),
                releases_dir.display()
            ))
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct CrashDecision {
    should_restart: bool,
    delay_ms: u64,
}

#[derive(Default)]
struct CrashBudget {
    window_started_at: Option<u64>,
    crash_count: usize,
}

impl CrashBudget {
    fn record_crash(&mut self, now: u64) -> CrashDecision {
        if self
            .window_started_at
            .is_none_or(|started| now.saturating_sub(started) >= CRASH_WINDOW_MS)
        {
            self.window_started_at = Some(now);
            self.crash_count = 0;
        }
        let index = self.crash_count;
        self.crash_count += 1;
        let delay_ms = CRASH_BACKOFF_MS[index.min(CRASH_BACKOFF_MS.len() - 1)];
        CrashDecision {
            should_restart: index < CRASH_BACKOFF_MS.len(),
            delay_ms,
        }
    }

    fn snapshot(&mut self, now: u64) -> CrashBudgetSnapshot {
        if self
            .window_started_at
            .is_some_and(|started| now.saturating_sub(started) >= CRASH_WINDOW_MS)
        {
            self.window_started_at = None;
            self.crash_count = 0;
        }
        CrashBudgetSnapshot {
            window_started_at: self.window_started_at,
            crash_count: self.crash_count as u32,
            next_restart_delay_ms: CRASH_BACKOFF_MS.get(self.crash_count).copied().unwrap_or(0),
            exhausted: self.crash_count > CRASH_BACKOFF_MS.len(),
        }
    }
}

fn split_listen_address(address: &str) -> Option<(String, u16)> {
    let address = address.trim();
    let separator = address.rfind(':')?;
    let host = address[..separator].trim_matches(|ch| ch == '[' || ch == ']');
    let port = address[separator + 1..].parse::<u16>().ok()?;
    if host.is_empty() || port == 0 {
        return None;
    }
    Some((host.to_string(), port))
}

fn format_exit(status: &std::io::Result<std::process::ExitStatus>) -> String {
    match status {
        Ok(status) => format!(
            "core exited code={:?} success={}",
            status.code(),
            status.success()
        ),
        Err(error) => format!("core wait failed: {error}"),
    }
}

fn spawn_activity_poll(supervisor: Arc<Supervisor>, generation: u64, host: String, port: u16) {
    tokio::spawn(async move {
        let client = reqwest::Client::new();
        let url = format!("http://{host}:{port}/api/server-status");
        let mut last = 0u32;
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            {
                let inner = supervisor.inner.lock().await;
                if !inner
                    .core
                    .as_ref()
                    .is_some_and(|core| core.generation == generation)
                {
                    return;
                }
            }
            let Ok(response) = client.get(&url).send().await else {
                continue;
            };
            let Ok(value) = response.json::<Value>().await else {
                continue;
            };
            let Some(count) = value
                .get("runningTaskCount")
                .and_then(Value::as_u64)
                .map(|count| count as u32)
            else {
                continue;
            };
            if count != last {
                last = count;
                let _ = supervisor.events.send(CoreEvent::Activity {
                    generation,
                    running_task_count: count,
                });
            }
        }
    });
}

/// Resolve `zcode-server[.exe]`: env override, release runtime, next to this
/// binary, then a dev checkout target dir (TS launcher precedence).
fn resolve_server_binary(
    layout: &ServerLayout,
    release: Option<&ReleaseManifest>,
) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        "zcode-server.exe"
    } else {
        "zcode-server"
    };
    let mut candidates: Vec<PathBuf> = Vec::new();
    for key in ["ZCODE_RUST_SERVER_PATH", "ZCODE_RUST_HOST_PATH"] {
        if let Some(value) = std::env::var_os(key) {
            let value = PathBuf::from(value);
            if !value.as_os_str().is_empty() {
                candidates.push(value);
            }
        }
    }
    if let Some(release) = release {
        candidates.push(Path::new(&release.release_dir).join("runtime").join(exe));
    }
    if let Ok(current) = std::env::current_exe() {
        if let Some(parent) = current.parent() {
            candidates.push(parent.join(exe));
        }
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    candidates.push(cwd.join("native").join("target").join("release").join(exe));
    candidates.push(cwd.join("native").join("target").join("debug").join(exe));
    candidates.push(layout.server_root.join("runtime").join(exe));
    candidates.into_iter().find(|candidate| candidate.is_file())
}

/// Read `status.json`; used by the CLI `status`/`stop` fallback.
pub async fn persisted_or_stopped(
    layout: &ServerLayout,
    version: &str,
    service_registered: bool,
) -> Value {
    match crate::status::read_status_detailed(layout).await {
        crate::status::StatusRead::Valid(status) => {
            serde_json::to_value(status).unwrap_or(Value::Null)
        }
        _ => crate::status::stopped_status(version, service_registered),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_budget_matches_the_ts_backoff_table() {
        let mut budget = CrashBudget::default();
        let first = budget.record_crash(1_000);
        assert!(first.should_restart);
        assert_eq!(first.delay_ms, 1_000);
        let second = budget.record_crash(1_100);
        assert_eq!(second.delay_ms, 2_000);
        let mut last = second;
        for _ in 0..4 {
            last = budget.record_crash(1_200);
        }
        assert!(!last.should_restart);
        assert_eq!(last.delay_ms, 16_000);
        let snapshot = budget.snapshot(2_000);
        assert_eq!(snapshot.crash_count, 6);
        assert!(snapshot.exhausted);
    }

    #[test]
    fn crash_window_resets_the_budget() {
        let mut budget = CrashBudget::default();
        budget.record_crash(1_000);
        let next = budget.record_crash(1_000 + CRASH_WINDOW_MS + 1);
        assert_eq!(next.delay_ms, 1_000);
        assert_eq!(budget.snapshot(1_000 + CRASH_WINDOW_MS + 2).crash_count, 1);
    }

    #[test]
    fn listen_address_parsing_handles_ipv6() {
        assert_eq!(
            split_listen_address("127.0.0.1:3030"),
            Some(("127.0.0.1".to_string(), 3030))
        );
        assert_eq!(
            split_listen_address("[::1]:3030"),
            Some(("::1".to_string(), 3030))
        );
        assert_eq!(split_listen_address("nonsense"), None);
    }
}
