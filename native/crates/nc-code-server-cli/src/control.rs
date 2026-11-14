//! Supervisor control plane: JSON lines over a Unix domain socket or a Windows
//! named pipe (TS `ipc/{framing,controlServer,controlClient}.ts` parity).
//!
//! One request per connection; the client sends one line and reads one line.
//! Frames are capped at [`MAX_CONTROL_FRAME_BYTES`] and malformed frames get an
//! `invalid-request` response instead of silently stalling the lifecycle.

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;

use crate::contracts::{ControlRequest, ControlResponse, MAX_CONTROL_FRAME_BYTES};

pub type HandlerFuture =
    Pin<Box<dyn std::future::Future<Output = Result<Value, ControlError>> + Send>>;
pub type ControlHandler = Arc<dyn Fn(ControlRequest) -> HandlerFuture + Send + Sync>;

#[derive(Debug, Clone)]
pub struct ControlError {
    pub code: String,
    pub message: String,
    pub retryable: Option<bool>,
    pub io_kind: Option<std::io::ErrorKind>,
    pub raw_os_error: Option<i32>,
}

impl ControlError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retryable: None,
            io_kind: None,
            raw_os_error: None,
        }
    }

    pub fn from_io(context: &str, error: &std::io::Error) -> Self {
        Self {
            code: "request-failed".to_string(),
            message: format!("{context}: {error}"),
            retryable: None,
            io_kind: Some(error.kind()),
            raw_os_error: error.raw_os_error(),
        }
    }

    /// Endpoint missing/refused: the CLI may fall back to `status.json`.
    pub fn is_unavailable(&self) -> bool {
        matches!(
            self.io_kind,
            Some(
                std::io::ErrorKind::NotFound
                    | std::io::ErrorKind::ConnectionRefused
                    | std::io::ErrorKind::AddrNotAvailable
            )
        ) || self.raw_os_error == Some(2)
    }
}

impl std::fmt::Display for ControlError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ControlError {}

pub struct ControlServer {
    shutdown: Option<oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
}

impl ControlServer {
    pub async fn start(
        endpoint: impl Into<String>,
        handler: ControlHandler,
    ) -> std::io::Result<Self> {
        let endpoint = endpoint.into();
        let (shutdown, shutdown_rx) = oneshot::channel::<()>();
        #[cfg(unix)]
        let task = spawn_unix(endpoint, handler, shutdown_rx).await?;
        #[cfg(windows)]
        let task = spawn_windows(endpoint, handler, shutdown_rx)?;
        Ok(Self {
            shutdown: Some(shutdown),
            task,
        })
    }

    /// Stop accepting and wait for the accept loop to release the endpoint.
    pub async fn close(mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        let _ = tokio::time::timeout(Duration::from_millis(2_000), self.task).await;
    }
}

#[cfg(unix)]
async fn spawn_unix(
    endpoint: String,
    handler: ControlHandler,
    mut shutdown: oneshot::Receiver<()>,
) -> std::io::Result<tokio::task::JoinHandle<()>> {
    use tokio::net::UnixListener;
    let path = std::path::PathBuf::from(&endpoint);
    let _ = tokio::fs::remove_file(&path).await;
    if let Some(parent) = path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    let listener = UnixListener::bind(&path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown => break,
                accepted = listener.accept() => {
                    match accepted {
                        Ok((stream, _)) => {
                            let handler = Arc::clone(&handler);
                            tokio::spawn(async move {
                                let _ = serve_stream(stream, handler).await;
                            });
                        }
                        Err(_) => break,
                    }
                }
            }
        }
        let _ = tokio::fs::remove_file(path).await;
    }))
}

#[cfg(windows)]
fn spawn_windows(
    endpoint: String,
    handler: ControlHandler,
    mut shutdown: oneshot::Receiver<()>,
) -> std::io::Result<tokio::task::JoinHandle<()>> {
    use tokio::net::windows::named_pipe::ServerOptions;
    // The first instance is created before returning so a client cannot race the
    // listener setup (TS `listen()` resolves before returning).
    let mut current = ServerOptions::new().create(&endpoint)?;
    Ok(tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown => break,
                connected = current.connect() => {
                    if connected.is_err() {
                        break;
                    }
                    let next = match ServerOptions::new().create(&endpoint) {
                        Ok(next) => next,
                        Err(_) => break,
                    };
                    let connected = current;
                    current = next;
                    let handler = Arc::clone(&handler);
                    tokio::spawn(async move {
                        let _ = serve_stream(connected, handler).await;
                    });
                }
            }
        }
    }))
}

async fn serve_stream<S>(stream: S, handler: ControlHandler) -> std::io::Result<()>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let (read_half, mut write_half) = tokio::io::split(stream);
    let mut reader = BufReader::new(read_half);
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = reader.read_until(b'\n', &mut line).await?;
        if read == 0 {
            return Ok(());
        }
        if line.len() > MAX_CONTROL_FRAME_BYTES {
            let response = ControlResponse {
                id: "invalid-frame".to_string(),
                ok: false,
                result: None,
                error: Some(crate::contracts::ControlErrorBody {
                    code: "invalid-frame".to_string(),
                    message: "JSONL frame exceeds maximum size".to_string(),
                    retryable: None,
                }),
            };
            write_response(&mut write_half, &response).await?;
            return Ok(());
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let request: ControlRequest = match serde_json::from_str(text) {
            Ok(request) => request,
            Err(_) => {
                let response = ControlResponse {
                    id: "invalid-request".to_string(),
                    ok: false,
                    result: None,
                    error: Some(crate::contracts::ControlErrorBody {
                        code: "invalid-request".to_string(),
                        message: "Invalid control request".to_string(),
                        retryable: None,
                    }),
                };
                write_response(&mut write_half, &response).await?;
                return Ok(());
            }
        };
        let id = request.id.clone();
        let response = match handler(request).await {
            Ok(result) => ControlResponse {
                id,
                ok: true,
                result: Some(result),
                error: None,
            },
            Err(error) => ControlResponse {
                id,
                ok: false,
                result: None,
                error: Some(crate::contracts::ControlErrorBody {
                    code: error.code,
                    message: error.message.chars().take(500).collect(),
                    retryable: error.retryable,
                }),
            },
        };
        write_response(&mut write_half, &response).await?;
        return Ok(());
    }
}

async fn write_response<W>(writer: &mut W, response: &ControlResponse) -> std::io::Result<()>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    let text = serde_json::to_string(response).map_err(std::io::Error::other)?;
    writer.write_all(text.as_bytes()).await?;
    writer.write_all(b"\n").await?;
    writer.flush().await
}

/// Send one request and return its `result`. `timeout` covers connect+response.
pub async fn request(
    endpoint: &str,
    request: Value,
    timeout: Duration,
) -> Result<Value, ControlError> {
    match tokio::time::timeout(timeout, request_inner(endpoint, request)).await {
        Ok(result) => result,
        Err(_) => Err(ControlError::new(
            "timeout",
            "Supervisor control request timed out",
        )),
    }
}

async fn request_inner(endpoint: &str, request: Value) -> Result<Value, ControlError> {
    #[cfg(unix)]
    let stream = {
        use tokio::net::UnixStream;
        UnixStream::connect(endpoint)
            .await
            .map_err(|error| ControlError::from_io("connect", &error))?
    };
    #[cfg(windows)]
    let stream = {
        use tokio::net::windows::named_pipe::ClientOptions;
        ClientOptions::new()
            .open(endpoint)
            .map_err(|error| ControlError::from_io("connect", &error))?
    };
    let mut stream = stream;
    let line = serde_json::to_string(&request)
        .map_err(|error| ControlError::new("invalid-request", format!("encode failed: {error}")))?;
    stream
        .write_all(line.as_bytes())
        .await
        .map_err(|error| ControlError::from_io("write", &error))?;
    stream
        .write_all(b"\n")
        .await
        .map_err(|error| ControlError::from_io("write", &error))?;
    stream
        .flush()
        .await
        .map_err(|error| ControlError::from_io("flush", &error))?;
    let mut reader = BufReader::new(stream);
    let mut response_line = Vec::new();
    reader
        .read_until(b'\n', &mut response_line)
        .await
        .map_err(|error| ControlError::from_io("read", &error))?;
    if response_line.len() > MAX_CONTROL_FRAME_BYTES {
        return Err(ControlError::new(
            "invalid-frame",
            "response frame exceeds maximum size",
        ));
    }
    let response: ControlResponse = serde_json::from_slice(&response_line).map_err(|error| {
        ControlError::new("invalid-response", format!("decode failed: {error}"))
    })?;
    if response.ok {
        Ok(response.result.unwrap_or(Value::Null))
    } else {
        let error = response
            .error
            .unwrap_or(crate::contracts::ControlErrorBody {
                code: "request-failed".to_string(),
                message: "Supervisor request failed".to_string(),
                retryable: None,
            });
        Err(ControlError {
            code: error.code,
            message: error.message,
            retryable: error.retryable,
            io_kind: None,
            raw_os_error: None,
        })
    }
}

/// Build the request value the TS client sends (`{id, command, ...}`).
pub fn request_value(id: &str, command: &str, extra: Value) -> Value {
    let mut value = json!({ "id": id, "command": command });
    if let (Some(target), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
        for (key, entry) in extra {
            target.insert(key.clone(), entry.clone());
        }
    }
    value
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn round_trips_one_request_over_a_unix_socket() {
        let endpoint = std::env::temp_dir().join(format!(
            "nc-cli-control-{}-{}.sock",
            std::process::id(),
            crate::layout::random_hex(6)
        ));
        let endpoint_text = endpoint.to_string_lossy().to_string();
        let handler: ControlHandler = Arc::new(|request| {
            Box::pin(async move {
                match request.command {
                    crate::contracts::ControlCommand::Ping => Ok(json!({"protocolVersion": 1})),
                    _ => Err(ControlError::new("unknown", "unexpected command")),
                }
            })
        });
        let server = ControlServer::start(endpoint_text.clone(), handler)
            .await
            .expect("start");
        let response = request(
            &endpoint_text,
            request_value("cli-1", "ping", json!({})),
            Duration::from_secs(5),
        )
        .await
        .expect("ping");
        assert_eq!(response["protocolVersion"], json!(1));
        server.close().await;
        assert!(!endpoint.exists());
    }
}
