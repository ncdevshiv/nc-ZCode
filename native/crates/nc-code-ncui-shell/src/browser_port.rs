//! Native browser-control port backed by the NC-UI runtime (ADR-017 Phase 2/3).
//!
//! The host's `Browser` tool sends a `BrowserCommand` JSON; this port maps it
//! onto the embedded NC-UI window: a child webview is embedded into the
//! window's frame, and the page is driven with `Runtime.evaluate` through the
//! verified CDP WebSocket transport. Unsupported methods return the explicit
//! `capability_unsupported` result instead of pretending the page was driven.

use nc_code_host::tools::browser::BrowserControlPort;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const BACKEND_ID: &str = "iab:ncui";

/// Browser control over the embedded NC-UI window.
///
/// The application is created after the backend starts, so the port holds a
/// late-bound slot that main fills once the window exists.
#[derive(Clone)]
pub struct NcuiBrowserPort {
    window: Arc<Mutex<Option<ncui_core::WindowId>>>,
}

impl NcuiBrowserPort {
    /// Creates the port; main binds the window identity after launch.
    pub fn new() -> Self {
        Self {
            window: Arc::new(Mutex::new(None)),
        }
    }

    /// Binds the running window's identity into the port.
    pub fn bind_window(&self, window: ncui_core::WindowId) {
        *self
            .window
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(window);
    }

    fn with_window<R>(&self, f: impl FnOnce(ncui_core::WindowId) -> R) -> Result<R, String> {
        let guard = self
            .window
            .lock()
            .map_err(|_| "the browser port lock was poisoned".to_string())?;
        let Some(window) = guard.as_ref() else {
            return Err("the NC-UI window is not running".to_owned());
        };
        Ok(f(*window))
    }

    /// Sends one CDP command to the window's DevTools endpoint.
    fn cdp(&self, method: &str, params: Value) -> Result<Value, String> {
        let command = json!({ "id": 1, "method": method, "params": params });
        self.with_window(|window| {
            let Some(proxy) = ncui_webview_wry::engine_proxy() else {
                return Err("the NC-UI engine is not running".to_owned());
            };
            let (reply, answers) = std::sync::mpsc::channel();
            proxy
                .send_event(ncui_webview_wry::host::HostEvent::CdpRequest {
                    window: window.to_string(),
                    command,
                    reply,
                })
                .map_err(|error| error.to_string())?;
            answers
                .recv_timeout(Duration::from_secs(30))
                .map_err(|error| error.to_string())?
                .map_err(|error| error.to_string())
        })?
    }

    /// Embeds the child webview the page will be driven in.
    fn ensure_child(&self) -> Result<(), String> {
        self.with_window(|window| {
            let Some(proxy) = ncui_webview_wry::engine_proxy() else {
                return Err("the NC-UI engine is not running".to_owned());
            };
            let (reply, answers) = std::sync::mpsc::channel();
            proxy
                .send_event(ncui_webview_wry::host::HostEvent::CreateChild {
                    parent: window.to_string(),
                    request: Box::new(ncui_webview_child::ChildWebviewRequest {
                        url: "about:blank".to_owned(),
                        x: 0,
                        y: 0,
                        width: 800,
                        height: 600,
                    }),
                    reply,
                })
                .map_err(|error| error.to_string())?;
            answers
                .recv_timeout(Duration::from_secs(30))
                .map_err(|error| error.to_string())?
                .map(|_| ())
                .map_err(|error| error.to_string())
        })?
    }

    /// Evaluates a script in the child's page through the CDP transport.
    async fn eval(&self, expression: &str, timeout: Duration) -> Result<Value, (String, String)> {
        self.ensure_child().map_err(|error| ("child_failed".to_owned(), error))?;
        let expression = expression.to_owned();
        let this = self.clone();
        let task = tokio::task::spawn_blocking(move || {
            this.cdp(
                "Runtime.evaluate",
                json!({
                    "expression": expression,
                    "returnByValue": true,
                    "awaitPromise": true,
                    "userGesture": true,
                }),
            )
        });
        match tokio::time::timeout(timeout, task).await {
            Ok(Ok(result)) => result.map_err(|error| ("cdp_failed".to_owned(), error)),
            Ok(Err(error)) => Err(("join_failed".to_owned(), error.to_string())),
            Err(_) => Err(("timeout".to_owned(), "the CDP exchange timed out".to_owned())),
        }
    }
}

#[async_trait::async_trait]
impl BrowserControlPort for NcuiBrowserPort {
    async fn list(&self) -> Result<Value, String> {
        Ok(json!([{
            "id": BACKEND_ID,
            "generation": 1,
            "type": "iab",
            "name": "ZCode In-app Browser (NC-UI)",
            "capabilities": {
                "navigate": true,
                "evaluate": true,
                "state": true,
            },
        }]))
    }

    async fn execute(&self, command: &Value) -> Result<Value, String> {
        let Some(method) = command.get("method").and_then(Value::as_str) else {
            return Err("browser command is missing `method`".to_string());
        };
        let timeout = Duration::from_millis(
            command
                .get("timeout_ms")
                .and_then(Value::as_u64)
                .unwrap_or(30_000)
                .min(120_000),
        );
        match method {
            "navigate" => {
                let Some(url) = command.get("url").and_then(Value::as_str) else {
                    return Err("navigate requires `url`".to_string());
                };
                self.eval(&format!("window.location.href = {url:?}; true"), timeout)
                    .await
                    .map(|_| json!({ "navigated": true }))
                    .map_err(|(code, message)| format!("{code}: {message}"))
            }
            "evaluate" | "evaluate_js" => {
                let Some(expression) = command.get("expression").and_then(Value::as_str) else {
                    return Err("evaluate requires `expression`".to_string());
                };
                self.eval(expression, timeout)
                    .await
                    .map(|value| json!({ "result": value }))
                    .map_err(|(code, message)| format!("{code}: {message}"))
            }
            _ => Err(format!(
                "browser method `{method}` is not supported by the NC-UI backend"
            )),
        }
    }
}
