//! Per-connection remote scope over a local channel transport.
//!
//! The Electron window host exposes one *scoped* service port per remote
//! workspace: the renderer's channel calls on that port must reach the remote
//! host, not the local one ([`packages/desktop/src/host/windowHostAttachmentRegistry.ts`]).
//! Tauri has no MessagePort, but its `/ws` connection can carry the same scope:
//! `ws://…/ws?remoteSessionId=…&workspacePath=…&workspaceIdentity=…`.
//!
//! This module builds the scoped registry: every channel registered on the
//! local server is replaced by a proxy that forwards `call`/`listen` to the
//! remote host's channel client. Channel names/args stay untouched, so the
//! renderer code is identical to the local connection.
//!
//! Fails closed: an unknown/disconnected/mismatched session never yields a
//! registry (the upgrade is rejected), never a locally-served fake.

use std::sync::Arc;

use async_trait::async_trait;
use nc_code_channels::{
    CancelToken, Channel, ChannelContext, ChannelFailure, ChannelRegistry, EventSubscription,
};
use nc_code_rpc::WireValue;
use nc_code_service_core::ServiceError;

use crate::remote_stdio_facade::StdioChannelClient;
use crate::remote_ws_facade::WsChannelClient;

/// The live transport backing a remote session.
#[derive(Clone)]
pub enum RemoteTransport {
    Stdio(Arc<StdioChannelClient>),
    Ws(Arc<WsChannelClient>),
}

impl RemoteTransport {
    pub async fn invoke(
        &self,
        channel: &str,
        method: &str,
        arg: WireValue,
    ) -> Result<WireValue, ChannelFailure> {
        match self {
            RemoteTransport::Stdio(client) => client.invoke(channel, method, arg).await,
            RemoteTransport::Ws(client) => client.invoke(channel, method, arg).await,
        }
    }

    pub async fn listen(
        &self,
        channel: &str,
        event: &str,
        arg: WireValue,
    ) -> Result<EventSubscription, ChannelFailure> {
        match self {
            RemoteTransport::Stdio(client) => client.listen(channel, event, arg).await,
            RemoteTransport::Ws(client) => client.listen(channel, event, arg).await,
        }
    }
}

/// One channel of the scoped registry: forwards to the remote host's channel of
/// the same name. `args` is re-encoded as a positional array (the same shape the
/// frontend `ProxyChannel` sends), so the remote dispatch sees identical input.
struct RemoteChannelProxy {
    channel: String,
    transport: RemoteTransport,
}

#[async_trait]
impl Channel for RemoteChannelProxy {
    async fn call(
        &self,
        _ctx: &ChannelContext,
        command: &str,
        args: Vec<WireValue>,
        _cancel: CancelToken,
    ) -> Result<WireValue, ChannelFailure> {
        self.transport
            .invoke(&self.channel, command, WireValue::Array(args))
            .await
    }

    async fn listen(
        &self,
        _ctx: &ChannelContext,
        event: &str,
        arg: WireValue,
    ) -> Result<EventSubscription, ChannelFailure> {
        self.transport.listen(&self.channel, event, arg).await
    }
}

/// Build a registry where every channel name in `base` is proxied to `transport`.
///
/// The remote `zcode-server` registers the same channel set, so forwarding all
/// names (rather than a hardcoded subset) keeps local and remote surfaces in
/// lockstep. A missing remote channel still fails with the remote server's own
/// `Unknown channel` error through the proxy.
pub fn scoped_registry(
    base: &ChannelRegistry,
    transport: RemoteTransport,
) -> Result<Arc<ChannelRegistry>, ServiceError> {
    let registry = Arc::new(ChannelRegistry::new());
    let mut names = base.names();
    if names.is_empty() {
        return Err(ServiceError::named(
            "RemoteSourceUnavailable",
            "local channel registry is empty; cannot build a remote scope",
        ));
    }
    names.sort();
    for name in names {
        let proxy = Arc::new(RemoteChannelProxy {
            channel: name.clone(),
            transport: transport.clone(),
        });
        registry
            .register(name, proxy)
            .map_err(|error| ServiceError::named("RemoteSourceUnavailable", error.to_string()))?;
    }
    Ok(registry)
}
