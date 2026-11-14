//! Token admission on the real channel router (`/api/*` and `/ws*`).
//!
//! The TS server protects those paths with `ZCODE_SERVER_AUTH_TOKEN`
//! (`packages/server/src/http.ts`). These tests pin the Rust equivalent and the
//! `/healthz` channel-count contract used by `scripts/dev-web.mjs`.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use nc_code_channels::ChannelRegistry;
use nc_code_server::{build_channel_router, ServerOptions};
use tower::ServiceExt;

fn router(token: Option<&str>) -> axum::Router {
    build_channel_router(
        Arc::new(ChannelRegistry::new()),
        ServerOptions {
            auth_token: token.map(str::to_string),
            ..ServerOptions::default()
        },
    )
}

async fn send(router: axum::Router, uri: &str) -> (StatusCode, serde_json::Value) {
    let response = router
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, body)
}

#[tokio::test]
async fn api_is_401_without_the_configured_token() {
    let (status, body) = send(router(Some("secret")), "/api/server-info").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"], "Unauthorized");
}

#[tokio::test]
async fn api_accepts_query_token_and_bearer_header() {
    let (status, _) = send(router(Some("secret")), "/api/server-info?token=secret").await;
    assert_eq!(status, StatusCode::OK);

    let response = router(Some("secret"))
        .oneshot(
            Request::builder()
                .uri("/api/server-info")
                .header("authorization", "Bearer secret")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn api_accepts_the_lite_cookie() {
    let response = router(Some("secret"))
        .oneshot(
            Request::builder()
                .uri("/api/server-info")
                .header("cookie", "zcode_lite_token=secret")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn healthz_stays_open_and_reports_the_channel_count() {
    let (status, body) = send(router(Some("secret")), "/healthz").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["channels"], 0);
}

#[tokio::test]
async fn no_token_configured_keeps_the_local_server_open() {
    let (status, _) = send(router(None), "/api/server-info").await;
    assert_eq!(status, StatusCode::OK);
}
