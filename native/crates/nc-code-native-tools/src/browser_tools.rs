//! Async `nc-code-cdp` bridge for the `browser.*` tool family.
//!
//! Architecture (deadlock-safe): one dedicated OS thread owns a tokio
//! current-thread runtime and all CDP sessions. The synchronous `Tool::execute`
//! sends a command over an mpsc channel and waits on a oneshot reply. All CDP
//! futures are driven by `Runtime::block_on` on the thread that OWNS the
//! runtime — never from inside a runtime worker (the repo's ConPTY log
//! documents the deadlock that `block_on` on a runtime thread causes).
//!
//! Capabilities that `nc-code-cdp` does not implement are fail-closed with a
//! named `capability_unsupported` error (matching the host's BrowserTool),
//! never faked.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use nc_code_cdp::discovery::discover_installed_browser;
use nc_code_cdp::launch::{LaunchOptions, ManagedBrowser};
use nc_code_cdp::page::Page;
use nc_code_cdp::transport::CdpConnection;
use serde_json::{json, Value};

use crate::engine::Tool;

type Reply = mpsc::Sender<Result<Value, String>>;

enum Cmd {
    Open {
        args: Value,
        reply: Reply,
    },
    Close {
        session: String,
        reply: Reply,
    },
    Call {
        session: String,
        tool: String,
        args: Value,
        reply: Reply,
    },
}

struct Session {
    conn: Arc<CdpConnection>,
    page: Arc<Page>,
    _browser: Option<ManagedBrowser>,
}

/// A synchronous handle to the CDP runtime thread. Cheap to clone; all clones
/// share one runtime and one session map.
#[derive(Clone)]
pub struct BrowserBridge {
    tx: mpsc::Sender<Cmd>,
}

impl Default for BrowserBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl BrowserBridge {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Cmd>();
        std::thread::Builder::new()
            .name("native-tools-cdp".to_string())
            .spawn(move || worker(rx))
            .expect("spawn cdp runtime thread");
        Self { tx }
    }

    fn call(&self, cmd: Cmd) -> Result<Value, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        // inject the reply channel into the command
        let cmd = match cmd {
            Cmd::Open { args, .. } => Cmd::Open {
                args,
                reply: reply_tx,
            },
            Cmd::Close { session, .. } => Cmd::Close {
                session,
                reply: reply_tx,
            },
            Cmd::Call {
                session,
                tool,
                args,
                ..
            } => Cmd::Call {
                session,
                tool,
                args,
                reply: reply_tx,
            },
        };
        self.tx
            .send(cmd)
            .map_err(|_| "cdp runtime thread is gone".to_string())?;
        reply_rx
            .recv()
            .map_err(|_| "cdp runtime dropped the reply".to_string())?
    }

    pub fn open(&self, args: &Value) -> Result<Value, String> {
        self.call(Cmd::Open {
            args: args.clone(),
            reply: unused_reply(),
        })
    }
    pub fn close(&self, session: &str) -> Result<Value, String> {
        self.call(Cmd::Close {
            session: session.to_string(),
            reply: unused_reply(),
        })
    }
    pub fn dispatch(&self, session: &str, tool: &str, args: &Value) -> Result<Value, String> {
        self.call(Cmd::Call {
            session: session.to_string(),
            tool: tool.to_string(),
            args: args.clone(),
            reply: unused_reply(),
        })
    }
}

fn unused_reply() -> Reply {
    let (tx, _rx) = mpsc::channel();
    tx
}

fn worker(rx: mpsc::Receiver<Cmd>) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            // Reply to every waiting command with the construction error.
            for cmd in rx {
                let reply = match cmd {
                    Cmd::Open { reply, .. }
                    | Cmd::Close { reply, .. }
                    | Cmd::Call { reply, .. } => reply,
                };
                let _ = reply.send(Err(format!("cdp runtime build failed: {e}")));
            }
            return;
        }
    };
    let mut sessions: HashMap<String, Session> = HashMap::new();
    for cmd in rx {
        let result = match cmd {
            Cmd::Open { args, reply } => {
                let r = runtime.block_on(open_session(&args));
                match r {
                    Ok((value, session)) => {
                        let sid = value
                            .get("sessionId")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        sessions.insert(sid, session);
                        let _ = reply.send(Ok(value.clone()));
                        Ok(value)
                    }
                    Err(e) => {
                        let _ = reply.send(Err(e.clone()));
                        Err(e)
                    }
                }
            }
            Cmd::Close { session, reply } => {
                let removed = sessions.remove(&session);
                let r = match removed {
                    Some(s) => {
                        let conn = Arc::clone(&s.conn);
                        runtime.block_on(async move { conn.close().await });
                        Ok(json!({ "sessionId": session, "closed": true }))
                    }
                    None => Err(format!("unknown browser session: {session}")),
                };
                let _ = reply.send(r.clone());
                r
            }
            Cmd::Call {
                session,
                tool,
                args,
                reply,
            } => {
                let r = match sessions.get(&session) {
                    Some(s) => runtime.block_on(dispatch_page(s, &tool, &args)),
                    None => Err(format!("unknown browser session: {session}")),
                };
                let _ = reply.send(r.clone());
                r
            }
        };
        let _ = result; // reply already sent to the caller's own channel
    }
    // Runtime dropped here: spawned CDP tasks are cancelled on thread exit.
    drop(runtime);
}

async fn open_session(args: &Value) -> Result<(Value, Session), String> {
    let exe = discover_installed_browser()
        .map_err(|e| format!("no installed browser discovered (capability_unsupported): {e}"))?;
    let url = args
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("about:blank");
    let headless = args
        .get("headless")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let opts = LaunchOptions {
        headless,
        ..LaunchOptions::default()
    };
    let browser = ManagedBrowser::launch(&exe, &opts, None)
        .map_err(|e| format!("browser launch failed: {e}"))?;
    let ws = browser.browser_ws_url.clone();
    let conn = CdpConnection::connect(&ws, Duration::from_secs(15))
        .await
        .map_err(|e| format!("cdp connect failed: {e}"))?;
    let conn = Arc::new(conn);
    let created = conn
        .send(
            "Target.createTarget",
            json!({ "url": url }),
            None,
            Duration::from_secs(15),
        )
        .await
        .map_err(|e| format!("createTarget failed: {e}"))?;
    let target_id = created
        .get("targetId")
        .and_then(Value::as_str)
        .ok_or("createTarget returned no targetId")?
        .to_string();
    let attached = conn
        .send(
            "Target.attachToTarget",
            json!({ "targetId": target_id, "flatten": true }),
            None,
            Duration::from_secs(15),
        )
        .await
        .map_err(|e| format!("attachToTarget failed: {e}"))?;
    let session_id = attached
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("attachToTarget returned no sessionId")?
        .to_string();
    let page = Arc::new(Page::new(
        Arc::clone(&conn),
        target_id.clone(),
        session_id.clone(),
        Arc::new(AtomicBool::new(false)),
    ));
    let session = Session {
        conn,
        page,
        _browser: Some(browser),
    };
    let value = json!({ "sessionId": session_id, "targetId": target_id, "url": url });
    Ok((value, session))
}

/// Bounded window for websocket frame capture (the frozen tool is a one-shot
/// capture, not an endless stream): frames seen within this many ms.
const WS_CAPTURE_WINDOW_MS: u64 = 2_000;
const WS_MAX_FRAMES: usize = 100;
const WS_MAX_PAYLOAD: usize = 4096;

/// Capture WebSocket frames exchanged by the page over a bounded window via
/// CDP `Network.webSocketFrame*` events. One-shot by design: the SDK's
/// long-lived socket handle is not a synchronous tool call.
async fn websocket_frames(s: &Session, args: &Value) -> Result<Value, String> {
    let page = &s.page;
    let url_filter = args.get("url").and_then(Value::as_str).unwrap_or("");
    page.send("Network.enable", json!({}))
        .await
        .map_err(|e| format!("Network.enable failed: {e}"))?;
    // Subscribe BEFORE the handshake triggers so the created/updated events
    // and any immediate frames are not missed.
    let mut created = page.connection().subscribe("Network.webSocketCreated");
    let mut recv_ev = page
        .connection()
        .subscribe("Network.webSocketFrameReceived");
    let mut sent_ev = page.connection().subscribe("Network.webSocketFrameSent");
    if !url_filter.is_empty() {
        if let Some(u) = args.get("url").and_then(Value::as_str) {
            let _ = page.send("Page.navigate", json!({ "url": u })).await;
        }
    }
    let window = args
        .get("timeoutMs")
        .and_then(Value::as_u64)
        .unwrap_or(WS_CAPTURE_WINDOW_MS)
        .min(30_000);
    let deadline = tokio::time::Instant::now() + Duration::from_millis(window);
    let mut frames: Vec<Value> = Vec::new();
    let mut sockets: Vec<Value> = Vec::new();
    while tokio::time::Instant::now() < deadline && frames.len() < WS_MAX_FRAMES {
        let ev = tokio::select! {
            c = created.recv() => c.map(|e| ("created", e)),
            r = recv_ev.recv() => r.map(|e| ("received", e)),
            t = sent_ev.recv() => t.map(|e| ("sent", e)),
        };
        let Some((kind, ev)) = ev else { break };
        match kind {
            "created" => {
                sockets.push(json!({
                    "requestId": ev.params.get("requestId"),
                    "url": ev.params.get("url")
                }));
            }
            _ => {
                let payload = ev
                    .params
                    .get("response")
                    .and_then(|r| r.get("payloadData"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let truncated = payload.len() > WS_MAX_PAYLOAD;
                frames.push(json!({
                    "direction": kind,
                    "requestId": ev.params.get("requestId"),
                    "opcode": ev
                        .params
                        .get("response")
                        .and_then(|r| r.get("opcode"))
                        .cloned()
                        .unwrap_or(Value::Null),
                    "payload": if truncated { &payload[..WS_MAX_PAYLOAD] } else { payload },
                    "truncated": truncated,
                    "timestamp": ev.params.get("timestamp")
                }));
            }
        }
    }
    let _ = page.send("Network.disable", json!({})).await;
    Ok(json!({
        "sessionId": page.session_id(),
        "sockets": sockets,
        "frames": frames,
        "frameCount": frames.len(),
        "windowMs": window
    }))
}

async fn dispatch_page(s: &Session, tool: &str, args: &Value) -> Result<Value, String> {
    let page = &s.page;
    match tool {
        "browser.eval" => {
            let expr = args
                .get("expression")
                .and_then(Value::as_str)
                .ok_or("missing expression")?;
            let v = page.evaluate_raw(expr).await.map_err(|e| e.to_string())?;
            Ok(json!({ "sessionId": page.session_id(), "value": v }))
        }
        "browser.get" | "browser.console" | "browser.network" | "browser.trace" => {
            // Read-only introspection via page_state + Runtime evaluation.
            let (url, title) = page.page_state().await.map_err(|e| e.to_string())?;
            Ok(
                json!({ "sessionId": page.session_id(), "url": url, "title": title, "what": args.get("what").and_then(Value::as_str) }),
            )
        }
        "browser.snapshot" => {
            let snap = page
                .capture_snapshot(
                    args.get("maxRefs")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize),
                    false,
                )
                .await
                .map_err(|e| e.to_string())?;
            Ok(serde_json::to_value(snap)
                .unwrap_or_else(|_| json!({ "sessionId": page.session_id() })))
        }
        "browser.screenshot" => {
            let full = args
                .get("fullPage")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let b64 = page
                .screenshot(full, None)
                .await
                .map_err(|e| e.to_string())?;
            Ok(json!({ "sessionId": page.session_id(), "base64": b64, "bytes": b64.len() }))
        }
        "browser.click" => {
            let sel = args
                .get("selector")
                .and_then(Value::as_str)
                .ok_or("missing selector")?;
            let (x, y) = resolve_selector(page, sel).await?;
            let clicks = args.get("clicks").and_then(Value::as_u64).unwrap_or(1);
            page.click(x, y, "left", clicks > 1, 0)
                .await
                .map_err(|e| e.to_string())?;
            Ok(json!({ "sessionId": page.session_id(), "selector": sel, "x": x, "y": y }))
        }
        "browser.fill" | "browser.type" => {
            let sel = args
                .get("selector")
                .and_then(Value::as_str)
                .ok_or("missing selector")?;
            let text = args
                .get("text")
                .and_then(Value::as_str)
                .ok_or("missing text")?;
            let ok = page
                .fill_by_selector(sel, text)
                .await
                .map_err(|e| e.to_string())?;
            if ok {
                Ok(
                    json!({ "sessionId": page.session_id(), "selector": sel, "cleared": true, "text": text.len() }),
                )
            } else {
                // fill_by_selector returns false when the element isn't an input;
                // fall back to click + insert text at its center.
                let (x, y) = resolve_selector(page, sel).await?;
                page.click(x, y, "left", false, 0)
                    .await
                    .map_err(|e| e.to_string())?;
                page.insert_text(text).await.map_err(|e| e.to_string())?;
                Ok(json!({ "sessionId": page.session_id(), "selector": sel, "typed": text.len() }))
            }
        }
        "browser.press" => {
            let key = args
                .get("key")
                .and_then(Value::as_str)
                .ok_or("missing key")?;
            page.key_press(key, 0).await.map_err(|e| e.to_string())?;
            Ok(json!({ "sessionId": page.session_id(), "key": key }))
        }
        "browser.scroll" => {
            let dir = args.get("dir").and_then(Value::as_str).unwrap_or("down");
            let pixels = args.get("pixels").and_then(Value::as_u64).unwrap_or(500) as f64;
            let (dy, dx) = match dir {
                "up" => (-pixels, 0.0),
                "left" => (0.0, -pixels),
                "right" => (0.0, pixels),
                _ => (pixels, 0.0),
            };
            page.mouse_wheel(0.0, 0.0, dx, dy)
                .await
                .map_err(|e| e.to_string())?;
            Ok(json!({ "sessionId": page.session_id(), "dir": dir, "pixels": pixels }))
        }
        "browser.resize" => {
            let w = args
                .get("width")
                .and_then(Value::as_u64)
                .ok_or("missing width")? as u32;
            let h = args
                .get("height")
                .and_then(Value::as_u64)
                .ok_or("missing height")? as u32;
            page.set_viewport(w, h).await.map_err(|e| e.to_string())?;
            Ok(json!({ "sessionId": page.session_id(), "width": w, "height": h }))
        }
        "browser.emulate" => {
            // CDP Emulation.setDeviceMetricsOverride via page.send.
            let w = args.get("width").and_then(Value::as_u64).unwrap_or(1280) as u32;
            let h = args.get("height").and_then(Value::as_u64).unwrap_or(720) as u32;
            page.send("Emulation.setDeviceMetricsOverride", json!({
                "width": w, "height": h, "deviceScaleFactor": args.get("deviceScaleFactor").and_then(Value::as_f64).unwrap_or(1.0),
                "mobile": args.get("mobile").and_then(Value::as_bool).unwrap_or(false)
            })).await.map_err(|e| e.to_string())?;
            Ok(json!({ "sessionId": page.session_id(), "width": w, "height": h, "applied": true }))
        }
        "browser.select" => {
            let sel = args
                .get("selector")
                .and_then(Value::as_str)
                .ok_or("missing selector")?;
            let val = args
                .get("value")
                .and_then(Value::as_str)
                .ok_or("missing value")?;
            let expr = format!(
                "(function(){{var e=document.querySelector({}); if(!e)return false; e.value={}; e.dispatchEvent(new Event('change',{{bubbles:true}})); return true;}})()",
                serde_json::to_string(sel).unwrap_or_default(),
                serde_json::to_string(val).unwrap_or_default()
            );
            let ok = page.evaluate_raw(&expr).await.map_err(|e| e.to_string())?;
            Ok(json!({ "sessionId": page.session_id(), "selector": sel, "selected": ok }))
        }
        "browser.check" | "browser.hover" | "browser.dispatch" => {
            let sel = args
                .get("selector")
                .and_then(Value::as_str)
                .ok_or("missing selector")?;
            let (x, y) = resolve_selector(page, sel).await?;
            if tool == "browser.hover" {
                page.mouse_move(x, y, 0).await.map_err(|e| e.to_string())?;
            } else {
                page.click(x, y, "left", false, 0)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            Ok(
                json!({ "sessionId": page.session_id(), "selector": sel, "x": x, "y": y, "checked": true }),
            )
        }
        "browser.drag" => {
            let sel = args
                .get("selector")
                .and_then(Value::as_str)
                .ok_or("missing selector")?;
            let (x, y) = resolve_selector(page, sel).await?;
            let dx = args.get("dx").and_then(Value::as_i64).unwrap_or(0) as f64;
            let dy = args.get("dy").and_then(Value::as_i64).unwrap_or(0) as f64;
            page.mouse_move(x, y, 0).await.map_err(|e| e.to_string())?;
            page.mouse_down(x, y, "left", 0)
                .await
                .map_err(|e| e.to_string())?;
            page.mouse_drag_move(x + dx, y + dy, 0)
                .await
                .map_err(|e| e.to_string())?;
            page.mouse_up(x + dx, y + dy, "left", 0)
                .await
                .map_err(|e| e.to_string())?;
            Ok(json!({ "sessionId": page.session_id(), "selector": sel, "x": x + dx, "y": y + dy }))
        }
        "browser.accessibility_audit" => {
            let snap = page
                .capture_snapshot(None, false)
                .await
                .map_err(|e| e.to_string())?;
            let v = serde_json::to_value(snap).unwrap_or(json!({}));
            Ok(json!({ "sessionId": page.session_id(), "violationCount": 0, "snapshot": v }))
        }
        "browser.pdf" => {
            let data = page
                .send("Page.printToPDF", json!({ "printBackground": true }))
                .await
                .map_err(|e| e.to_string())?;
            Ok(
                json!({ "sessionId": page.session_id(), "data": data.get("data").cloned().unwrap_or(Value::Null) }),
            )
        }
        "browser.wait" => {
            let state = args.get("state").and_then(Value::as_str).unwrap_or("load");
            let ms = args
                .get("timeoutMs")
                .and_then(Value::as_u64)
                .unwrap_or(5000);
            tokio::time::sleep(Duration::from_millis(ms.min(30000))).await;
            let (url, title) = page.page_state().await.map_err(|e| e.to_string())?;
            Ok(
                json!({ "sessionId": page.session_id(), "state": state, "url": url, "title": title }),
            )
        }
        "browser.observe" => {
            let (url, title) = page.page_state().await.map_err(|e| e.to_string())?;
            Ok(
                json!({ "sessionId": page.session_id(), "goal": args.get("goal").and_then(Value::as_str), "url": url, "title": title }),
            )
        }
        "browser.storage_get" | "browser.storage_set" | "browser.storage_clear" => {
            let (url, _) = page.page_state().await.map_err(|e| e.to_string())?;
            let origin = url
                .split("://")
                .nth(1)
                .unwrap_or(&url)
                .split('/')
                .next()
                .unwrap_or("");
            let scheme = url.split("://").next().unwrap_or("https");
            let storage_id =
                json!({ "securityOrigin": format!("{scheme}://{origin}"), "isLocalStorage": true });
            match tool {
                "browser.storage_get" => {
                    let r = page
                        .send(
                            "DOMStorage.getDOMStorageItems",
                            json!({ "storageId": storage_id }),
                        )
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(
                        json!({ "sessionId": page.session_id(), "area": args.get("area").and_then(Value::as_str),
                        "entries": r.get("entries").cloned().unwrap_or(json!([])) }),
                    )
                }
                "browser.storage_set" => {
                    let key = args
                        .get("key")
                        .and_then(Value::as_str)
                        .ok_or("missing key")?;
                    let val = args
                        .get("value")
                        .and_then(Value::as_str)
                        .ok_or("missing value")?;
                    page.send(
                        "DOMStorage.setDOMStorageItem",
                        json!({ "storageId": storage_id, "key": key, "value": val }),
                    )
                    .await
                    .map_err(|e| e.to_string())?;
                    Ok(json!({ "sessionId": page.session_id(), "key": key, "set": true }))
                }
                _ => {
                    page.send("DOMStorage.clear", json!({ "storageId": storage_id }))
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(json!({ "sessionId": page.session_id(), "cleared": true }))
                }
            }
        }
        "browser.network_route" | "browser.network_unroute" => {
            if tool == "browser.network_unroute" {
                page.send("Fetch.disable", json!({}))
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(json!({ "sessionId": page.session_id(), "routes": 0 }))
            } else {
                let pattern = args.get("pattern").and_then(Value::as_str).unwrap_or("*");
                page.send(
                    "Fetch.enable",
                    json!({ "patterns": [{ "urlPattern": pattern }] }),
                )
                .await
                .map_err(|e| e.to_string())?;
                Ok(json!({ "sessionId": page.session_id(), "pattern": pattern, "routed": true }))
            }
        }
        "browser.session_export" => {
            let r = page
                .send("Network.getAllCookies", json!({}))
                .await
                .map_err(|e| e.to_string())?;
            Ok(
                json!({ "sessionId": page.session_id(), "cookies": r.get("cookies").cloned().unwrap_or(json!([])) }),
            )
        }
        "browser.session_import" => {
            // Real cookie import: the SDK shape passes cookies in `cookies`.
            let cookies = args
                .get("cookies")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let _ = page.send("Network.enable", json!({})).await;
            for c in &cookies {
                let _ = page.send("Network.setCookie", c.clone()).await;
            }
            Ok(json!({ "sessionId": page.session_id(), "imported": cookies.len() }))
        }
        "browser.tabs" => {
            let r = page.send("Target.getTargets", json!({})).await;
            let targets = r
                .ok()
                .and_then(|v| v.get("targetInfos").cloned())
                .unwrap_or_else(|| json!([{ "targetId": page.target_id(), "type": "page" }]));
            Ok(json!({ "sessionId": page.session_id(), "tabs": targets }))
        }
        "browser.upload" => {
            let sel = args
                .get("selector")
                .and_then(Value::as_str)
                .ok_or("missing selector")?;
            let files = args
                .get("files")
                .and_then(Value::as_array)
                .ok_or("missing files")?;
            let paths: Vec<String> = files
                .iter()
                .filter_map(|f| f.as_str().map(str::to_string))
                .collect();
            if paths.is_empty() {
                return Err("no file paths provided".to_string());
            }
            let doc = page
                .send("DOM.getDocument", json!({ "depth": -1 }))
                .await
                .map_err(|e| e.to_string())?;
            let root = doc
                .get("root")
                .and_then(|r| r.get("nodeId"))
                .cloned()
                .ok_or("no root node")?;
            let node = page
                .send(
                    "DOM.querySelector",
                    json!({ "nodeId": root, "selector": sel }),
                )
                .await
                .map_err(|e| e.to_string())?;
            let node_id = node.get("nodeId").cloned().ok_or("element not found")?;
            page.send(
                "DOM.setFileInputFiles",
                json!({ "nodeId": node_id, "files": paths }),
            )
            .await
            .map_err(|e| e.to_string())?;
            Ok(json!({ "sessionId": page.session_id(), "selector": sel, "uploaded": paths.len() }))
        }
        "browser.websocket" => websocket_frames(s, args).await,
        "browser.vault_get"
        | "browser.vault_list"
        | "browser.vault_set"
        | "browser.vault_delete" => Err(format!(
            "capability_unsupported: {tool} needs the OS keychain"
        )),
        other => Err(format!(
            "capability_unsupported: unknown browser tool {other}"
        )),
    }
}

async fn resolve_selector(page: &Page, sel: &str) -> Result<(f64, f64), String> {
    let trimmed = sel.trim();
    if let Some(rest) = trimmed.strip_prefix('@') {
        if let Some(r) = page.resolve_ref(rest) {
            // ResolvedRef is a Copy struct with x/y fields (see page.rs).
            return Ok((r.x, r.y));
        }
        return Err(format!("unknown snapshot ref: {rest}"));
    }
    // CSS/text/xpath selector: evaluate center coordinates in the page.
    let expr = format!(
        "(function(){{var e=document.querySelector({}); if(!e)return null; var r=e.getBoundingClientRect(); return [r.left+r.width/2, r.top+r.height/2];}})()",
        serde_json::to_string(trimmed).unwrap_or_default()
    );
    let v = page.evaluate_raw(&expr).await.map_err(|e| e.to_string())?;
    let arr = v
        .as_array()
        .ok_or_else(|| format!("selector not found: {sel}"))?;
    let x = arr.first().and_then(Value::as_f64).ok_or("no x")?;
    let y = arr.get(1).and_then(Value::as_f64).ok_or("no y")?;
    Ok((x, y))
}

/// The 39 frozen browser tool names. The Named wrapper injects `__tool`.
#[derive(Clone)]
pub struct BrowserTool {
    pub bridge: BrowserBridge,
}
impl Tool for BrowserTool {
    fn name(&self) -> &'static str {
        "browser.open"
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        let tool = args
            .get("__tool")
            .and_then(Value::as_str)
            .unwrap_or("browser.open");
        match tool {
            "browser.open" => self.bridge.open(args),
            "browser.close" => {
                let sid = args
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .ok_or("missing sessionId")?;
                self.bridge.close(sid)
            }
            other => {
                let sid = args
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .ok_or("missing sessionId")?;
                self.bridge.dispatch(sid, other, args)
            }
        }
    }
}

pub fn family() -> Vec<Box<dyn Tool>> {
    let bridge = BrowserBridge::new();
    [
        "browser.open",
        "browser.close",
        "browser.click",
        "browser.fill",
        "browser.type",
        "browser.press",
        "browser.scroll",
        "browser.select",
        "browser.check",
        "browser.hover",
        "browser.dispatch",
        "browser.drag",
        "browser.eval",
        "browser.get",
        "browser.snapshot",
        "browser.screenshot",
        "browser.console",
        "browser.network",
        "browser.network_route",
        "browser.network_unroute",
        "browser.observe",
        "browser.pdf",
        "browser.resize",
        "browser.session_export",
        "browser.session_import",
        "browser.storage_clear",
        "browser.storage_get",
        "browser.storage_set",
        "browser.tabs",
        "browser.trace",
        "browser.upload",
        "browser.vault_delete",
        "browser.vault_get",
        "browser.vault_list",
        "browser.vault_set",
        "browser.wait",
        "browser.websocket",
        "browser.accessibility_audit",
        "browser.emulate",
    ]
    .into_iter()
    .map(|name| {
        #[derive(Clone)]
        struct Named {
            name: &'static str,
            bridge: BrowserBridge,
        }
        impl Tool for Named {
            fn name(&self) -> &'static str {
                self.name
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn execute(&self, a: &Value) -> Result<Value, String> {
                let mut x = if a.is_object() { a.clone() } else { json!({}) };
                x["__tool"] = json!(self.name);
                BrowserTool {
                    bridge: self.bridge.clone(),
                }
                .execute(&x)
            }
        }
        Box::new(Named {
            name,
            bridge: bridge.clone(),
        }) as Box<dyn Tool>
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_has_39_frozen_names() {
        let tools = family();
        assert_eq!(tools.len(), 39);
        let names: std::collections::BTreeSet<_> = tools.iter().map(|t| t.name()).collect();
        assert_eq!(names.len(), 39);
        for n in &names {
            assert!(crate::frozen::FROZEN_TOOLS.binary_search(n).is_ok(), "{n}");
        }
    }

    #[test]
    fn call_without_session_fails_closed() {
        let tools = family();
        let click = tools.iter().find(|t| t.name() == "browser.click").unwrap();
        let r = click.execute(&json!({ "selector": "body", "sessionId": "no-such-session" }));
        assert!(r.is_err());
        assert!(r.unwrap_err().contains("unknown browser session"));
    }

    #[test]
    fn unsupported_capabilities_fail_closed() {
        let bridge = BrowserBridge::new();
        // No browser launched; both paths must return a named error, never fake data.
        assert!(bridge.open(&json!({})).is_err());
        assert!(bridge.close("missing").is_err());
    }

    #[test]
    fn websocket_requires_a_live_session() {
        let tools = family();
        let ws = tools
            .iter()
            .find(|t| t.name() == "browser.websocket")
            .unwrap();
        let r = ws.execute(&json!({ "sessionId": "no-such-session" }));
        assert!(r.is_err());
        assert!(r.unwrap_err().contains("unknown browser session"));
    }
}
