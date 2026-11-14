//! Stdio transport for channel RPC.
//!
//! The TS remote host deploys a stdio-hosted server inside WSL/Docker and runs the
//! channel protocol over the child's stdin/stdout (`packages/server/src/remote/
//! stdio-socket.ts`). This module is the Rust server half: the exact same framed
//! channel protocol as `/ws`, without an HTTP listener.
//!
//! Framing/`ChannelConnection` are shared with [`crate::ws`]; only the byte
//! transport differs. stdout carries protocol frames only — diagnostics go to
//! stderr.

use std::sync::Arc;

use nc_code_channels::{ChannelConnection, ChannelContext, ChannelRegistry, ClientMode};
use nc_code_rpc::{encode_frame, FrameDecoder, PROTOCOL_MESSAGE_REGULAR};
use nc_code_service_core::logger::ServiceLogger;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

/// Serve channel RPC over stdin/stdout until EOF or a protocol violation.
pub async fn serve_stdio(
    registry: Arc<ChannelRegistry>,
    client_mode: ClientMode,
    connection_id: String,
) -> std::io::Result<()> {
    let (outbound, mut outgoing) = mpsc::unbounded_channel::<Vec<u8>>();
    let connection = ChannelConnection::new(
        registry,
        ChannelContext::new(connection_id.clone(), client_mode),
        outbound,
    );
    if connection.start().is_err() {
        return Err(std::io::Error::other("channel connection start failed"));
    }

    let mut stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut decoder = FrameDecoder::default();
    let mut buffer = vec![0u8; 16 * 1024];

    let violation = loop {
        tokio::select! {
            read = stdin.read(&mut buffer) => {
                match read {
                    Ok(0) => break None,
                    Ok(n) => match decoder.push(&buffer[..n]) {
                        Ok(frames) => {
                            let mut protocol_error = None;
                            for frame in frames {
                                if frame.message_type != PROTOCOL_MESSAGE_REGULAR {
                                    continue;
                                }
                                if let Err(error) = connection.handle_payload(&frame.payload) {
                                    protocol_error = Some(error.to_string());
                                    break;
                                }
                            }
                            if let Some(error) = protocol_error {
                                break Some(error);
                            }
                        }
                        Err(error) => break Some(error.message),
                    },
                    Err(error) => break Some(format!("stdio read failed: {error}")),
                }
            }
            payload = outgoing.recv() => {
                match payload {
                    Some(payload) => {
                        stdout.write_all(&encode_frame(&payload)).await?;
                        stdout.flush().await?;
                    }
                    None => break None,
                }
            }
        }
    };

    connection.shutdown();
    if let Some(reason) = violation {
        ServiceLogger::new("nc-code-server").warn(
            None,
            format!("stdio channel connection {connection_id} closed: {reason}"),
        );
    }
    Ok(())
}
