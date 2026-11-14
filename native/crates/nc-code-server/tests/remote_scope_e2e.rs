//! Per-connection remote scope e2e (Electron scoped-service-port parity).
//!
//! The Electron window host exposes one MessagePort per remote workspace; every
//! channel call on that port must reach the remote host. Tauri has no
//! MessagePort, so the same scope is carried by
//! `ws://Ã¢â‚¬Â¦/ws?remoteSessionId=Ã¢â‚¬Â¦&workspacePath=Ã¢â‚¬Â¦&workspaceIdentity=Ã¢â‚¬Â¦`.
//!
//! This test runs two real servers (no handlers are stubbed):
//! - "remote" server: `probe-scope` answers `remote`;
//! - "local" server: `probe-scope` answers `local`, with a
//!   [`RemoteConnectionRegistry`] whose facade is a real WS client to the
//!   remote server.
//!
//! Then:
//! 1. a plain local connection answers `local`;
//! 2. a scoped connection answers `remote` (proved routing, not a local call);
//! 3. a stale scope (disposed session) is rejected before the upgrade;
//! 4. an unknown/mismatched scope is rejected.

use std::sync::Arc;

use async_trait::async_trait;
use nc_code_channels::{
    CancelToken, Channel, ChannelContext, ChannelFailure, ChannelRegistry, EventSubscription,
};
use nc_code_rpc::WireValue;
use nc_code_server::ServerOptions;
use nc_code_services_client::{RemoteConnectionRegistry, WsChannelClient, WsTaskService};
use serde_json::{json, Value};

/// A channel whose answer identifies which server served the call.
struct ProbeChannel {
    answer: &'static str,
}

#[async_trait]
impl Channel for ProbeChannel {
    async fn call(
        &self,
        _ctx: &ChannelContext,
        _command: &str,
        _args: Vec<WireValue>,
        _cancel: CancelToken,
    ) -> Result<WireValue, ChannelFailure> {
        Ok(WireValue::Json(json!({ "servedBy": self.answer })))
    }

    async fn listen(
        &self,
        _ctx: &ChannelContext,
        event: &str,
        _arg: WireValue,
    ) -> Result<EventSubscription, ChannelFailure> {
        Err(ChannelFailure::event_not_found(event))
    }
}

fn probe_registry(answer: &'static str) -> Arc<ChannelRegistry> {
    let registry = Arc::new(ChannelRegistry::new());
    registry
        .register("probe-scope", Arc::new(ProbeChannel { answer }))
        .expect("register probe");
    registry
}

async fn spawn_server(
    registry: Arc<ChannelRegistry>,
    options: ServerOptions,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let task = tokio::spawn(async move {
        let _ = nc_code_server::serve(listener, registry, options).await;
    });
    (format!("{addr}"), task)
}

async fn call_who(client: &WsChannelClient) -> Value {
    let result = client
        .invoke("probe-scope", "who", WireValue::Json(json!([])))
        .await
        .expect("probe call");
    result.as_json().expect("json result").clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn scoped_connection_routes_every_channel_to_the_remote_host() {
    // 1. Remote host.
    let (remote_addr, remote_task) =
        spawn_server(probe_registry("remote"), ServerOptions::default()).await;
    // 2. Local host with a real remote-session facade.
    let remotes = RemoteConnectionRegistry::new();
    let facade = WsTaskService::connect(&format!("ws://{remote_addr}/ws"))
        .await
        .expect("connect remote facade");
    let session = remotes.connect_ws_facade("/remote/ws", "/remote/ws", facade);
    let local_registry = probe_registry("local");
    let (local_addr, local_task) = spawn_server(
        Arc::clone(&local_registry),
        ServerOptions {
            remote: Some(Arc::clone(&remotes)),
            ..ServerOptions::default()
        },
    )
    .await;

    // Plain local connection: no scope Ã¢â€ â€™ local implementation.
    let local = WsChannelClient::connect(&format!("ws://{local_addr}/ws"))
        .await
        .expect("local connect");
    assert_eq!(call_who(&local).await["servedBy"], json!("local"));

    // Scoped connection: same channel name, remote implementation.
    let scoped_url = format!(
        "ws://{local_addr}/ws?remoteSessionId={}&workspacePath={}&workspaceIdentity={}",
        session.remote_session_id, "/remote/ws", "/remote/ws"
    );
    let scoped = WsChannelClient::connect(&scoped_url)
        .await
        .expect("scoped connect");
    assert_eq!(call_who(&scoped).await["servedBy"], json!("remote"));

    // Workspace mismatch is rejected before the upgrade (no local fallback).
    let mismatch = format!(
        "ws://{local_addr}/ws?remoteSessionId={}&workspacePath={}&workspaceIdentity={}",
        session.remote_session_id, "/other/ws", "/other/ws"
    );
    let error = WsChannelClient::connect(&mismatch)
        .await
        .expect_err("mismatched scope must not upgrade");
    assert!(
        error.to_string().contains("409"),
        "mismatched scope must be rejected with 409: {error}"
    );

    // Disposed session: new scoped connections are rejected too.
    remotes.dispose_session(&session.remote_session_id);
    let error = WsChannelClient::connect(&scoped_url)
        .await
        .expect_err("disposed scope must not upgrade");
    assert!(
        error.to_string().contains("409"),
        "disposed scope must be rejected with 409: {error}"
    );

    local_task.abort();
    remote_task.abort();
}
