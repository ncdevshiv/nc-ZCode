//! Channel-RPC WebSocket client for the GPUI shell.
//!
//! Connects to the embedded backend's `/ws?client_mode=desktop-continuous`
//! endpoint and speaks the exact wire protocol the web client uses, reusing the
//! byte-for-byte port in `nc-code-rpc` (13-byte frames + channel messages).
//!
//! Threading: a plain OS thread owns the socket. The GPUI side sends `Cmd`s and
//! drains `Event`s through `std::sync::mpsc` channels; failures reconnect with
//! a short backoff and are surfaced as `Event::Status` so the UI can show them.

use std::time::Duration;

use serde_json::Value;

use nc_code_rpc::{
    ChannelMessage, FrameDecoder, PROTOCOL_MESSAGE_REGULAR, ProtocolMessageType, WireValue,
    encode_frame, encode_frame_with,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionStatus {
    Connecting,
    Connected,
    Disconnected(String),
}

#[derive(Debug)]
pub enum Cmd {
    Call {
        id: u32,
        channel: String,
        method: String,
        arg: Value,
    },
    /// Subscribe to a dynamic channel event (`EventListen`); the server then
    /// pushes `EventFire` frames carrying this id.
    Listen {
        id: u32,
        channel: String,
        event: String,
        arg: Value,
    },
    /// Dispose a dynamic event subscription (`EventDispose`).
    Dispose { id: u32 },
}

#[derive(Debug)]
pub enum Event {
    Status(ConnectionStatus),
    Response {
        id: u32,
        result: Result<Value, String>,
    },
    /// Server-pushed event. Fields are consumed by later port milestones
    /// (live task updates); the variant is part of the protocol surface.
    #[allow(dead_code)]
    Fire {
        id: u32,
        data: Value,
    },
}

pub struct Client {
    pub cmd_tx: std::sync::mpsc::Sender<Cmd>,
    pub event_rx: std::sync::mpsc::Receiver<Event>,
}

/// Spawn the client thread. It never touches GPUI state directly; the UI polls
/// `event_rx` on its own executor.
pub fn spawn(origin: String) -> Client {
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<Cmd>();
    let (event_tx, event_rx) = std::sync::mpsc::channel::<Event>();
    std::thread::Builder::new()
        .name("zcode-gpui-rpc".into())
        .spawn(move || run_loop(origin, cmd_rx, event_tx))
        .expect("spawn the channel RPC client thread");
    Client { cmd_tx, event_rx }
}

fn ws_url(origin: &str) -> String {
    let base = origin.trim_end_matches('/');
    let base = base
        .replacen("http://", "ws://", 1)
        .replacen("https://", "wss://", 1);
    format!("{base}/ws?client_mode=desktop-continuous")
}

fn run_loop(
    origin: String,
    cmd_rx: std::sync::mpsc::Receiver<Cmd>,
    event_tx: std::sync::mpsc::Sender<Event>,
) {
    let url = ws_url(&origin);
    loop {
        let _ = event_tx.send(Event::Status(ConnectionStatus::Connecting));
        match tungstenite::connect(url.as_str()) {
            Ok((mut socket, _response)) => {
                // A short read timeout turns the blocking read into a tick that
                // also services outgoing commands.
                if let tungstenite::stream::MaybeTlsStream::Plain(tcp) = socket.get_ref() {
                    let _ = tcp.set_read_timeout(Some(Duration::from_millis(50)));
                    let _ = tcp.set_write_timeout(Some(Duration::from_secs(5)));
                }
                let _ = event_tx.send(Event::Status(ConnectionStatus::Connected));
                // The server greets the client with its Initialize frame; the
                // client must not send one (the server closes with 1002 on a
                // client→server Initialize).
                session(&mut socket, &cmd_rx, &event_tx);
                let _ = event_tx.send(Event::Status(ConnectionStatus::Disconnected(
                    "connection closed".to_string(),
                )));
            }
            Err(error) => {
                let _ = event_tx.send(Event::Status(ConnectionStatus::Disconnected(
                    error.to_string(),
                )));
            }
        }
        // Fail every queued call while offline so the UI never waits silently.
        while let Ok(Cmd::Call { id, .. }) = cmd_rx.try_recv() {
            let _ = event_tx.send(Event::Response {
                id,
                result: Err("offline: the backend connection is down".to_string()),
            });
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn session(
    socket: &mut tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>,
    cmd_rx: &std::sync::mpsc::Receiver<Cmd>,
    event_tx: &std::sync::mpsc::Sender<Event>,
) {
    let mut decoder = FrameDecoder::default();
    let mut tick: u64 = 0;
    loop {
        // Drain pending commands first so user actions are never delayed by a
        // quiet socket.
        while let Ok(cmd) = cmd_rx.try_recv() {
            let message = match cmd {
                Cmd::Call {
                    id,
                    channel,
                    method,
                    arg,
                } => ChannelMessage::Promise {
                    id,
                    channel,
                    method,
                    arg: WireValue::Json(arg),
                },
                Cmd::Listen {
                    id,
                    channel,
                    event,
                    arg,
                } => ChannelMessage::EventListen {
                    id,
                    channel,
                    method: event,
                    arg: WireValue::Json(arg),
                },
                Cmd::Dispose { id } => ChannelMessage::EventDispose { id },
            };
            if socket
                .send(tungstenite::Message::Binary(encode_frame(
                    &message.encode(),
                )))
                .is_err()
            {
                return;
            }
        }
        // Periodic keep-alive, mirroring the TS socket protocol.
        tick += 1;
        if tick.is_multiple_of(300) {
            let keepalive = encode_frame_with(ProtocolMessageType::KeepAlive as u8, 0, 0, &[]);
            if socket
                .send(tungstenite::Message::Binary(keepalive))
                .is_err()
            {
                return;
            }
        }
        match socket.read() {
            Ok(tungstenite::Message::Binary(bytes)) => {
                let frames = match decoder.push(&bytes) {
                    Ok(frames) => frames,
                    Err(_) => return,
                };
                for frame in frames {
                    if frame.message_type != PROTOCOL_MESSAGE_REGULAR {
                        continue;
                    }
                    if let Ok(message) = ChannelMessage::decode(&frame.payload)
                        && !dispatch(message, event_tx)
                    {
                        return;
                    }
                }
            }
            Ok(tungstenite::Message::Close(_)) => return,
            Ok(_) => {}
            Err(tungstenite::Error::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                // Read timeout: just a tick. Windows reports TimedOut, Unix WouldBlock.
            }
            Err(_) => return,
        }
    }
}

/// Route one decoded channel message to the UI. Returns `false` when the
/// socket must be treated as closed.
fn dispatch(message: ChannelMessage, event_tx: &std::sync::mpsc::Sender<Event>) -> bool {
    match message {
        ChannelMessage::Initialize => {
            let _ = event_tx.send(Event::Status(ConnectionStatus::Connected));
            true
        }
        ChannelMessage::PromiseSuccess { id, data } => {
            let _ = event_tx.send(Event::Response {
                id,
                result: Ok(wire_to_json(&data)),
            });
            true
        }
        ChannelMessage::PromiseError { id, data } => {
            let _ = event_tx.send(Event::Response {
                id,
                result: Err(error_message(&data)),
            });
            true
        }
        ChannelMessage::PromiseErrorObj { id, data } => {
            let _ = event_tx.send(Event::Response {
                id,
                result: Err(error_message(&wire_to_json(&data))),
            });
            true
        }
        ChannelMessage::EventFire { id, data } => {
            let _ = event_tx.send(Event::Fire {
                id,
                data: wire_to_json(&data),
            });
            true
        }
        // Requests never arrive on the client side of this connection.
        ChannelMessage::Promise { .. }
        | ChannelMessage::PromiseCancel { .. }
        | ChannelMessage::EventListen { .. }
        | ChannelMessage::EventDispose { .. } => true,
    }
}

fn wire_to_json(value: &WireValue) -> Value {
    match value {
        WireValue::Json(value) => value.clone(),
        WireValue::Undefined => Value::Null,
        WireValue::String(text) => Value::String(text.clone()),
        WireValue::Int(int) => Value::from(*int),
        WireValue::Array(items) => Value::Array(items.iter().map(wire_to_json).collect()),
        WireValue::Bytes(_) | WireValue::VsBuffer(_) => Value::Null,
    }
}

fn error_message(data: &Value) -> String {
    data.get("message")
        .and_then(Value::as_str)
        .unwrap_or("unknown RPC error")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ws_url_uses_desktop_continuous_mode() {
        assert_eq!(
            ws_url("http://127.0.0.1:43117/"),
            "ws://127.0.0.1:43117/ws?client_mode=desktop-continuous"
        );
    }

    #[test]
    fn wire_values_convert_losslessly_for_json_payloads() {
        assert_eq!(wire_to_json(&WireValue::Undefined), Value::Null);
        assert_eq!(
            wire_to_json(&WireValue::String("x".into())),
            Value::String("x".into())
        );
        assert_eq!(
            wire_to_json(&WireValue::Json(serde_json::json!({"a": 1}))),
            serde_json::json!({"a": 1})
        );
    }
}
