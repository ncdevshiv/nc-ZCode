//! HTTP-level proof for the retired `packages/server/src/hostCapability.ts`.
//!
//! The TS core issued a single-use, short-lived capability at
//! `POST /api/rpc-host-capability` and required it on `/ws/host`. Rust keeps the
//! same contract. The issue route is driven through the real router (tower
//! `oneshot`) and the upgrade through a real `zcode-server` listener, because a
//! WebSocket upgrade needs a live connection to complete:
//!
//! 1. the issue route returns `{capability, expiresAt}`;
//! 2. `/ws/host` without a capability (or with a fabricated one) fails the
//!    handshake with HTTP 401;
//! 3. a real capability upgrades successfully;
//! 4. replaying that capability fails with 401 (it was consumed).

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use nc_code_channels::ChannelRegistry;
use nc_code_server::{build_channel_router, ServerOptions};
use serde_json::Value;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Error as WsError;
use tower::ServiceExt;

const CAPABILITY_HEADER: &str = "x-nc-code-rpc-host-capability";

fn router() -> axum::Router {
    build_channel_router(Arc::new(ChannelRegistry::new()), ServerOptions::default())
}

async fn issue(app: axum::Router) -> (StatusCode, Value) {
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/rpc-host-capability")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).expect("issue body must be JSON"),
    )
}

fn upgrade_request(
    addr: &str,
    capability: Option<&str>,
) -> tokio_tungstenite::tungstenite::handshake::client::Request {
    let mut request = format!("ws://{addr}/ws/host")
        .into_client_request()
        .expect("valid ws request");
    if let Some(capability) = capability {
        request
            .headers_mut()
            .insert(CAPABILITY_HEADER, capability.parse().expect("header value"));
    }
    request
}

async fn handshake_status(addr: &str, capability: Option<&str>) -> Option<u16> {
    match tokio_tungstenite::connect_async(upgrade_request(addr, capability)).await {
        Ok((socket, response)) => {
            drop(socket);
            response.status().as_u16().into()
        }
        Err(WsError::Http(response)) => Some(response.status().as_u16()),
        Err(other) => panic!("unexpected ws error: {other}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn host_capability_is_issued_then_single_use() {
    // One router state: the issue route and the live server share the same store.
    let app = router();
    let client = app.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr").to_string();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let (status, issued) = issue(client).await;
    assert_eq!(status, StatusCode::OK);
    let capability = issued["capability"]
        .as_str()
        .expect("capability must be a string")
        .to_string();
    assert_eq!(capability.len(), 64, "32 random bytes as hex");
    assert!(
        issued["expiresAt"]
            .as_u64()
            .is_some_and(|expires| expires > 0),
        "expiresAt must be a positive epoch-ms value: {issued:?}"
    );

    // Missing and fabricated tickets are rejected during the handshake.
    assert_eq!(handshake_status(&addr, None).await, Some(401));
    assert_eq!(
        handshake_status(&addr, Some("not-a-ticket")).await,
        Some(401)
    );

    // A real ticket upgrades exactly once.
    assert_eq!(handshake_status(&addr, Some(&capability)).await, Some(101));
    // Replay is rejected: the first use consumed it.
    assert_eq!(handshake_status(&addr, Some(&capability)).await, Some(401));

    server.abort();
    tokio::time::sleep(Duration::from_millis(10)).await;
}
