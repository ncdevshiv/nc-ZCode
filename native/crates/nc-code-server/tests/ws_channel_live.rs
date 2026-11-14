//! Live WS channel e2e against the real `zcode-server` binary.
//!
//! Spawns the binary, parses `LISTENING`, connects a WS client, asserts the
//! server's immediate `Initialize` response, then performs a real
//! `system.info` Promise round-trip over the channel wire. This proves the
//! transport the MessagePort bridge forwards (binary WS messages = framed
//! channel messages).

use std::time::Duration;

use futures::{SinkExt, StreamExt};
use nc_code_rpc::{encode_frame, encode_request, ChannelMessage, FrameDecoder, WireValue};
use nc_code_testkit::{spawn_and_wait, SpawnedServer, TestWorkspace};

fn spawn_server() -> (SpawnedServer, u16, TestWorkspace) {
    let workspace = TestWorkspace::new("zcode-ws-live").expect("workspace");
    let args = [
        "--host".to_string(),
        "127.0.0.1".to_string(),
        "--port".to_string(),
        "0".to_string(),
        "--static-dir".to_string(),
        workspace.path().to_string_lossy().into_owned(),
    ];

    let server = spawn_and_wait(
        env!("CARGO_BIN_EXE_zcode-server"),
        args.iter().map(String::as_str),
        |line| {
            line.strip_prefix("LISTENING ")
                .map(|value| value.trim().to_string())
        },
        Duration::from_secs(30),
    )
    .expect("LISTENING timeout");

    let port = server
        .ready_value
        .rsplit(':')
        .next()
        .and_then(|port| port.parse::<u16>().ok())
        .expect("port");

    (server, port, workspace)
}

async fn recv_frame(
    stream: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> ChannelMessage {
    let mut decoder = FrameDecoder::default();
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(10), stream.next())
            .await
            .expect("ws next timeout")
            .expect("ws message")
            .expect("ws msg ok");
        let bytes = match msg {
            tokio_tungstenite::tungstenite::protocol::Message::Binary(b) => b,
            other => panic!("expected binary ws message, got {other:?}"),
        };
        let frames = decoder.push(&bytes).expect("decode frames");
        for frame in frames {
            if let Ok(message) = ChannelMessage::decode(&frame.payload) {
                return message;
            }
        }
    }
}

#[tokio::test]
async fn live_server_initialize_and_system_info_round_trip() {
    let (server, port, workspace) = spawn_server();
    let url = format!("ws://127.0.0.1:{port}/ws");
    let (mut stream, _) = tokio_tungstenite::connect_async(&url)
        .await
        .expect("ws connect");

    // Server sends Initialize immediately on connect.
    let init = recv_frame(&mut stream).await;
    assert!(
        matches!(init, ChannelMessage::Initialize),
        "first frame must be Initialize, got {init:?}"
    );

    // Promise(system.info) → PromiseSuccess(id=1).
    let request = encode_request(1, "system", "info", &WireValue::Undefined);
    stream
        .send(tungstenite_frame(&request))
        .await
        .expect("ws send");
    let response = recv_frame(&mut stream).await;
    match response {
        ChannelMessage::PromiseSuccess { id, .. } => assert_eq!(id, 1),
        other => panic!("expected PromiseSuccess id=1, got {other:?}"),
    }

    drop(server);
    drop(workspace);
}

fn tungstenite_frame(payload: &[u8]) -> tokio_tungstenite::tungstenite::protocol::Message {
    let framed = encode_frame(payload);
    tokio_tungstenite::tungstenite::protocol::Message::Binary(framed)
}
