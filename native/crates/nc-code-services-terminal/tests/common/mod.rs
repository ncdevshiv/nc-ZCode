//! Shared warm fixtures for the terminal e2e tests.
//!
//! Why this exists: every `TerminalService::create` opens a pseudoconsole and
//! spawns a real shell. Idle that is ~0.3 s; under nextest parallelism with
//! Defender scanning freshly linked binaries it measured 100–300 s (spec
//! `native-test-architecture.md` §11). The shell *binary resolution* and the
//! first ConPTY warm-up are the same work for every test in this binary, so we
//! pay them once: one process-wide `TerminalService` (it is just an `Arc` of
//! maps — cheap) plus one warm-up `create`+`dispose` cycle that touches the
//! real shell path before the first real assertion runs.
//!
//! Isolation rules: tests that need a clean service (asserting `open_count()`,
//! `reaped_count()` or id numbering from 0) build their own with
//! [`fresh_service`]. Tests that only exercise one terminal's behaviour can
//! share [`shared_service`]; ids stay unique because the shared service's
//! counter keeps incrementing.
#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use nc_code_channels::{CancelToken, Channel, ChannelContext, ChannelFailure, ClientMode};
use nc_code_rpc::WireValue;
use nc_code_service_core::AppPaths;
use nc_code_services_terminal::TerminalService;
use serde_json::{json, Value};
use tokio::sync::OnceCell;
use tokio::time::timeout;

/// A shell has to print its prompt within this budget or the test fails loudly.
pub const EVENT_WAIT: Duration = Duration::from_secs(20);
/// Short quiet period used to let the start-up banner land before typing.
pub const WARM_UP: Duration = Duration::from_millis(1500);

fn context() -> ChannelContext {
    ChannelContext::new("pty-e2e", ClientMode::DesktopContinuous)
}

/// A service bound to throwaway temp paths. Cheap to build; the expensive part
/// is the shell spawn each `create` performs.
pub fn fresh_service() -> Arc<TerminalService> {
    TerminalService::new(AppPaths::new(std::env::temp_dir(), std::env::temp_dir()))
}

/// One service per test process. The first caller pays one extra
/// create+dispose cycle to warm the ConPTY/shell path (DLL loads, Defender
/// scan of the binary, profile cache); every later `create` on any service is
/// then measurably faster because the OS caches are hot.
static SHARED: OnceCell<Arc<TerminalService>> = OnceCell::const_new();

pub async fn shared_service() -> Arc<TerminalService> {
    SHARED
        .get_or_init(|| async {
            let service = fresh_service();
            // Warm-up: real spawn, real teardown, result ignored. If the platform
            // cannot spawn a shell at all the tests below fail with their own
            // messages; the warm-up must not mask or duplicate that failure.
            if let Ok(created) = create(&service, 80, 24, None).await {
                if let Some(id) = created["id"].as_str() {
                    let _ = call(&service, "dispose", json!({ "id": id })).await;
                }
            }
            service
        })
        .await
        .clone()
}

pub async fn call(
    service: &Arc<TerminalService>,
    command: &str,
    params: Value,
) -> Result<WireValue, ChannelFailure> {
    // PTY 调用在 ConPTY 异常的机器上可能永久阻塞（spawn 卡死、控制台会话不可用）。
    // 测试自身必须有上限：超时按显式失败处理，而不是把整个 nextest 进程挂到 360s。
    let result = timeout(
        EVENT_WAIT,
        service.call(
            &context(),
            command,
            vec![WireValue::Json(params)],
            CancelToken::new(),
        ),
    )
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => Err(ChannelFailure::error(format!(
            "terminal call '{command}' timed out after {EVENT_WAIT:?}"
        ))),
    }
}

pub async fn create(
    service: &Arc<TerminalService>,
    cols: u32,
    rows: u32,
    cwd: Option<&str>,
) -> Result<Value, ChannelFailure> {
    let mut params = json!({ "cols": cols, "rows": rows });
    if let Some(cwd) = cwd {
        params["cwd"] = Value::String(cwd.to_string());
    }
    let created = call(service, "create", params).await?;
    match created {
        WireValue::Json(value) => Ok(value),
        other => Err(ChannelFailure::error(format!(
            "create must return an object, got {other:?}"
        ))),
    }
}

pub async fn listen(
    service: &Arc<TerminalService>,
    event: &str,
    id: &str,
) -> nc_code_channels::EventSubscription {
    service
        .listen(&context(), event, WireValue::String(id.to_string()))
        .await
        .unwrap_or_else(|error| panic!("{event} subscription must succeed: {error:?}"))
}

/// Reads events until the deadline, returning everything that arrived.
pub async fn collect(
    subscription: &mut nc_code_channels::EventSubscription,
    budget: Duration,
) -> String {
    let stop = tokio::time::Instant::now() + budget;
    let mut accumulated = String::new();
    loop {
        let remaining = stop.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return accumulated;
        }
        match timeout(remaining, subscription.next()).await {
            Ok(Some(WireValue::String(text))) => accumulated.push_str(&text),
            Ok(Some(other)) => panic!("onDynamicData must deliver a string, got {other:?}"),
            Ok(None) => return accumulated,
            Err(_) => return accumulated,
        }
    }
}

/// Reads events until `predicate` accepts the accumulated output.
pub async fn wait_for(
    subscription: &mut nc_code_channels::EventSubscription,
    budget: Duration,
    predicate: impl Fn(&str) -> bool,
) -> String {
    let stop = tokio::time::Instant::now() + budget;
    let mut accumulated = String::new();
    loop {
        if predicate(&accumulated) {
            return accumulated;
        }
        let remaining = stop.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return accumulated;
        }
        match timeout(remaining, subscription.next()).await {
            Ok(Some(WireValue::String(text))) => accumulated.push_str(&text),
            Ok(Some(other)) => panic!("onDynamicData must deliver a string, got {other:?}"),
            Ok(None) => return accumulated,
            Err(_) => return accumulated,
        }
    }
}

/// ConPTY asks the terminal for a cursor-position report (`ESC[6n`) right after the
/// console starts, and the shell blocks until it gets the answer. A real client is xterm.js,
/// which replies automatically; these tests are the terminal client, so they must reply too —
/// otherwise every keystroke is typed into a shell that has not finished starting.
pub const CURSOR_POSITION_QUERY: &str = "\u{1b}[6n";
pub const CURSOR_POSITION_REPORT: &str = "\u{1b}[1;1R";

pub fn answer_cursor_position(
    service: &Arc<TerminalService>,
    id: &str,
    accumulated: &str,
) -> Option<tokio::task::JoinHandle<()>> {
    if !accumulated.contains(CURSOR_POSITION_QUERY) {
        return None;
    }
    let service = Arc::clone(service);
    let params = json!({ "id": id, "data": CURSOR_POSITION_REPORT });
    Some(tokio::spawn(async move {
        let _ = call(&service, "write", params).await;
    }))
}

pub fn preview(text: &str) -> String {
    text.chars().take(400).collect::<String>()
}
