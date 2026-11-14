//! Stdio-channel proxy facade for remote sessions.
//!
//! TS remote WSL/Docker hosts run the channel protocol over the child process's
//! stdin/stdout (`packages/server/src/remote/stdio-socket.ts`). This is the Rust
//! client half: spawn a host command, frame requests into its stdin, decode
//! `ChannelMessage` frames from stdout, and expose the task channel.
//!
//! The child is owned here: [`StdioChannelClient::close`] kills and reaps it, so
//! a disposed remote session never leaves a host process behind.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use nc_code_channels::{CancelToken, Channel, ChannelContext, ChannelFailure, EventSubscription};
use nc_code_rpc::{encode_frame, encode_request, ChannelMessage, FrameDecoder, WireValue};
use nc_code_service_core::ServiceError;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot, watch, Mutex};

/// One live stdio channel connection to a spawned remote host.
pub struct StdioChannelClient {
    program: String,
    write_tx: mpsc::Sender<Vec<u8>>,
    pending: Arc<Mutex<HashMap<u32, oneshot::Sender<ChannelMessage>>>>,
    events: Arc<Mutex<HashMap<u32, mpsc::Sender<ChannelMessage>>>>,
    next_id: AtomicU32,
    control: Arc<AtomicBool>,
    pid: Option<u32>,
    /// Filled by the waiter task that owns the `Child` (single reaper).
    exit_rx: watch::Receiver<Option<std::process::ExitStatus>>,
    _tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl std::fmt::Debug for StdioChannelClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StdioChannelClient")
            .field("program", &self.program)
            .field("pid", &self.pid)
            .finish()
    }
}

impl StdioChannelClient {
    /// Spawn `program args...` and speak the framed channel protocol over its
    /// stdio. Fails closed when the process cannot start or its pipes are not
    /// available — never fabricates a session.
    pub async fn spawn(program: &str, args: &[String]) -> Result<Arc<Self>, ServiceError> {
        let program = program.trim();
        if program.is_empty() {
            return Err(ServiceError::invalid_params(
                "remote host program is required",
            ));
        }
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|error| {
            ServiceError::named(
                "RemoteSourceUnavailable",
                format!("spawn remote host ({program}): {error}"),
            )
        })?;
        let pid = child.id();
        let stdin = child.stdin.take().ok_or_else(|| {
            ServiceError::named("RemoteSourceUnavailable", "remote host stdin is not piped")
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            ServiceError::named("RemoteSourceUnavailable", "remote host stdout is not piped")
        })?;
        let stderr = child.stderr.take();

        let (write_tx, mut write_rx) = mpsc::channel::<Vec<u8>>(256);
        let pending: Arc<Mutex<HashMap<u32, oneshot::Sender<ChannelMessage>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let events: Arc<Mutex<HashMap<u32, mpsc::Sender<ChannelMessage>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let control = Arc::new(AtomicBool::new(true));

        let writer_control = Arc::clone(&control);
        let writer = tokio::spawn(async move {
            let mut stdin = stdin;
            while writer_control.load(Ordering::SeqCst) {
                match write_rx.recv().await {
                    Some(bytes) => {
                        if stdin.write_all(&bytes).await.is_err() {
                            break;
                        }
                        if stdin.flush().await.is_err() {
                            break;
                        }
                    }
                    None => break,
                }
            }
        });

        let pending_reader = Arc::clone(&pending);
        let events_reader = Arc::clone(&events);
        let reader_control = Arc::clone(&control);
        let reader = tokio::spawn(async move {
            let mut stdout = stdout;
            let mut decoder = FrameDecoder::default();
            let mut buffer = vec![0u8; 16 * 1024];
            while reader_control.load(Ordering::SeqCst) {
                match stdout.read(&mut buffer).await {
                    Ok(0) => break,
                    Ok(n) => match decoder.push(&buffer[..n]) {
                        Ok(frames) => {
                            for frame in frames {
                                let Ok(message) = ChannelMessage::decode(&frame.payload) else {
                                    continue;
                                };
                                route_message(message, &pending_reader, &events_reader).await;
                            }
                        }
                        Err(_) => break,
                    },
                    Err(_) => break,
                }
            }
        });

        let stderr_task = tokio::spawn(async move {
            let Some(stderr) = stderr else {
                return;
            };
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                eprintln!("[remote-host] {line}");
            }
        });

        // Single reaper: the waiter owns the Child, so registry disposal kills by
        // pid and this task still reaps it (no zombie, no double-wait).
        let (exit_tx, exit_rx) = watch::channel::<Option<std::process::ExitStatus>>(None);
        let waiter = tokio::spawn(async move {
            let status = child.wait().await;
            let _ = exit_tx.send(status.ok());
        });

        Ok(Arc::new(Self {
            program: program.to_string(),
            write_tx,
            pending,
            events,
            next_id: AtomicU32::new(1),
            control,
            pid,
            exit_rx,
            _tasks: vec![writer, reader, stderr_task, waiter],
        }))
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    fn alloc_id(&self) -> u32 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Invoke `channel/method` over stdio and await the correlated response.
    pub async fn invoke(
        &self,
        channel: &str,
        method: &str,
        arg: WireValue,
    ) -> Result<WireValue, ChannelFailure> {
        let id = self.alloc_id();
        let payload = encode_request(id, channel, method, &arg);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);
        self.send_framed(&payload).await?;
        let response = tokio::time::timeout(std::time::Duration::from_secs(30), rx)
            .await
            .map_err(|_| {
                ChannelFailure::error(format!("stdio invoke timed out: {channel}/{method}"))
            })
            .and_then(|result| {
                result.map_err(|_| {
                    ChannelFailure::error(format!("stdio channel closed: {channel}/{method}"))
                })
            })?;
        match response {
            ChannelMessage::PromiseSuccess { id: rid, data } if rid == id => Ok(data),
            ChannelMessage::PromiseError { id: rid, data } if rid == id => {
                let message = data
                    .get("message")
                    .and_then(|value| value.as_str())
                    .unwrap_or("remote channel error")
                    .to_string();
                let name = data
                    .get("name")
                    .and_then(|value| value.as_str())
                    .unwrap_or("Error")
                    .to_string();
                Err(ChannelFailure::error_named(name, message))
            }
            ChannelMessage::PromiseErrorObj { id: rid, data } if rid == id => {
                Err(ChannelFailure::Thrown(data))
            }
            other => Err(ChannelFailure::error(format!(
                "stdio invoke unexpected response for {channel}/{method}: {other:?}"
            ))),
        }
    }

    /// Subscribe to `channel/event` over stdio (`EventListen`).
    pub async fn listen(
        &self,
        channel: &str,
        event: &str,
        arg: WireValue,
    ) -> Result<EventSubscription, ChannelFailure> {
        let id = self.alloc_id();
        let payload = ChannelMessage::EventListen {
            id,
            channel: channel.to_string(),
            method: event.to_string(),
            arg,
        }
        .encode();
        let (tx, mut rx) = mpsc::channel::<ChannelMessage>(256);
        self.events.lock().await.insert(id, tx);
        self.send_framed(&payload).await?;
        let (out_tx, out_rx) = mpsc::channel::<WireValue>(256);
        tokio::spawn(async move {
            while let Some(message) = rx.recv().await {
                if let ChannelMessage::EventFire { data, .. } = message {
                    if out_tx.send(data).await.is_err() {
                        break;
                    }
                }
            }
        });
        Ok(EventSubscription::from_receiver(out_rx))
    }

    async fn send_framed(&self, payload: &[u8]) -> Result<(), ChannelFailure> {
        self.write_tx
            .send(encode_frame(payload))
            .await
            .map_err(|_| ChannelFailure::error("remote host stdin is closed"))
    }

    /// Kill and reap the host process (idempotent). Pending requests/events are
    /// dropped so callers never hang on a disposed child.
    pub async fn close(&self) {
        if self.control.swap(false, Ordering::SeqCst) {
            self.pending.lock().await.clear();
            self.events.lock().await.clear();
        }
        if let Some(pid) = self.pid {
            let _ = nc_code_proc::kill_tree(pid, 2_000);
        }
        let mut exit_rx = self.exit_rx.clone();
        if exit_rx.borrow().is_none() {
            let _ =
                tokio::time::timeout(std::time::Duration::from_secs(5), exit_rx.changed()).await;
        }
    }

    /// Watch for the host child exit. The registry's monitor awaits this to emit
    /// `session-closed` for an unexpected exit (dispose sets its stop flag first).
    pub fn exit_receiver(&self) -> watch::Receiver<Option<std::process::ExitStatus>> {
        self.exit_rx.clone()
    }

    pub fn exit_status(&self) -> Option<std::process::ExitStatus> {
        *self.exit_rx.borrow()
    }
}

async fn route_message(
    message: ChannelMessage,
    pending: &Mutex<HashMap<u32, oneshot::Sender<ChannelMessage>>>,
    events: &Mutex<HashMap<u32, mpsc::Sender<ChannelMessage>>>,
) {
    let id = match &message {
        ChannelMessage::PromiseSuccess { id, .. }
        | ChannelMessage::PromiseError { id, .. }
        | ChannelMessage::PromiseErrorObj { id, .. }
        | ChannelMessage::EventFire { id, .. } => *id,
        _ => return,
    };
    if let Some(tx) = pending.lock().await.remove(&id) {
        let _ = tx.send(message);
        return;
    }
    if let Some(tx) = events.lock().await.get(&id) {
        let _ = tx.send(message).await;
    }
}

/// Task-shaped stdio facade: forwards every `Channel::call`/`listen` to the
/// spawned host's `zcode-task` channel. Holds no local task state.
pub struct StdioTaskService {
    client: Arc<StdioChannelClient>,
}

impl StdioTaskService {
    pub async fn spawn(program: &str, args: &[String]) -> Result<Arc<Self>, ServiceError> {
        let client = StdioChannelClient::spawn(program, args).await?;
        Ok(Arc::new(Self { client }))
    }

    pub fn client(&self) -> &Arc<StdioChannelClient> {
        &self.client
    }
}

#[async_trait]
impl Channel for StdioTaskService {
    async fn call(
        &self,
        _ctx: &ChannelContext,
        command: &str,
        args: Vec<WireValue>,
        _cancel: CancelToken,
    ) -> Result<WireValue, ChannelFailure> {
        let arg = args.into_iter().next().unwrap_or(WireValue::Undefined);
        self.client.invoke("zcode-task", command, arg).await
    }

    async fn listen(
        &self,
        _ctx: &ChannelContext,
        event: &str,
        arg: WireValue,
    ) -> Result<EventSubscription, ChannelFailure> {
        self.client.listen("zcode-task", event, arg).await
    }
}
