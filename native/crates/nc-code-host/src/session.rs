//! Sessionï¼šä¸€ä¸ªä¼šè¯çš„æƒå¨æŠ•å½±æ€ + ä¸²è¡Œ admission + è®¢é˜…è€…å¸§ç®¡çº¿ã€‚
//!
//! æ‰€æœ‰æƒï¼ˆspecs/rust-native-crates.md S3 ä¸Žæœ¬ increment çš„éªŒæ”¶ï¼‰ï¼šsession æ˜¯è¡Œã€
//! revisionã€logEpochã€phase ä¸Žå‘½ä»¤ inbox çš„å”¯ä¸€æ‰€æœ‰è€…ï¼›turn åªé€šè¿‡æœ¬æ¨¡å—çš„
//! æ–¹æ³•å˜æ›´çŠ¶æ€å¹¶å‘å°„å¸§ï¼›stdio è¿žæŽ¥åªæºå¸¦è®¢é˜…è€…èº«ä»½ï¼Œä¸æŒæœ‰ä¼šè¯äº‹å®žã€‚
//!
//! äº‹ä»¶é¡ºåºä¿è¯ï¼šæ‰€æœ‰æŠ•å½±å˜æ›´å…ˆè¿½åŠ è¿› session è¡Œé›†åˆå¹¶è½ç›˜ï¼Œå†è¿›å…¥å„è®¢é˜…è€…çš„
//! flush ç®¡çº¿ï¼›åŒä¸€è®¢é˜…è€…å†…å¸§åºä¸¥æ ¼é€’å¢žï¼›å›žæ”¾ç¼“å†²ä¸Žåœ¨çº¿å¸§èµ°åŒä¸€æ¡ç¼–ç è·¯å¾„ã€‚

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use nc_code_core::inbox::{CommandInbox, SharedCommandInbox};
use nc_code_core::protocol::{CommandAck, CommandInboxHost, CommandKey};
use nc_code_service_core::logger::ServiceLogger;
use serde_json::{json, Value};

use crate::frame::{self, TopicFrameInput, DELIVERY_KIND_ONLINE};
use crate::goal::GoalRecord;
use crate::profile::{
    coalesce_deltas, filter_deltas_for_profile, DeliveryProfile, DeliveryProfileName, ReplayBuffer,
};
use crate::rows::{self, RowBase};
use crate::snapshot::{self, SnapshotInput};
use crate::store::{now_ms, TranscriptStore};
use crate::workspace_hooks::{ReviewTarget, WorkspaceHookAdmission};
use nc_code_provider::request::{Message, MessageRole};

/// è®¢é˜…è€…ç¼“å†²åŒºä¸Šé™ï¼šé•œåƒ `PROTOCOL_V4_LIMITS.subscriberBufferMaxOps/Bytes`ã€‚
const SUBSCRIBER_BUFFER_MAX_OPS: usize = 500;
const SUBSCRIBER_BUFFER_MAX_BYTES: usize = 1024 * 1024;

/// inbox å›žè°ƒé¢ï¼šsession çš„ revision/epoch/transcript å›žæºã€‚
pub struct SessionHost {
    pub session_id: String,
    pub revision: AtomicI64,
    pub log_epoch: String,
    transcript_acks: Mutex<HashMap<String, Value>>,
}

impl CommandInboxHost for SessionHost {
    fn get_revision(&self, _session_id: &str) -> Option<i64> {
        Some(self.revision.load(Ordering::SeqCst))
    }

    fn get_log_epoch(&self, _session_id: &str) -> Option<String> {
        Some(self.log_epoch.clone())
    }

    /// transcript å›žæºï¼štranscript â†’ timeline â†’ child â†’ discarded ä¼˜å…ˆçº§ä¸çš„ç¬¬ä¸€çº§ã€‚
    /// ç»ˆæ€ ack åœ¨ session è½ç›˜ï¼ˆå¹‚ç‰é‡æçš„æƒå¨äº‹å®žï¼‰ã€‚
    fn lookup_transcript_command(&self, key: &CommandKey) -> Option<CommandAck> {
        let guard = self.transcript_acks.lock().ok()?;
        let raw = guard.get(&key.command_id)?;
        serde_json::from_value(raw.clone()).ok()
    }

    fn now_ms(&self) -> i64 {
        now_ms()
    }
}

/// ä¸€ä¸ª turn çš„ header äº‹å®žï¼ˆç»ˆæ€ upsert å¿…é¡»åŽŸæ ·å¤ç”¨çš„å—æ®µï¼‰ã€‚
///
/// WHY ä¸å¤ç”¨è¡Œé›†é‡Œé‚£è¡Œã€ä¹Ÿä¸ç”¨ now()ï¼šç»ˆæ€ upsert è‹¥æŠŠ `startedAt` å†™æˆç»“æŸæ—¶é—´ï¼Œ
/// `turnHeader` çš„"è¿™è½®ä½•æ—¶å¼€å§‹"ä¸Žéšä¹‹æŽ¨ç®—çš„å·¥æ—¶ä¸€èµ·å¤±çœŸï¼›è€Œ append_row è½ç›˜å¤±è´¥æ—¶
/// è¡Œæ ¹æœ¬ä¸åœ¨å†…å˜é‡Œï¼Œåªæœ‰è¿™ä»½è®°è´¦èƒ½è®©ç»ˆæ€å¸§å›žåˆ°æ£ç¡®çš„ rowId ä¸Šã€‚
#[derive(Debug, Clone)]
struct TurnHeaderFact {
    row_id: u64,
    started_at: i64,
    origin: String,
    history_round_count: usize,
    /// The prompt this turn was started with (`turn.started.input`).
    input: String,
}

/// In-memory batch for the next `part.delta` event. Never a source of truth:
/// the flushed event carries the full concatenated text.
#[derive(Debug, Clone)]
struct PendingDelta {
    turn_id: String,
    message_id: String,
    part_id: String,
    field: String,
    text: String,
    started_at: i64,
}

struct Subscriber {
    id: String,
    profile: DeliveryProfile,
    last_to_seq: u64,
    pending: Vec<Value>,
    last_flush_at_ms: i128,
    replay: ReplayBuffer,
}

pub struct Session {
    pub id: String,
    pub workspace_root: PathBuf,
    pub workspace_identity: String,
    /// First time this session was created (ms since epoch). `meta.json.createdAt`.
    created_at: i64,
    /// Last state write (ms since epoch). `meta.json.updatedAt`.
    updated_at: AtomicI64,
    /// `meta.json.taskType`; `Some("subagent_child")` marks a child session that must
    /// not appear in the user's task list.
    pub task_type: Option<String>,
    /// `meta.json.parentSessionId` for forked/subagent child sessions.
    pub parent_session_id: Option<String>,
    title: Mutex<(String, String)>,
    pub rows: Mutex<Vec<Value>>,
    next_row_id: AtomicU64,
    /// æŠ•å½±è®°è´¦ï¼šæ¯ä¸ª op é€’å¢žï¼›å¸§çš„ (fromSeq, toSeq] åŒºé—´ä»¥å®ƒä¸ºå‡†ã€‚
    op_seq: AtomicU64,
    logical_frame_ordinal: AtomicU64,
    pub phase: Mutex<String>,
    pub last_error: Mutex<Option<Value>>,
    /// turn å–æ¶ˆæŽ¢é’ˆï¼šå·¥å…·å±‚ä¸Ž provider executor å…±ç”¨åŒä¸€ä¸ªå¼€å…³ã€‚
    pub cancel: Arc<AtomicBool>,
    /// å½“å‰å‰å°æ‰§è¡Œçš„ sourceCommandIdï¼ˆstop çš„ expectedForegroundExecutionId æŠ¤æ ï¼‰ã€‚
    active_command: Mutex<Option<String>>,
    /// å¸§çš„å”¯ä¸€æœ‰åºå‡ºå£ï¼ˆhost outboxï¼‰ã€‚turn æœŸé—´ eager æŠ•é€’ï¼Œä¿è¯å¸§åº = æŠ•å½±åºï¼š
    /// å¦åˆ™ã€Œinline flush çš„å¸§è¢«å»¶åŽåˆ° turn ç»“æŸæ‰å‘ã€ä¼šæŽ’åœ¨ ticker åŽç»å¸§ä¹‹åŽ
    /// ï¼ˆupserted å…ˆäºŽ appended åˆ°è¾¾ â†’ è¡ŒçŠ¶æ€é”™ä¹±ï¼‰ã€‚
    frame_sink: Mutex<Option<tokio::sync::mpsc::UnboundedSender<String>>>,
    eager_frames: AtomicBool,
    /// äº§å“è¾“å…¥é˜Ÿåˆ—ï¼ˆbusy æ—¶æŽ’é˜Ÿï¼›å•ä¸€æ‰€æœ‰è€…è§ `queue` æ¨¡å—ï¼‰ã€‚
    input_queue: Mutex<crate::queue::InputQueue>,
    queue_pause_reason: Mutex<Option<String>>,
    /// åå‘è¯·æ±‚ç™»è®°è¡¨ï¼ˆpermission/userInputï¼›å•ä¸€æ‰€æœ‰è€…è§ `interaction` æ¨¡å—ï¼‰ã€‚
    interactions: Mutex<crate::interaction::InteractionRegistry>,
    /// ç”¨æˆ·åœ¨ permission äº¤äº’é‡Œé€‰æ‹© `fullAccess` åŽæŽˆäºˆçš„ä¼šè¯çº§æŽˆæƒã€‚
    full_access_granted: AtomicBool,
    /// ç‰å¾… permission åº”ç”çš„ oneshotï¼ˆinteractionId â†’ senderï¼‰ã€‚
    interaction_waiters: Mutex<HashMap<String, tokio::sync::oneshot::Sender<Value>>>,
    /// æ£åœ¨æ”¶å°¾çš„ turn çš„ header äº‹å®žï¼ˆsource_command_id â†’ factï¼‰ã€‚append_row è½ç›˜å¤±è´¥æ—¶
    /// è¡Œä¸ä¼šè¿›å…¥ `rows` å†…å˜ï¼Œä½†æŠ•å½±ä»éœ€æŒ‰åŽŸ rowId upsert ç»ˆæ€ï¼Œå› æ¤å•ç‹¬è®°è´¦ï¼Œ
    /// é¿å… `project_turn_finished` é€€åŒ–æˆ rowId=0 çš„å¤å„¿ upsertã€‚
    turn_header_facts: Mutex<HashMap<String, TurnHeaderFact>>,
    /// æ¯è½®èµ·å§‹æ—¶æ¨¡åž‹åŽ†å²çš„æ¡æ•°ï¼ˆturnId â†’ countï¼‰ï¼ŒæŒ‰è½è½®é¡ºåºæŽ’åˆ—ã€‚
    /// åˆ†æ”¯æˆªæ–ï¼ˆeditUserQuery / retryTurnï¼‰ç”¨å®ƒæŠŠåŽ†å²åˆ‡å›žç›®æ ‡è½®çš„èµ·ç‚¹ã€‚
    turn_history_starts: Mutex<Vec<(String, usize)>>,
    /// ä¼šè¯çº§é˜Ÿåˆ—è‡ªåŠ¨ drain æŽˆæƒä½ï¼ˆAtomicBoolï¼Œä¸Žæ–¹æ³•ååŒºåˆ†ï¼‰ã€‚
    queue_auto_drain_bit: AtomicBool,
    /// Headless CLI: frames have an internal subscriber, but no human can answer an
    /// interaction; permission/plan gates must fail closed instead of waiting.
    headless: AtomicBool,
    followup_mode: Mutex<String>,
    provider: Mutex<String>,
    model: Mutex<String>,
    thought: Mutex<String>,
    collaboration_mode: Mutex<String>,
    /// The mode to restore when leaving plan mode (`""` = none).
    plan_previous_mode: Mutex<String>,
    /// Tool-driven plan transition `{toolCallId, enabled}`; `None` = no transition.
    plan_transition: Mutex<Option<Value>>,
    /// ä¼šè¯ç›®æ ‡ï¼ˆTS `SessionGoal` / targetï¼‰ã€‚å”¯ä¸€æ‰€æœ‰è€…ï¼›æŒä¹…åŒ–è½åœ¨
    /// `meta.json` çš„ `goal` é”®ï¼ˆ`HostServer::persist_meta`ï¼‰ï¼Œé‡å¯åŽéš meta æ¢å¤ã€‚
    goal: Mutex<Option<GoalRecord>>,
    subscribers: Mutex<Vec<Subscriber>>,
    /// Bounded replay log for `v4/conversation/subscribe` base.seq resume.
    resume_log: Mutex<std::collections::VecDeque<(u64, Vec<Value>)>>,
    /// revision / logEpoch / transcript å›žæºçš„å”¯ä¸€æ‰€æœ‰è€…æ˜¯ inbox çš„ host
    /// ï¼ˆ`CommandInboxHost`ï¼‰ï¼›æœ¬ç»“æž„ä¸æŒæœ‰ç¬¬äºŒä»½ revision/epochã€‚
    pub inbox: SharedCommandInbox<SessionHost>,
    /// read-before-edit çŠ¶æ€ï¼šä¼šè¯çº§ï¼ˆè·¨ turn ä¿æŒï¼‰ï¼Œå·¥å…·å±‚è¯»å†™å®ƒã€‚
    pub read_state: Arc<Mutex<HashSet<PathBuf>>>,
    /// ä¼šè¯çº§ todo åˆ—è¡¨ï¼ˆå·¥å…·ä¸Ž runtime å…±ç”¨åŒä¸€å®žä¾‹ï¼›éš meta æŒä¹…åŒ–åŽå¯æ¢å¤ï¼‰ã€‚
    pub todos: crate::tools::todo::TodoStore,
    /// workspace hook å‡†å…¥çŠ¶æ€ï¼ˆå¿«ç…§/å°è´¦/ç–ç•¥/è¯„å®¡ flow çš„å”¯ä¸€æ‰€æœ‰è€…ï¼‰ã€‚
    hooks: Arc<WorkspaceHookAdmission>,
    /// å½“å‰è¯„å®¡äº¤äº’çš„ä¸å¯å˜ payloadï¼ˆpending æ—¶å˜åœ¨ï¼›ä½œä¸º `pendingInteractions`
    /// çš„ä¸€æ¡æŠ•å½±ç»™å®¢æˆ·ç«¯ï¼‰ã€‚`None` = æ²¡æœ‰åœ¨é€”è¯„å®¡ã€‚
    hook_review_payload: Mutex<Option<Value>>,
    /// ä¸‹ä¸€æ¬¡è¯„å®¡ flow çš„ generationï¼ˆåŒ flow é‡å¼€å¿…é¡»å‰è¿›ï¼‰ã€‚
    hook_review_generation: AtomicU32,
    /// æ¨¡åž‹è¯·æ±‚/å¤±è´¥è®¡æ•°ï¼ˆ`v4/conversation/usage` çš„äº‹å®žæºï¼›é‡è¯•è½®æŒ‰ä¸€æ¬¡è¯·æ±‚è®¡ï¼‰ã€‚
    model_request_count: AtomicU64,
    model_error_count: AtomicU64,
    /// æœ¬è½®ï¼ˆè‡ª `begin_turn_usage` èµ·ï¼‰çš„æ¨¡åž‹è¯·æ±‚/å¤±è´¥è®¡æ•°ã€‚`v4/usage/stats` çš„
    /// æŒ‰è½®äº‹å®žéœ€è¦**æœ¬è½®å¢žé‡**ï¼Œä¼šè¯ç´¯è®¡å€¼è·¨è½®ä¸å¯ç”¨ï¼›ä¸¤è€…åœ¨åŒä¸€ä¸ªè®°å½•ç‚¹è‡ªå¢žï¼Œ
    /// å”¯ä¸€æ‰€æœ‰è€…ä»æ˜¯æœ¬ä¼šè¯ã€‚
    turn_model_request_count: AtomicU64,
    turn_model_error_count: AtomicU64,
    /// SessionStart hook çš„ additionalContextï¼ˆåªæ³¨å…¥æœ¬ä¼šè¯ç¬¬ä¸€æ¡ç”¨æˆ·æ¶ˆæ¯ï¼‰ã€‚
    hook_session_context: Mutex<Option<String>>,
    /// Background bash/agent work owned by this session (TaskOutput/TaskStop).
    pub background: Arc<crate::background::BackgroundRegistry>,
    /// å·²å®Œæˆã€ç‰å¾…å®¿ä¸»æŠ•é€’çš„åŽå°ä»»åŠ¡é€šçŸ¥ï¼ˆTS çš„ notification é˜Ÿåˆ—ï¼‰ã€‚
    /// ç”± `BackgroundNotifier` è¿½åŠ ï¼Œturn ç©ºé—²æ—¶æŒ‰ FIFO æ¶ˆè´¹æˆ `backgroundResult` è½®ã€‚
    pending_background_results: Mutex<Vec<crate::background::BackgroundWork>>,
    /// åŒä¸€æ—¶åˆ»åªå…è®¸ä¸€ä¸ªé€šçŸ¥ drain å¾ªçŽ¯ï¼ˆé¿å… notify ä¸Ž turn æ”¶å°¾å„èµ·ä¸€ä¸ªï¼‰ã€‚
    background_drain_active: AtomicBool,
    /// Per-session provider attempt ledger (readSessionDebug).
    pub debug_ledger: Mutex<crate::session_debug::SessionDebugLedger>,
    /// Live `workflowRuns` projection (reducer output; cold rebuild fills it).
    workflow_runs: Mutex<Option<Value>>,
    /// True while a compaction is in flight (compactSession returns `already_running`).
    compacting: AtomicBool,
    /// æ–‡ä»¶å˜æ›´å°è´¦ï¼ˆ`applyFileRewind` çš„äº‹å®žæ¥æºï¼›å·¥å…·å›žåˆå†™å…¥ï¼Œrewind è¯»å–ï¼‰ã€‚
    file_ledger: Arc<crate::file_ledger::FileLedger>,
    /// æ¨¡åž‹æ¶ˆæ¯åŽ†å²çš„**å”¯ä¸€æ‰€æœ‰è€…**ï¼ˆspecs/rust-native-crates.md S3 session
    /// memory è§„åˆ™ 1ï¼‰ã€‚turn åªç» append_history è¿½åŠ ï¼Œä¸æŒæœ‰ç¬¬äºŒä»½å‰¯æœ¬ã€‚
    history: Mutex<Vec<Message>>,
    store: TranscriptStore,
    usage: Mutex<Value>,
    /// Append-only protocol event ledger (the Rust `SessionEventStorePort`).
    /// `seq` is the protocol seq: 1-based, monotonic, stable across restarts.
    event_log: Mutex<Vec<Value>>,
    /// Batched text deltas waiting for the next ledger append.
    pending_delta: Mutex<Option<PendingDelta>>,
    /// Cumulative usage snapshot at `begin_turn_usage`, so `turn.completed` can
    /// report this turn's tokens instead of the session total.
    turn_usage_start: Mutex<Value>,
    /// rowId â†’ message/part identity, so `row.removed` can emit `message.removed`
    /// for the real message instead of a synthetic id.
    event_entities: Mutex<HashMap<u64, String>>,
}

/// æž„é€ å‚æ•°é›†ä¸åˆ°ä¸€ä¸ªç»“æž„ï¼ˆè°ƒç”¨ç‚¹ä¸¤ä¸ªï¼šcreate/resumeï¼‰ã€‚
pub struct SessionInit {
    pub id: String,
    pub workspace_root: PathBuf,
    pub workspace_identity: String,
    /// Creation timestamp (ms). Callers restoring from disk pass the persisted value;
    /// new sessions pass `now_ms()`.
    pub created_at: i64,
    /// Last-activity timestamp (ms). Restoring callers pass the persisted value so a cold
    /// session does not report `updatedAt == createdAt`; new sessions pass `created_at`.
    pub updated_at: i64,
    pub task_type: Option<String>,
    pub parent_session_id: Option<String>,
    pub log_epoch: String,
    pub title: String,
    pub title_source: String,
    pub rows: Vec<Value>,
    pub revision: i64,
    pub transcript_acks: HashMap<String, Value>,
    pub next_row_id: u64,
    /// å†·æ¢å¤å‡ºæ¥çš„æ¨¡åž‹åŽ†å²ï¼ˆcreateSession æ—¶ä¸ºç©ºï¼‰ã€‚
    pub history: Vec<Message>,
    /// å†·æ¢å¤å‡ºæ¥çš„æ–‡ä»¶å˜æ›´å°è´¦ï¼ˆrewind çš„äº‹å®žæ¥æºï¼›æ–°å»ºä¼šè¯ä¸ºç©ºï¼‰ã€‚
    pub file_changes: Vec<crate::file_ledger::FileChangeRecord>,
    /// ç”± transcript å›žæ”¾çš„ã€Œè½® â†’ èµ·å§‹åŽ†å²æ¡æ•°ã€è¡¨ï¼ˆåˆ†æ”¯æˆªæ–ç”¨ï¼›æ–°å»ºä¼šè¯ä¸ºç©ºï¼‰ã€‚
    pub turn_history_starts: Vec<(String, usize)>,
    /// ä¼šè¯çº§é…ç½®ï¼ˆå†·æ¢å¤ä»Ž meta è£…è½½ï¼›æ–°å»ºä¸ºé»˜è®¤å€¼ï¼‰ã€‚
    pub followup_mode: String,
    pub collaboration_mode: String,
    pub provider: String,
    pub model: String,
    pub thought: String,
    /// å†·æ¢å¤å‡ºæ¥çš„ç›®æ ‡ï¼ˆæ–°å»ºä¼šè¯ä¸º Noneï¼‰ã€‚
    pub goal: Option<GoalRecord>,
    /// 「本会话始终允许」授权位（冷恢复从 meta 装载；新建为 false）。
    pub full_access_granted: bool,
    /// workspace hook å‡†å…¥çŠ¶æ€ï¼ˆç”± `open_session` æŒ‰å·¥ä½œåŒºæž„å»ºï¼‰ã€‚
    pub hooks: Arc<WorkspaceHookAdmission>,
    pub store: TranscriptStore,
}

impl Session {
    pub fn new(init: SessionInit) -> Arc<Self> {
        let max_row_id = init
            .rows
            .iter()
            .filter_map(|row| row.get("rowId").and_then(Value::as_u64))
            .max()
            .unwrap_or(0);
        // å°è´¦ä¸Žå®ƒçš„è½ç›˜é€šé“åœ¨æž„é€ å‰è£…é…å¥½ï¼ˆè§ file_ledger::new_with_transcript_sinkï¼‰ã€‚
        let file_ledger = crate::file_ledger::new_with_transcript_sink(
            &init.id,
            &init.store,
            init.file_changes.clone(),
        );
        let host = SessionHost {
            session_id: init.id.clone(),
            revision: AtomicI64::new(init.revision),
            log_epoch: init.log_epoch,
            transcript_acks: Mutex::new(init.transcript_acks),
        };
        let background = crate::background::BackgroundRegistry::new(
            init.id.clone(),
            init.store.session_dir(&init.id).join("background"),
        );
        // Todo list is a session fact (TS `sessionStore.updateTodos`): restore it from
        // the session dir so a restart does not silently clear the user's tasks.
        let todos = crate::tools::todo::new_todo_store();
        let todos_path = init.store.session_dir(&init.id).join("todos.json");
        if let Ok(raw) = std::fs::read_to_string(&todos_path) {
            match serde_json::from_str::<Vec<crate::tools::todo::TodoItem>>(&raw) {
                Ok(items) => {
                    if let Ok(mut guard) = todos.lock() {
                        *guard = items;
                    }
                }
                Err(error) => eprintln!(
                    "[zcode-host] todos.json is unreadable for {}: {error}",
                    init.id
                ),
            }
        }
        // Protocol event ledger: restore from `events.jsonl` so `seq` stays stable
        // across host restarts. The TS store is optionally persistent; the Rust
        // store always persists, which is the stronger contract.
        let event_log = init.store.load_events(&init.id).unwrap_or_else(|error| {
            eprintln!(
                "[zcode-host] event ledger unreadable for {}: {error}",
                init.id
            );
            Vec::new()
        });
        Arc::new(Self {
            id: init.id,
            workspace_root: init.workspace_root,
            workspace_identity: init.workspace_identity,
            created_at: init.created_at,
            updated_at: AtomicI64::new(init.updated_at.max(init.created_at)),
            task_type: init.task_type,
            parent_session_id: init.parent_session_id,
            title: Mutex::new((init.title, init.title_source)),
            rows: Mutex::new(init.rows),
            next_row_id: AtomicU64::new(init.next_row_id.max(max_row_id)),
            op_seq: AtomicU64::new(max_row_id),
            logical_frame_ordinal: AtomicU64::new(1),
            phase: Mutex::new("draft".to_string()),
            last_error: Mutex::new(None),
            cancel: Arc::new(AtomicBool::new(false)),
            active_command: Mutex::new(None),
            frame_sink: Mutex::new(None),
            eager_frames: AtomicBool::new(false),
            input_queue: Mutex::new(crate::queue::InputQueue::new()),
            queue_pause_reason: Mutex::new(None),
            interactions: Mutex::new(crate::interaction::InteractionRegistry::new()),
            full_access_granted: AtomicBool::new(init.full_access_granted),
            interaction_waiters: Mutex::new(HashMap::new()),
            queue_auto_drain_bit: AtomicBool::new(true),
            headless: AtomicBool::new(false),
            followup_mode: Mutex::new(init.followup_mode),
            provider: Mutex::new(init.provider),
            model: Mutex::new(init.model),
            thought: Mutex::new(init.thought),
            collaboration_mode: Mutex::new(init.collaboration_mode),
            plan_previous_mode: Mutex::new(String::new()),
            plan_transition: Mutex::new(None),
            goal: Mutex::new(init.goal),
            turn_header_facts: Mutex::new(HashMap::new()),
            turn_history_starts: Mutex::new(init.turn_history_starts),
            background,
            pending_background_results: Mutex::new(Vec::new()),
            background_drain_active: AtomicBool::new(false),
            debug_ledger: Mutex::new(crate::session_debug::SessionDebugLedger::default()),
            workflow_runs: Mutex::new(None),
            compacting: AtomicBool::new(false),
            file_ledger,
            subscribers: Mutex::new(Vec::new()),
            resume_log: Mutex::new(std::collections::VecDeque::new()),
            inbox: SharedCommandInbox::new(CommandInbox::new(host)),
            read_state: Arc::new(Mutex::new(HashSet::new())),
            todos,
            hooks: init.hooks,
            hook_review_payload: Mutex::new(None),
            hook_review_generation: AtomicU32::new(0),
            model_request_count: AtomicU64::new(0),
            model_error_count: AtomicU64::new(0),
            turn_model_request_count: AtomicU64::new(0),
            turn_model_error_count: AtomicU64::new(0),
            hook_session_context: Mutex::new(None),
            history: Mutex::new(init.history),
            store: init.store,
            usage: Mutex::new(snapshot::empty_usage()),
            event_log: Mutex::new(event_log),
            pending_delta: Mutex::new(None),
            turn_usage_start: Mutex::new(Value::Null),
            event_entities: Mutex::new(HashMap::new()),
        })
    }

    pub fn log_epoch(&self) -> String {
        self.inbox.host().log_epoch.clone()
    }

    pub fn created_at(&self) -> i64 {
        self.created_at
    }

    /// Highest protocol event `seq` (0 = no events recorded yet).
    pub fn event_seq(&self) -> u64 {
        self.event_log
            .lock()
            .map(|guard| {
                guard
                    .last()
                    .and_then(|event| event.get("seq").and_then(Value::as_u64))
                    .unwrap_or(0)
            })
            .unwrap_or(0)
    }

    /// Append one protocol session event and persist it.
    ///
    /// Single write path: every lifecycle point either calls this directly (session
    /// open/close, permissions) or feeds it from the v4 row projection through
    /// [`Self::record_protocol_events`], so the ledger and the conversation rows
    /// describe the same facts.
    pub fn append_session_event(&self, kind: &str, turn_id: Option<&str>, payload: Value) -> Value {
        let mut guard = match self.event_log.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let seq = guard
            .last()
            .and_then(|event| event.get("seq").and_then(Value::as_u64))
            .unwrap_or(0)
            + 1;
        let mut event = json!({
            "eventId": format!("{}-{seq}", self.id),
            "sessionId": self.id,
            "seq": seq,
            "timestamp": now_ms(),
            "type": kind,
        });
        if let (Some(turn_id), Some(object)) = (turn_id, event.as_object_mut()) {
            object.insert("turnId".to_string(), json!(turn_id));
        }
        if !payload.is_null() {
            if let Some(object) = event.as_object_mut() {
                object.insert("payload".to_string(), payload);
            }
        }
        guard.push(event.clone());
        if let Err(error) = self.store.append_event(&self.id, &event) {
            // The in-memory ledger is still authoritative for this process; a
            // failed append must be visible, never silently swallowed.
            eprintln!(
                "[zcode-host] event append failed for {} ({kind}): {error}",
                self.id
            );
        }
        event
    }

    /// Append a text delta. Deltas for the same part are batched in memory and
    /// flushed to the ledger at 512 chars (or when the part changes / the part is
    /// finalized), matching the TS protocol's streaming-delta batching without
    /// writing one line per token. Reconstruction is exact: the flushed event
    /// carries the concatenated text.
    pub fn append_part_delta(
        &self,
        turn_id: &str,
        message_id: &str,
        part_id: &str,
        field: &str,
        delta: &str,
    ) {
        if delta.is_empty() {
            return;
        }
        const MAX_BATCH_CHARS: usize = 512;
        let pending = {
            let mut guard = match self.pending_delta.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let same_part = guard.as_ref().is_some_and(|pending| {
                pending.turn_id == turn_id
                    && pending.message_id == message_id
                    && pending.part_id == part_id
                    && pending.field == field
                    && pending.text.len() < MAX_BATCH_CHARS
            });
            if same_part {
                let pending = guard.as_mut().expect("checked above");
                pending.text.push_str(delta);
                if pending.text.len() < MAX_BATCH_CHARS {
                    return;
                }
            }
            let previous = guard.take();
            let next = PendingDelta {
                turn_id: turn_id.to_string(),
                message_id: message_id.to_string(),
                part_id: part_id.to_string(),
                field: field.to_string(),
                text: delta.to_string(),
                started_at: now_ms(),
            };
            if next.text.len() < MAX_BATCH_CHARS {
                *guard = Some(next);
                None
            } else {
                Some((next, previous))
            }
        };
        match pending {
            None => {}
            Some((next, previous)) => {
                if let Some(previous) = previous {
                    self.flush_pending_delta_value(previous);
                }
                self.flush_pending_delta_value(next);
            }
        }
    }

    /// Flush the in-memory delta batch (if any) into the ledger.
    pub fn flush_pending_delta(&self) {
        let pending = {
            let mut guard = match self.pending_delta.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.take()
        };
        if let Some(pending) = pending {
            self.flush_pending_delta_value(pending);
        }
    }

    fn flush_pending_delta_value(&self, pending: PendingDelta) {
        self.append_session_event(
            "part.delta",
            Some(&pending.turn_id),
            json!({
                "messageId": pending.message_id,
                "partId": pending.part_id,
                "field": pending.field,
                "delta": pending.text,
            }),
        );
    }

    /// `readSessionEvents`: visible events strictly after `afterSeq`, then the
    /// last `limit` of them (TS `visibleEvents.slice(-limit)`).
    pub fn read_session_events(&self, after_seq: u64, limit: Option<usize>) -> Vec<Value> {
        self.flush_pending_delta();
        let guard = match self.event_log.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut events: Vec<Value> = guard
            .iter()
            .filter(|event| event.get("seq").and_then(Value::as_u64).unwrap_or(0) > after_seq)
            .cloned()
            .collect();
        if let Some(limit) = limit {
            if events.len() > limit {
                events = events.split_off(events.len() - limit);
            }
        }
        events
    }

    pub fn updated_at(&self) -> i64 {
        self.updated_at.load(Ordering::SeqCst)
    }

    /// Record a real state write. The value is monotonic and never goes backwards,
    /// so a clock adjustment cannot make `updatedAt < createdAt`.
    pub fn touch(&self) {
        let now = now_ms().max(self.created_at);
        let mut current = self.updated_at.load(Ordering::SeqCst);
        while now > current {
            match self
                .updated_at
                .compare_exchange(current, now, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => break,
                Err(observed) => current = observed,
            }
        }
    }

    pub fn task_type(&self) -> Option<String> {
        self.task_type.clone()
    }

    pub fn parent_session_id(&self) -> Option<String> {
        self.parent_session_id.clone()
    }

    pub fn revision(&self) -> i64 {
        self.inbox.host().revision.load(Ordering::SeqCst)
    }

    pub fn set_revision(&self, revision: i64) {
        self.inbox.host().revision.store(revision, Ordering::SeqCst);
    }

    /// ä¼šè¯çº§é…ç½®å˜æ›´çš„ revision æŽ¨è¿›ï¼ˆCAS è¯ä¹‰ï¼šé…ç½®å˜æ›´åŽæ—§ baseRevision å¤±æ•ˆï¼‰ã€‚
    pub fn bump_revision(&self) -> i64 {
        let host = self.inbox.host();
        let next = host.revision.load(Ordering::SeqCst).saturating_add(1);
        host.revision.store(next, Ordering::SeqCst);
        next
    }

    pub fn phase(&self) -> String {
        self.phase
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    /// `sessionPhaseSchema` çš„é—é›†ï¼ˆpackages/shared/zcode-protocol-v4/snapshot.tsï¼‰ã€‚
    /// å†™å…¥éžæ³•ç›¸ä½ä¼šè®© snapshot.control è¢«å®¢æˆ·ç«¯ schema æ‹’ç»ï¼Œå› æ¤ fail-closedã€‚
    pub(crate) const VALID_PHASES: &'static [&'static str] = &[
        "draft",
        "prewarming",
        "running",
        "completedSuccess",
        "completedInterrupted",
        "error",
    ];

    pub fn set_phase(&self, phase: &str) {
        if !Self::VALID_PHASES.contains(&phase) {
            eprintln!("[zcode-host] refusing invalid session phase: {phase}");
            return;
        }
        if let Ok(mut guard) = self.phase.lock() {
            *guard = phase.to_string();
        }
    }

    pub fn title(&self) -> (String, String) {
        self.title
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    pub fn set_title(&self, title: String, source: &str) {
        let previous = if let Ok(mut guard) = self.title.lock() {
            let previous = guard.0.clone();
            *guard = (title.clone(), source.to_string());
            previous
        } else {
            String::new()
        };
        if previous != title {
            self.append_session_event(
                "session.titleUpdated",
                None,
                json!({
                    "previousTitle": previous,
                    "title": title,
                    "source": source,
                }),
            );
        }
    }

    pub fn goal(&self) -> Option<GoalRecord> {
        self.goal
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    pub fn set_goal(&self, goal: Option<GoalRecord>) {
        if let Ok(mut guard) = self.goal.lock() {
            *guard = goal;
        }
    }

    /// ç›®æ ‡çŠ¶æ€çš„è¯»-æ”¹-å†™ï¼šæ•´ä¸ªä¼šè¯åªæœ‰è¿™ä¸€æŠŠé”ï¼Œé—åŒ…å†…ä¸å¾—å†è°ƒç”¨ä¼šå–åŒä¸€æŠŠé”çš„
    /// æ–¹æ³•ï¼ˆå¦‚ `goal()`ï¼‰ã€‚
    pub fn update_goal<T>(&self, update: impl FnOnce(&mut GoalRecord) -> T) -> Option<T> {
        match self.goal.lock() {
            Ok(mut guard) => guard.as_mut().map(update),
            Err(poisoned) => poisoned.into_inner().as_mut().map(update),
        }
    }

    /// æŠ•å½±æ€ statusï¼ˆ`goalStateSchema.status`ï¼‰ï¼Œæ²¡æœ‰ç›®æ ‡æ—¶ä¸º Noneã€‚
    pub fn goal_status(&self) -> Option<String> {
        self.goal().map(|goal| goal.projection_status())
    }

    pub fn goal_projection(&self) -> Value {
        self.goal()
            .map(|goal| goal.to_projection())
            .unwrap_or(Value::Null)
    }

    /// è£åˆ¤åœ¨é€”ï¼ˆ`computeInputRouting` çš„ goalVerifying / `control.activeWorks`ï¼‰ã€‚
    pub fn goal_verifying(&self) -> bool {
        self.goal()
            .is_some_and(|goal| goal.verification_in_flight.is_some())
    }

    /// `control.activeWorks` çš„æœ¬ host åé›†ï¼šç›®å‰åªæœ‰ goalVerifier ä¸€ç§å·¥ä½œã€‚
    pub fn active_works(&self) -> Vec<Value> {
        let Some(goal) = self.goal() else {
            return Vec::new();
        };
        match goal.verification_in_flight {
            Some(started_at) => vec![json!({"kind": "goalVerifier", "startedAt": started_at})],
            None => Vec::new(),
        }
    }

    /// ç›®æ ‡å˜æ›´çš„æƒå¨æŠ•å½±ï¼šgoal + availability + inputRouting + revisionã€‚
    /// ä¸Ž turn æ”¶å£åŒè§„åˆ™â€”â€”revision åªèƒ½éšä¸€æ¡ `state.updated` ä¸€èµ·å‰ç§»ã€‚
    pub fn project_goal_update(&self) -> Vec<String> {
        self.bump_revision();
        let patch = json!({
            "revision": self.revision(),
            "goal": self.goal_projection(),
            "availability": snapshot::availability(self.goal_status().as_deref()),
            "inputRouting": self.input_routing_value(),
        });
        self.project_deltas(vec![rows::state_updated(patch)], false)
    }

    /// ç‰å¾… gate çš„ admitted å‘½ä»¤æ•°ï¼ˆgoal å¾ªçŽ¯çš„è®©ä½åˆ¤æ®ï¼šç”¨æˆ·å‘½ä»¤ä¼˜å…ˆäºŽè‡ªåŠ¨ç»è·‘ï¼‰ã€‚
    pub fn inbox_pending_commands(&self) -> usize {
        self.inbox.pending_command_ids(Some(&self.id)).len()
    }

    /// `goalVerify` æ—¶é—´çº¿ markerï¼ˆ`timelineMarkerRowSchema`ï¼Œlane = turnTailBoundaryï¼‰ã€‚
    ///
    /// TS ç”¨ `targetId_goalIteration` ä½œä¸ºç”Ÿå‘½å‘¨æœŸé”®ï¼šstarted å»ºè¡Œã€ç»ˆæ€ upsertï¼Œ
    /// åŒä¸€è½®é‡è¯•ï¼ˆæ–° verificationIdï¼‰ä¸ä¼šé•¿å‡ºç¬¬äºŒè¡Œã€‚è¿”å›ž (rowId, å¸§)ã€‚
    pub fn project_goal_verify_marker(
        &self,
        target_id: &str,
        iteration: u32,
        outcome: &str,
        detail: Option<&str>,
        turn_id_hint: Option<&str>,
    ) -> (u64, Vec<String>) {
        let entity_id = format!("{target_id}_goal_{iteration}");
        let mut marker = json!({
            "type": "goalVerify",
            "iteration": iteration,
            "outcome": outcome,
        });
        if let Some(detail) = detail.filter(|detail| !detail.is_empty()) {
            marker["detail"] = json!(detail);
        }
        let existing = self.rows_snapshot().into_iter().find(|row| {
            row.get("kind").and_then(Value::as_str) == Some("timelineMarker")
                && row.get("entityId").and_then(Value::as_str) == Some(entity_id.as_str())
        });
        if let Some(mut row) = existing {
            let row_id = row.get("rowId").and_then(Value::as_u64).unwrap_or(0);
            if let Some(object) = row.as_object_mut() {
                object.insert("marker".to_string(), marker);
            }
            self.upsert_row(row.clone());
            return (
                row_id,
                self.project_deltas(vec![rows::row_upserted(row)], false),
            );
        }
        let turn_id = turn_id_hint
            .map(str::to_string)
            .or_else(|| self.latest_turn_id())
            .unwrap_or_else(|| format!("goal-{target_id}"));
        let base = self.row_base(&turn_id, &entity_id);
        let mut row = rows::row_base(&base);
        if let Some(object) = row.as_object_mut() {
            object.insert("kind".to_string(), json!("timelineMarker"));
            // è½®å°¾è¾¹ç•Œï¼šUI æŠŠå®ƒç•™åœ¨è½®ç»“å°¾ï¼Œä¸æŠ˜è¿› turn åˆ†ç»„ã€‚
            object.insert("lane".to_string(), json!("turnTailBoundary"));
            object.insert("marker".to_string(), marker);
        }
        let row_id = base.row_id;
        self.append_row(row.clone());
        (
            row_id,
            self.project_deltas(vec![rows::row_appended(row)], false),
        )
    }

    pub fn hooks(&self) -> &Arc<WorkspaceHookAdmission> {
        &self.hooks
    }

    /// å½“å‰è¯„å®¡äº¤äº’æŠ•å½±ï¼ˆpending æ—¶å˜åœ¨ï¼‰ã€‚
    pub fn hook_review_interaction(&self) -> Option<Value> {
        self.hook_review_payload
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or(None)
    }

    /// æ‰“å¼€/åˆ·æ–°è¯„å®¡ flowï¼šæœ‰å¾…å®¡é¡¹ä¸”æ²¡æœ‰å¯å¤ç”¨çš„ pending flow æ—¶ï¼Œç”¨å‰è¿›çš„
    /// generation å¼€ä¸€æ¡æ–°çš„ï¼›æ— å¾…å®¡é¡¹æ—¶æ¸…ç©ºäº¤äº’ã€‚è¿”å›žæ˜¯å¦æ–°å»ºäº† flowã€‚
    pub fn ensure_hook_review(&self, now_ms: i64) -> bool {
        self.refresh_hook_review(now_ms, false)
    }

    /// `force_supersede`ï¼šæ¡ç›®çŠ¶æ€å˜äº†ä½† bundle æ²¡å˜ï¼ˆæ’¤é”€/éƒ¨åˆ†æŽˆæƒï¼‰æ—¶ä¹Ÿå¿…é¡»æ¢ä¸€ä»£ï¼Œ
    /// å¦åˆ™æ—§äº¤äº’ä¸Šçš„åº”ç”è¿˜èƒ½ç»§ç»æŽˆæƒåˆšè¢«æ’¤é”€çš„å£°æ˜Žã€‚
    pub fn refresh_hook_review(&self, now_ms: i64, force_supersede: bool) -> bool {
        let admission = &self.hooks;
        let pending = admission
            .evaluation()
            .map(|evaluation| evaluation.pending_count())
            .unwrap_or(0);
        if pending == 0 {
            let _ = admission.close_review_if_pending();
            if let Ok(mut guard) = self.hook_review_payload.lock() {
                *guard = None;
            }
            return false;
        }
        let stale = admission.flow_bundle_stale();
        let pending_flow = admission.flow_is_pending();
        if pending_flow && !stale && !force_supersede {
            // å¤ç”¨ï¼špayload è¿˜åœ¨å°±ä¸åŠ¨ï¼›ä¸¢äº†ï¼ˆç†è®ºä¸Šä¸ä¼šï¼‰å°±æŒ‰åŒä¸€ä»£é‡å»ºã€‚
            if self.hook_review_interaction().is_some() {
                return false;
            }
        }
        let generation = self
            .hook_review_generation
            .fetch_add(1, Ordering::SeqCst)
            .saturating_add(1);
        let review_flow_id = format!("hook-review-{}", self.id);
        let interaction_id = format!("workspace-hook-interaction:{}:{generation}", self.id);
        let result = if pending_flow {
            let Some(target) = self.hook_review_target() else {
                return false;
            };
            admission.supersede_review(
                &target,
                &self.id,
                &review_flow_id,
                generation,
                &interaction_id,
                now_ms,
            )
        } else {
            admission
                .request_review(
                    &self.id,
                    &review_flow_id,
                    generation,
                    &interaction_id,
                    now_ms,
                )
                .map(|outcome| outcome.payload.unwrap_or(Value::Null))
        };
        match result {
            Ok(payload) if !payload.is_null() => {
                if let Ok(mut guard) = self.hook_review_payload.lock() {
                    *guard = Some(payload);
                }
                true
            }
            Ok(_) => false,
            Err(error) => {
                eprintln!(
                    "[zcode-host] workspace hook review could not start: {} ({error:?})",
                    error.reason_code()
                );
                false
            }
        }
    }

    fn hook_review_target(&self) -> Option<ReviewTarget> {
        let payload = self.hook_review_interaction()?;
        crate::workspace_hooks::review_target_from_payload(&payload)
    }

    /// è¯„å®¡ flow æ”¶å£åŽåŒæ¥æŠ•å½±ï¼šflow ä¸å† pending æ—¶ç§»é™¤äº¤äº’ã€‚
    pub fn sync_hook_review(&self) {
        if !self.hooks.flow_is_pending() {
            if let Ok(mut guard) = self.hook_review_payload.lock() {
                *guard = None;
            }
        }
    }

    /// `workspaceHookAdmission` + `pendingInteractions` çš„æƒå¨æŠ•å½±ï¼ˆrevision åŒå¸§å‰ç§»ï¼‰ã€‚
    pub fn project_hook_state_update(&self) -> Vec<String> {
        self.bump_revision();
        let patch = json!({
            "revision": self.revision(),
            "workspaceHookAdmission": self
                .hooks
                .admission_state()
                .unwrap_or(Value::Null),
            "pendingInteractions": self.interactions_projection(),
        });
        self.project_deltas(vec![rows::state_updated(patch)], false)
    }

    /// è¯„å®¡ deadline åˆ°ç‚¹ï¼šæ”¶å£ flowï¼ˆä¸æŽˆæƒï¼‰ï¼Œè¿”å›žéœ€è¦å¹¿æ’çš„å¸§ã€‚
    pub fn expire_hook_review(&self, now_ms: i64) -> Vec<String> {
        if !self.hooks.flow_is_pending() {
            return Vec::new();
        }
        if self.hooks.expire(now_ms).is_none() {
            return Vec::new();
        }
        self.sync_hook_review();
        self.project_hook_state_update()
    }

    /// è¿è¡Œä¸€ç»„ workspace hookï¼ˆPreToolUse/PostToolUse/UserPromptSubmit...ï¼‰ï¼Œ
    /// å¹¶æŠŠè°ƒç”¨äº‹å®žæŠ•å½±æˆä¸€æ¡ `hookInvocation` è¡Œã€‚
    ///
    /// æ²¡æœ‰å¿«ç…§/æ²¡æœ‰åŒ¹é…å£°æ˜Žæ—¶**ä¸å‘è¡Œ**ï¼šç©ºçš„ hookInvocation è¡Œåªä¼šæ±¡æŸ“æ—¶é—´çº¿ã€‚
    pub fn run_hook_event(
        &self,
        event: crate::workspace_hooks::HookEventName,
        match_value: Option<&str>,
        input: crate::workspace_hooks::runtime::HookInput,
        turn_id: &str,
        lane: &str,
        anchor_tool_call_id: Option<&str>,
    ) -> crate::workspace_hooks::runtime::HookEventOutcome {
        let Some(snapshot) = self.hooks.snapshot() else {
            return Default::default();
        };
        let Some(evaluation) = self.hooks.evaluation() else {
            return Default::default();
        };
        let started_at = now_ms();
        let cancel: Arc<dyn Fn() -> bool + Send + Sync> = {
            let cancel = Arc::clone(&self.cancel);
            Arc::new(move || cancel.load(Ordering::SeqCst))
        };
        let outcome = crate::workspace_hooks::runtime::run_event(
            event,
            match_value,
            &input,
            &evaluation,
            &snapshot,
            &self.workspace_root,
            cancel,
        );
        if outcome.invocations.is_empty() {
            return outcome;
        }
        let ended_at = now_ms();
        let executions: Vec<Value> = outcome
            .invocations
            .iter()
            .enumerate()
            .map(|(index, invocation)| {
                let did_execute = !matches!(
                    invocation.status,
                    crate::workspace_hooks::runtime::InvocationStatus::Skipped { .. }
                );
                let (state, outcome_label) = match &invocation.status {
                    crate::workspace_hooks::runtime::InvocationStatus::Ran => {
                        ("completed", Some("success"))
                    }
                    crate::workspace_hooks::runtime::InvocationStatus::Blocked => {
                        ("completed", Some("blocked"))
                    }
                    crate::workspace_hooks::runtime::InvocationStatus::Background => {
                        ("completed", None)
                    }
                    crate::workspace_hooks::runtime::InvocationStatus::Skipped { .. } => {
                        ("completed", None)
                    }
                    crate::workspace_hooks::runtime::InvocationStatus::Error => (
                        "failed",
                        Some(
                            if invocation.reason_code.as_deref() == Some("workspace_hook_timeout") {
                                "timed_out"
                            } else {
                                "failed"
                            },
                        ),
                    ),
                };
                let mut execution = json!({
                    "hookRunId": invocation.review_item_id,
                    "hookIndex": index,
                    "didExecute": did_execute,
                    "state": state,
                    "startedAt": started_at,
                    "endedAt": ended_at,
                    "durationMs": invocation.duration_ms,
                    "displayName": invocation.command_display,
                    "sourceKind": "project",
                });
                if let Some(label) = outcome_label {
                    execution["outcome"] = json!(label);
                }
                if let Some(code) = &invocation.reason_code {
                    execution["blockReason"] = json!(code);
                }
                if let Some(tool_name) = &input.tool_name {
                    execution["toolName"] = json!(tool_name);
                }
                execution
            })
            .collect();
        let failed = outcome.invocations.iter().any(|invocation| {
            matches!(
                invocation.status,
                crate::workspace_hooks::runtime::InvocationStatus::Error
            )
        });
        let base = self.row_base(
            turn_id,
            &format!("hook:{turn_id}:{event:?}:{}", self.next_op_seq()),
        );
        let row = rows::hook_invocation_row(
            &base,
            rows::HookInvocationFields {
                hook_invocation_id: base.entity_id.as_str(),
                event: event.as_str(),
                state: if failed { "failed" } else { "completed" },
                started_at,
                ended_at,
                lane,
                anchor_tool_call_id,
                executions,
            },
        );
        self.append_row(row.clone());
        self.project_deltas(vec![rows::row_appended(row)], false);
        outcome
    }

    /// async ä¾§çš„ hook å…¥å£ï¼šhook æ˜¯åŒæ¥å¤–éƒ¨è¿›ç¨‹ï¼ˆæœ€é•¿ 60sï¼‰ï¼Œå¿…é¡»æ”¾è¿›é˜»å¡žæ± ï¼Œ
    /// å¦åˆ™ä¼šå ä½ tokio workerï¼Œåˆ«çš„ä¼šè¯çš„å¸§/å‘½ä»¤ä¸€èµ·å¡ä½ã€‚
    pub async fn run_hook_event_blocking(
        self: &Arc<Self>,
        event: crate::workspace_hooks::HookEventName,
        match_value: Option<String>,
        input: crate::workspace_hooks::runtime::HookInput,
        turn_id: String,
        lane: &'static str,
        anchor_tool_call_id: Option<String>,
    ) -> crate::workspace_hooks::runtime::HookEventOutcome {
        let session = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            session.run_hook_event(
                event,
                match_value.as_deref(),
                input,
                &turn_id,
                lane,
                anchor_tool_call_id.as_deref(),
            )
        })
        .await
        .unwrap_or_default()
    }

    /// æœ€åŽä¸€æ¡ assistantText è¡Œçš„æ£æ–‡ï¼ˆStop hook çš„ `last_assistant_message`ï¼‰ã€‚
    pub fn last_assistant_text(&self) -> Option<String> {
        self.rows_snapshot()
            .into_iter()
            .rev()
            .find(|row| row.get("kind").and_then(Value::as_str) == Some("assistantText"))
            .and_then(|row| row.get("text").and_then(Value::as_str).map(str::to_string))
    }

    /// SessionStart hookï¼šä¼šè¯æ‰“å¼€/æ¢å¤æ—¶è¿è¡Œä¸€æ¬¡ï¼ŒadditionalContext ç•™ç»™ç¬¬ä¸€æ¡ç”¨æˆ·æ¶ˆæ¯ã€‚
    pub fn run_session_start_hooks(&self, source: &str) {
        let input = crate::workspace_hooks::runtime::HookInput {
            session_id: self.id.clone(),
            cwd: self.workspace_root.to_string_lossy().to_string(),
            mode: self.collaboration_mode(),
            source: Some(source.to_string()),
            ..Default::default()
        };
        let outcome = self.run_hook_event(
            crate::workspace_hooks::HookEventName::SessionStart,
            None,
            input,
            "session-start",
            "assistantWork",
            None,
        );
        if outcome.result.additional_contexts.is_empty() {
            return;
        }
        self.set_session_start_context(Some(outcome.result.additional_contexts.join("\n\n")));
    }

    /// SessionStart hooks çš„ additionalContextï¼šå–èµ°ï¼ˆåªæ³¨å…¥ä¸€æ¬¡ï¼‰ã€‚
    pub fn take_session_start_context(&self) -> Option<String> {
        self.hook_session_context
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
    }

    pub fn set_session_start_context(&self, context: Option<String>) {
        if let Ok(mut guard) = self.hook_session_context.lock() {
            *guard = context;
        }
    }

    /// æœ€è¿‘ä¸€è½®çš„ turnIdï¼ˆgoalVerify marker çš„å½’å±žè½®ï¼‰ã€‚
    pub fn latest_turn_id(&self) -> Option<String> {
        self.turn_history_starts
            .lock()
            .ok()
            .and_then(|guard| guard.last().map(|(turn_id, _)| turn_id.clone()))
    }

    /// `computeInputRouting` çš„å½“å‰å€¼ï¼ˆæ‰€æœ‰æŠ•å½±ç‚¹å…±ç”¨åŒä¸€ä»½å…¥å‚ï¼‰ã€‚
    pub fn input_routing_value(&self) -> Value {
        snapshot::input_routing(
            &self.phase(),
            &self.followup_mode(),
            self.queue_len(),
            self.queue_auto_drain(),
            self.goal_verifying(),
        )
    }

    /// ä¼šè¯çº§é˜Ÿåˆ—è‡ªåŠ¨ drain æŽˆæƒä½ï¼ˆTS `setQueueAutoDrain`ï¼‰ã€‚AtomicBool æ— é”ï¼Œ
    /// å¤±è´¥ä¸å¯èƒ½â€”â€”store ç›´æŽ¥å†™å…¥å³å¯ã€‚
    pub fn set_queue_auto_drain(&self, value: bool) {
        self.queue_auto_drain_bit.store(value, Ordering::SeqCst);
    }

    pub fn queue_auto_drain(&self) -> bool {
        self.queue_auto_drain_bit.load(Ordering::SeqCst)
    }

    pub fn set_followup_mode(&self, value: &str) {
        if let Ok(mut guard) = self.followup_mode.lock() {
            *guard = value.to_string();
        }
    }

    pub fn followup_mode(&self) -> String {
        self.followup_mode
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "queue".to_string())
    }

    pub fn set_model_config(&self, provider: &str, model: &str, thought: &str) {
        if let Ok(mut g) = self.provider.lock() {
            *g = provider.to_string();
        }
        if let Ok(mut g) = self.model.lock() {
            *g = model.to_string();
        }
        if let Ok(mut g) = self.thought.lock() {
            *g = thought.to_string();
        }
    }
    pub fn provider(&self) -> String {
        self.provider.lock().map(|g| g.clone()).unwrap_or_default()
    }
    pub fn model(&self) -> String {
        self.model.lock().map(|g| g.clone()).unwrap_or_default()
    }
    pub fn thought(&self) -> String {
        self.thought.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn set_collaboration_mode(&self, mode: &str) {
        if let Ok(mut g) = self.collaboration_mode.lock() {
            *g = mode.to_string();
        }
    }
    pub fn collaboration_mode(&self) -> String {
        self.collaboration_mode
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "build".to_string())
    }

    pub fn is_plan_mode(&self) -> bool {
        self.collaboration_mode() == "plan"
    }

    pub fn set_plan_previous_mode(&self, mode: &str) {
        if let Ok(mut guard) = self.plan_previous_mode.lock() {
            *guard = mode.to_string();
        }
    }

    pub fn plan_previous_mode(&self) -> Option<String> {
        self.plan_previous_mode
            .lock()
            .ok()
            .map(|guard| guard.clone())
            .filter(|mode| !mode.is_empty())
    }

    /// TS writes `config.planTransition` only for a tool-driven transition.
    pub fn set_plan_transition(&self, tool_call_id: &str, enabled: bool) {
        if let Ok(mut guard) = self.plan_transition.lock() {
            *guard = Some(json!({
                "toolCallId": tool_call_id,
                "enabled": enabled,
            }));
        }
    }

    pub fn plan_transition(&self) -> Option<Value> {
        self.plan_transition
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    }

    /// `config` å…¨é‡æŠ•å½±ï¼ˆä¾› state.updated patch ç”¨ï¼›å—æ®µä¸Ž snapshot.config åŒå½¢ï¼‰ã€‚
    pub fn config_projection(&self) -> Value {
        let mode = self.collaboration_mode();
        let mut projection = json!({
            "provider": self.provider(),
            "model": self.model(),
            "thought": self.thought(),
            "thoughtLevels": [],
            "followupMode": self.followup_mode(),
            "mode": mode,
            "planEnabled": mode == "plan",
        });
        if let Some(transition) = self.plan_transition() {
            projection["planTransition"] = transition;
        }
        projection
    }

    /// setFollowupMode / switchModelConfig / switchCollaborationMode çš„ state.updated
    /// æŠ•å½±ï¼šconfig + availability + inputRouting + revisionï¼Œä¸Ž TS çš„
    /// onFollowupModeChanged/onSessionModeChanged å½¢çŠ¶ä¸€è‡´ã€‚
    pub fn project_config_update(&self) -> Vec<String> {
        let patch = json!({
            "config": self.config_projection(),
            "availability": snapshot::availability(self.goal_status().as_deref()),
            "inputRouting": self.input_routing_value(),
            "revision": self.revision(),
        });
        self.project_deltas(vec![rows::state_updated(patch)], false)
    }

    // â”€â”€ äº§å“è¾“å…¥é˜Ÿåˆ—ï¼ˆæŽ’é˜Ÿäº‹å®žç”± `queue` æ¨¡å—ç‹¬å ï¼‰â”€â”€

    pub fn queue_len(&self) -> usize {
        self.input_queue
            .lock()
            .map(|guard| guard.len())
            .unwrap_or(0)
    }

    pub fn queue_has_command(&self, command_id: &str) -> bool {
        self.input_queue
            .lock()
            .map(|guard| guard.contains_command(command_id))
            .unwrap_or(false)
    }

    pub fn enqueue_input(
        &self,
        envelope: nc_code_core::protocol::CommandEnvelope,
        text: String,
        client_id: String,
        admitted_at: i64,
        tool_disallowlist: Option<Vec<String>>,
    ) {
        if let Ok(mut guard) = self.input_queue.lock() {
            guard.enqueue(envelope, text, client_id, admitted_at, tool_disallowlist);
        }
    }

    pub fn queue_edit(
        &self,
        item_id: &str,
        new_text: &str,
    ) -> Result<(), crate::queue::QueueError> {
        match self.input_queue.lock() {
            Ok(mut guard) => guard.edit(item_id, new_text),
            Err(poisoned) => poisoned.into_inner().edit(item_id, new_text),
        }
    }

    pub fn queue_reorder(&self, item_id: &str, before_item_id: Option<&str>) -> bool {
        match self.input_queue.lock() {
            Ok(mut guard) => guard.reorder(item_id, before_item_id),
            Err(poisoned) => poisoned.into_inner().reorder(item_id, before_item_id),
        }
    }

    pub fn queue_remove(&self, item_id: &str) -> Option<crate::queue::QueueItem> {
        match self.input_queue.lock() {
            Ok(mut guard) => guard.remove(item_id),
            Err(poisoned) => poisoned.into_inner().remove(item_id),
        }
    }

    pub fn pop_queue_front(&self) -> Option<crate::queue::QueueItem> {
        match self.input_queue.lock() {
            Ok(mut guard) => guard.pop_front(),
            Err(poisoned) => poisoned.into_inner().pop_front(),
        }
    }

    pub fn queue_item(&self, item_id: &str) -> Option<crate::queue::QueueItem> {
        self.input_queue
            .lock()
            .ok()
            .and_then(|guard| guard.get(item_id).cloned())
    }

    pub fn set_queue_pause_reason(&self, reason: Option<&str>) {
        if let Ok(mut guard) = self.queue_pause_reason.lock() {
            *guard = reason.map(str::to_string);
        }
    }

    /// åŒæ¥å‘½ä»¤ç”¨ï¼šforced + deferredï¼ˆè¿”å›žå¸§ç”±è°ƒç”¨æ–¹æŽ’åœ¨ response ä¹‹åŽå‘é€ï¼‰ã€‚
    pub fn project_queue_update_deferred(&self) -> Vec<String> {
        let patch = json!({
            "queue": self.queue_state(),
            "revision": self.revision(),
        });
        self.project_deltas_deferred(vec![rows::state_updated(patch)], true)
    }

    pub fn project_input_routing_update_deferred(&self) -> Vec<String> {
        let patch = json!({
            "inputRouting": self.input_routing_value(),
            "revision": self.revision(),
        });
        self.project_deltas_deferred(vec![rows::state_updated(patch)], true)
    }

    /// `queueStateSchema` æŠ•å½±ï¼ˆitems + autoDrain + pauseReason?ï¼‰ã€‚
    pub fn queue_state(&self) -> Value {
        let pause_reason = self
            .queue_pause_reason
            .lock()
            .ok()
            .and_then(|guard| guard.clone());
        match self.input_queue.lock() {
            Ok(guard) => guard.projection(self.queue_auto_drain(), pause_reason.as_deref()),
            Err(poisoned) => poisoned
                .into_inner()
                .projection(self.queue_auto_drain(), pause_reason.as_deref()),
        }
    }

    /// setAutoDrain / é˜Ÿåˆ—å˜æ›´çš„ state.updated æŠ•å½±ï¼šqueue å®¹å™¨æ•´ä½“æ›¿æ¢ã€‚
    pub fn project_queue_update(&self) -> Vec<String> {
        let patch = json!({
            "queue": self.queue_state(),
            "revision": self.revision(),
        });
        self.project_deltas(vec![rows::state_updated(patch)], false)
    }

    /// renameSession çš„ state.updated æŠ•å½±ï¼šmeta {title,titleSource} å…¨é‡æ›¿æ¢ã€‚
    /// æ—§å®žçŽ°åªè½ç›˜ meta.jsonï¼Œlive è®¢é˜…è€…çœ‹ä¸åˆ°æ ‡é¢˜å˜æ›´ã€‚
    pub fn project_meta_update(&self) -> Vec<String> {
        let (title, title_source) = self.title();
        let patch = json!({
            "meta": {"title": title, "titleSource": title_source},
            "revision": self.revision(),
        });
        self.project_deltas(vec![rows::state_updated(patch)], false)
    }

    /// é˜Ÿåˆ—é•¿åº¦/autoDrain å˜åŒ–æ—¶é‡ç®— inputRoutingï¼ˆA åŒºè·¯ç”±æŽˆæƒä½ï¼‰ã€‚
    pub fn project_input_routing_update(&self) -> Vec<String> {
        let patch = json!({
            "inputRouting": self.input_routing_value(),
            "revision": self.revision(),
        });
        self.project_deltas(vec![rows::state_updated(patch)], false)
    }

    /// stop çš„ state.updated æŠ•å½±ï¼šcontrol.stopState ä»Ž stoppable â†’ stoppingï¼Œ
    /// è®©è®¢é˜…è€…ç«‹åˆ»çœ‹åˆ°ã€Œåœæ¢å·²å—ç†ã€turn å°šæœªæ”¶å£ã€ã€‚
    pub fn project_control_update(&self) -> Vec<String> {
        let works = self.active_works();
        let patch = json!({
            "control": snapshot::control(
                &self.phase(),
                self.is_running(),
                self.cancel.load(Ordering::SeqCst),
                self.last_error().as_ref(),
                &works,
            ),
            "revision": self.revision(),
        });
        self.project_deltas(vec![rows::state_updated(patch)], false)
    }

    /// setAssistantFeedbackï¼šç›®æ ‡è¡Œå¿…é¡»æ˜¯ assistantTextã€‚`feedback=None` æ¸…é™¤åé¦ˆ
    /// ï¼ˆpayload çš„ nullï¼‰ã€‚è¿”å›žæŠ•å½±è¡Œï¼›è§£æžå¤±è´¥è¿”å›ž Errï¼ˆè°ƒç”¨æ–¹ fail-closed settleï¼‰ã€‚
    pub fn apply_assistant_feedback(
        &self,
        row_id: u64,
        feedback: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let mut row = self
            .rows_snapshot()
            .into_iter()
            .find(|row| row.get("rowId").and_then(Value::as_u64) == Some(row_id))
            .ok_or_else(|| {
                format!("setAssistantFeedback targetRowId {row_id} æ— æ³•è§£æžåˆ° transcript messageId")
            })?;
        if row.get("kind").and_then(Value::as_str) != Some("assistantText") {
            return Err(format!(
                "setAssistantFeedback targetRowId {row_id} æ— æ³•è§£æžåˆ° transcript messageId"
            ));
        }
        match feedback {
            Some(value) => {
                if let Some(obj) = row.as_object_mut() {
                    obj.insert("feedback".to_string(), json!(value));
                }
            }
            None => {
                if let Some(obj) = row.as_object_mut() {
                    obj.remove("feedback");
                }
            }
        }
        self.upsert_row(row.clone());
        Ok(self.project_deltas(vec![rows::row_upserted(row)], true))
    }

    /// True while a compaction owns this session (manual `/compact` returns
    /// `already_running` instead of starting a second one).
    pub fn is_compacting(&self) -> bool {
        self.compacting.load(Ordering::SeqCst)
    }

    pub fn set_compacting(&self, compacting: bool) {
        self.compacting.store(compacting, Ordering::SeqCst);
    }

    /// True while a foreground turn/command owns the session.
    pub fn has_execution_in_flight(&self) -> bool {
        self.active_command
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
            || matches!(self.phase().as_str(), "running" | "streaming")
            // The admission ack is returned before the spawned turn task starts; an
            // admitted-but-not-yet-started command still owns the session gate.
            || self.inbox_pending_commands() > 0
    }

    /// `readSessionDebug`: the current process's model-attempt ledger.
    pub fn debug_snapshot(&self) -> Value {
        match self.debug_ledger.lock() {
            Ok(ledger) => ledger.snapshot(&self.id),
            Err(poisoned) => poisoned.into_inner().snapshot(&self.id),
        }
    }

    /// The session's `workflowRuns` projection (None until the first event or a cold rebuild).
    pub fn workflow_runs_state(&self) -> Option<Value> {
        self.workflow_runs
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    }

    pub fn set_workflow_runs(&self, state: Option<Value>) {
        if let Ok(mut guard) = self.workflow_runs.lock() {
            *guard = state;
        }
    }

    /// Fold one workflow progress event into the session projection.
    pub fn apply_workflow_event(&self, event: &Value) -> Option<Value> {
        let next = {
            let current = self.workflow_runs_state();
            crate::workflow_projection::reduce_workflow_runs(current.as_ref(), event)?
        };
        self.set_workflow_runs(Some(next.clone()));
        Some(next)
    }

    /// Durable usage-fact sink (the `v4/usage/stats` write path). The store is the
    /// same append-only transcript the session itself uses, so a usage fact lands in
    /// the session's own file and is replayed on resume.
    pub fn append_usage_fact(&self, fact: &Value) -> Result<(), crate::store::StoreError> {
        self.store.append_usage_fact(&self.id, fact)
    }

    /// Turn boundary for the per-turn usage fact: reset the incremental counters.
    /// Session-lifetime counters stay untouched (they own `v4/conversation/usage`).
    pub fn begin_turn_usage(&self) {
        self.turn_model_request_count.store(0, Ordering::SeqCst);
        self.turn_model_error_count.store(0, Ordering::SeqCst);
        if let Ok(mut guard) = self.turn_usage_start.lock() {
            *guard = self.usage();
        }
    }

    /// This turn's usage: cumulative at `begin_turn_usage` subtracted from the
    /// current cumulative (saturating; a reset never goes negative).
    pub fn turn_usage_delta(&self) -> Value {
        let start = self
            .turn_usage_start
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or(Value::Null);
        let current = self.usage();
        let start_cumulative = start
            .get("cumulative")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let current_cumulative = current
            .get("cumulative")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let mut delta = json!({});
        for key in [
            "inputTokens",
            "outputTokens",
            "reasoningTokens",
            "cacheReadTokens",
            "cacheWriteTokens",
        ] {
            let before = start_cumulative
                .get(key)
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let after = current_cumulative
                .get(key)
                .and_then(Value::as_u64)
                .unwrap_or(0);
            delta[key] = json!(after.saturating_sub(before));
        }
        delta
    }

    pub fn turn_model_request_count(&self) -> u64 {
        self.turn_model_request_count.load(Ordering::SeqCst)
    }

    pub fn turn_model_error_count(&self) -> u64 {
        self.turn_model_error_count.load(Ordering::SeqCst)
    }

    pub fn usage(&self) -> Value {
        self.usage
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    /// ç´¯åŠ ä¸€è½®æ¨¡åž‹è°ƒç”¨çš„ token ç”¨é‡åˆ°ä¼šè¯ç´¯è®¡å€¼ï¼ˆå¤šè½® tool loop / å¤š turn ç´¯åŠ ï¼‰ã€‚
    /// æ—§å®žçŽ°æ¯è½®**è¦†ç›–** cumulativeï¼Œå¯¼è‡´æœ€ç»ˆå€¼åªå‰©æœ€åŽä¸€è½®ã€‚
    pub fn accumulate_usage(&self, round: &Value) {
        if let Ok(mut guard) = self.usage.lock() {
            let previous = guard
                .get("cumulative")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let mut merged = json!({
                "inputTokens": 0,
                "outputTokens": 0,
                "reasoningTokens": 0,
                "cacheReadTokens": 0,
                "cacheWriteTokens": 0,
            });
            for key in [
                "inputTokens",
                "outputTokens",
                "reasoningTokens",
                "cacheReadTokens",
                "cacheWriteTokens",
            ] {
                let prev = previous.get(key).and_then(Value::as_u64).unwrap_or(0);
                let add = round.get(key).and_then(Value::as_u64).unwrap_or(0);
                merged[key] = json!(prev + add);
            }
            *guard = json!({"contextWindow": Value::Null, "cumulative": merged});
        }
    }

    /// ä¸€æ¬¡æ¨¡åž‹ HTTP è¯·æ±‚ï¼ˆexecutor å†…éƒ¨ attempt é‡è¯•ç®—åŒä¸€æ¬¡ï¼Œä¸Ž TS çš„
    /// `modelRequestCount` è¯ä¹‰ä¸€è‡´ï¼šæŒ‰ request è€Œä¸æ˜¯æŒ‰ attempt è®¡ï¼‰ã€‚
    pub fn record_model_request(&self) {
        self.model_request_count.fetch_add(1, Ordering::SeqCst);
        self.turn_model_request_count.fetch_add(1, Ordering::SeqCst);
    }

    pub fn record_model_error(&self) {
        self.model_error_count.fetch_add(1, Ordering::SeqCst);
        self.turn_model_error_count.fetch_add(1, Ordering::SeqCst);
    }

    /// `v4/conversation/usage` çš„ç»“æžœï¼ˆ`v4ConversationUsageResultSchema`ï¼‰ã€‚
    pub fn usage_report(&self) -> Value {
        let cumulative = self
            .usage()
            .get("cumulative")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let field = |name: &str| cumulative.get(name).and_then(Value::as_u64).unwrap_or(0);
        let input = field("inputTokens");
        let output = field("outputTokens");
        json!({
            "sessionId": self.id,
            "totalTokens": input.saturating_add(output),
            "inputTokens": input,
            "outputTokens": output,
            "reasoningTokens": field("reasoningTokens"),
            "cacheCreationTokens": field("cacheWriteTokens"),
            "cacheReadTokens": field("cacheReadTokens"),
            "modelRequestCount": self.model_request_count.load(Ordering::SeqCst),
            "modelErrorCount": self.model_error_count.load(Ordering::SeqCst),
            // æœ¬ host ä¸æŒ‰ querySource è®°åŸºçº¿ï¼›ç©ºå¯¹è±¡æ˜¯"æ²¡æœ‰åŸºçº¿"ï¼Œä¸æ˜¯ä¸¢å¤±æ•°æ®ã€‚
            "inputBaselineBySource": {},
        })
    }

    pub fn last_error(&self) -> Option<Value> {
        self.last_error.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn set_last_error(&self, error: Option<Value>) {
        if let Ok(mut guard) = self.last_error.lock() {
            *guard = error;
        }
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn take_cancel(&self) -> bool {
        self.cancel.swap(false, Ordering::SeqCst)
    }

    /// host outbox çš„å†™ç«¯ï¼ˆè¿›ç¨‹å†…å”¯ä¸€ï¼Œæ³¨å†Œä¼šè¯æ—¶æ³¨å…¥ä¸€æ¬¡ï¼‰ã€‚
    pub fn set_frame_sink(&self, sink: tokio::sync::mpsc::UnboundedSender<String>) {
        if let Ok(mut guard) = self.frame_sink.lock() {
            *guard = Some(sink);
        }
    }

    /// turn æœŸé—´å¼€å¯ eager å¸§æŠ•é€’ï¼ˆsettle æ—¶å…³é—ï¼‰ã€‚
    /// Headless already owns a single stdout consumer and receives the turn's
    /// returned lines from `run_turn_command`. Eager delivery into the same
    /// outbox would emit those frames twice, so headless keeps eager off.
    pub fn set_eager_frames(&self, eager: bool) {
        let effective = eager && !self.headless.load(Ordering::SeqCst);
        self.eager_frames.store(effective, Ordering::SeqCst);
    }

    pub(crate) fn interactions_lock(
        &self,
    ) -> std::sync::LockResult<std::sync::MutexGuard<'_, crate::interaction::InteractionRegistry>>
    {
        self.interactions.lock()
    }

    pub(crate) fn register_waiter(
        &self,
        interaction_id: &str,
        sender: tokio::sync::oneshot::Sender<Value>,
    ) {
        if let Ok(mut guard) = self.interaction_waiters.lock() {
            guard.insert(interaction_id.to_string(), sender);
        }
    }

    pub(crate) fn take_waiter(
        &self,
        interaction_id: &str,
    ) -> Option<tokio::sync::oneshot::Sender<Value>> {
        self.interaction_waiters
            .lock()
            .ok()
            .and_then(|mut guard| guard.remove(interaction_id))
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub(crate) fn full_access_flag(&self) -> bool {
        self.full_access_granted.load(Ordering::SeqCst)
    }

    /// 授权落盘（specs/permission-mode-gate.md 规则 4）：load-mutate-write 只翻转
    /// 授权位，其余字段以磁盘事实为准。修复前授权只存内存，重启/冷恢复即丢失。
    pub(crate) fn persist_full_access_grant(&self) {
        let Ok(mut meta) = self.store.load_meta(&self.id) else {
            return;
        };
        meta.full_access_granted = true;
        let _ = self.store.write_meta(&meta);
    }

    pub(crate) fn set_full_access_flag(&self, value: bool) {
        self.full_access_granted.store(value, Ordering::SeqCst);
    }

    pub fn has_subscribers(&self) -> bool {
        if self.headless.load(Ordering::SeqCst) {
            return false;
        }
        self.subscribers
            .lock()
            .map(|guard| !guard.is_empty())
            .unwrap_or(false)
    }

    /// Headless CLI mode: keep the internal frame subscriber but never wait for a
    /// human interaction (permission/plan gates fail closed).
    pub fn set_headless(&self, headless: bool) {
        self.headless.store(headless, Ordering::SeqCst);
    }

    /// æŠŠå·²ç»ç¼–ç å¥½çš„å¸§è¡Œå†™å…¥ä¼šè¯å”¯ä¸€ FIFOï¼ˆå·¥å…·ä»»åŠ¡ç‰éž turn ä¸»è·¯å¾„ä½¿ç”¨ï¼‰ã€‚
    pub fn emit_frames(&self, lines: Vec<String>) {
        for line in lines {
            self.enqueue_line(line);
        }
    }

    pub fn has_frame_sink(&self) -> bool {
        self.frame_sink
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
    }

    /// æŠŠåè®®è¡Œå†™å…¥ä¼šè¯å”¯ä¸€ FIFOï¼ˆå“åº”ä¸Žå¸§å…±åºï¼‰ã€‚è¿”å›žæ˜¯å¦æŠ•é€’æˆåŠŸã€‚
    pub fn enqueue_line(&self, line: String) -> bool {
        let sink = self.frame_sink.lock().ok().and_then(|guard| guard.clone());
        match sink {
            Some(sink) => sink.send(line).is_ok(),
            None => false,
        }
    }

    /// è‹¥å¤„äºŽ eager æ¨¡å¼ä¸”æœ‰ outboxï¼Œç«‹å³æŠ•é€’å¹¶è¿”å›ž trueï¼ˆè°ƒç”¨æ–¹ä¸å†é‡å¤è¿”å›žè¯¥è¡Œï¼‰ã€‚
    /// æŠ•é€’å‘ç”Ÿåœ¨æŒæœ‰ subscribers é”çš„è·¯å¾„å†…ï¼Œå› æ¤ä¸Ž ticker çš„å¸§åºä¸€è‡´ã€‚
    fn deliver_eager(&self, line: &str) -> bool {
        if !self.eager_frames.load(Ordering::SeqCst) {
            return false;
        }
        let sink = self.frame_sink.lock().ok().and_then(|guard| guard.clone());
        match sink {
            Some(sink) => sink.send(line.to_string()).is_ok(),
            None => false,
        }
    }

    /// æ ‡è®°/æ¸…é™¤å½“å‰å‰å°æ‰§è¡Œçš„ sourceCommandIdã€‚
    pub fn set_active_command(&self, command_id: Option<String>) {
        if let Ok(mut guard) = self.active_command.lock() {
            *guard = command_id;
        }
    }

    pub fn active_command(&self) -> Option<String> {
        self.active_command
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or(None)
    }

    fn allocate_row_id(&self) -> u64 {
        self.next_row_id.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn next_op_seq(&self) -> u64 {
        self.op_seq.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn op_seq(&self) -> u64 {
        self.op_seq.load(Ordering::SeqCst)
    }

    fn row_base(&self, turn_id: &str, entity_id: &str) -> RowBase {
        let row_id = self.allocate_row_id();
        let created_at = now_ms();
        RowBase {
            row_id,
            turn_id: turn_id.to_string(),
            entity_id: entity_id.to_string(),
            created_at,
            created_at_seq: self.next_op_seq(),
        }
    }

    /// è¿½åŠ ä¸€è¡Œå¹¶è¿”å›žå…¶ rowIdï¼›è½ç›˜ä¼˜å…ˆäºŽæŠ•å½±ã€‚
    pub fn append_row(&self, row: Value) -> u64 {
        let row_id = row.get("rowId").and_then(Value::as_u64).unwrap_or(0);
        // è½ç›˜ä¼˜å…ˆäºŽæŠ•å½±ï¼šå†…å˜æ˜¯ç£ç›˜çš„æŠ•å½±ï¼Œç£ç›˜å†™å¤±è´¥æ—¶**ä¸**æ›´æ–°å†…å˜ï¼Œ
        // å¦åˆ™é‡å¯åŽå†…å˜é‡Œå¤šå‡ºä¸€è¡Œã€ç£ç›˜é‡Œæ²¡æœ‰ï¼Œ projection ä¸Ž durable äº‹å®žåˆ†å‰ã€‚
        if let Err(error) = self.store.append_row(&self.id, &row) {
            // ç£ç›˜å†™å¤±è´¥æ—¶å†…å˜æŠ•å½±è·³è¿‡ï¼ˆfail-closedï¼‰ï¼Œè¯¥è¡Œä¸ä¼šå‡ºçŽ°åœ¨ UIï¼Œå¯è§‚æµ‹æ€§
            // é è¿™é‡Œçš„ error çº§æ—¥å¿—å¸¦ session/rowId ä¸Šä¸‹æ–‡ï¼Œè€Œä¸æ˜¯é å¹»å½±è¡Œæç¤ºç”¨æˆ·ã€‚
            ServiceLogger::new("zcode-host").error(
                None,
                format!(
                    "append_row failed session={} rowId={row_id}: {error}",
                    self.id
                ),
            );
            return row_id;
        }
        if let Ok(mut guard) = self.rows.lock() {
            guard.push(row);
        }
        row_id
    }

    /// å°±åœ°æ›´æ–°ä¸€è¡Œï¼ˆç»“æž„å˜åŒ–ï¼Œæ•´è¡Œæ›¿æ¢ï¼‰ï¼›transcript è®° Upsertï¼Œé‡æ”¾ä¸é‡å¤ã€‚
    pub fn upsert_row(&self, row: Value) -> u64 {
        let row_id = row.get("rowId").and_then(Value::as_u64).unwrap_or(0);
        if let Err(error) = self.store.append_upsert(&self.id, &row) {
            // åŒ append_rowï¼šç£ç›˜å¤±è´¥è·³è¿‡å†…å˜æŠ•å½±ï¼ˆfail-closedï¼‰ï¼Œerror çº§æ—¥å¿—å¸¦
            // session/rowId ä¸Šä¸‹æ–‡ä¾›è¿ç»´å®šä½ï¼Œé¿å…é™é»˜ä¸¢æ›´æ–°ã€‚
            ServiceLogger::new("zcode-host").error(
                None,
                format!(
                    "append_upsert failed session={} rowId={row_id}: {error}",
                    self.id
                ),
            );
            return row_id;
        }
        if let Ok(mut guard) = self.rows.lock() {
            if let Some(slot) = guard
                .iter_mut()
                .find(|candidate| candidate.get("rowId").and_then(Value::as_u64) == Some(row_id))
            {
                *slot = row;
            } else {
                guard.push(row);
            }
        }
        row_id
    }

    pub fn rows_snapshot(&self) -> Vec<Value> {
        self.rows
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    /// çª—å£æŠ•å½±ï¼šå°¾éƒ¨ 60 è¡Œï¼ˆ`PROTOCOL_V4_LIMITS.snapshotTailWindowRows` é•œåƒï¼‰ã€‚
    pub fn rows_window(&self) -> Vec<Value> {
        const TAIL_WINDOW_ROWS: usize = 60;
        let rows = self.rows_snapshot();
        if rows.len() > TAIL_WINDOW_ROWS {
            rows[rows.len() - TAIL_WINDOW_ROWS..].to_vec()
        } else {
            rows
        }
    }

    pub fn total_row_count(&self) -> usize {
        self.rows.lock().map(|guard| guard.len()).unwrap_or(0)
    }

    /// 冷恢复收口：把上次进程退出时悬挂的运行态行写成终态 `cancelled`。
    ///
    /// 原因（permission 冻结缺陷）：交互登记表只活在内存里，进程重启后为空，
    /// 但转录里的 toolCall 行仍停在 `pendingApproval`（带 approvalInteractionId）。
    /// 若把这样的行原样投影，UI 会一直显示"等待审批"，用户点确认只是对一个
    /// 已不存在的 interaction 做幂等空应答，永远收不了口。这里在 resume 时把
    /// running/pendingApproval 的 toolCall 与 streaming 的 assistant/reasoning
    /// 行统一收口为终态，确保快照不再携带死交互，也让客户端拿到权威终态。
    /// 用 `upsert_row` 走唯一写入口（transcript 记 Upsert，重放幂等）。
    pub fn settle_interrupted_rows_on_resume(&self) -> usize {
        let now = crate::store::now_ms();
        let stale: Vec<Value> = self
            .rows_snapshot()
            .into_iter()
            .filter(|row| {
                let kind = row.get("kind").and_then(Value::as_str).unwrap_or("");
                match kind {
                    "toolCall" => matches!(
                        row.get("status").and_then(Value::as_str),
                        Some("running") | Some("pendingApproval") | Some("inputStreaming")
                    ),
                    "assistantText" | "reasoning" => {
                        matches!(row.get("state").and_then(Value::as_str), Some("streaming"))
                    }
                    _ => false,
                }
            })
            .collect();
        let mut settled = 0usize;
        for mut row in stale {
            if let Some(object) = row.as_object_mut() {
                match object.get("kind").and_then(Value::as_str).unwrap_or("") {
                    "toolCall" => {
                        object.insert("status".to_string(), json!("cancelled"));
                        object.insert("endedAt".to_string(), json!(now));
                        // 终态行不得再携带审批外键（rows.ts: 终态行清掉它）。
                        object.remove("approvalInteractionId");
                        object.remove("outputPreview");
                    }
                    _ => {
                        object.insert("state".to_string(), json!("interrupted"));
                    }
                }
            }
            self.upsert_row(row);
            settled += 1;
        }
        settled
    }

    pub fn first_row_id(&self) -> Option<u64> {
        self.rows_snapshot()
            .first()
            .and_then(|row| row.get("rowId").and_then(Value::as_u64))
    }

    /// å·²è½å®š ack çš„åªè¯»å›žæºï¼ˆv4/commands/query ç”¨ï¼‰ã€‚
    ///
    /// è´¦æœ¬åœ¨ `inbox.host()` ä¸Šï¼Œè€Œ `SessionHost` æ˜¯**æ¯ session ä¸€ä»½**
    /// ï¼ˆå¸¦è‡ªå·±çš„ session_id ä¸Ž transcript_acksï¼‰ï¼Œæ‰€ä»¥è¿™é‡Œå¤©ç„¶æŒ‰ session éš”ç¦»ï¼Œ
    /// ä¸ä¼šæŠŠåˆ«çš„ session çš„ ack ç”ç»™è°ƒç”¨æ–¹ã€‚
    pub fn settled_ack(&self, command_id: &str) -> Option<Value> {
        self.inbox
            .host()
            .transcript_acks
            .lock()
            .ok()?
            .get(command_id)
            .cloned()
    }

    /// è½ç›˜å‘½ä»¤ ackï¼ˆå¹‚ç‰æŸ¥è¯¢é¢çš„äº‹å®žæ¥æºï¼‰ã€‚**è¿”å›ž Result**ï¼šè½ç›˜å¤±è´¥æ—¶è°ƒç”¨æ–¹å¿…é¡»èƒ½
    /// è§‚æµ‹åˆ°ï¼ˆå¦åˆ™ commands/query æ°¸è¿œè¯»ä¸åˆ°è¿™ä¸ª ackï¼Œå¹‚ç‰é‡æä¼šé‡æ–°æ‰§è¡Œâ€”â€”
    /// é™é»˜åžæŽ‰å°±æ˜¯é™é»˜é‡å¤æ‰§è¡Œï¼‰ã€‚å†…å˜è´¦æœ¬åªåœ¨è½ç›˜æˆåŠŸåŽæ›´æ–°ï¼Œä¿æŒã€Œå†…å˜æ˜¯ç£ç›˜æŠ•å½±ã€ã€‚
    pub fn persist_ack(
        &self,
        command_id: &str,
        ack: &Value,
    ) -> Result<(), crate::store::StoreError> {
        // å†…å˜è´¦æœ¬**æ€»æ˜¯**æ›´æ–°ï¼ˆcommands/query çš„è¯»æºåœ¨è¿›ç¨‹å†…ï¼Œå³ä½¿ç£ç›˜å†™å¤±è´¥æœ¬è½®ä¹Ÿ
        // å¿…é¡»èƒ½æŸ¥åˆ°ç»ˆæ€ï¼‰ï¼Œç£ç›˜å†™å¤±è´¥åªè®°æ—¥å¿—ã€ä¸é˜»æ–æŸ¥è¯¢é¢â€”â€”ä¸Ž history çš„ã€Œå†…å˜æ˜¯ç£ç›˜
        // æŠ•å½±ã€çºªå¾‹ä¸åŒï¼šack æ˜¯æŸ¥è¯¢é¢äº‹å®žï¼Œä¸æ˜¯æ¨¡åž‹ä¸Šä¸‹æ–‡ï¼Œä¸¢å¤±åªå½±å“é‡å¯åŽçš„å¯æŸ¥æ€§ã€‚
        let disk_result = self.store.append_ack(&self.id, command_id, ack);
        if let Ok(mut guard) = self.inbox.host().transcript_acks.lock() {
            guard.insert(command_id.to_string(), ack.clone());
        }
        disk_result
    }

    // â”€â”€ æ¨¡åž‹åŽ†å²ï¼ˆsession memory è§„åˆ™ 1 çš„å”¯ä¸€å†™å…¥å£ï¼‰â”€â”€

    /// åŽ†å²å¿«ç…§ï¼ˆä¾› turn ç»„è£…è¯·æ±‚ä½“ï¼‰ã€‚
    ///
    /// **é”ä¸æ¯’è¿”å›ž `Err`ï¼Œä¸æ˜¯ç©ºåŽ†å²**ï¼ˆreview round2 MINOR-Cï¼‰ã€‚åŽŸæ³¨é‡Šå†™çš„æ˜¯
    /// ã€Œfail-closedã€ï¼Œä½†è¿”å›ž `Vec::new()` æ°æ°æ˜¯ fail-**open**ï¼š`turn.rs` ä¼šæ‹¿è¿™ä¸ª
    /// ç©ºåŽ†å²ç»„è£…è¯·æ±‚ä½“ï¼Œæ¨¡åž‹åœ¨æ²¡æœ‰ä¸Šä¸‹æ–‡çš„æƒ…å†µä¸‹å›žç”â€”â€”æ£æ˜¯ MAJOR-1 é‚£ç±»ã€Œæ¨¡åž‹çœ‹åˆ°
    /// çš„ä¸Šä¸‹æ–‡ä¸Ž durable çŠ¶æ€ä¸ä¸€è‡´ã€ã€‚`Mutex` ä¸æ¯’æ„å‘³ç€æŒé”æœŸé—´å·²ç»å‘ç”Ÿè¿‡ panicï¼Œ
    /// è¯šå®žçš„å›žåº”æ˜¯è®©æœ¬è½®å¤±è´¥ï¼Œè€Œä¸æ˜¯ç¼–é€ ä¸€æ®µå¯¹è¯ã€‚ï¼ˆå¯¹ç…§ `project_deltas` ç”¨
    /// `poisoned.into_inner()`ï¼šé‚£æ˜¯æŠ•å½±è·¯å¾„ã€å¯å®¹å¿ï¼›è¿™é‡Œæ˜¯**è¾“å…¥**è·¯å¾„ï¼Œä¸å¯ã€‚ï¼‰
    pub fn history_snapshot(&self) -> Result<Vec<Message>, crate::store::StoreError> {
        self.history
            .lock()
            .map(|guard| guard.clone())
            .map_err(|_| crate::store::StoreError::HistoryPoisoned)
    }

    /// è¿½åŠ ä¸€æ¡åŽ†å²æ¶ˆæ¯ï¼š**å…ˆè½ç›˜å†è¿›å†…å˜**ï¼Œå¤±è´¥å¯è§‚æµ‹ã€‚
    ///
    /// é¡ºåºä¸Žè¡ŒæŠ•å½±ä¸€è‡´ï¼ˆå…ˆ durable åŽå¯è§ï¼‰ï¼Œç†ç”±æ˜¯é‡å¯åŽå›žæ”¾çš„æƒå¨æ¥æºæ˜¯ç£ç›˜ï¼š
    /// å†…å˜é‡Œå¤šä¸€æ¡è€Œç£ç›˜æ²¡æœ‰çš„æ¶ˆæ¯ï¼Œä¼šåœ¨é‡å¯åŽå‡ç©ºæ¶ˆå¤±ï¼Œç‰äºŽæŠŠã€Œæ¨¡åž‹ä»¥ä¸ºå‘ç”Ÿè¿‡
    /// çš„äº‹ã€å˜æˆä¸å¯å¤çŽ°ã€‚è½ç›˜å¤±è´¥æ—¶**ä¸**è¿›å†…å˜â€”â€”å†…å˜çŠ¶æ€å¿…é¡»å§‹ç»ˆæ˜¯ç£ç›˜çŠ¶æ€çš„
    /// æŠ•å½±ï¼Œå¦åˆ™ fail-closed æ–¹å‘å°±åäº†ã€‚
    ///
    /// **è¿”å›ž `Result` è€Œä¸æ˜¯ `()` æ˜¯åˆ»æ„çš„**ï¼ˆreview MAJOR-1ï¼‰ï¼šè°ƒç”¨æ–¹åœ¨è½ç›˜å¤±è´¥
    /// æ—¶å¿…é¡»èƒ½æ‹’ç»ç»§ç»ã€‚`turn.rs` è®°å½•æœ¬è½®ç”¨æˆ·è¾“å…¥åŽå°±ç”¨ `history_snapshot()`
    /// ç»„è£…è¯·æ±‚ä½“ï¼›è‹¥å†™å¤±è´¥è¢«é™é»˜åžæŽ‰ï¼Œæ¨¡åž‹ä¼šåŽ»å›žç”ä¸€ä¸ª**ä»Žæœªæ”¶åˆ°**çš„é—®é¢˜ï¼Œè€Œ turn
    /// ä»ä»¥ `completedSuccess` è½å®šï¼ŒUI ä¸Šè¿˜æ˜¾ç¤ºç€ç”¨æˆ·çš„é—®é¢˜ä¸Žä¸€ä¸ªå¯¹ä¸ä¸Šçš„å›žç”ã€‚
    /// è¿”å›žå€¼è®©ã€Œè¾“å…¥æ²¡è¢«è®°ä½ã€å˜æˆè°ƒç”¨æ–¹å¯æ–è¨€çš„ typed é”™è¯¯ã€‚
    pub fn append_history(&self, message: Message) -> Result<(), crate::store::StoreError> {
        self.store.append_history(&self.id, &message)?;
        // è½ç›˜æˆåŠŸåŽ**å¿…é¡»**è¿›å†…å˜ï¼›é”ä¸æ¯’æ„å‘³ç€æŒé”æœŸé—´å·²ç» panicï¼Œæœ¬è½®ä¸èƒ½å†ç»§ç»ï¼Œ
        // å¦åˆ™å†…å˜ä¸Žç£ç›˜æ°¸ä¹…åˆ†å‰ä¸”æ— ä¿¡å·ï¼ˆfail-openï¼‰ã€‚æŠŠä¸æ¯’å‡çº§æˆ HistoryPoisonedã€‚
        let mut guard = self
            .history
            .lock()
            .map_err(|_| crate::store::StoreError::HistoryPoisoned)?;
        guard.push(message);
        Ok(())
    }

    /// Persist the session's todo list to `sessions/<id>/todos.json` (TS
    /// `sessionStore.updateTodos`). The list is session-owned state; a restart
    /// must not silently clear it.
    pub fn persist_todos(&self) -> Result<(), String> {
        let path = self.store.session_dir(&self.id).join("todos.json");
        let items = self
            .todos
            .lock()
            .map_err(|_| "todo store lock poisoned".to_string())?
            .clone();
        let body = serde_json::to_string_pretty(&items)
            .map_err(|error| format!("serialize todos: {error}"))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("create session dir: {error}"))?;
        }
        std::fs::write(&path, body).map_err(|error| format!("write todos.json: {error}"))
    }

    /// åŽ‹ç¼©åŽç”¨æ–°åŽ†å²æ•´ä½“æ›¿æ¢ï¼ˆåŒæ ·å…ˆè½ç›˜å†æ”¹å†…å˜ï¼‰ï¼Œå¤±è´¥å¯è§‚æµ‹ã€‚
    ///
    /// æ˜¯å¦å€¼å¾—æ›¿æ¢ç”±è°ƒç”¨æ–¹åˆ¤æ–ï¼ˆmicrocompact çœ‹æ˜¯å¦æœ‰æ¶ˆæ¯è¢«ç˜¦èº«ï¼ŒLLM æ‘˜è¦çœ‹é•¿åº¦
    /// æ˜¯å¦çœŸçš„å˜çŸï¼‰ï¼›æœ¬æ–¹æ³•åªè´Ÿè´£ã€Œå…ˆè½ç›˜ã€åŽæ”¹å†…å˜ã€è¿™ä¸€ä¸ªä¸å˜é‡ï¼Œä¸æ›¿åŽ‹ç¼©å™¨
    /// åšå†³ç–â€”â€”ç–ç•¥å±žäºŽåŽ‹ç¼©å±‚ï¼ŒæŒä¹…åŒ–å±žäºŽ sessionï¼Œä¸¤è€…ä¸æ··ã€‚
    ///
    /// **ä¸Ž `append_history` åŒæ ·è¿”å›ž `Result`**ï¼ˆreview round2 NEW MAJOR-Aï¼‰ï¼šè¿™é‡Œ
    /// é™é»˜åžæŽ‰å†™å¤±è´¥æ¯” `append_history` æ›´ç³Ÿâ€”â€”åŽ‹ç¼©äº‹ä»¶ä¸€ä¸¢ï¼Œç£ç›˜ä¿ç•™çš„æ˜¯**åŽ‹ç¼©å‰**
    /// çš„åŽ†å²ï¼Œè€Œæœ¬è½®æ¨¡åž‹çœ‹åˆ°çš„æ˜¯åŽ‹ç¼©åŽçš„ï¼Œä¸¤è€…æ°¸ä¹…åˆ†å‰ä¸”æ— ä»»ä½•ä¿¡å·ã€‚è°ƒç”¨æ–¹å¿…é¡»èƒ½
    /// æŠŠè¿™ä¸ªå¤±è´¥å¹¶è¿›æœ¬è½®çš„ `history_persist_failed` è®°è´¦ã€‚
    /// åˆ†æ”¯æˆªæ–ï¼ˆ`editUserQuery` / `retryTurn` çš„ durable ä¾§ï¼‰ï¼šè¡Œé›†åˆ‡åˆ°
    /// `from_row_id` ä¹‹å‰ï¼ˆå«è¯¥è¡Œï¼‰ï¼Œæ¨¡åž‹åŽ†å²åˆ‡å›ž `history_keep` æ¡ã€‚
    /// **å…ˆç£ç›˜åŽå†…å˜**ï¼šä»»ä¸€æ¥å¤±è´¥éƒ½ä¸æ”¹åŠ¨å†…å˜æŠ•å½±ã€‚
    ///
    /// WHY ç¬¬äºŒæ¡å†™å¤±è´¥è¦è¡¥å¿ï¼šåªè½äº†ä¸€æ¡ `rowsTruncated` å°±è¿”å›žé”™è¯¯ï¼Œç£ç›˜ä¼šåœåœ¨
    /// ã€Œè¡Œå·²æˆªã€åŽ†å²æœªæˆªã€çš„åŠç¨‹çŠ¶æ€ï¼Œé‡æ”¾å‡ºæ¥çš„è¡Œé›†æ¯”åŽ†å²å°‘ä¸€è½®â€”â€”æ¨¡åž‹ä¸Šä¸‹æ–‡ä¸Ž
    /// UI è¡Œé›†åˆ†å‰ã€‚è¡¥å¿æ˜¯æŠŠåˆšæˆªæŽ‰çš„è¡Œç”¨ `Row` æ¡ç›®åŽŸæ ·è¡¥å›žï¼ˆæ¤åˆ»å†…å˜è¿˜æ²¡åŠ¨è¿‡ï¼‰ï¼Œ
    /// é‡æ”¾ç»“æžœå›žåˆ°æˆªæ–å‰ï¼Œè°ƒç”¨æ–¹çš„ fail-closed æ‹’ç»æ‰æœ‰æ„ä¹‰ã€‚
    pub fn truncate_branch(
        &self,
        from_row_id: u64,
        history_keep: usize,
    ) -> Result<(), crate::store::StoreError> {
        let is_dropped = |row: &Value| {
            row.get("rowId")
                .and_then(Value::as_u64)
                .is_some_and(|id| id >= from_row_id)
        };
        let dropped_rows: Vec<Value> = self
            .rows_snapshot()
            .into_iter()
            .filter(is_dropped)
            .collect();
        let retained_history: Vec<Message> = {
            let guard = self
                .history
                .lock()
                .map_err(|_| crate::store::StoreError::HistoryPoisoned)?;
            guard
                .iter()
                .take(history_keep.min(guard.len()))
                .cloned()
                .collect()
        };
        self.store.append_rows_truncated(&self.id, from_row_id)?;
        if let Err(error) = self
            .store
            .append_history_compaction(&self.id, &retained_history)
        {
            for row in &dropped_rows {
                let _ = self.store.append_row(&self.id, row);
            }
            return Err(error);
        }
        if let Ok(mut guard) = self.rows.lock() {
            guard.retain(|row| !is_dropped(row));
        }
        if let Ok(mut guard) = self.history.lock() {
            let keep = history_keep.min(guard.len());
            guard.truncate(keep);
        }
        // è¢«æˆªæŽ‰çš„è½®ï¼šèµ·å§‹ç‚¹ >= history_keepï¼Œæˆ– turnHeader è¡Œæœ¬èº«å·²è¢«æˆªæŽ‰ã€‚
        // åªæŒ‰èµ·å§‹ç‚¹ç›ä¼šæŠŠç›®æ ‡è½®è‡ªå·±ç•™ä¸‹ï¼ˆå®ƒçš„èµ·ç‚¹æ£å¥½ == history_keepï¼‰ï¼Œ
        // ä¸‹ä¸€æ¬¡ edit/retry å°±ä¼šæ‹¿ç€ä¸€ä¸ªå·²ç»ä¸å˜åœ¨çš„è½®åšæˆªæ–ã€‚
        if let Ok(mut guard) = self.turn_history_starts.lock() {
            guard.retain(|(turn_id, start)| {
                *start < history_keep && !Self::is_dropped_header(turn_id, &dropped_rows)
            });
        }
        // è¢«æˆªæŽ‰çš„è½®ä¸å†å¯å›žæ»šï¼šè®°å½•ç•™åœ¨å°è´¦é‡Œï¼Œrewind å°±ä¼šåŽ»æ¢å¤ä¸€ä¸ª
        // å·²ç»ä¸å˜åœ¨äºŽå¯¹è¯ä¸çš„è½®æ¬¡ã€‚
        self.file_ledger
            .drop_turns(&dropped_turn_ids(&dropped_rows));
        // è¢«æˆªæŽ‰çš„è½®ä¸å†å¯å›žæ»šï¼šå®ƒçš„æ–‡ä»¶è®°å½•ç•™åœ¨å°è´¦é‡Œï¼Œrewind å°±ä¼šåŽ»æ¢å¤ä¸€ä¸ª
        // å·²ç»ä¸å˜åœ¨äºŽå¯¹è¯ä¸çš„è½®æ¬¡ã€‚
        self.file_ledger
            .drop_turns(&dropped_turn_ids(&dropped_rows));
        Ok(())
    }

    /// è½®é”šç‚¹æ˜¯å¦å±žäºŽè¢«æˆªæŽ‰çš„è¡Œï¼šæŒ‰ turnHeader çš„ turnId åˆ¤å®šã€‚
    fn is_dropped_header(turn_id: &str, dropped_rows: &[Value]) -> bool {
        dropped_rows.iter().any(|row| {
            row.get("kind").and_then(Value::as_str) == Some("turnHeader")
                && row.get("turnId").and_then(Value::as_str) == Some(turn_id)
        })
    }

    /// åˆ†å‰ç”¨çš„åªè¯»åˆ‡ç‰‡ï¼šçˆ¶ä¼šè¯çš„å‰ `row_count` è¡Œä¸Žå‰ `history_end` æ¡æ¨¡åž‹åŽ†å²ã€‚
    ///
    /// å¤åˆ¶æ—¶**å‰¥æŽ‰ `actions.canRewindFiles`**ï¼šfork åªå¤åˆ¶å¯¹è¯ï¼Œä¸æŽ¥ç®¡å·¥ä½œåŒºï¼Œ
    /// child çš„å°è´¦æ˜¯ç©ºçš„ï¼›ç•™ç€è¿™ä¸ªé”®ç‰äºŽ advertise ä¸€ä¸ª child æ‰§è¡Œä¸äº†çš„åŠ¨ä½œ
    /// ï¼ˆå®ƒä¼šåŽ»åˆ çˆ¶ä¼šè¯åœ¨å…±äº« workspace é‡Œç•™ä¸‹çš„æ–‡ä»¶ï¼‰ã€‚`fileChanges` ä½œä¸ºå±•ç¤º
    /// æ•°æ®ä¿ç•™ã€‚
    pub fn conversation_copy(
        &self,
        row_count: usize,
        history_end: usize,
    ) -> (Vec<Value>, Vec<Message>) {
        let rows: Vec<Value> = self
            .rows_snapshot()
            .into_iter()
            .take(row_count)
            .map(|mut row| {
                if let Some(actions) = row
                    .as_object_mut()
                    .and_then(|object| object.get_mut("actions"))
                    .and_then(Value::as_object_mut)
                {
                    actions.remove("canRewindFiles");
                    if actions.is_empty() {
                        row.as_object_mut().expect("object").remove("actions");
                    }
                }
                row
            })
            .collect();
        let history = self
            .history_snapshot()
            .unwrap_or_default()
            .into_iter()
            .take(history_end)
            .collect();
        (rows, history)
    }

    /// æŠŠæŸä¸€è½® turnHeader çš„ `fileChanges.state` æ”¹æˆ `"reverted"`ï¼ˆrewind æˆåŠŸåŽï¼‰ã€‚
    ///
    /// WHY ç”± host æ”¹å†™è€Œä¸æ˜¯è®©å®¢æˆ·ç«¯è‡ªå·±æ ‡ï¼šstate æ˜¯"è¿˜èƒ½ä¸èƒ½å†å›žæ»š"çš„æƒå¨äº‹å®žï¼Œ
    /// ä¸¤æ¬¡ rewind ä¼šæŠŠåŒä¸€æ‰¹æ–‡ä»¶åå¤è¦†ç›–ï¼›TS ç”¨åŒä¸€å¥—æ ‡è®°åš `canRewindFiles` é—¨ç¦ã€‚
    pub fn mark_turn_files_reverted(&self, turn_id: &str) -> Vec<String> {
        let mut updated: Option<Value> = None;
        if let Ok(mut guard) = self.rows.lock() {
            for row in guard.iter_mut() {
                if !(row_kind_is(row, "turnHeader")
                    && row.get("turnId").and_then(Value::as_str) == Some(turn_id))
                {
                    continue;
                }
                let Some(object) = row.as_object_mut() else {
                    break;
                };
                let state_ok = object
                    .get("fileChanges")
                    .and_then(Value::as_object)
                    .and_then(|changes| changes.get("state"))
                    .and_then(Value::as_str)
                    == Some("active");
                if !state_ok {
                    break;
                }
                if let Some(changes) = object.get_mut("fileChanges").and_then(Value::as_object_mut)
                {
                    changes.insert("state".to_string(), json!("reverted"));
                }
                if let Some(actions) = object.get_mut("actions").and_then(Value::as_object_mut) {
                    actions.remove("canRewindFiles");
                }
                updated = Some(row.clone());
                break;
            }
        }
        let Some(row) = updated else {
            return Vec::new();
        };
        self.upsert_row(row.clone());
        self.project_deltas(vec![rows::row_upserted(row)], false)
    }

    /// åˆ†æ”¯æˆªæ–çš„æŠ•å½±å¸§ï¼šä¸€ä¸ª `row.removed{fromRowId}`ï¼ˆåˆ é™¤è¯¥è¡ŒåŠå…¶åŽæ‰€æœ‰ï¼‰ã€‚
    pub fn project_rows_removed(&self, from_row_id: u64) -> Vec<String> {
        self.project_deltas(vec![rows::row_removed(from_row_id)], false)
    }

    pub fn replace_history(&self, compacted: &[Message]) -> Result<(), crate::store::StoreError> {
        self.store.append_history_compaction(&self.id, compacted)?;
        let mut guard = self
            .history
            .lock()
            .map_err(|_| crate::store::StoreError::HistoryPoisoned)?;
        *guard = compacted.to_vec();
        Ok(())
    }

    // â”€â”€ è®¢é˜…è€…ä¸Žå¸§å‘å°„ â”€â”€

    pub fn add_subscriber(&self, id: String, profile: DeliveryProfileName) {
        // åŒä¸€ subscriptionId é‡æ–°è®¢é˜… = æ›¿æ¢æ—§è¿žæŽ¥ï¼ˆå¹‚ç‰ï¼‰ï¼Œå¦åˆ™ä¼šä¿ç•™ä¸¤ä¸ªåŒå
        // subscriberï¼ŒåŒä¸€ op è¢«æŠ•å½±ä¸¤æ¬¡ï¼ˆé‡å¤å¸§ï¼‰ã€‚
        self.remove_subscriber(&id);
        let subscriber = Subscriber {
            id,
            profile: DeliveryProfile::named(profile),
            last_to_seq: self.op_seq(),
            pending: Vec::new(),
            last_flush_at_ms: now_ms() as i128,
            replay: ReplayBuffer::new(SUBSCRIBER_BUFFER_MAX_OPS, SUBSCRIBER_BUFFER_MAX_BYTES),
        };
        if let Ok(mut guard) = self.subscribers.lock() {
            guard.push(subscriber);
        }
    }

    /// Re-subscribe at a client watermark: the next frame starts at `last_to_seq`.
    pub fn add_subscriber_at(&self, id: String, profile: DeliveryProfileName, last_to_seq: u64) {
        self.remove_subscriber(&id);
        let subscriber = Subscriber {
            id,
            profile: DeliveryProfile::named(profile),
            last_to_seq,
            pending: Vec::new(),
            last_flush_at_ms: now_ms() as i128,
            replay: ReplayBuffer::new(SUBSCRIBER_BUFFER_MAX_OPS, SUBSCRIBER_BUFFER_MAX_BYTES),
        };
        if let Ok(mut guard) = self.subscribers.lock() {
            guard.push(subscriber);
        }
    }

    /// Deltas strictly after `watermark`; `None` when the log no longer covers it.
    pub fn resume_since(&self, watermark: u64) -> Option<Vec<Value>> {
        if watermark > self.op_seq() {
            return None;
        }
        let log = self.resume_log.lock().ok()?;
        let oldest = log.front()?.0;
        if watermark < oldest.saturating_sub(1) {
            return None;
        }
        let mut deltas = Vec::new();
        for (seq, batch) in log.iter() {
            if *seq > watermark {
                deltas.extend(batch.iter().cloned());
            }
        }
        Some(deltas)
    }

    pub fn replay_to_subscriber(
        &self,
        id: &str,
        deltas: Vec<Value>,
        delivery_kind: &'static str,
    ) -> Option<String> {
        if deltas.is_empty() {
            return None;
        }
        let now = now_ms() as i128;
        let mut guard = self.subscribers.lock().ok()?;
        let subscriber = guard.iter_mut().find(|item| item.id == id)?;
        subscriber.pending.extend(deltas);
        self.flush_subscriber(subscriber, now, false, delivery_kind)
    }

    pub fn has_subscriber(&self, id: &str) -> bool {
        self.subscribers
            .lock()
            .map(|guard| guard.iter().any(|subscriber| subscriber.id == id))
            .unwrap_or(false)
    }

    pub fn remove_subscriber(&self, id: &str) {
        if let Ok(mut guard) = self.subscribers.lock() {
            guard.retain(|subscriber| subscriber.id != id);
        }
    }

    pub fn subscriber_count(&self) -> usize {
        self.subscribers
            .lock()
            .map(|guard| guard.len())
            .unwrap_or(0)
    }

    /// æŠ•å½±ä¸€æ‰¹ deltaï¼šå…¥å„è®¢é˜…è€…å¾…å‘é˜Ÿåˆ—ï¼›åˆ°æœŸæˆ– force æ—¶æ‰“å¸§ã€‚
    /// è¿”å›žéœ€è¦å†™å…¥ stdout çš„å®Œæ•´ NDJSON è¡Œï¼ˆæ¯è®¢é˜…è€…ä¸€è‡³å¤šå¸§ï¼‰ã€‚
    pub fn project_deltas(&self, deltas: Vec<Value>, force: bool) -> Vec<String> {
        self.project_deltas_inner(deltas, force, true)
    }

    /// åŒæ¥å‘½ä»¤å¤„ç†å™¨ç”¨ï¼šå³ä½¿ turn æ£åœ¨ eager æŠ•é€’ï¼Œæœ¬è°ƒç”¨äº§å‡ºçš„å¸§ä¹Ÿè¿”å›žç»™è°ƒç”¨æ–¹ï¼Œ
    /// ç”±å®ƒæŽ’åœ¨ response ä¹‹åŽå‘é€ï¼ˆä¿è¯ã€Œå“åº”å…ˆäºŽå¸§ã€ï¼‰ã€‚
    pub fn project_deltas_deferred(&self, deltas: Vec<Value>, force: bool) -> Vec<String> {
        self.project_deltas_inner(deltas, force, false)
    }

    /// Translate the canonical v4 row deltas into protocol session events.
    ///
    /// WHY here: `project_deltas_inner` is the single funnel every lifecycle point
    /// already goes through (turn start/finish, user input, assistant text, tools,
    /// interaction state). Projecting the ledger from the same deltas means the two
    /// views can never disagree and no call site grows a second write path.
    fn record_protocol_events(&self, deltas: &[Value]) {
        // One snapshot per batch: `row.delta` needs the row's turn/message identity,
        // and a streaming turn can carry many deltas per projection call.
        let rows_for_deltas = deltas
            .iter()
            .any(|delta| delta.get("op").and_then(Value::as_str) == Some(rows::OP_ROW_DELTA))
            .then(|| self.rows_snapshot());
        for delta in deltas {
            match delta.get("op").and_then(Value::as_str) {
                Some(rows::OP_ROW_APPENDED) | Some(rows::OP_ROW_UPSERTED) => {
                    let appended =
                        delta.get("op").and_then(Value::as_str) == Some(rows::OP_ROW_APPENDED);
                    if let Some(row) = delta.get("row") {
                        self.record_row_event(row, appended);
                    }
                }
                Some(rows::OP_ROW_DELTA) => {
                    let path = delta.get("path").and_then(Value::as_str).unwrap_or("");
                    let append = delta.get("append").and_then(Value::as_str).unwrap_or("");
                    if path != "text" || append.is_empty() {
                        continue;
                    }
                    let row_id = delta.get("rowId").and_then(Value::as_u64).unwrap_or(0);
                    let Some(row) = rows_for_deltas.as_ref().and_then(|rows| {
                        rows.iter()
                            .find(|row| row.get("rowId").and_then(Value::as_u64) == Some(row_id))
                    }) else {
                        continue;
                    };
                    let turn_id = row
                        .get("turnId")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let message_id = row
                        .get("entityId")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if turn_id.is_empty() || message_id.is_empty() {
                        continue;
                    }
                    self.append_part_delta(turn_id, message_id, message_id, "text", append);
                }
                Some(rows::OP_ROW_REMOVED) => {
                    let from_row_id = delta.get("fromRowId").and_then(Value::as_u64).unwrap_or(0);
                    let removed: Vec<(u64, String)> = {
                        let mut guard = match self.event_entities.lock() {
                            Ok(guard) => guard,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        let ids: Vec<u64> = guard
                            .keys()
                            .copied()
                            .filter(|row_id| *row_id >= from_row_id)
                            .collect();
                        ids.into_iter()
                            .filter_map(|row_id| guard.remove(&row_id).map(|id| (row_id, id)))
                            .collect()
                    };
                    let mut seen = HashSet::new();
                    for (_, message_id) in removed {
                        if seen.insert(message_id.clone()) {
                            self.append_session_event(
                                "message.removed",
                                None,
                                json!({"messageId": message_id, "reason": "rewind"}),
                            );
                        }
                    }
                }
                Some(rows::OP_STATE_UPDATED) => {
                    if let Some(patch) = delta.get("patch") {
                        self.append_session_event("session.updated", None, patch.clone());
                    }
                }
                _ => {}
            }
        }
    }

    fn record_row_event(&self, row: &Value, appended: bool) {
        let kind = row.get("kind").and_then(Value::as_str).unwrap_or_default();
        let turn_id = row
            .get("turnId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let turn = (!turn_id.is_empty()).then_some(turn_id.as_str());
        match kind {
            "turnHeader" => {
                let state = row.get("state").and_then(Value::as_str).unwrap_or_default();
                let source_command_id = row
                    .get("sourceCommandId")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if state == "running" && appended {
                    let history_round_count = row
                        .get("historyRoundCount")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let input = self
                        .turn_header_facts
                        .lock()
                        .ok()
                        .and_then(|guard| {
                            guard.get(source_command_id).map(|fact| fact.input.clone())
                        })
                        .unwrap_or_default();
                    let mut payload = json!({
                        "turnNumber": history_round_count + 1,
                        "input": input,
                        "inputId": source_command_id,
                        "messageId": format!("turn:{turn_id}"),
                        "originMeta": {"origin": row.get("origin")},
                    });
                    if let Some(object) = payload.as_object_mut() {
                        if let Some(kind) = row.get("executionKind").and_then(Value::as_str) {
                            object.insert("executionKind".to_string(), json!(kind));
                        }
                        if let Some(target) = row.get("targetId").and_then(Value::as_str) {
                            object.insert("targetId".to_string(), json!(target));
                        }
                    }
                    self.append_session_event("turn.started", turn, payload);
                } else if state == "completedSuccess" {
                    self.flush_pending_delta();
                    let response = self.turn_response_text(&turn_id);
                    let tool_call_count = self
                        .rows_snapshot()
                        .iter()
                        .filter(|row| {
                            row.get("kind").and_then(Value::as_str) == Some("toolCall")
                                && row.get("turnId").and_then(Value::as_str) == Some(&turn_id)
                        })
                        .count() as u64;
                    let usage = self.turn_usage_delta();
                    let token_count = usage
                        .get("inputTokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        .saturating_add(
                            usage
                                .get("outputTokens")
                                .and_then(Value::as_u64)
                                .unwrap_or(0),
                        );
                    let duration_ms = row
                        .get("startedAt")
                        .and_then(Value::as_i64)
                        .map(|started| (now_ms() - started).max(0))
                        .unwrap_or(0);
                    self.append_session_event(
                        "turn.completed",
                        turn,
                        json!({
                            "response": response,
                            "tokenCount": token_count,
                            "usage": usage,
                            "toolCallCount": tool_call_count,
                            "historyRoundCount": row.get("historyRoundCount").cloned().unwrap_or(json!(0)),
                            "duration": duration_ms as f64 / 1000.0,
                            "inputId": source_command_id,
                            "resultType": "success",
                        }),
                    );
                } else if !state.is_empty() && state != "running" {
                    self.flush_pending_delta();
                    self.append_session_event(
                        "turn.failed",
                        turn,
                        json!({
                            "error": {"type": "TurnFailed", "message": state},
                            "turnPhase": state,
                            "inputId": source_command_id,
                        }),
                    );
                }
            }
            "userInput" => {
                let message_id = row
                    .get("entityId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let text = row.get("text").and_then(Value::as_str).unwrap_or("");
                let mut payload = json!({"content": text, "type": "user"});
                if let Some(attachments) = row.get("attachments") {
                    if let Some(object) = payload.as_object_mut() {
                        object.insert("attachments".to_string(), attachments.clone());
                    }
                }
                self.append_session_event("message.upserted", turn, payload);
                self.append_session_event(
                    "part.upserted",
                    turn,
                    json!({"part": {
                        "partId": message_id,
                        "sessionId": self.id,
                        "messageId": message_id,
                        "type": "text",
                        "text": text,
                    }}),
                );
                self.remember_entity(row, &message_id);
            }
            "assistantText" => {
                let message_id = row
                    .get("entityId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if appended {
                    self.append_session_event(
                        "message.upserted",
                        turn,
                        json!({"content": "", "type": "assistant"}),
                    );
                } else {
                    let state = row.get("state").and_then(Value::as_str).unwrap_or("");
                    let text = row.get("text").and_then(Value::as_str).unwrap_or("");
                    if !text.is_empty() && state != "streaming" {
                        self.flush_pending_delta();
                        self.append_session_event(
                            "part.upserted",
                            turn,
                            json!({"part": {
                                "partId": message_id,
                                "sessionId": self.id,
                                "messageId": message_id,
                                "type": "text",
                                "text": text,
                            }}),
                        );
                    }
                }
                self.remember_entity(row, &message_id);
            }
            "reasoning" => {
                let message_id = row
                    .get("entityId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let text = row.get("text").and_then(Value::as_str).unwrap_or("");
                let state = row.get("state").and_then(Value::as_str).unwrap_or("");
                if !appended && !text.is_empty() && state != "streaming" {
                    self.append_session_event(
                        "part.upserted",
                        turn,
                        json!({"part": {
                            "partId": message_id,
                            "sessionId": self.id,
                            "messageId": message_id,
                            "type": "reasoning",
                            "text": text,
                        }}),
                    );
                }
                self.remember_entity(row, &message_id);
            }
            "toolCall" => {
                let tool_call_id = row
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let tool_name = row
                    .get("toolName")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let status = row.get("status").and_then(Value::as_str).unwrap_or("");
                let payload = match status {
                    "running" | "pendingApproval" => json!({
                        "kind": "started",
                        "toolCallId": tool_call_id,
                        "toolName": tool_name,
                        "startedAt": row.get("startedAt").and_then(Value::as_i64).unwrap_or_else(now_ms),
                    }),
                    "success" => json!({
                        "kind": "result",
                        "toolCallId": tool_call_id,
                        "toolName": tool_name,
                        "result": row.get("output").cloned().unwrap_or_else(|| json!({})),
                        "duration": row
                            .get("endedAt")
                            .and_then(Value::as_i64)
                            .unwrap_or_else(now_ms)
                            .saturating_sub(
                                row.get("startedAt").and_then(Value::as_i64).unwrap_or_else(now_ms)
                            ) as f64
                            / 1000.0,
                    }),
                    "error" | "cancelled" => json!({
                        "kind": "error",
                        "toolCallId": tool_call_id,
                        "toolName": tool_name,
                        "error": {
                            "type": status,
                            "message": row
                                .get("error")
                                .and_then(|error| error.get("message"))
                                .and_then(Value::as_str)
                                .unwrap_or(status),
                        },
                    }),
                    _ => return,
                };
                self.append_session_event("tool.updated", turn, payload);
            }
            _ => {}
        }
    }

    fn remember_entity(&self, row: &Value, entity_id: &str) {
        if let Some(row_id) = row.get("rowId").and_then(Value::as_u64) {
            if let Ok(mut guard) = self.event_entities.lock() {
                guard.insert(row_id, entity_id.to_string());
            }
        }
    }

    /// The last completed assistant text for a turn (`turn.completed.response`).
    fn turn_response_text(&self, turn_id: &str) -> String {
        self.rows_snapshot()
            .into_iter()
            .rev()
            .find(|row| {
                row.get("kind").and_then(Value::as_str) == Some("assistantText")
                    && row.get("turnId").and_then(Value::as_str) == Some(turn_id)
            })
            .and_then(|row| row.get("text").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default()
    }

    fn project_deltas_inner(
        &self,
        deltas: Vec<Value>,
        force: bool,
        allow_eager: bool,
    ) -> Vec<String> {
        if !deltas.is_empty() {
            self.record_protocol_events(&deltas);
            if let Ok(mut log) = self.resume_log.lock() {
                log.push_back((self.op_seq(), deltas.clone()));
                while log.len() > 2_000 {
                    log.pop_front();
                }
            }
        }
        let now = now_ms() as i128;
        let mut out = Vec::new();
        let mut guard = match self.subscribers.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for subscriber in guard.iter_mut() {
            let filtered = filter_deltas_for_profile(&deltas, subscriber.profile);
            if !filtered.is_empty() {
                subscriber.pending.extend(filtered);
            }
            let window_elapsed =
                now - subscriber.last_flush_at_ms >= subscriber.profile.flush_window_ms as i128;
            if !force && !window_elapsed {
                continue;
            }
            if let Some(line) =
                self.flush_subscriber(subscriber, now, allow_eager, DELIVERY_KIND_ONLINE)
            {
                out.push(line);
            }
        }
        out
    }

    /// å®šæ—¶ flushï¼šflushWindowMs åˆ°æœŸåŽæŠŠæ»žç•™ delta å‘å‡ºã€‚turn ç»“æŸåŽçš„å°¾å¸§ä¸Ž
    /// é™é»˜æœŸçš„çª—å£æŽ¨è¿›éƒ½é å®ƒï¼Œä¸ä¾èµ–æ–°äº‹ä»¶åˆ°è¾¾ï¼ˆTS ä¾§åŒä¸ºç”±å®šæ—¶å™¨é©±åŠ¨ï¼‰ã€‚
    pub fn flush_expired(&self) -> Vec<String> {
        let now = now_ms() as i128;
        let mut out = Vec::new();
        let mut guard = match self.subscribers.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for subscriber in guard.iter_mut() {
            if subscriber.pending.is_empty() {
                continue;
            }
            if now - subscriber.last_flush_at_ms < subscriber.profile.flush_window_ms as i128 {
                continue;
            }
            if let Some(line) = self.flush_subscriber(subscriber, now, true, DELIVERY_KIND_ONLINE) {
                out.push(line);
            }
        }
        out
    }

    fn flush_subscriber(
        &self,
        subscriber: &mut Subscriber,
        now: i128,
        allow_eager: bool,
        delivery_kind: &'static str,
    ) -> Option<String> {
        if subscriber.pending.is_empty() {
            subscriber.last_flush_at_ms = now;
            return None;
        }
        let to_seq = self.op_seq();
        let line = self.encode_frame(
            subscriber,
            json!({"kind": "deltas", "deltas": coalesce_deltas(&subscriber.pending)}),
            delivery_kind,
            to_seq,
        );
        subscriber.pending.clear();
        subscriber.last_to_seq = to_seq;
        subscriber.last_flush_at_ms = now;
        match line {
            Some(line) => {
                subscriber.replay.push(line.clone());
                // turn æœŸé—´ç«‹å³ç»å”¯ä¸€ outbox æŠ•é€’ï¼Œè°ƒç”¨æ–¹ä¸å†æŠŠå®ƒå¸¦å›žåŽ»å»¶åŽå‘é€ã€‚
                if allow_eager && self.deliver_eager(&line) {
                    None
                } else {
                    Some(line)
                }
            }
            None => None,
        }
    }

    /// å…¨é‡ snapshot å¸§ï¼ˆinitial / recoveryï¼‰ã€‚
    pub fn project_snapshot(&self, subscriber_id: &str, delivery_kind: &str) -> Vec<String> {
        let (title, title_source) = self.title();
        let usage = self.usage();
        let rows = self.rows_window();
        let snapshot = snapshot::conversation_snapshot(&SnapshotInput {
            session_id: &self.id,
            log_epoch: &self.log_epoch(),
            seq: self.op_seq(),
            revision: self.revision(),
            phase: &self.phase(),
            can_stop: self.is_running(),
            last_error: self.last_error().as_ref(),
            title: &title,
            title_source: &title_source,
            rows: &rows,
            total_row_count: self.total_row_count(),
            first_row_id: self.first_row_id(),
            usage: &usage,
            queue: self.queue_state(),
            pending_interactions: self.interactions_projection(),
            stop_requested: self.cancel.load(Ordering::SeqCst),
            followup_mode: self.followup_mode(),
            provider: self.provider(),
            model: self.model(),
            thought: self.thought(),
            collaboration_mode: self.collaboration_mode(),
            goal: self.goal_projection(),
            active_works: self.active_works(),
            workspace_hook_admission: self.hooks.admission_state().unwrap_or(Value::Null),
        });
        let payload = json!({"kind": "snapshot", "snapshot": snapshot});
        let mut guard = match self.subscribers.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut out = Vec::new();
        if let Some(subscriber) = guard
            .iter_mut()
            .find(|subscriber| subscriber.id == subscriber_id)
        {
            let to_seq = self.op_seq();
            if let Some(line) = self.encode_frame(subscriber, payload, delivery_kind, to_seq) {
                subscriber.replay.push(line.clone());
                out.push(line);
            }
        }
        out
    }

    fn encode_frame(
        &self,
        subscriber: &Subscriber,
        payload: Value,
        delivery_kind: &str,
        to_seq: u64,
    ) -> Option<String> {
        let topic = format!("conversation/{}", self.id);
        let ordinal = self.logical_frame_ordinal.fetch_add(1, Ordering::SeqCst);
        let input = TopicFrameInput {
            topic: &topic,
            subscription_id: &subscriber.id,
            delivery_kind,
            from_seq: subscriber.last_to_seq,
            to_seq,
            sent_at: now_ms(),
            payload: &payload,
            logical_frame_id: format!("{}-{ordinal}", self.id),
            logical_frame_ordinal: ordinal,
        };
        match frame::encode_frame_line(&input) {
            Ok(line) => Some(line),
            Err(error) => {
                // ä¿¡å°è¶…é™æ˜¯ typed errorï¼šæŠ•å½±ä¾§è®°å½•å¹¶å¯è§‚æµ‹ï¼Œç»ä¸é™é»˜ä¸¢å¸§åŽå‡è£…æˆåŠŸã€‚
                if let Ok(mut guard) = self.last_error.lock() {
                    *guard = Some(snapshot::session_error_info(
                        "fault.frame.envelopeTooLarge",
                        &error.to_string(),
                        true,
                        "runtime",
                        now_ms(),
                    ));
                }
                None
            }
        }
    }

    pub fn is_running(&self) -> bool {
        self.phase() == "running"
    }

    /// å…¥é˜Ÿä¸€æ¡åŽå°å®Œæˆé€šçŸ¥ï¼ˆ`BackgroundNotifier` çš„å”¯ä¸€å†™å…¥å£ï¼‰ã€‚
    pub fn queue_background_result(&self, work: crate::background::BackgroundWork) {
        if let Ok(mut guard) = self.pending_background_results.lock() {
            guard.push(work);
        }
    }

    /// å–å‡ºé˜Ÿé¦–é€šçŸ¥ï¼›`None` = å½“å‰æ²¡æœ‰å¾…æŠ•é€’çš„åŽå°ç»“æžœã€‚
    pub fn pop_background_result(&self) -> Option<crate::background::BackgroundWork> {
        self.pending_background_results
            .lock()
            .ok()
            .and_then(|mut guard| {
                if guard.is_empty() {
                    None
                } else {
                    Some(guard.remove(0))
                }
            })
    }

    pub fn background_results_len(&self) -> usize {
        self.pending_background_results
            .lock()
            .map(|guard| guard.len())
            .unwrap_or(0)
    }

    /// é€šçŸ¥ drain çš„äº’æ–¥ä½ï¼šè¿”å›ž true è¡¨ç¤ºæœ¬æ¬¡è°ƒç”¨å–å¾—äº† drain æ‰€æœ‰æƒã€‚
    pub fn begin_background_drain(&self) -> bool {
        !self.background_drain_active.swap(true, Ordering::SeqCst)
    }

    pub fn end_background_drain(&self) {
        self.background_drain_active.store(false, Ordering::SeqCst);
    }

    /// rowsRangeï¼šæŒ‰ [fromRowId, toRowId] è¯»è¡Œï¼ˆåªè¯»æŸ¥è¯¢ï¼Œæ— çŠ¶æ€ï¼‰ã€‚
    pub fn rows_range(
        &self,
        from_row_id: Option<u64>,
        to_row_id: Option<u64>,
        limit: Option<usize>,
    ) -> Vec<Value> {
        const DEFAULT_LIMIT: usize = 60;
        let rows = self.rows_snapshot();
        let limit = limit.unwrap_or(DEFAULT_LIMIT).min(200);
        rows.into_iter()
            .filter(|row| {
                let row_id = row.get("rowId").and_then(Value::as_u64).unwrap_or(0);
                from_row_id.is_none_or(|from| row_id >= from)
                    && to_row_id.is_none_or(|to| row_id <= to)
            })
            .take(limit)
            .collect()
    }

    // â”€â”€ turn æŠ•å½±åŠ©æ‰‹ï¼ˆturn.rs è°ƒç”¨ï¼‰â”€â”€

    /// è½ä¸€è½®çš„ turnHeaderï¼ˆorigin ç”±å‘½ä»¤ç±»åž‹å†³å®šï¼šæ™®é€šè¾“å…¥ `userInput`ï¼Œ
    /// edit/retry é‡æ”¾ `editRerun`ï¼‰ã€‚
    pub fn project_turn_started(
        &self,
        turn_id: &str,
        source_command_id: &str,
        origin: &str,
        input: &str,
    ) -> Vec<String> {
        let base = self.row_base(turn_id, &format!("turn:{turn_id}"));
        let history_round_count = self.turn_count();
        if let Ok(mut guard) = self.turn_header_facts.lock() {
            guard.insert(
                source_command_id.to_string(),
                TurnHeaderFact {
                    row_id: base.row_id,
                    started_at: base.created_at,
                    origin: origin.to_string(),
                    history_round_count,
                    input: input.to_string(),
                },
            );
        }
        // åˆ†æ”¯æˆªæ–çš„åŽ†å²é”šç‚¹ï¼šæœ¬è½®å¼€å§‹**ä¹‹å‰**å·²ç»è½äº†å‡ æ¡æ¶ˆæ¯ã€‚
        if let Ok(mut guard) = self.turn_history_starts.lock() {
            guard.push((turn_id.to_string(), self.history_len()));
        }
        let header = rows::turn_header_row(
            &base,
            rows::TurnHeaderFields {
                origin,
                state: "running",
                started_at: base.created_at,
                source_command_id,
                history_round_count,
                // è¿è¡Œä¸çš„è½®è¿˜æ²¡æœ‰å®Œæ•´çš„æ–‡ä»¶å˜æ›´ï¼Œä¸ä¸‹å‘ fileChanges / canRewindFilesã€‚
                file_changes: None,
                can_rewind_files: false,
                execution_kind: None,
                workflow_launch: None,
            },
        );
        self.append_row(header.clone());
        self.project_deltas(vec![rows::row_appended(header)], false)
    }

    /// å·²è½è½®æ•°ï¼ˆ`turnHeader` è®°è´¦æ•°ï¼›ä¸å«æ£åœ¨è½çš„è¿™ä¸€è½®ï¼Œè°ƒç”¨ç‚¹åœ¨è¿½åŠ ä¹‹å‰ï¼‰ã€‚
    pub fn turn_count(&self) -> usize {
        self.turn_history_starts
            .lock()
            .map(|guard| guard.len())
            .unwrap_or(0)
    }

    /// 会话是否已经落过任何用户轮（不含当前正在开启的一轮）。
    /// zvec「首条消息自动嵌入」用它在轮开始时判定冷启动。
    pub fn has_completed_turn(&self) -> bool {
        self.turn_count() > 0
    }

    /// æ¨¡åž‹åŽ†å²å½“å‰æ¡æ•°ï¼ˆåˆ†æ”¯é”šç‚¹çš„ç›´æŽ¥æ¥æºï¼‰ã€‚é”ä¸æ¯’æ—¶æŒ‰ 0 è®¡ï¼Œä¸Žæ—¢æœ‰åªè¯»å£å¾„ä¸€è‡´ï¼›
    /// çœŸæ£çš„å†™è·¯å¾„ä¸€å¾‹èµ° `history_snapshot` çš„ fail-closed åˆ†æ”¯ã€‚
    /// æ–‡ä»¶å˜æ›´å°è´¦ï¼ˆå·¥å…·å›žåˆä¸Ž rewind å‘½ä»¤å…±ç”¨åŒä¸€ä¸ªå®žä¾‹ï¼‰ã€‚
    pub fn file_ledger(&self) -> &Arc<crate::file_ledger::FileLedger> {
        &self.file_ledger
    }

    pub fn history_len(&self) -> usize {
        self.history.lock().map(|guard| guard.len()).unwrap_or(0)
    }

    /// ã€Œè½® â†’ èµ·å§‹åŽ†å²æ¡æ•°ã€çš„åªè¯»å¿«ç…§ï¼ˆåˆ†æ”¯å®šä½ç”¨ï¼‰ã€‚
    pub fn turn_history_snapshot(&self) -> Vec<(String, usize)> {
        self.turn_history_starts
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn project_turn_finished(
        &self,
        turn_id: &str,
        source_command_id: &str,
        state: &str,
    ) -> Vec<String> {
        let fact = {
            let mut guard = self.turn_header_facts.lock().ok();
            let found = guard
                .as_ref()
                .and_then(|g| g.get(source_command_id).cloned());
            if found.is_some() {
                if let Some(g) = guard.as_mut() {
                    g.remove(source_command_id);
                }
            }
            found
        }
        .or_else(|| {
            // å›žæºï¼šè¿›ç¨‹åœ¨ turn ä¸é—´é‡å¯è¿‡ï¼Œç»ˆæ€å¸§ä»è¦è½å›žåŽŸæ¥é‚£è¡Œã€‚
            self.rows_snapshot()
                .iter()
                .find(|row| {
                    row.get("kind").and_then(Value::as_str) == Some("turnHeader")
                        && row.get("sourceCommandId").and_then(Value::as_str)
                            == Some(source_command_id)
                })
                .map(|row| TurnHeaderFact {
                    row_id: row.get("rowId").and_then(Value::as_u64).unwrap_or(0),
                    started_at: row.get("startedAt").and_then(Value::as_i64).unwrap_or(0),
                    origin: row
                        .get("origin")
                        .and_then(Value::as_str)
                        .unwrap_or(rows::TURN_ORIGIN_USER_INPUT)
                        .to_string(),
                    history_round_count: row
                        .get("historyRoundCount")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as usize,
                    input: String::new(),
                })
        })
        .unwrap_or_else(|| TurnHeaderFact {
            row_id: 0,
            started_at: now_ms(),
            origin: rows::TURN_ORIGIN_USER_INPUT.to_string(),
            history_round_count: 0,
            input: String::new(),
        });
        let base = RowBase {
            row_id: fact.row_id,
            turn_id: turn_id.to_string(),
            entity_id: format!("turn:{turn_id}"),
            created_at: now_ms(),
            created_at_seq: self.next_op_seq(),
        };
        // æœ¬è½®çš„æ–‡ä»¶å˜æ›´æ±‡æ€»ï¼šå°è´¦é‡Œæœ‰å°±ä¸‹å‘ï¼ˆå®¢æˆ·ç«¯æ®æ¤æ˜¾ç¤º"æœ¬è½®æ”¹äº† N ä¸ªæ–‡ä»¶"
        // å¹¶å…è®¸å›žæ»šï¼‰ï¼Œæ²¡æœ‰å°±ä¸å¸¦è¿™ä¸ªé”®â€”â€”å†™ä¸€ä¸ªå‡çš„é›¶å€¼ç‰äºŽç»™ UI ä¸€ä¸ªæŒ‰ä¸‹åŽ»
        // ä»€ä¹ˆéƒ½ä¸ä¼šå‘ç”Ÿçš„æŒ‰é’®ã€‚
        let summary = self.file_ledger.summary_for_turn(turn_id);
        let header = rows::turn_header_row(
            &base,
            rows::TurnHeaderFields {
                origin: &fact.origin,
                state,
                started_at: fact.started_at,
                source_command_id,
                history_round_count: fact.history_round_count,
                file_changes: summary.as_ref(),
                can_rewind_files: summary.is_some(),
                execution_kind: None,
                workflow_launch: None,
            },
        );
        self.upsert_row(header.clone());
        self.project_deltas(vec![rows::row_upserted(header)], false)
    }

    pub fn project_user_input(
        &self,
        turn_id: &str,
        text: &str,
        source_command_id: &str,
        client_id: &str,
    ) -> Vec<String> {
        self.project_user_input_with_origin(
            turn_id,
            text,
            source_command_id,
            client_id,
            "realUser",
            &[],
        )
    }

    /// userInput è¡Œçš„ origin å˜ä½“ï¼šåŽå°ç»“æžœé€šçŸ¥è½®ç”¨ `backgroundResult`ï¼Œ
    /// å®¢æˆ·ç«¯æ®æ¤æŠŠè¿™ä¸€è¡Œç”»æˆä»»åŠ¡é€šçŸ¥è€Œä¸æ˜¯æ™®é€šç”¨æˆ·æ°”æ³¡ã€‚
    pub fn project_user_input_with_origin(
        &self,
        turn_id: &str,
        text: &str,
        source_command_id: &str,
        client_id: &str,
        origin: &str,
        attachments: &[Value],
    ) -> Vec<String> {
        let base = self.row_base(turn_id, &format!("ui:{source_command_id}"));
        let row = rows::user_input_row_with_origin(
            &base,
            text,
            origin,
            source_command_id,
            Some(client_id),
            None,
            attachments,
        );
        self.append_row(row.clone());
        self.project_deltas(vec![rows::row_appended(row)], false)
    }

    /// ä¸æž¢ç›´æŽ¥å¯åŠ¨å·¥ä½œæµ / ä¿®æ”¹è¿è¡Œè®¾ç½®çš„æŽ§åˆ¶è½®ï¼ˆTS `emitControlOnlyUserTurn` +
    /// `persistWorkflowLaunchUserMessage`ï¼‰ï¼šè¿™æ˜¯ç”¨æˆ·åœ¨ä¸æž¢é‡Œçš„çœŸå®žåŠ¨ä½œï¼Œéœ€è¦
    /// **å¯è§çš„ç”¨æˆ·è¡Œ**å’Œ**å®Œæ•´è½®è¾¹ç•Œ**ï¼Œä½†ä¸æ‰§è¡Œ Agentã€‚
    ///
    /// é¡ºåºå¯¹é½ TSï¼šå…ˆæŠŠæ–‡æœ¬å†™è¿›æ¨¡åž‹åŽ†å²ï¼ˆä¸‹ä¸€è½®æ¨¡åž‹è¦è¯»åˆ°ï¼‰ï¼Œå†è½ç»ˆæ€è¡Œï¼›
    /// æ–‡æœ¬ä»ç•™åœ¨ `userInput.text`ï¼ˆæ—§å®¢æˆ·ç«¯/TUI çš„é™çº§å‘ˆçŽ°ï¼‰ï¼Œæ–°å®¢æˆ·ç«¯ç”¨
    /// `workflowLaunch` å…ƒæ•°æ®ç”»è½®å°¾ run å¡ã€‚`executionKind: "controlOnly"`
    /// è®© UI ä¸ä¼šæŠŠ 0ms çš„æŽ§åˆ¶è½®å½“ä½œã€Œå·¥ä½œäº†ä¸€ç§’ã€ã€‚
    pub fn project_workflow_launch_turn(
        &self,
        turn_id: &str,
        source_command_id: &str,
        text: &str,
        meta: &Value,
    ) -> Vec<String> {
        let history_round_count = self.turn_count();
        // åˆ†æ”¯é”šç‚¹ä¸Ž `project_turn_started` åŒå£å¾„ï¼šè®°å½•æœ¬è½®ç”¨æˆ·æ¶ˆæ¯**ä¹‹å‰**çš„
        // åŽ†å²æ¡æ•°ï¼Œedit/retry æˆªæ–æ—¶æ£å¥½åˆ‡å›žè¿™é‡Œã€‚
        if let Ok(mut guard) = self.turn_history_starts.lock() {
            guard.push((turn_id.to_string(), self.history_len()));
        }
        // æŽ§åˆ¶è½®çš„æ–‡æœ¬å°±æ˜¯ç”¨æˆ·æ„å›¾ï¼šåŽ†å²è½ç›˜å¤±è´¥å¿…é¡»å‡ºå£°ï¼ˆä¸‹ä¸€è½®æ¨¡åž‹ä¼šæ¼è¯»ï¼‰ã€‚
        if let Err(error) = self.append_history(Message::text(MessageRole::User, text)) {
            eprintln!(
                "[zcode-host] workflow launch input could not be persisted \
                 ({source_command_id}): {error}"
            );
        }
        let base = self.row_base(turn_id, &format!("turn:{turn_id}"));
        let started_at = base.created_at;
        let header = rows::turn_header_row(
            &base,
            rows::TurnHeaderFields {
                origin: rows::TURN_ORIGIN_WORKFLOW_LAUNCH,
                state: "completedSuccess",
                started_at,
                source_command_id,
                history_round_count,
                file_changes: None,
                can_rewind_files: false,
                execution_kind: Some("controlOnly"),
                workflow_launch: Some(meta),
            },
        );
        self.append_row(header.clone());
        let input_base = self.row_base(turn_id, &format!("ui:{source_command_id}"));
        let input = rows::user_input_row_with_origin(
            &input_base,
            text,
            rows::TURN_ORIGIN_WORKFLOW_LAUNCH,
            source_command_id,
            None,
            Some(meta),
            &[],
        );
        self.append_row(input.clone());
        // ä¸€è½®æŽ§åˆ¶è½®åŒæ—¶è½ä¸¤è¡Œï¼šåŒä¸€æ‰¹ delta ä¿è¯è®¢é˜…è€…çœ‹åˆ°çš„è¾¹ç•Œå®Œæ•´ã€‚
        self.project_deltas(
            vec![rows::row_appended(header), rows::row_appended(input)],
            false,
        )
    }

    /// assistant æ–‡æœ¬è¡Œï¼šåˆ›å»ºï¼ˆstreamingï¼‰â†’ delta è¿½åŠ  â†’ ç»ˆæ€ upsertã€‚
    pub fn project_assistant_row(
        &self,
        turn_id: &str,
        response_id: &str,
        model: Option<&str>,
    ) -> u64 {
        let base = self.row_base(turn_id, response_id);
        let row = rows::assistant_text_row(&base, response_id, "", "streaming", model, None);
        let row_id = base.row_id;
        self.append_row(row.clone());
        self.project_deltas(vec![rows::row_appended(row)], false);
        row_id
    }

    pub fn project_assistant_delta(&self, row_id: u64, append: &str) -> Vec<String> {
        self.project_deltas(vec![rows::row_delta(row_id, "text", append)], false)
    }

    /// è¿è¡Œä¸çš„ toolCall è¡Œè¿½åŠ /æ›¿æ¢ `outputPreview`ï¼ˆTS `projectToolActivity`ï¼‰ã€‚
    /// åªåœ¨è¡Œå˜åœ¨ä¸”ä»æ˜¯ running æ—¶ç”Ÿæ•ˆï¼šç»ˆæ€è¡Œå·²ç» upsert è¿‡ï¼Œè¿Ÿåˆ°çš„è¿›åº¦å¸§
    /// ä¸èƒ½æŠŠ `outputPreview` åˆè´´å›žç»ˆæ€è¡Œä¸Šã€‚
    pub fn project_tool_preview(
        &self,
        _turn_id: &str,
        tool_call_id: &str,
        preview: Value,
    ) -> Vec<String> {
        let existing = self.rows_snapshot().into_iter().find(|row| {
            row.get("kind").and_then(Value::as_str) == Some("toolCall")
                && row.get("toolCallId").and_then(Value::as_str) == Some(tool_call_id)
                && row.get("status").and_then(Value::as_str) == Some("running")
        });
        let Some(mut row) = existing else {
            return Vec::new();
        };
        if let Some(object) = row.as_object_mut() {
            object.insert("outputPreview".to_string(), preview);
        }
        self.upsert_row(row.clone());
        self.project_deltas(vec![rows::row_upserted(row)], false)
    }

    /// reasoning è¡Œï¼šopenï¼ˆstreamingï¼‰â†’ è‹¥å¹² row.delta(path=text) â†’ ç»ˆæ€ upsertã€‚
    /// TS çš„ openReasoningRow/closeReasoningRow åŒå½¢ï¼ˆassistantResponseId å½’ç»„ï¼‰ã€‚
    pub fn project_reasoning_start(&self, turn_id: &str, response_id: &str) -> (u64, Vec<String>) {
        let base = self.row_base(turn_id, &format!("reasoning:{response_id}"));
        let row_id = base.row_id;
        let row = rows::reasoning_row(&base, response_id, "", "streaming", None);
        self.append_row(row.clone());
        (
            row_id,
            self.project_deltas(vec![rows::row_appended(row)], false),
        )
    }

    pub fn project_reasoning_delta(&self, row_id: u64, append: &str) -> Vec<String> {
        self.project_deltas(vec![rows::row_delta(row_id, "text", append)], false)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn project_reasoning_final(
        &self,
        row_id: u64,
        turn_id: &str,
        response_id: &str,
        text: &str,
        state: &str,
        duration_ms: Option<i64>,
    ) -> Vec<String> {
        let base = RowBase {
            row_id,
            turn_id: turn_id.to_string(),
            entity_id: format!("reasoning:{response_id}"),
            created_at: now_ms(),
            created_at_seq: self.next_op_seq(),
        };
        let row = rows::reasoning_row(&base, response_id, text, state, duration_ms);
        self.upsert_row(row.clone());
        self.project_deltas(vec![rows::row_upserted(row)], false)
    }

    /// toolCall è¡Œï¼šrunning â†’ ç»ˆæ€ï¼ˆsuccess/error/cancelledï¼‰ä¸¤æ¬¡æŠ•å½±ï¼›
    /// `inputText` æ˜¯æµå¼è·¯å¾„ï¼Œcontinuous æ¡£éšçª—å£ flushï¼Œç»ˆæ€ upsert æºå…¨é‡ã€‚
    #[allow(clippy::too_many_arguments)]
    pub fn project_tool_call(
        &self,
        turn_id: &str,
        tool_call_id: &str,
        tool_name: &str,
        status: &str,
        input_text: &str,
        error: Option<(&str, &str)>,
        output_text: Option<&str>,
        display: Option<Value>,
        work_id: Option<&str>,
    ) -> Vec<String> {
        // The row's locating key is `(turnId, toolCallId)`, not the global toolCallId:
        // a resumed/new turn may reuse a tool call id left behind by a previous turn,
        // and a global match would rewrite that older turn's row (and make the new
        // turn's terminal state invisible to a client that only holds the new deltas).
        let existing = self.rows_snapshot().into_iter().find(|row| {
            row.get("kind").and_then(Value::as_str) == Some("toolCall")
                && row.get("toolCallId").and_then(Value::as_str) == Some(tool_call_id)
                && row.get("turnId").and_then(Value::as_str) == Some(turn_id)
        });
        let existing_row_id = existing
            .as_ref()
            .and_then(|row| row.get("rowId").and_then(Value::as_u64));
        let started_at = existing
            .as_ref()
            .and_then(|row| row.get("startedAt").and_then(Value::as_i64))
            .unwrap_or_else(now_ms);
        let ended_at = matches!(status, "success" | "error" | "cancelled").then(now_ms);
        let approval_interaction_id = existing
            .as_ref()
            .and_then(|row| row.get("approvalInteractionId").and_then(Value::as_str))
            .filter(|_| status == "pendingApproval");
        let base = match existing_row_id {
            Some(row_id) => RowBase {
                row_id,
                turn_id: turn_id.to_string(),
                entity_id: tool_call_id.to_string(),
                created_at: now_ms(),
                created_at_seq: self.next_op_seq(),
            },
            None => self.row_base(turn_id, tool_call_id),
        };
        let row = rows::tool_call_row(
            &base,
            tool_call_id,
            tool_name,
            status,
            input_text,
            error,
            output_text,
            display,
            work_id,
            Some(started_at),
            ended_at,
            approval_interaction_id,
        );
        if existing_row_id.is_some() {
            self.upsert_row(row.clone());
            self.project_deltas(vec![rows::row_upserted(row)], false)
        } else {
            self.append_row(row.clone());
            self.project_deltas(vec![rows::row_appended(row)], false)
        }
    }

    /// æƒé™äº¤äº’æ‰“å¼€æ—¶æŠŠ running çš„ toolCall è¡Œæ”¹æˆ `pendingApproval`ï¼Œå¹¶å†™å…¥
    /// `approvalInteractionId`ï¼ˆå®¢æˆ·ç«¯æ®æ¤æŠŠå·¥å…·å¡å’Œå®¡æ‰¹å¡å…³è”ï¼‰ã€‚`startedAt`
    /// ä»ŽåŽŸè¡Œç»§æ‰¿â€”â€”å®¡æ‰¹ä¸æ˜¯é‡æ–°å¼€å§‹ï¼Œåªæ˜¯åŒä¸€ä¸ªè°ƒç”¨çš„ä¸é—´çŠ¶æ€ã€‚
    pub fn project_tool_pending_approval(
        &self,
        tool_call_id: &str,
        interaction_id: &str,
    ) -> Vec<String> {
        let existing = self.rows_snapshot().into_iter().find(|row| {
            row.get("kind").and_then(Value::as_str) == Some("toolCall")
                && row.get("toolCallId").and_then(Value::as_str) == Some(tool_call_id)
                && row.get("status").and_then(Value::as_str) == Some("running")
        });
        let Some(mut row) = existing else {
            return Vec::new();
        };
        if let Some(object) = row.as_object_mut() {
            object.insert("status".to_string(), json!("pendingApproval"));
            object.insert("approvalInteractionId".to_string(), json!(interaction_id));
            if !object.contains_key("startedAt") {
                object.insert("startedAt".to_string(), json!(now_ms()));
            }
        }
        self.upsert_row(row.clone());
        self.project_deltas(vec![rows::row_upserted(row)], false)
    }

    pub fn project_assistant_final(
        &self,
        row_id: u64,
        response_id: &str,
        text: &str,
        state: &str,
        model: Option<&str>,
        throughput: Option<&Value>,
    ) -> Vec<String> {
        let turn_id = self
            .rows_snapshot()
            .iter()
            .find(|row| row.get("rowId").and_then(Value::as_u64) == Some(row_id))
            .and_then(|row| {
                row.get("turnId")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_default();
        let base = RowBase {
            row_id,
            entity_id: response_id.to_string(),
            turn_id,
            created_at: now_ms(),
            created_at_seq: self.next_op_seq(),
        };
        let row = rows::assistant_text_row(&base, response_id, text, state, model, throughput);
        self.upsert_row(row.clone());
        self.project_deltas(vec![rows::row_upserted(row)], true)
    }
}

/// è¡Œçš„ kind åˆ¤å®šï¼ˆé¿å…å„å¤„é‡å¤å—é¢é‡æ¯”è¾ƒï¼‰ã€‚
fn row_kind_is(row: &Value, kind: &str) -> bool {
    row.get("kind").and_then(Value::as_str) == Some(kind)
}

/// è¢«æˆªæŽ‰è¡Œé‡Œæ¶‰åŠçš„ turnId é›†åˆã€‚
fn dropped_turn_ids(rows: &[Value]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for row in rows {
        if let Some(turn_id) = row.get("turnId").and_then(Value::as_str) {
            if !ids.iter().any(|existing| existing == turn_id) {
                ids.push(turn_id.to_string());
            }
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::SessionMeta;
    use crate::store::TranscriptStore;
    use nc_code_provider::request::{ContentPart, MessageRole};

    /// æµ‹è¯• store æ ¹ç›®å½•å¸¦ pid åŽç¼€ï¼š`--test-threads` å¹¶è¡Œè·‘åŒä¸€äºŒè¿›åˆ¶æ—¶ï¼Œå›ºå®šåå—
    /// ä¼šäº’ç›¸ `remove_dir_all`ï¼ˆè¿™æ£æ˜¯æ—§ç‰ˆæŠŠå´©æºƒæ®‹ç•™é™é»˜æ¸…æŽ‰çš„éšæ‚£ï¼‰ã€‚
    fn test_store(id: &str) -> TranscriptStore {
        TranscriptStore::new(
            std::env::temp_dir().join(format!("zcode-host-test-{id}-{}", std::process::id())),
        )
    }

    fn test_hook_admission(id: &str) -> Arc<crate::workspace_hooks::WorkspaceHookAdmission> {
        // æµ‹è¯•ä¸è¯»å·¥ä½œåŒºï¼šç©ºå¿«ç…§ + ç‹¬ç«‹å°è´¦æ–‡ä»¶ï¼Œè¯„å®¡æµç¨‹ä¿æŒ idleã€‚
        let base = std::env::temp_dir().join(format!("hook-admission-{id}"));
        let store = std::sync::Arc::new(crate::workspace_hooks::TrustStore::new(
            base.join(crate::workspace_hooks::TRUST_STORE_FILE),
        ));
        std::sync::Arc::new(crate::workspace_hooks::WorkspaceHookAdmission::new(
            base,
            format!("/ws/{id}"),
            id.to_string(),
            store,
        ))
    }

    fn test_session(id: &str) -> Arc<Session> {
        let store = test_store(id);
        let _ = std::fs::remove_dir_all(store.session_dir(id));
        // ä¸Ž `create_session` åŒä¸€å½¢çŠ¶ï¼štranscript.jsonl å¿…é¡»å…ˆå˜åœ¨ï¼Œå¦åˆ™ç¬¬ä¸€æ¬¡
        // è¿½åŠ ä¼šå› æ–‡ä»¶ç¼ºå¤±å¤±è´¥ï¼ˆUnix) æˆ–ä¾èµ– append åˆ›å»ºï¼ˆWindowsï¼‰â€”â€”ä¸¤ç§å¹³å°
        // è¡Œä¸ºä¸ä¸€è‡´æ£æ˜¯è¿™é‡Œè¦æ¶ˆççš„ã€‚
        store
            .create_session(&SessionMeta {
                session_id: id.to_string(),
                title: String::new(),
                title_source: "default".to_string(),
                log_epoch: "epoch-1".to_string(),
                revision: 0,
                workspace_identity: format!("/ws/{id}"),
                created_at: 0,
                updated_at: 0,
                task_type: None,
                parent_session_id: None,
                plan_previous_mode: String::new(),
                followup_mode: "queue".to_string(),
                collaboration_mode: "build".to_string(),
                provider: String::new(),
                model: String::new(),
                thought: String::new(),
                goal: None,
                full_access_granted: false,
            })
            .expect("create session dir");
        Session::new(SessionInit {
            id: id.to_string(),
            workspace_root: std::env::temp_dir().join(format!("ws-{id}")),
            workspace_identity: format!("/ws/{id}"),
            created_at: 0,
            updated_at: 0,
            task_type: None,
            parent_session_id: None,
            log_epoch: "epoch-1".to_string(),
            title: String::new(),
            title_source: "default".to_string(),
            rows: Vec::new(),
            revision: 0,
            transcript_acks: HashMap::new(),
            next_row_id: 0,
            history: Vec::new(),
            turn_history_starts: Vec::new(),
            file_changes: Vec::new(),
            followup_mode: "queue".to_string(),
            collaboration_mode: "build".to_string(),
            provider: String::new(),
            model: String::new(),
            thought: String::new(),
            goal: None,
            full_access_granted: false,
            hooks: test_hook_admission(id),
            store,
        })
    }

    #[test]
    fn rows_assigned_to_no_subscriber_are_buffered_not_emitted() {
        let session = test_session("monotonic");
        let lines = session.project_user_input("t1", "a", "cmd-1", "c1");
        assert!(
            lines.is_empty(),
            "no subscriber: projection is buffered, not emitted"
        );
        let rows = session.rows_snapshot();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["rowId"], json!(1));
    }

    #[test]
    fn set_phase_rejects_values_outside_schema_enum() {
        let session = test_session("phase");
        assert_eq!(session.phase(), "draft");
        // "idle" ä¸åœ¨ sessionPhaseSchema é—é›†é‡Œï¼ˆæ—§ run_compact ä¼šå†™å®ƒï¼‰ã€‚
        session.set_phase("idle");
        assert_eq!(session.phase(), "draft", "invalid phase must be rejected");
        session.set_phase("running");
        assert_eq!(session.phase(), "running");
        for valid in [
            "prewarming",
            "completedSuccess",
            "completedInterrupted",
            "error",
            "draft",
        ] {
            session.set_phase(valid);
            assert_eq!(session.phase(), valid);
        }
    }

    #[test]
    fn resubscribing_same_id_replaces_and_does_not_double_emit() {
        let session = test_session("resub");
        let id = "conn:conversation/resub".to_string();
        session.add_subscriber(id.clone(), DeliveryProfileName::Continuous);
        session.add_subscriber(id, DeliveryProfileName::Continuous);
        let lines = session.project_deltas(
            vec![json!({"op": "state.updated", "patch": {"revision": 1}})],
            true,
        );
        assert_eq!(
            lines.len(),
            1,
            "re-subscribing the same id must replace, not duplicate the subscriber"
        );
    }

    #[test]
    fn assistant_stream_then_final_is_idempotent() {
        let session = test_session("stream");
        session.project_user_input("t1", "hi", "cmd-1", "c1");
        let row_id = session.project_assistant_row("t1", "resp-1", Some("m"));
        session.project_assistant_delta(row_id, "he");
        session.project_assistant_delta(row_id, "llo");
        session.project_assistant_final(row_id, "resp-1", "hello", "complete", Some("m"), None);
        let rows = session.rows_snapshot();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1]["text"], json!("hello"));
        assert_eq!(rows[1]["state"], json!("complete"));
    }

    #[test]
    fn rows_range_is_bounded() {
        let session = test_session("range");
        for index in 0..5 {
            session.project_user_input("t1", &format!("m{index}"), "cmd", "c1");
        }
        assert_eq!(session.rows_range(Some(2), None, None).len(), 4);
        assert_eq!(session.rows_range(None, Some(2), None).len(), 2);
    }

    // â”€â”€ session memoryï¼ˆspecs/rust-native-crates.md S3 è§„åˆ™ 1-4ï¼‰â”€â”€

    #[test]
    fn history_accumulates_across_turns_instead_of_restarting() {
        let session = test_session("history-accumulates");
        for text in ["turn one", "answer one", "turn two"] {
            let role = if text == "answer one" {
                MessageRole::Assistant
            } else {
                MessageRole::User
            };
            session
                .append_history(Message::text(role, text))
                .expect("append");
        }

        // è§„åˆ™ 1ï¼šç¬¬äºŒè½®çš„å¿«ç…§å¿…é¡»å¸¦ä¸Šç¬¬ä¸€è½®çš„é—®ç”ï¼Œè€Œä¸æ˜¯åªå‰©æœ€åŽä¸€æ¡è¾“å…¥ã€‚
        let snapshot = session.history_snapshot().expect("history readable");
        assert_eq!(snapshot.len(), 3);
        let texts: Vec<String> = snapshot
            .iter()
            .map(|message| {
                message
                    .parts
                    .iter()
                    .map(|part| match part {
                        ContentPart::Text { text } => text.clone(),
                        _ => String::new(),
                    })
                    .collect::<String>()
            })
            .collect();
        assert_eq!(texts, vec!["turn one", "answer one", "turn two"]);
    }

    #[test]
    fn history_survives_restart_via_transcript_replay() {
        let session = test_session("history-restart");
        session
            .append_history(Message::text(MessageRole::User, "remember this"))
            .expect("append user");
        let mut with_tool = Message::text(MessageRole::Tool, "wrote 3 bytes");
        with_tool.tool_call_id = Some("toolu_1".to_string());
        session.append_history(with_tool).expect("append tool");
        session
            .append_history(Message::text(MessageRole::Assistant, "done"))
            .expect("append assistant");

        // è§„åˆ™ 2/4ï¼šé‡æ–°æ‰“å¼€ store å¿…é¡»é€å—æ®µè¿˜åŽŸåŒä¸€ä»½åŽ†å²ï¼ˆå« tool_call_idï¼‰ï¼Œ
        // å¦åˆ™é‡å¯åŽæ¨¡åž‹ä¼šä¸¢æŽ‰å·¥å…·é…å¯¹ã€‚
        let replayed = test_store("history-restart")
            .load_transcript("history-restart")
            .expect("transcript replay")
            .history;
        assert_eq!(replayed.len(), 3);
        assert_eq!(replayed[0].role, MessageRole::User);
        assert_eq!(replayed[1].role, MessageRole::Tool);
        assert_eq!(
            replayed[1].tool_call_id.as_deref(),
            Some("toolu_1"),
            "tool_call_id must survive the roundtrip"
        );
        assert_eq!(replayed[2].role, MessageRole::Assistant);
    }

    /// åˆ†æ”¯æˆªæ–å¿…é¡»æŠŠ**è¢«æˆªæŽ‰é‚£ä¸€è½®è‡ªå·±çš„é”šç‚¹**ä¹Ÿåˆ æŽ‰ã€‚
    ///
    /// WHY è¿™æ¡ç”¨ä¾‹å˜åœ¨ï¼šç›®æ ‡è½®çš„èµ·å§‹ç‚¹æ£å¥½ç‰äºŽä¿ç•™é•¿åº¦ `history_keep`ï¼Œæ—©å…ˆåªç”¨
    /// `start < history_keep` è¿‡æ»¤ä¼šæŠŠå®ƒçš„é”šç‚¹ç•™ä¸‹ï¼›ä¸‹ä¸€æ¬¡ edit/retry äºŽæ˜¯ä¼šå¯¹ä¸€ä¸ª
    /// å·²ç»ä¸å˜åœ¨çš„è½®åšæˆªæ–ï¼ŒåŽ†å²ä¼šè¢«åˆ‡åˆ°é”™è¯¯ä½ç½®ï¼ˆå›žæ”¾ä¾§åŒä¸€ bug ç”±
    /// `benches::replay_transcript_after_branch_cut` é’‰ä½ï¼‰ã€‚
    /// å°è´¦çš„ä¸¤æ¡ durable æ€§è´¨ï¼šéš transcript è½ç›˜ï¼ˆé‡å¯åŽè¿˜èƒ½ rewindï¼‰ï¼Œ
    /// å¹¶ä¸”åˆ†æ”¯æˆªæ–æ—¶**ç£ç›˜ä¸Žå†…å˜ä¸€èµ·è£**ï¼ˆå¦åˆ™é‡å¯ä¼šæŠŠå·²æ”¾å¼ƒçš„è½®æ¬¡åˆå˜æˆå¯å›žæ»šï¼‰ã€‚
    #[test]
    fn file_ledger_is_durable_and_pruned_with_the_branch() {
        let session = test_session("ledger-durable");
        for (index, (turn_id, command_id, path)) in
            [("t1", "cmd-1", "a.txt"), ("t2", "cmd-2", "b.txt")]
                .iter()
                .enumerate()
        {
            session.project_turn_started(turn_id, command_id, rows::TURN_ORIGIN_USER_INPUT, "");
            session.project_user_input(turn_id, &format!("q{index}"), command_id, "c1");
            session
                .append_history(Message::text(MessageRole::User, format!("q{index}")))
                .expect("history");
            session
                .file_ledger()
                .record(crate::file_ledger::FileChangeRecord {
                    turn_id: turn_id.to_string(),
                    tool_call_id: format!("call-{turn_id}"),
                    tool_name: "Write".to_string(),
                    path: path.to_string(),
                    existed_before: false,
                    before_content: None,
                    after_content: Some("written".to_string()),
                    additions: 1,
                    deletions: 0,
                })
                .expect("ledger record persists");
        }

        let transcript = session
            .store
            .load_transcript(&session.id)
            .expect("transcript readable");
        assert_eq!(
            transcript.file_changes.len(),
            2,
            "æ¯ä¸€è½®çš„æ–‡ä»¶å˜æ›´éƒ½å¿…é¡»è½è¿› transcript"
        );
        assert_eq!(transcript.turn_history_starts.len(), 2);

        // æˆªæŽ‰ç¬¬äºŒè½®ï¼ˆå®ƒçš„ turnHeader æ˜¯ rowId 2ï¼ŒåŽ†å²ä¿ç•™ 1 æ¡ï¼‰ã€‚
        let header_t2 = transcript
            .rows
            .iter()
            .find(|row| {
                row.get("kind").and_then(Value::as_str) == Some("turnHeader")
                    && row.get("turnId").and_then(Value::as_str) == Some("t2")
            })
            .and_then(|row| row.get("rowId").and_then(Value::as_u64))
            .expect("t2 header");
        session.truncate_branch(header_t2, 1).expect("truncate");

        let after = session
            .store
            .load_transcript(&session.id)
            .expect("transcript readable");
        assert_eq!(
            after.file_changes.len(),
            1,
            "è¢«æˆªæ–è½®æ¬¡çš„æ–‡ä»¶è®°å½•å¿…é¡»ä»Žç£ç›˜æ¶ˆå¤±ï¼Œå¦åˆ™é‡å¯åŽåˆå˜æˆå¯å›žæ»š"
        );
        assert_eq!(after.file_changes[0].turn_id, "t1");
        assert_eq!(
            session.file_ledger().for_turn("t2").len(),
            0,
            "å†…å˜åŒæ ·è£æŽ‰"
        );
        assert_eq!(session.file_ledger().for_turn("t1").len(), 1);

        // å†·æ¢å¤ï¼šä»Ž transcript é‡å»ºçš„ä¼šè¯å¿…é¡»å¸¦å›žå‰©ä¸‹çš„é‚£æ¡è®°å½•ä¸Žé”šç‚¹ã€‚
        let resumed = Session::new(SessionInit {
            id: session.id.clone(),
            workspace_root: session.workspace_root.clone(),
            workspace_identity: session.workspace_identity.clone(),
            created_at: session.created_at(),
            updated_at: session.updated_at(),
            task_type: session.task_type(),
            parent_session_id: session.parent_session_id(),
            log_epoch: session.log_epoch(),
            title: String::new(),
            title_source: "default".to_string(),
            rows: after.rows,
            revision: 0,
            transcript_acks: HashMap::new(),
            next_row_id: 4,
            history: after.history,
            turn_history_starts: after.turn_history_starts,
            file_changes: after.file_changes,
            followup_mode: "queue".to_string(),
            collaboration_mode: "build".to_string(),
            provider: String::new(),
            model: String::new(),
            thought: String::new(),
            goal: None,
            full_access_granted: false,
            hooks: test_hook_admission("resume"),
            store: session.store.clone(),
        });
        assert_eq!(resumed.file_ledger().records().len(), 1);
        assert_eq!(
            resumed
                .file_ledger()
                .summary_for_turn("t1")
                .map(|s| s.files),
            Some(1),
            "é‡å¯åŽä»èƒ½ç®—å‡ºè¯¥è½®æ”¹äº† 1 ä¸ªæ–‡ä»¶ï¼ˆrewind çš„é—¨ç¦ä¾èµ–å®ƒï¼‰"
        );
    }

    #[test]
    fn truncate_branch_prunes_the_truncated_turn_anchor() {
        let session = test_session("branch-prune");
        // ä¸¤è½®ï¼Œæ¯è½® 2 æ¡åŽ†å²ã€‚
        for (turn_id, command_id, text) in [
            ("t1", "cmd-1", "question one"),
            ("t2", "cmd-2", "question two"),
        ] {
            session.project_turn_started(turn_id, command_id, rows::TURN_ORIGIN_USER_INPUT, "");
            session.project_user_input(turn_id, text, command_id, "c1");
            session
                .append_history(Message::text(MessageRole::User, text))
                .expect("history");
            session
                .append_history(Message::text(MessageRole::Assistant, "answer"))
                .expect("history");
        }
        assert_eq!(
            session.turn_history_snapshot(),
            vec![("t1".to_string(), 0usize), ("t2".to_string(), 2usize)]
        );
        let header_t2 = session
            .rows_snapshot()
            .iter()
            .find(|row| {
                row.get("kind").and_then(Value::as_str) == Some("turnHeader")
                    && row.get("turnId").and_then(Value::as_str) == Some("t2")
            })
            .and_then(|row| row.get("rowId").and_then(Value::as_u64))
            .expect("t2 header row");

        session.truncate_branch(header_t2, 2).expect("truncate");

        assert_eq!(
            session.turn_history_snapshot(),
            vec![("t1".to_string(), 0usize)],
            "the truncated turn must not leave an anchor behind"
        );
        assert_eq!(
            session.history_len(),
            2,
            "history cut back to the kept prefix"
        );
        let surviving_turns: Vec<String> = session
            .rows_snapshot()
            .iter()
            .filter(|row| row.get("kind").and_then(Value::as_str) == Some("turnHeader"))
            .filter_map(|row| row.get("turnId").and_then(Value::as_str))
            .map(str::to_string)
            .collect();
        assert_eq!(surviving_turns, vec!["t1".to_string()]);
        // ç£ç›˜ä¾§åŒæ ·åªå‰© t1ï¼šå†·æ¢å¤ä¸ä¼šæŠŠå·²æ”¾å¼ƒçš„åˆ†æ”¯æ”¾å›žæ¥ï¼ˆå›žæ”¾è£å‰ªä¸Žå†…å˜è£å‰ª
        // å¿…é¡»æ˜¯åŒä¸€æ¡è§„åˆ™ï¼Œå¦åˆ™ç¬¬äºŒæ¬¡ edit ä¼šæ‹¿åˆ°ä¸€ä¸ªåªåœ¨ç£ç›˜ä¸Šå˜åœ¨çš„è½®ï¼‰ã€‚
        let transcript = session
            .store
            .load_transcript(&session.id)
            .expect("transcript readable");
        assert_eq!(
            transcript.turn_history_starts,
            vec![("t1".to_string(), 0usize)],
            "replay must prune the truncated turn's anchor as well"
        );
        assert_eq!(
            transcript.history.len(),
            2,
            "durable history cut to the prefix"
        );
        assert_eq!(
            transcript
                .rows
                .iter()
                .filter(|row| row.get("kind").and_then(Value::as_str) == Some("turnHeader"))
                .count(),
            1,
            "only the surviving turn's header is replayed"
        );
    }

    #[test]
    fn replace_history_is_the_only_way_messages_disappear() {
        let session = test_session("history-replace");
        for text in ["a", "b", "c"] {
            session
                .append_history(Message::text(MessageRole::User, text))
                .expect("append");
        }
        session
            .replace_history(&[Message::text(MessageRole::User, "summary")])
            .expect("replace");
        let snapshot = session.history_snapshot().expect("history readable");
        assert_eq!(snapshot.len(), 1, "compaction replaced the whole history");

        // æ›¿æ¢ä¹‹åŽçš„æ–°æ¶ˆæ¯ç»§ç»è¿½åŠ åœ¨åŽ‹ç¼©ç»“æžœä¹‹åŽã€‚
        session
            .append_history(Message::text(MessageRole::User, "next"))
            .expect("append after compaction");
        assert_eq!(session.history_snapshot().expect("readable").len(), 2);
    }

    /// çœŸæ£æ‰“ä¸ fail-closed åˆ†æ”¯ï¼ˆreview MINOR-1ï¼šæ—§ç”¨ä¾‹åªæ–è¨€äº†æˆåŠŸè·¯å¾„ï¼Œ
    /// äºŽæ˜¯ MAJOR-1 æ‰èƒ½ä¸€è·¯æºœè¿‡ï¼‰ã€‚
    ///
    /// é€ çœŸå®žçš„å†™å¤±è´¥ï¼šåˆ æŽ‰ `transcript.jsonl`â€”â€”`append_entry` ç”¨ `.append(true)`
    /// ä¸”**æ²¡æœ‰** `.create(true)`ï¼Œæ–‡ä»¶ç¼ºå¤±æ—¶æ¯æ¬¡å†™éƒ½å¤±è´¥ã€‚æ–è¨€ä¸‰ä»¶äº‹ï¼š
    /// å†™è¿”å›ž Errï¼ˆè°ƒç”¨æ–¹èƒ½ fail-closedï¼‰ã€æ¶ˆæ¯**ä¸**è¿›å†…å˜ã€å†…å˜ä¸åç¦»ç£ç›˜ã€‚
    #[test]
    fn failed_history_write_reports_error_and_keeps_memory_in_sync_with_disk() {
        let session = test_session("history-write-fail");
        let store = test_store("history-write-fail");
        let transcript_path = store
            .session_dir("history-write-fail")
            .join("transcript.jsonl");
        std::fs::remove_file(&transcript_path).expect("remove transcript to force a write failure");

        let result = session.append_history(Message::text(MessageRole::User, "never stored"));
        assert!(
            result.is_err(),
            "a failed durable append must be observable so the turn can fail closed"
        );
        assert!(
            session.history_snapshot().expect("readable").is_empty(),
            "a message that never reached disk must not enter memory"
        );
        // ç¼ºå¤±æ–‡ä»¶çŽ°åœ¨èµ°å®¹é”™é€šè·¯ï¼šè¿”å›žç©º transcript ä½†**å¸¦** skipped_linesï¼Œ
        // è¿™æ · resume çš„è¯Šæ–æ‰ä¼šå“ï¼ˆreview round2 MAJOR-2 çš„ç¬¬äºŒæ‰‡é—¨ï¼‰ã€‚
        let replayed = store
            .load_transcript("history-write-fail")
            .expect("load must not fail wholesale");
        assert!(
            replayed.history.is_empty(),
            "nothing was ever written, so nothing replays"
        );
        assert_eq!(
            replayed.skipped_lines.len(),
            1,
            "a missing transcript must be reported, not silent: {:?}",
            replayed.skipped_lines
        );
    }

    /// åŽ‹ç¼©å†™å¤±è´¥å¿…é¡»å¯è§‚æµ‹ï¼ˆreview round2 NEW MAJOR-Aï¼‰ï¼š`replace_history` ä¸Ž
    /// `append_history` æ˜¯åŒä¸€æ¡ä¸å˜é‡çš„ä¸¤ä¸ªå‡ºå£ï¼Œé™é»˜åžæŽ‰ä¼šè®©ç£ç›˜æ°¸ä¹…åœåœ¨
    /// åŽ‹ç¼©å‰çš„åŽ†å²ã€å†…å˜åœåœ¨åŽ‹ç¼©åŽï¼Œä¸¤è€…åˆ†å‰ä¸”æ— ä¿¡å·ã€‚
    #[test]
    fn failed_replace_history_reports_error_and_keeps_memory_in_sync() {
        let session = test_session("history-replace-fail");
        let store = test_store("history-replace-fail");
        session
            .append_history(Message::text(MessageRole::User, "one"))
            .expect("append");
        std::fs::remove_file(
            store
                .session_dir("history-replace-fail")
                .join("transcript.jsonl"),
        )
        .expect("remove transcript to force a write failure");

        let result = session.replace_history(&[Message::text(MessageRole::User, "summary")]);
        assert!(
            result.is_err(),
            "a failed compaction write must be observable"
        );
        assert_eq!(
            session.history_snapshot().expect("readable").len(),
            1,
            "memory must keep the pre-compaction history that disk still has"
        );
    }

    /// åŽ†å²é”ä¸æ¯’å¿…é¡»**å¤±è´¥**è€Œä¸æ˜¯è¿”å›žç©ºåŽ†å²ï¼ˆreview round2 MINOR-Cï¼‰ï¼š
    /// è¿”å›ž `Vec::new()` ä¼šè®© turn æ‹¿ç©ºä¸Šä¸‹æ–‡åŽ»è¯·æ±‚æ¨¡åž‹â€”â€”æ£æ˜¯è¿™æ¡é˜²çº¿è¦é˜²çš„äº‹ã€‚
    #[test]
    fn poisoned_history_lock_fails_instead_of_fabricating_empty_history() {
        use std::sync::Mutex;

        // ç›´æŽ¥æµ‹è¢«æ¯’åŒ–çš„ Mutex ä¸Šçš„å–å€¼å½¢çŠ¶ã€‚`Mutex` ä¸å¯é‡å…¥ï¼Œæ‰€ä»¥åœ¨**å¦ä¸€ä¸ªçº¿ç¨‹**é‡Œ
        // panicâ€”â€”åŒä¸€çº¿ç¨‹ç¬¬äºŒæ¬¡ `lock()` æ˜¯é˜»å¡žç‰å¾…è€Œä¸æ˜¯æ¯’åŒ–ï¼Œç”¨ä¾‹ä¼šæ»é”ï¼ˆç¬¬ä¸€ç‰ˆå°±
        // æ˜¯è¿™ä¹ˆæŒ‚ä½çš„ï¼‰ã€‚
        let poisoned: Arc<Mutex<Vec<Message>>> = Arc::new(Mutex::new(Vec::new()));
        let for_panic = Arc::clone(&poisoned);
        let handle = std::thread::spawn(move || {
            let _guard = for_panic.lock().expect("lock in panicking thread");
            panic!("poison the history lock on purpose");
        });
        assert!(handle.join().is_err(), "the thread must have panicked");
        // è¿™æ£æ˜¯ `Session::history_snapshot` çš„å–å€¼å½¢çŠ¶ï¼šä¸æ¯’ â†’ Errï¼Œç»ä¸æ˜¯ç©ºåŽ†å²
        // ï¼ˆç©ºåŽ†å²ä¼šè®© turn æ‹¿é›¶ä¸Šä¸‹æ–‡åŽ»è¯·æ±‚æ¨¡åž‹ï¼‰ã€‚
        assert!(poisoned.lock().map(|guard| guard.clone()).is_err());
    }

    /// å®¹é”™å›žæ”¾ï¼ˆreview MAJOR-2ï¼‰ï¼šä¸€è¡Œåã€å…¶ä½™å¥½æ—¶ï¼Œåè¡Œè¢«è·³è¿‡å¹¶è®¡æ•°ï¼Œ**ä¸**
    /// é™é»˜æ¸…ç©ºæ•´ä»½åŽ†å²ã€‚
    #[test]
    fn corrupt_line_is_skipped_and_counted_instead_of_erasing_history() {
        let session = test_session("history-tolerate");
        let store = test_store("history-tolerate");
        session
            .append_history(Message::text(MessageRole::User, "first"))
            .expect("append first");
        session
            .append_history(Message::text(MessageRole::Assistant, "second"))
            .expect("append second");

        // è¿½åŠ ä¸€è¡Œæˆªæ–çš„ JSONï¼ˆæ¨¡æ‹Ÿå´©æºƒå†™åˆ°ä¸€åŠï¼‰ï¼Œå†è¿½åŠ ä¸€è¡Œæœªæ¥æ ‡ç¾çš„æ¡ç›®
        // ï¼ˆæ¨¡æ‹Ÿæ—§äºŒè¿›åˆ¶è¯»æ–°ç‰ˆæœ¬å†™çš„æ–‡ä»¶ï¼‰ã€‚
        let path = store
            .session_dir("history-tolerate")
            .join("transcript.jsonl");
        let mut raw = std::fs::read_to_string(&path).expect("read transcript");
        raw.push_str("{\"t\":\"history\",\"message\":{\"role\":\"user\",\n");
        raw.push_str("{\"t\":\"futureThingFromANewerBinary\",\"payload\":{}}\n");
        std::fs::write(&path, raw).expect("write corrupt lines");

        let replayed = store
            .load_transcript("history-tolerate")
            .expect("replay must not fail wholesale");
        assert_eq!(
            replayed.history.len(),
            2,
            "the two intact messages must survive: {:?}",
            replayed.history
        );
        assert_eq!(
            replayed.skipped_lines.len(),
            2,
            "both bad lines must be reported, not swallowed: {:?}",
            replayed.skipped_lines
        );
    }

    /// å®¹é”™å›žæ”¾ + åŽ‹ç¼©çš„ç»„åˆï¼šåŽ‹ç¼©äº‹ä»¶ä¹‹åŽå‡ºçŽ°åè¡Œæ—¶ï¼Œ**ä¸èƒ½**æŠŠåŽ‹ç¼©å‰çš„æ—§æ¶ˆæ¯
    /// å¤æ´»ï¼ˆé‚£ä¼šæ˜¯ä¸€æ¡ã€Œçœ‹èµ·æ¥åˆç†ä½†å·²ç»ä½œåºŸã€çš„åŽ†å²ï¼Œæ¯”ä¸¢æ¶ˆæ¯æ›´å±é™©ï¼‰ã€‚
    #[test]
    fn corrupt_line_after_compaction_does_not_resurrect_pre_compaction_history() {
        let session = test_session("history-compact-corrupt");
        let store = test_store("history-compact-corrupt");
        for text in ["old one", "old two", "old three"] {
            session
                .append_history(Message::text(MessageRole::User, text))
                .expect("append");
        }
        session
            .replace_history(&[
                Message::text(MessageRole::User, "summary of old three"),
                Message::text(MessageRole::User, "current"),
            ])
            .expect("replace history");

        let path = store
            .session_dir("history-compact-corrupt")
            .join("transcript.jsonl");
        let mut raw = std::fs::read_to_string(&path).expect("read transcript");
        raw.push_str("{\"t\":\"history\",\"message\":{\"role\":\"user\",\n");
        std::fs::write(&path, raw).expect("write corrupt line");

        let replayed = store
            .load_transcript("history-compact-corrupt")
            .expect("replay must not fail wholesale");
        assert_eq!(
            replayed.skipped_lines.len(),
            1,
            "the corrupt line is reported"
        );
        let texts: Vec<String> = replayed
            .history
            .iter()
            .flat_map(|message| message.parts.iter())
            .filter_map(|part| match part {
                ContentPart::Text { text } => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            vec!["summary of old three", "current"],
            "compaction must stay applied; pre-compaction messages must not come back"
        );
    }

    /// CRLF å®¹å¿ï¼šWindows ç¼–è¾‘å™¨å†™å‡ºçš„ transcript è¡Œæœ«å¸¦ `\\r` æ—¶ï¼Œè¡Œä»èƒ½è¢«æ£ç¡®è§£æžï¼Œ
    /// ä¸” `skipped_lines` ä¸ºç©ºï¼ˆä¸æ˜¯æŠŠæ•´è¡Œå½“æˆæŸåï¼‰ã€‚
    #[test]
    fn crlf_terminated_lines_are_parsed_not_counted_as_corrupt() {
        let store = test_store("crlf-lines");
        let meta = SessionMeta {
            session_id: "crlf-lines".to_string(),
            title: String::new(),
            title_source: "default".to_string(),
            log_epoch: "epoch".to_string(),
            revision: 0,
            workspace_identity: "/tmp/ws".to_string(),
            created_at: 0,
            updated_at: 0,
            task_type: None,
            parent_session_id: None,
            plan_previous_mode: String::new(),
            followup_mode: "queue".to_string(),
            collaboration_mode: "build".to_string(),
            provider: String::new(),
            model: String::new(),
            thought: String::new(),
            goal: None,
            full_access_granted: false,
        };
        store.create_session(&meta).expect("create session");

        // æ‰‹å·¥å†™å…¥å¸¦ CRLF çš„ transcriptï¼ˆæ¨¡æ‹Ÿ Windows ç¼–è¾‘å™¨ï¼‰ã€‚
        let path = store.session_dir("crlf-lines").join("transcript.jsonl");
        let line = "{\"t\":\"row\",\"row\":{\"rowId\":1,\"kind\":\"x\"}}\r\n";
        std::fs::write(&path, line).expect("write crlf transcript");

        let transcript = store.load_transcript("crlf-lines").expect("replay");
        assert!(
            transcript.skipped_lines.is_empty(),
            "CRLF line must not be counted as corrupt: {:?}",
            transcript.skipped_lines
        );
        assert_eq!(transcript.rows.len(), 1, "the row must be recovered");
    }

    #[test]
    fn usage_report_matches_the_protocol_shape_and_counts_requests() {
        let session = test_session("usage-report");
        assert_eq!(session.usage_report()["modelRequestCount"], json!(0));
        session.record_model_request();
        session.record_model_request();
        session.record_model_error();
        session.accumulate_usage(&json!({
            "inputTokens": 10,
            "outputTokens": 4,
            "reasoningTokens": 3,
            "cacheReadTokens": 2,
            "cacheWriteTokens": 1,
        }));
        session.accumulate_usage(&json!({"inputTokens": 5, "outputTokens": 1}));
        let report = session.usage_report();
        assert_eq!(report["sessionId"], json!(session.id));
        assert_eq!(report["inputTokens"], json!(15));
        assert_eq!(report["outputTokens"], json!(5));
        assert_eq!(report["reasoningTokens"], json!(3));
        assert_eq!(report["cacheReadTokens"], json!(2));
        assert_eq!(report["cacheCreationTokens"], json!(1));
        assert_eq!(report["totalTokens"], json!(20));
        assert_eq!(report["modelRequestCount"], json!(2));
        assert_eq!(report["modelErrorCount"], json!(1));
        assert_eq!(report["inputBaselineBySource"], json!({}));
    }

    #[test]
    fn usage_accumulates_across_rounds_instead_of_overwriting() {
        let session = test_session("usage-acc");
        session.accumulate_usage(&json!({
            "inputTokens": 10, "outputTokens": 2, "cacheReadTokens": 1, "cacheWriteTokens": 0
        }));
        session.accumulate_usage(&json!({
            "inputTokens": 5, "outputTokens": 3, "cacheReadTokens": 0, "cacheWriteTokens": 4
        }));
        let usage = session.usage();
        assert_eq!(usage["cumulative"]["inputTokens"], json!(15));
        assert_eq!(usage["cumulative"]["outputTokens"], json!(5));
        assert_eq!(usage["cumulative"]["cacheReadTokens"], json!(1));
        assert_eq!(usage["cumulative"]["cacheWriteTokens"], json!(4));
        assert_eq!(usage["contextWindow"], Value::Null);
    }

    #[test]
    fn assistant_feedback_sets_clears_and_rejects_wrong_kind() {
        let session = test_session("feedback");
        session.append_row(json!({
            "rowId": 7, "kind": "assistantText", "text": "hi", "state": "complete"
        }));
        // è®¾ç½® like
        session
            .apply_assistant_feedback(7, Some("like"))
            .expect("assistantText row accepts feedback");
        let row = session
            .rows_snapshot()
            .into_iter()
            .find(|row| row["rowId"] == json!(7))
            .expect("row present");
        assert_eq!(row["feedback"], json!("like"));

        // null â†’ æ¸…é™¤å—æ®µ
        session
            .apply_assistant_feedback(7, None)
            .expect("null clears feedback");
        let row = session
            .rows_snapshot()
            .into_iter()
            .find(|row| row["rowId"] == json!(7))
            .expect("row present");
        assert!(row.get("feedback").is_none(), "feedback must be removed");

        // éž assistantText â†’ æ‹’ç»
        session.append_row(json!({"rowId": 8, "kind": "userInput", "text": "x"}));
        assert!(session.apply_assistant_feedback(8, Some("like")).is_err());

        // ä¸å˜åœ¨çš„è¡Œ â†’ æ‹’ç»
        assert!(session.apply_assistant_feedback(999, Some("like")).is_err());
    }
}
