//! Lightweight span tracing for the native host (plan W4).
//!
//! Goal: every RPC method and every tool call produces a **span** with a
//! duration and an outcome, a `trace_id` chains a UI click all the way down to
//! the work it triggered, and failures or slow spans raise **realtime alerts**.
//!
//! Cost model: when no recorder is installed the global hooks are a single
//! `AtomicBool` check, so an unconfigured host pays nothing. When installed,
//! spans go into a bounded ring (old spans are dropped, never grown without
//! bound) and alerts go to a bounded channel that the server drains into the
//! UI; a dropped alert is counted, never blocking the hot path.

use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Monotonically increasing span identifier within this process.
pub type SpanId = u64;

/// A measured unit of work: one RPC method, one tool call, one turn.
#[derive(Debug, Clone, Serialize)]
pub struct Span {
    pub id: SpanId,
    /// Correlates a UI click/request with every span it caused.
    pub trace_id: String,
    pub parent_id: Option<SpanId>,
    /// e.g. `rpc/v4/conversation/send`, `tool/Bash`, `tool/fs.read`.
    pub name: String,
    /// `rpc` or `tool`.
    pub kind: &'static str,
    pub started_at_ms: u64,
    pub duration_ms: u64,
    /// `ok` | `error` | `cancelled`.
    pub outcome: &'static str,
    /// Error message when `outcome == "error"` (failure attribution).
    pub error: Option<String>,
}

/// A realtime alert raised from a span: failure, cancellation, or slow span.
#[derive(Debug, Clone, Serialize)]
pub struct Alert {
    pub severity: &'static str,
    pub name: String,
    pub trace_id: String,
    pub message: String,
    pub duration_ms: u64,
    pub at_ms: u64,
}

/// Where alerts go. The server drains this and forwards it to the UI as a
/// notification, so a failure surfaces without the UI polling.
pub trait AlertSink: Send + Sync {
    fn alert(&self, alert: Alert);
}

/// Bounded ring of the most recent spans.
struct Ring {
    spans: std::collections::VecDeque<Span>,
    capacity: usize,
    dropped: u64,
}

/// Bounded ring of the most recent alerts.
struct AlertRing {
    alerts: std::collections::VecDeque<Alert>,
    dropped: u64,
}

/// Alert ring capacity: small on purpose — alerts are for "something is wrong
/// right now", not a permanent audit log (spans already carry the history).
const ALERT_RING_CAPACITY: usize = 128;

/// Records spans and raises alerts. Cheap to clone; install one globally.
pub struct SpanRecorder {
    ring: Mutex<Ring>,
    alerts: Mutex<mpsc_alert::Sender>,
    /// Bounded ring of the most recent alerts (the pollable alert surface).
    alert_ring: Mutex<AlertRing>,
    /// Spans slower than this raise a `slow` alert (0 disables).
    slow_threshold_ms: u64,
    next_id: AtomicU64,
    /// Alerts that could not be queued (UI not keeping up).
    alerts_dropped: AtomicU64,
}

impl SpanRecorder {
    pub fn new(capacity: usize, slow_threshold_ms: u64) -> (Arc<Self>, mpsc_alert::Receiver) {
        let (tx, rx) = mpsc_alert::channel(256);
        (
            Arc::new(Self {
                ring: Mutex::new(Ring {
                    spans: std::collections::VecDeque::with_capacity(capacity),
                    capacity,
                    dropped: 0,
                }),
                alerts: Mutex::new(tx),
                alert_ring: Mutex::new(AlertRing {
                    alerts: std::collections::VecDeque::with_capacity(ALERT_RING_CAPACITY),
                    dropped: 0,
                }),
                slow_threshold_ms,
                next_id: AtomicU64::new(1),
                alerts_dropped: AtomicU64::new(0),
            }),
            rx,
        )
    }

    fn push(&self, span: Span) {
        let mut ring = match self.ring.lock() {
            Ok(ring) => ring,
            Err(_) => return,
        };
        if ring.spans.len() >= ring.capacity {
            ring.spans.pop_front();
            ring.dropped += 1;
        }
        ring.spans.push_back(span);
    }

    fn maybe_alert(&self, span: &Span) {
        let (severity, message) = if span.outcome == "error" {
            (
                "error",
                span.error.clone().unwrap_or_else(|| "failed".into()),
            )
        } else if span.outcome == "cancelled" {
            ("warn", "cancelled".to_string())
        } else if self.slow_threshold_ms > 0 && span.duration_ms >= self.slow_threshold_ms {
            ("warn", format!("slow span ({} ms)", span.duration_ms))
        } else {
            return;
        };
        let alert = Alert {
            severity,
            name: span.name.clone(),
            trace_id: span.trace_id.clone(),
            message,
            duration_ms: span.duration_ms,
            at_ms: span.started_at_ms + span.duration_ms,
        };
        // Bounded send: a disconnected/slow UI must never stall the hot path.
        // The alert ring is the pollable surface (v4/telemetry/spans); the channel
        // stays for a future push pump.
        if let Ok(mut ring) = self.alert_ring.lock() {
            if ring.alerts.len() >= ALERT_RING_CAPACITY {
                ring.alerts.pop_front();
                ring.dropped += 1;
            }
            ring.alerts.push_back(alert.clone());
        }
        let sent = self
            .alerts
            .lock()
            .ok()
            .map(|tx| tx.try_send(alert).is_ok())
            .unwrap_or(false);
        if !sent {
            self.alerts_dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Most recent spans, oldest first.
    pub fn recent(&self, limit: usize) -> Vec<Span> {
        let ring = match self.ring.lock() {
            Ok(ring) => ring,
            Err(_) => return Vec::new(),
        };
        let skip = ring.spans.len().saturating_sub(limit);
        ring.spans.iter().skip(skip).cloned().collect()
    }

    /// Spans belonging to one trace, oldest first — the click→result chain.
    pub fn trace(&self, trace_id: &str) -> Vec<Span> {
        let ring = match self.ring.lock() {
            Ok(ring) => ring,
            Err(_) => return Vec::new(),
        };
        ring.spans
            .iter()
            .filter(|span| span.trace_id == trace_id)
            .cloned()
            .collect()
    }

    /// How many spans were dropped to keep the ring bounded.
    pub fn dropped(&self) -> u64 {
        self.ring.lock().map(|ring| ring.dropped).unwrap_or(0)
    }

    /// Alerts raised but never drained (UI not keeping up).
    pub fn alerts_dropped(&self) -> u64 {
        self.alerts_dropped.load(Ordering::Relaxed)
    }

    /// Most recent alerts, oldest first (pollable realtime alert surface).
    pub fn recent_alerts(&self, limit: usize) -> Vec<Alert> {
        let ring = match self.alert_ring.lock() {
            Ok(ring) => ring,
            Err(_) => return Vec::new(),
        };
        let skip = ring.alerts.len().saturating_sub(limit);
        ring.alerts.iter().skip(skip).cloned().collect()
    }

    /// How many alerts were dropped from the ring to keep it bounded.
    pub fn alert_ring_dropped(&self) -> u64 {
        self.alert_ring.lock().map(|ring| ring.dropped).unwrap_or(0)
    }
}

/// Bridging so the channel types stay private to this module.
pub mod mpsc_alert {
    use super::Alert;
    pub struct Sender(std::sync::mpsc::SyncSender<Alert>);
    pub struct Receiver(std::sync::mpsc::Receiver<Alert>);

    pub(super) fn channel(capacity: usize) -> (Sender, Receiver) {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Alert>(capacity);
        (Sender(tx), Receiver(rx))
    }

    impl Sender {
        pub fn try_send(&self, alert: Alert) -> Result<(), Alert> {
            self.0.try_send(alert).map_err(|e| match e {
                std::sync::mpsc::TrySendError::Full(a) => a,
                std::sync::mpsc::TrySendError::Disconnected(a) => a,
            })
        }
    }
    impl Receiver {
        /// Non-blocking drain of currently queued alerts.
        pub fn drain(&self) -> Vec<Alert> {
            let mut out = Vec::new();
            while let Ok(alert) = self.0.try_recv() {
                out.push(alert);
            }
            out
        }

        /// Blocking wait with a cap, for tests and for a server pump.
        pub fn recv_timeout(&self, timeout: std::time::Duration) -> Option<Alert> {
            self.0.recv_timeout(timeout).ok()
        }
    }
}

static RECORDER: Mutex<Option<Arc<SpanRecorder>>> = Mutex::new(None);
static ENABLED: AtomicBool = AtomicBool::new(false);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Install (or replace) the process-wide recorder and enable recording.
/// Replacing is what lets tests isolate themselves; production installs once.
pub fn install(recorder: Arc<SpanRecorder>) -> bool {
    let replaced = match RECORDER.lock() {
        Ok(mut slot) => {
            let replaced = slot.is_some();
            *slot = Some(recorder);
            replaced
        }
        Err(_) => return false,
    };
    ENABLED.store(true, Ordering::Release);
    replaced
}

/// The installed recorder, if any (used by the RPC query surface).
pub fn global() -> Option<Arc<SpanRecorder>> {
    RECORDER.lock().ok().and_then(|slot| slot.clone())
}

/// Install a default recorder (2048-span ring, 5 s slow-span threshold) and
/// enable recording. Idempotent: the first call wins, later calls keep the
/// existing recorder.
pub fn install_default() {
    if global().is_none() {
        let (recorder, _rx) = SpanRecorder::new(2048, 5_000);
        install(recorder);
    }
    set_enabled(true);
}

/// Turn recording off without removing the recorder (tests, shutdown).
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Release);
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

/// A fresh trace id for a new UI-driven request.
pub fn new_trace_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("tr-{}-{}", now, NEXT_ID.fetch_add(1, Ordering::Relaxed))
}

/// 点事件（无时长）：把结构化事实写进 span 环（kind="event"，duration=0）。
/// 用于 tools.disclosure 这类每轮一次的低频指标，不新增第二套环。
pub fn record_event(name: &str, attrs: serde_json::Value) {
    if !is_enabled() {
        return;
    }
    let Some(recorder) = RECORDER.lock().ok().and_then(|slot| slot.clone()) else {
        return;
    };
    let span = Span {
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        trace_id: format!("event-{name}"),
        parent_id: None,
        name: format!("{name} {attrs}"),
        kind: "event",
        started_at_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
        duration_ms: 0,
        outcome: "ok",
        error: None,
    };
    recorder.push(span.clone());
    recorder.maybe_alert(&span);
}

/// Starts a span and records it on drop. Creating a guard is free when tracing
/// is disabled (one relaxed atomic load).
pub struct SpanGuard {
    start: Instant,
    trace_id: String,
    parent_id: Option<SpanId>,
    name: String,
    kind: &'static str,
    started_at_ms: u64,
    span_id: SpanId,
    active: bool,
}

impl SpanGuard {
    /// Begins a span under `trace_id`.
    pub fn start(
        trace_id: &str,
        parent_id: Option<SpanId>,
        name: &str,
        kind: &'static str,
    ) -> Self {
        let active = is_enabled();
        let span_id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        Self {
            start: Instant::now(),
            trace_id: trace_id.to_string(),
            parent_id,
            name: name.to_string(),
            kind,
            started_at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            span_id,
            active,
        }
    }

    pub fn id(&self) -> SpanId {
        self.span_id
    }

    /// Explicitly finish with an outcome; `drop` finishes as `ok` unless
    /// [`SpanGuard::fail`] was called.
    pub fn finish(mut self, outcome: &'static str) {
        self.active = false;
        self.emit(outcome, None);
    }

    /// Finish as an error with the failure message.
    pub fn fail(mut self, error: &str) {
        self.active = false;
        self.emit("error", Some(error.to_string()));
    }

    fn emit(&self, outcome: &'static str, error: Option<String>) {
        if !is_enabled() {
            return;
        }
        let Some(recorder) = RECORDER.lock().ok().and_then(|slot| slot.clone()) else {
            return;
        };
        let span = Span {
            id: self.span_id,
            trace_id: self.trace_id.clone(),
            parent_id: self.parent_id,
            name: self.name.clone(),
            kind: self.kind,
            started_at_ms: self.started_at_ms,
            duration_ms: self.start.elapsed().as_millis() as u64,
            outcome,
            error,
        };
        recorder.push(span.clone());
        recorder.maybe_alert(&span);
    }
}

impl Drop for SpanGuard {
    fn drop(&mut self) {
        if self.active {
            self.active = false;
            self.emit("ok", None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;
    use std::time::Duration;

    /// These tests mutate the process-global recorder, so they must not run in
    /// parallel with each other.
    fn global_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: StdMutex<()> = StdMutex::new(());
        LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn recorder() -> (Arc<SpanRecorder>, mpsc_alert::Receiver) {
        SpanRecorder::new(16, 5)
    }

    #[test]
    fn disabled_by_default_and_records_nothing() {
        let _serial = global_lock();
        let (rec, _rx) = recorder();
        install(rec.clone());
        // Disabled after install: spans must not be recorded at all.
        set_enabled(false);
        {
            let _guard = SpanGuard::start("tr-x", None, "tool/Bash", "tool");
        }
        assert!(rec.recent(10).is_empty(), "disabled = no spans");
        set_enabled(true);
        assert!(is_enabled());
        {
            let _guard = SpanGuard::start("tr-y", None, "tool/Bash", "tool");
        }
        assert_eq!(rec.recent(10).len(), 1, "re-enabled = spans recorded");
        set_enabled(false);
    }

    #[test]
    fn spans_are_recorded_with_duration_and_outcome() {
        let _serial = global_lock();
        set_enabled(true);
        let (rec, _rx) = recorder();
        install(rec.clone());
        {
            let _g = SpanGuard::start("tr-a", None, "rpc/test", "rpc");
            std::thread::sleep(Duration::from_millis(5));
        }
        let spans = rec.recent(10);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].name, "rpc/test");
        assert_eq!(spans[0].outcome, "ok");
        assert!(spans[0].duration_ms >= 4, "duration measured");
        set_enabled(false);
    }

    #[test]
    fn trace_chains_parent_and_child() {
        let _serial = global_lock();
        set_enabled(true);
        let (rec, _rx) = recorder();
        install(rec.clone());
        let trace = new_trace_id();
        let parent = SpanGuard::start(&trace, None, "rpc/parent", "rpc");
        let parent_id = parent.id();
        {
            let _child = SpanGuard::start(&trace, Some(parent_id), "tool/Bash", "tool");
        }
        parent.finish("ok");
        let chain = rec.trace(&trace);
        assert_eq!(chain.len(), 2, "click→result chain");
        let parent = chain
            .iter()
            .find(|s| s.name == "rpc/parent")
            .expect("parent span");
        let child = chain
            .iter()
            .find(|s| s.name == "tool/Bash")
            .expect("child span");
        assert_eq!(child.parent_id, Some(parent_id), "child links to parent");
        assert_eq!(child.trace_id, trace);
        assert!(
            parent.duration_ms >= child.duration_ms,
            "parent outlives child"
        );
        set_enabled(false);
    }

    #[test]
    fn failure_and_slow_span_raise_alerts() {
        let _serial = global_lock();
        set_enabled(true);
        let (rec, rx) = recorder();
        install(rec.clone());
        SpanGuard::start("tr-err", None, "tool/Bash", "tool").fail("boom");
        let alert = rx
            .recv_timeout(Duration::from_millis(500))
            .expect("error alert");
        assert_eq!(alert.severity, "error");
        assert_eq!(alert.message, "boom");

        // Slow but successful span raises a warn alert.
        std::thread::sleep(Duration::from_millis(6));
        {
            let _g = SpanGuard::start("tr-slow", None, "rpc/slow", "rpc");
            std::thread::sleep(Duration::from_millis(7));
        }
        let alert = rx
            .recv_timeout(Duration::from_millis(500))
            .expect("slow alert");
        assert_eq!(alert.severity, "warn");
        set_enabled(false);
    }

    #[test]
    fn ring_is_bounded_and_reports_drops() {
        let _serial = global_lock();
        set_enabled(true);
        let (rec, _rx) = SpanRecorder::new(4, 0);
        install(rec.clone());
        for _ in 0..10 {
            let _g = SpanGuard::start("tr-ring", None, "rpc/x", "rpc");
        }
        assert_eq!(rec.recent(100).len(), 4, "ring bounded");
        assert!(rec.dropped() > 0, "drops reported");
        set_enabled(false);
    }

    #[test]
    fn drop_without_finish_records_ok() {
        let _serial = global_lock();
        set_enabled(true);
        let (rec, _rx) = recorder();
        install(rec.clone());
        {
            let _g = SpanGuard::start("tr-drop", None, "tool/fs.read", "tool");
        }
        assert_eq!(rec.recent(10)[0].outcome, "ok");
        set_enabled(false);
    }

    #[test]
    fn alert_ring_is_bounded_and_pollable() {
        let _serial = global_lock();
        set_enabled(true);
        let (rec, _rx) = SpanRecorder::new(8, 0);
        install(rec.clone());
        for i in 0..6 {
            SpanGuard::start("tr-alert", None, "tool/Bash", "tool").fail(&format!("boom-{i}"));
        }
        let alerts = rec.recent_alerts(100);
        assert_eq!(alerts.len(), 6, "all alerts recorded in the ring");
        assert_eq!(alerts[0].message, "boom-0");
        assert_eq!(alerts.last().map(|a| a.message.as_str()), Some("boom-5"));
        assert_eq!(rec.alert_ring_dropped(), 0);
        assert!(rec.recent_alerts(2).len() == 2, "limit respected");
        set_enabled(false);
    }

    #[test]
    fn alert_ring_drops_oldest_when_full() {
        let _serial = global_lock();
        set_enabled(true);
        let (rec, _rx) = SpanRecorder::new(8, 0);
        install(rec.clone());
        for i in 0..(ALERT_RING_CAPACITY + 10) {
            SpanGuard::start("tr-alert-full", None, "tool/Bash", "tool").fail(&format!("e-{i}"));
        }
        let alerts = rec.recent_alerts(usize::MAX);
        assert_eq!(alerts.len(), ALERT_RING_CAPACITY, "ring bounded");
        assert_eq!(alerts[0].message, "e-10", "oldest dropped first");
        assert!(rec.alert_ring_dropped() >= 10, "drops counted");
        set_enabled(false);
    }
}
