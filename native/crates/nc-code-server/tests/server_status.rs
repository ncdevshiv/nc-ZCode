//! `/api/server-status` is the standalone supervisor contract (`zcode-server-cli`):
//! readiness plus the running-task count that gates update/uninstall.
//!
//! The handler must read the injected `TaskActivity` (no hardcoded zero) and the
//! default (no agent) must report zero.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use nc_code_channels::ChannelRegistry;
use nc_code_server::{build_channel_router, ServerOptions, TaskActivity};
use serde_json::{json, Value};
use tower::ServiceExt;

struct StubActivity(usize);

#[async_trait::async_trait]
impl TaskActivity for StubActivity {
    async fn running_task_count(&self) -> usize {
        self.0
    }
}

async fn get_status(options: ServerOptions) -> (StatusCode, Value) {
    let router = build_channel_router(Arc::new(ChannelRegistry::new()), options);
    let response = router
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/server-status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).expect("JSON body"))
}

#[tokio::test]
async fn server_status_reports_the_injected_running_task_count() {
    let (status, body) = get_status(ServerOptions {
        task_activity: Some(Arc::new(StubActivity(7))),
        ..ServerOptions::default()
    })
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["runningTaskCount"], json!(7));
    assert_eq!(body["version"], json!(env!("CARGO_PKG_VERSION")));
    assert!(body["pid"].as_u64().is_some_and(|pid| pid > 0));
}

#[tokio::test]
async fn server_status_without_an_agent_reports_zero() {
    let (status, body) = get_status(ServerOptions::default()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["runningTaskCount"], json!(0));
}
