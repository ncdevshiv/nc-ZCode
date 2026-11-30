//! Turn æ‰§è¡Œï¼šadmission â†’ context è£…é… â†’ æ¨¡åž‹/å·¥å…·å¾ªçŽ¯ â†’ settle çš„å®Œæ•´ç”Ÿå‘½å‘¨æœŸã€‚
//!
//! ä¸Ž TS runtime çš„å…³ç³»ï¼ˆspecs/rust-native-crates.md S3 éªŒæ”¶ï¼‰ï¼šæœ¬ increment çš„
//! turn æ˜¯ã€Œå¤šå›žåˆ agent å¾ªçŽ¯ã€â€”â€”æ¨¡åž‹å›žåˆä¸Žå·¥å…·å›žåˆäº¤æ›¿ç›´åˆ°æ¨¡åž‹ç»™å‡ºæ— å·¥å…·è°ƒç”¨
//! çš„ç»ˆæ€æ–‡æœ¬ã€‚admission è¯­ä¹‰å®Œæ•´ï¼ˆä¸²è¡Œ gateã€å¹‚ç­‰é‡æã€cancel èµ°
//! `zcode-core` CommandInboxï¼‰ï¼›å·¥å…·å±‚è§ `tools/`ï¼ˆå…­å·¥å…· + æƒé™é—¸é—¨ï¼‰ï¼›context
//! è£…é…è§ `turn_context.rs`ã€‚
//!
//! fail-closed çºªå¾‹ï¼šæ²¡æœ‰ provider é…ç½®æ—¶ä¸å‘èµ·ä»»ä½•æ¨¡åž‹è°ƒç”¨ï¼Œturn ä»¥
//! `ModelErrorCode::ProviderNotConfigured` ç»ˆæ€æŠ•å½±ï¼ˆturnHeader failed +
//! sessionErrorInfoï¼‰ï¼Œå‘½ä»¤ settle ä¸º failedâ€”â€”ç»ä¸ä¼ªé€  providerã€ç»ä¸åžé”™è¯¯ã€‚
//!
//! é˜²è·‘é£žï¼ˆä¸æ˜¯ tool-count ç¡¬åœæ­¢ï¼‰ï¼šè¿žç»­ 3 æ¬¡ç›¸åŒ (tool, input) ç­¾å â†’ typed
//! fault ç»ˆæ­¢ï¼›å• turn æ¨¡åž‹/å·¥å…·å›žåˆä¸Šé™ 64 â†’ typed fault ç»ˆæ­¢ã€‚

use std::sync::Arc;

use nc_code_core::inbox::Admitted;
use nc_code_core::protocol::{CommandFinal, CommandStatus};
use nc_code_provider::executor::{self, StreamRequest};
use nc_code_provider::http_transport::HttpTransport;
use nc_code_provider::request::{
    build_anthropic_messages_body, build_openai_compatible_body, Message, MessageRole,
    ProviderKind, RequestBodyOptions, ToolCallRequest, ToolDefinition,
};
use nc_code_provider::transport::{RealClock, TransportRequest};
use nc_code_provider::{AdapterError, ModelErrorCode, ModelStreamEvent, ModelToolCall, ModelUsage};
use nc_code_service_core::logger::ServiceLogger;
use serde_json::{json, Value};

use crate::provider_config::ProviderConfig;
use crate::rows;
use crate::session::Session;
use crate::snapshot;
use crate::store::now_ms;
use crate::tools::{ToolContext, ToolError, ToolErrorCode, ToolRegistry};
use crate::turn_context::{self, ContextFacts};

/// host å®šä¹‰çš„ fault codeï¼ˆTS ä¾§ fault è¯è¡¨çš„å®Œæ•´ç§»æ¤å°šæœªå®Œæˆï¼ŒREADME å·®å¼‚è¡¨è®°å½•ï¼‰ã€‚
pub const FAULT_PROVIDER_NOT_CONFIGURED: &str = "fault.model.providerNotConfigured";
pub const FAULT_TURN_STOPPED: &str = "fault.turn.stopped";
pub const FAULT_MODEL_FAILED: &str = "fault.model.requestFailed";
pub const FAULT_TOOL_ROUND_LIMIT: &str = "fault.turn.roundLimitExceeded";
pub const FAULT_REPEATED_TOOL_CALL: &str = "fault.turn.repeatedToolCall";
/// æœ¬è½®è¾“å…¥/å›žåˆå¢žé‡æ— æ³•è½è¿› transcriptï¼šä¼šè¯è®°å¿†ä¸å¯ä¿¡ï¼Œturn ä»¥ typed fault
/// ç»“æŸï¼ˆreview MAJOR-1 çš„ fail-closed å‡ºå£ï¼‰ã€‚ä¸ç”¨æ›´æ³›çš„ `fault.model.*` æ˜¯å› ä¸º
/// æ ¹å› ä¸æ˜¯æ¨¡åž‹â€”â€”æ¨¡åž‹æ ¹æœ¬æ²¡è¢«æ­£ç¡®å‘ŠçŸ¥ç”¨æˆ·åœ¨è¯´ä»€ä¹ˆã€‚
pub const FAULT_HISTORY_NOT_PERSISTED: &str = "fault.turn.historyNotPersisted";
/// ç”¨æˆ·æç¤ºè¢« UserPromptSubmit hook é˜»æ–­ï¼ˆåŠ¨ä½œæœªæ‰§è¡Œï¼‰ã€‚
pub const FAULT_HOOK_PROMPT_BLOCKED: &str = "hook.promptBlocked";
/// hook è¿›ç¨‹å¤±è´¥ï¼ˆéž 0/2 é€€å‡ºã€è¶…æ—¶ã€è¾“å‡ºä¸åˆæ³•ï¼‰ã€‚
pub const FAULT_HOOK_FAILED: &str = "hook.failed";

const MAX_TOOL_ROUNDS: usize = 64;
const REPEATED_TOOL_CALL_LIMIT: usize = 3;
/// TS `MAX_STOP_HOOK_CONTINUATIONS`ï¼šStop hook æœ€å¤šæŠŠåŒä¸€è½®å»¶é•¿ 3 æ¬¡ã€‚
const MAX_STOP_HOOK_CONTINUATIONS: u32 = 3;
/// è§¦å‘ LLM æ‘˜è¦åŽ‹ç¼©çš„åŽ†å²æ¶ˆæ¯æ¡æ•°ï¼ˆ> è¯¥å€¼æ—¶åŽ‹ç¼©æ—§éƒ¨åˆ†ï¼Œä¿ç•™æœ€è¿‘è‹¥å¹²æ¡ï¼‰ã€‚
const COMPACT_HISTORY_THRESHOLD_MESSAGES: usize = 24;

/// turn ä¾èµ–ï¼ˆhost çº§åªè¯»äº‹å®žï¼Œæ¯ host æž„å»ºä¸€æ¬¡ï¼‰ã€‚
pub struct TurnDeps {
    pub registry: Arc<ToolRegistry>,
    pub context: ContextFacts,
    /// `--full-access`ï¼šdestructive å·¥å…·è°ƒç”¨è‡ªåŠ¨å…è®¸ï¼›ç¼ºçœ fail-closedã€‚
    pub full_access: bool,
    /// host çº§ provider é…ç½®ï¼ˆListModels çš„äº‹å®žæ¥æºï¼‰ã€‚
    pub provider_config: Option<Arc<ProviderConfig>>,
    /// Self-reference for tools that need host-level services (plan controller,
    /// subagent runner, session context). Set once in `HostServer::new`.
    pub host: std::sync::OnceLock<std::sync::Weak<crate::HostServer>>,
    /// Per-run model/tool round ceiling. `None` = the host default (64).
    pub max_tool_rounds: Option<usize>,
    /// 进程内 nc-tools engine：第一方工具吸收 engine 能力的统一入口。
    pub kernel: Option<Arc<nc_code_native_tools::ToolEngine>>,
    /// 工具披露（specs「Tool disclosure」）：`None` = 全量披露（ENTRY 170 行为）。
    /// `Some` = core 常驻 + 目录按需激活；激活集是 per-session 状态。
    pub tool_search: Option<Arc<crate::tools::tool_search::ToolSearchTool>>,
}

struct RoundResult {
    text: String,
    tool_calls: Vec<ModelToolCall>,
    /// Measured generation throughput for this round (`assistantText.throughput`);
    /// `None` when no streaming window was observed.
    throughput: Option<Value>,
}

/// ä¸€è½®çš„è¾“å…¥å½¢æ€ã€‚`GoalContinuation` æ˜¯ **model-only** è¾“å…¥ï¼ˆTS
/// `inputVisibility: "model-only"`ï¼‰ï¼šå®ƒè¿›æ¨¡åž‹åŽ†å²ï¼Œä½†ä¸äº§ç”Ÿå¯è§çš„ userInput è¡Œã€‚
/// `BackgroundResult` æ˜¯å®¿ä¸»è‡ªå·±å‘èµ·çš„åŽå°å®Œæˆé€šçŸ¥è½®ï¼šè¾“å…¥æ˜¯
/// `<task-notification>` XMLï¼Œæ—¢æœ‰å¯è§çš„ userInput è¡Œï¼ˆorigin=backgroundResultï¼‰ï¼Œ
/// ä¹Ÿè¿›æ¨¡åž‹åŽ†å²ï¼ˆä¸‹ä¸€è½®æ¨¡åž‹æ®æ­¤è¯»å– TaskOutputï¼‰ã€‚
pub(crate) enum TurnInput<'a> {
    User {
        text: &'a str,
        client_id: &'a str,
        /// `AttachmentRef[]` from the sendText payload (resolved into content parts).
        attachments: &'a [Value],
    },
    GoalContinuation {
        prompt: &'a str,
    },
    BackgroundResult {
        text: &'a str,
    },
}

/// ä¸€è½®çš„æ‰§è¡Œè¯·æ±‚ã€‚`admitted` ä¸º None çš„æ˜¯å®¿ä¸»è‡ªå·±å‘èµ·çš„è½®ï¼ˆgoal ç»­è·‘ï¼‰ï¼Œ
/// æ²¡æœ‰ inbox ticket å¯ settleã€‚
pub(crate) struct TurnRequest<'a> {
    pub input: TurnInput<'a>,
    pub turn_id: &'a str,
    pub source_command_id: &'a str,
    pub origin: &'a str,
    pub admitted: Option<Admitted>,
}

/// è½®çš„ç»“æžœï¼ˆgoal å¾ªçŽ¯æ®æ­¤å†³å®šç»­è·‘ / æš‚åœ / ç»“æŸï¼‰ã€‚
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TurnState {
    Completed,
    Interrupted,
    Failed,
}

pub(crate) struct TurnReport {
    pub lines: Vec<String>,
    pub state: TurnState,
    /// Final assistant text (the last completed assistant row of the turn).
    /// Subagent runs persist this as `subagent-output.txt`.
    pub final_text: String,
}

/// Run one turn for a delegated child session. The child has no inbox ticket: its
/// turn is host-scheduled, exactly like a goal continuation. The returned final text
/// is what `subagent-output.txt` (TaskOutput) exposes to the parent.
pub(crate) async fn run_subagent_turn(
    session: Arc<Session>,
    provider: Option<&ProviderConfig>,
    deps: &TurnDeps,
    prompt: &str,
    turn_id: &str,
    source_command_id: &str,
) -> TurnReport {
    run_turn_request(
        session,
        provider,
        deps,
        TurnRequest {
            input: TurnInput::User {
                text: prompt,
                client_id: "subagent",
                attachments: &[],
            },
            turn_id,
            source_command_id,
            origin: rows::TURN_ORIGIN_USER_INPUT,
            admitted: None,
        },
    )
    .await
}

/// æ‰§è¡Œä¸€ä¸ª admitted çš„ sendText turnã€‚è¿”å›žéœ€è¦å¹¿æ’­çš„å¸§è¡Œï¼ˆç”±è°ƒç”¨æ–¹å†™å…¥ stdoutï¼‰ã€‚
pub async fn run_turn(
    session: Arc<Session>,
    provider: Option<&ProviderConfig>,
    deps: &TurnDeps,
    admitted: Admitted,
) -> Vec<String> {
    let text = admitted
        .envelope
        .payload
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let source_command_id = admitted.envelope.command_id.clone();
    // turnHeader.originï¼šedit/retry çš„é‡æ”¾è½®æ ‡æˆ editRerunï¼ŒUI ä¸Žå®¡è®¡æ®æ­¤åŒºåˆ†
    // ã€Œé‡è·‘ã€ä¸Žã€Œæ–°è¾“å…¥ã€ï¼Œä¸ç”¨æ–‡æœ¬å†…å®¹çŒœï¼ˆTS çš„ origin é—­é›†ï¼‰ã€‚
    let origin = if matches!(
        admitted.envelope.command_type.as_str(),
        "retryTurn" | "editUserQuery"
    ) {
        rows::TURN_ORIGIN_EDIT_RERUN
    } else {
        rows::TURN_ORIGIN_USER_INPUT
    };
    let client_id = admitted.envelope.client_id.clone();
    // Attachments enter the row via the projected shape (the preview/share
    // authorization source) and the model context via the same objects.
    let attachments: Vec<Value> =
        crate::attachment::projectable_attachment_refs(&admitted.envelope.payload);
    let turn_id = source_command_id.clone();
    run_turn_request(
        session,
        provider,
        deps,
        TurnRequest {
            input: TurnInput::User {
                text: &text,
                client_id: &client_id,
                attachments: &attachments,
            },
            turn_id: &turn_id,
            source_command_id: &source_command_id,
            origin,
            admitted: Some(admitted),
        },
    )
    .await
    .lines
}

/// goal ç»­è·‘è½®ï¼šmodel-only è¾“å…¥ + `turnHeader.origin = goalContinuation`ï¼Œ
/// ä¸ settle ä»»ä½•å‘½ä»¤ï¼ˆå®¿ä¸»è‡ªå·±çš„è½®ï¼‰ã€‚
pub(crate) async fn run_goal_turn(
    session: Arc<Session>,
    provider: Option<&ProviderConfig>,
    deps: &TurnDeps,
    prompt: &str,
    turn_id: &str,
    source_command_id: &str,
) -> TurnReport {
    run_model_only_turn(
        session,
        provider,
        deps,
        prompt,
        turn_id,
        source_command_id,
        rows::TURN_ORIGIN_GOAL_CONTINUATION,
    )
    .await
}

/// åŽå°ä»»åŠ¡å®Œæˆé€šçŸ¥è½®ï¼šå®¿ä¸»è‡ªå·±å‘èµ·ï¼Œè¾“å…¥æ˜¯ `<task-notification>` XMLï¼›
/// `turnHeader` / `userInput` éƒ½ç”¨ `backgroundResult` originï¼Œä¸ settle ä»»ä½•å‘½ä»¤ã€‚
pub(crate) async fn run_background_result_turn(
    session: Arc<Session>,
    provider: Option<&ProviderConfig>,
    deps: &TurnDeps,
    text: &str,
    turn_id: &str,
    source_command_id: &str,
) -> TurnReport {
    run_turn_request(
        session,
        provider,
        deps,
        TurnRequest {
            input: TurnInput::BackgroundResult { text },
            turn_id,
            source_command_id,
            origin: rows::TURN_ORIGIN_BACKGROUND_RESULT,
            admitted: None,
        },
    )
    .await
}

async fn run_model_only_turn(
    session: Arc<Session>,
    provider: Option<&ProviderConfig>,
    deps: &TurnDeps,
    prompt: &str,
    turn_id: &str,
    source_command_id: &str,
    origin: &'static str,
) -> TurnReport {
    run_turn_request(
        session,
        provider,
        deps,
        TurnRequest {
            input: TurnInput::GoalContinuation { prompt },
            turn_id,
            source_command_id,
            origin,
            admitted: None,
        },
    )
    .await
}

async fn run_turn_request(
    session: Arc<Session>,
    provider: Option<&ProviderConfig>,
    deps: &TurnDeps,
    request: TurnRequest<'_>,
) -> TurnReport {
    let TurnRequest {
        input,
        turn_id,
        source_command_id,
        origin,
        admitted,
    } = request;
    let (mut history_input, user_row) = match &input {
        TurnInput::User {
            text,
            client_id,
            attachments,
        } => (
            (*text).to_string(),
            Some(((*text).to_string(), *client_id, *attachments)),
        ),
        TurnInput::GoalContinuation { prompt } => {
            (crate::goal::wrap_continuation_prompt(prompt), None)
        }
        TurnInput::BackgroundResult { text } => (
            (*text).to_string(),
            Some(((*text).to_string(), "background", &[][..])),
        ),
    };
    let input_origin = match &input {
        TurnInput::BackgroundResult { .. } => rows::TURN_ORIGIN_BACKGROUND_RESULT,
        _ => "realUser",
    };
    let mut lines = Vec::new();
    session.set_phase("running");
    session.set_active_command(Some(source_command_id.to_string()));
    session.set_eager_frames(true);
    // Usage fact window starts here: request/error deltas and the first-content
    // timestamp below are the per-turn facts the app-usage aggregate reads.
    session.begin_turn_usage();
    lines.extend(session.project_turn_started(turn_id, source_command_id, origin, &history_input));
    // zvec「首条消息自动嵌入」：会话第一条用户输入就触发 workspace 全量索引，
    // 不等回合结束。桌面运行时 + zvecEnabled + autoIndexWorkspaceFiles 全开才执行；
    // 失败只记日志，绝不影响本轮（与 turn 关闭时的 session 索引同一容错语义）。
    if matches!(input, TurnInput::User { .. }) {
        if let Some(host) = deps.host.get().and_then(|weak| weak.upgrade()) {
            if let Some(zvec) = host.zvec_service() {
                let config = zvec.config();
                if config.enabled
                    && config.auto_index_workspace_files
                    && zvec.is_desktop_runtime()
                    && !session.has_completed_turn()
                {
                    let zvec = Arc::clone(&zvec);
                    let workspace_root = session.workspace_root.clone();
                    let session_id = session.id.clone();
                    tokio::spawn(async move {
                        match nc_code_services_zvec::indexer::index_workspace(&zvec, &workspace_root)
                            .await
                        {
                            Ok(stats) => eprintln!(
                                "[zcode-host] zvec first-message index (session {session_id}): {} files, {} chunks, {} unchanged",
                                stats.files_seen, stats.chunks_upserted, stats.skipped_unchanged
                            ),
                            Err(error) => eprintln!(
                                "[zcode-host] zvec first-message index failed: {}",
                                error.message
                            ),
                        }
                    });
                }
            }
        }
    }
    if let Some((text, client_id, attachments)) = &user_row {
        lines.extend(session.project_user_input_with_origin(
            turn_id,
            text,
            source_command_id,
            client_id,
            input_origin,
            attachments,
        ));
    }
    // SessionStart çš„ additionalContext åªæ³¨å…¥æœ¬ä¼šè¯ç¬¬ä¸€æ¡ç”¨æˆ·æ¶ˆæ¯ï¼›UserPromptSubmit
    // hook åœ¨ç”¨æˆ·æç¤ºè¿›å…¥æ¨¡åž‹åŽ†å²**ä¹‹å‰**è¿è¡Œï¼šblock/deny æ—¶æœ¬è½®ä¸è°ƒæ¨¡åž‹ï¼ˆåŠ¨ä½œæœªæ‰§è¡Œï¼‰ã€‚
    let mut hook_block: Option<(String, String)> = None;
    if matches!(input, TurnInput::User { .. }) {
        let mut contexts: Vec<String> = Vec::new();
        if let Some(session_context) = session.take_session_start_context() {
            contexts.push(session_context);
        }
        let hook_input = crate::workspace_hooks::runtime::HookInput {
            session_id: session.id.clone(),
            cwd: session.workspace_root.to_string_lossy().to_string(),
            mode: session.collaboration_mode(),
            prompt: Some(history_input.clone()),
            ..Default::default()
        };
        let outcome = session
            .run_hook_event_blocking(
                crate::workspace_hooks::HookEventName::UserPromptSubmit,
                None,
                hook_input,
                turn_id.to_string(),
                "assistantWork",
                None,
            )
            .await;
        contexts.extend(outcome.result.additional_contexts.iter().cloned());
        if let Some(error) = &outcome.hook_error {
            hook_block = Some((FAULT_HOOK_FAILED.to_string(), error.clone()));
        }
        if outcome.result.block_requested
            || outcome.result.permission_behavior
                == Some(crate::workspace_hooks::runtime::PermissionBehavior::Deny)
        {
            hook_block = Some((
                FAULT_HOOK_PROMPT_BLOCKED.to_string(),
                outcome
                    .result
                    .stop_reason
                    .clone()
                    .unwrap_or_else(|| "blocked by workspace hook".to_string()),
            ));
        }
        let prelude = wrap_hook_context(&contexts);
        if !prelude.is_empty() {
            history_input = format!("{prelude}{history_input}");
        }
    }

    let model_label = provider.map(|config| config.model.as_str());
    let response_id = format!("resp-{source_command_id}");
    let row_id = session.project_assistant_row(turn_id, &response_id, model_label);

    // ä¼šè¯æ¨¡åž‹åŽ†å²ç”± Session æ‹¥æœ‰ï¼ˆspecs/rust-native-crates.md S3 session memory
    // è§„åˆ™ 1ï¼‰ï¼šæœ¬è½®è¾“å…¥**è¿½åŠ **åˆ°æ—¢æœ‰åŽ†å²æœ«å°¾ï¼Œè€Œä¸æ˜¯ç”¨ `vec![user text]` é‡æ–°
    // èµ·å¤´ã€‚æ—§å®žçŽ°æ¯è½®é‡å»º vectorï¼Œæ¨¡åž‹åœ¨ç¬¬ 2 è½®ä¹‹åŽå°±å¤±å¿†äº†ã€‚
    //
    // å†™å¤±è´¥ = æœ¬è½®è¾“å…¥æ— æ³•è¢«è®°ä½ = **fail-closed ç»“æŸæœ¬è½®**ï¼ˆreview MAJOR-1ï¼‰ã€‚
    // ç»§ç»­è·‘çš„è¯ï¼Œè¯·æ±‚ä½“æ¥è‡ª `history_snapshot()`ï¼Œé‡Œé¢**æ²¡æœ‰**ç”¨æˆ·è¿™å¥è¯ï¼Œ
    // æ¨¡åž‹ä¼šåŽ»å›žç­”ä¸€ä¸ªä»Žæœªæ”¶åˆ°çš„é—®é¢˜ï¼Œè€Œ UI ä¸Šä»æ˜¾ç¤ºç”¨æˆ·çš„é—®é¢˜ä¸Žä¸€ä¸ªå¯¹ä¸ä¸Šçš„
    // å›žç­”ã€‚å®å¯è¿™ä¸€è½®å¤±è´¥ï¼Œä¹Ÿä¸èƒ½ä¼ªé€ ä¸Šä¸‹æ–‡ã€‚
    let mut user_message = Message::text(MessageRole::User, history_input.as_str());
    if let Some((_, _, attachments)) = &user_row {
        if !attachments.is_empty() {
            if let Some(host) = deps.host.get().and_then(|weak| weak.upgrade()) {
                user_message
                    .parts
                    .extend(crate::attachment::model_parts_for_attachments(
                        &host.attachments,
                        &session.id,
                        attachments,
                    ));
            }
        }
    }
    let input_persisted = match session.append_history(user_message) {
        Ok(()) => true,
        Err(error) => {
            // ä¸Žä¸­é€”/åŽ‹ç¼©å†™å¤±è´¥åŒæ ·è¦**å‡ºå£°**ï¼štyped fault ä¼šèµ°åè®®ï¼Œä½†è¯Šæ–­ä¹Ÿè¦æœ‰ï¼Œ
            // å¦åˆ™è¿ç»´åªèƒ½ä»Žç”¨æˆ·æŠ¥çš„ã€Œç­”éžæ‰€é—®ã€å¾€å›žæŽ¨ã€‚
            ServiceLogger::new("zcode-host").error(
                None,
                format!(
                    "{FAULT_HISTORY_NOT_PERSISTED} session={} turn={turn_id} command={source_command_id}: user input could not be persisted: {error}",
                    session.id
                ),
            );
            false
        }
    };
    let mut history_persist_failed = false;
    let mut streamed_text = String::new();
    let mut final_throughput: Option<Value> = None;

    let outcome = match provider {
        Some(config) if input_persisted && hook_block.is_none() => {
            // ä»Žä¼šè¯åŽ†å²èµ·æ‰‹ï¼ˆå«æœ¬è½®å·²è¿½åŠ çš„ user è¾“å…¥ï¼‰ï¼šå·¥ä½œå‰¯æœ¬ã€‚é”ä¸­æ¯’ = æ—
            // æ³•ä¿è¯æ‰€æœ‰æƒï¼Œ**ä¸**ç”¨ç©ºåŽ†å²å‡‘åˆï¼ˆè§ `history_snapshot` çš„æ³¨é‡Šï¼‰ã€‚
            let history = match session.history_snapshot() {
                Ok(history) => history,
                Err(error) => {
                    // å·²èµ° fail_history_turn typed faultï¼ˆåè®®ä¾§å¯è§ï¼‰ï¼Œè¿™é‡Œè¡¥
                    // session/turn/command ä¸Šä¸‹æ–‡è®©è¿ç»´æ—¥å¿—èƒ½å®šä½åˆ°å…·ä½“è½®æ¬¡ã€‚
                    ServiceLogger::new("zcode-host").error(
                        None,
                        format!(
                            "{FAULT_HISTORY_NOT_PERSISTED} session={} turn={turn_id} command={source_command_id}: {error}",
                            session.id
                        ),
                    );
                    return fail_history_turn(
                        &session,
                        admitted,
                        row_id,
                        &response_id,
                        model_label,
                        turn_id,
                        source_command_id,
                        streamed_text,
                        lines,
                    );
                }
            };
            let mut history = history;
            let mut new_messages: Vec<Message> = Vec::new();
            let mut compacted = false;
            let outcome = run_agent_loop(
                &session,
                config,
                deps,
                turn_id,
                &mut history,
                &mut new_messages,
                &mut compacted,
                &mut streamed_text,
                &mut final_throughput,
                row_id,
                &mut lines,
            )
            .await;
            // æŒä¹…åŒ–æœ¬è½®å¢žé‡ã€‚æ— è®ºæœ¬è½®æˆåŠŸã€å¤±è´¥è¿˜æ˜¯è¢«å–æ¶ˆéƒ½ç…§å®žè½ç›˜ï¼šæ¨¡åž‹ç¡®å®žæ”¶åˆ°
            // è¿‡è¿™äº›å†…å®¹ï¼Œä¸‹ä¸€è½®ç†åº”çœ‹åˆ°ï¼Œå¦åˆ™ç­‰äºŽä¼ªé€ ä¸Šä¸‹æ–‡ã€‚åŽ‹ç¼©å‘ç”Ÿè¿‡çš„è½®æ¬¡èµ°
            // æ•´ä½“æ›¿æ¢ï¼ˆå·¥ä½œå‰¯æœ¬å°±æ˜¯åŽ‹ç¼©åŽçš„çœŸç›¸ï¼‰ï¼Œå¦åˆ™è¿½åŠ â€”â€”é¡ºåºå³è½ç›˜é¡ºåºï¼Œ
            // é‡å¯å›žæ”¾å¾—åˆ°åŒä¸€ä»½åŽ†å²ã€‚ä¸¤æ¡å†™è·¯å¾„çš„å¤±è´¥éƒ½å¹¶è¿›åŒä¸€ä»½è®°è´¦
            // ï¼ˆreview round2 NEW MAJOR-Aï¼šåŽ‹ç¼©å†™å¤±è´¥åŒæ ·ä¼šæ°¸ä¹…åˆ†å‰ï¼Œä¸èƒ½é™é»˜ï¼‰ã€‚
            let persist_result = if compacted {
                session.replace_history(&history)
            } else {
                persist_history_increment(&session, &new_messages)
            };
            if let Err(error) = persist_result {
                eprintln!(
                    "[zcode-host] {FAULT_HISTORY_NOT_PERSISTED} ({source_command_id}): {error}"
                );
                history_persist_failed = true;
            }
            outcome
        }
        None => Err(AdapterError::new(
            ModelErrorCode::ProviderNotConfigured,
            "no provider configured; pass --provider-config to enable model calls",
        )),
        _ => Err(AdapterError::new(
            ModelErrorCode::ModelRequestFailed,
            FAULT_HISTORY_NOT_PERSISTED.to_string(),
        )),
    };
    // æœ¬è½®åŽ†å²æ— æ³•æŒä¹…åŒ–æ—¶çš„ typed faultã€‚å®ƒæ˜¯**ç‹¬ç«‹å­—æ®µ**è€Œä¸æ˜¯å¡žè¿›
    // `AdapterError::new(code, message)` çš„ messageï¼šsettle æ˜ å°„æŒ‰ `error.code`
    // é€‰æ‹© faultï¼ˆè§ä¸‹ï¼‰ï¼Œæ”¾è¿› message ä¼šè¢« `FAULT_MODEL_FAILED` è¦†ç›–ï¼Œfault è¯è¡¨
    // é‡Œå°±å¤šä¸€æ¡ä»»ä½•æ¶ˆè´¹è€…éƒ½è¯»ä¸åˆ°çš„å­—ç¬¦ä¸²ï¼ˆreview round2 MAJOR-1 çš„å®žæµ‹åè¯ï¼‰ã€‚
    let history_fault = (history_persist_failed || !input_persisted)
        .then(|| FAULT_HISTORY_NOT_PERSISTED.to_string());

    let stopped = session.take_cancel();
    let (final_text, row_state, failure) = if stopped {
        let info = snapshot::session_error_info(
            FAULT_TURN_STOPPED,
            "turn stopped by user",
            true,
            "runtime",
            now_ms(),
        );
        (streamed_text, "interrupted", Some(info))
    } else if let Some((reason, message)) = hook_block.clone() {
        let info = snapshot::session_error_info(&reason, &message, false, "hook", now_ms());
        (streamed_text, "failed", Some(info))
    } else if let Some(fault) = history_fault.clone() {
        // åŽ†å²ä¸¢å¤±ä¼˜å…ˆäºŽæ¨¡åž‹é”™è¯¯è¡¨è¾¾ï¼šå³ä½¿æœ¬è½®å·²ç»å› ä¸ºåˆ«çš„åŽŸå› å¤±è´¥ï¼Œç”¨æˆ·æ›´éœ€è¦çŸ¥é“
        // ã€Œè¿™æ®µå¯¹è¯æ²¡å­˜ä½ã€ï¼Œå¦åˆ™é‡å¯åŽä»–ä¼šä»¥ä¸ºæ¨¡åž‹åªæ˜¯ä¸è®°å¾—ã€‚
        let info = snapshot::session_error_info(
            &fault,
            "conversation history could not be persisted; this turn was not recorded",
            false,
            "runtime",
            now_ms(),
        );
        (streamed_text, "failed", Some(info))
    } else {
        match outcome {
            Ok(()) => (streamed_text, "complete", None),
            Err(error) => {
                let code = match error.code {
                    ModelErrorCode::ProviderNotConfigured => FAULT_PROVIDER_NOT_CONFIGURED,
                    _ => FAULT_MODEL_FAILED,
                };
                let info =
                    snapshot::session_error_info(code, &error.message, false, "provider", now_ms());
                (streamed_text, "failed", Some(info))
            }
        }
    };

    session.set_last_error(failure.clone());
    lines.extend(session.project_assistant_final(
        row_id,
        &response_id,
        &final_text,
        row_state,
        model_label,
        final_throughput.as_ref(),
    ));

    // Auto-index the closed turn into the local vector store (fire-and-forget;
    // failures are logged and never fail the turn — specs/zvec-vector-store.md §4).
    if let Some(host) = deps.host.get().and_then(|weak| weak.upgrade()) {
        if let Some(zvec) = host.zvec_service() {
            let config = zvec.config();
            if config.enabled && config.auto_index_sessions {
                let document = nc_code_services_zvec::handoff::DocumentInput {
                    id: format!("session-history:{}:{turn_id}:assistant", session.id),
                    text: truncate_index_text(&final_text),
                    metadata: serde_json::json!({
                        "kind": "assistant-turn",
                        "sessionId": session.id,
                        "turnId": turn_id,
                        "createdAt": now_ms(),
                    }),
                };
                tokio::spawn(async move {
                    if let Err(error) = zvec
                        .index_documents(
                            nc_code_services_zvec::handoff::SESSION_HISTORY_COLLECTION,
                            vec![document],
                        )
                        .await
                    {
                        eprintln!("[zcode-host] zvec session index failed: {}", error.message);
                    }
                });
            }
        }
    }

    let (header_state, turn_phase, status, reason_code, result) = if stopped {
        (
            "completedInterrupted",
            "completedInterrupted",
            CommandStatus::Failed,
            Some(FAULT_TURN_STOPPED.to_string()),
            None,
        )
    } else if failure.is_some() {
        (
            "failed",
            "error",
            CommandStatus::Failed,
            failure.as_ref().and_then(|error| {
                error
                    .get("code")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            }),
            None,
        )
    } else {
        (
            "completedSuccess",
            "completedSuccess",
            CommandStatus::Accepted,
            None,
            Some(input_accepted_result(source_command_id)),
        )
    };

    finish_turn(
        &session,
        turn_id,
        source_command_id,
        header_state,
        turn_phase,
        model_label,
        &mut lines,
    );
    if let Some(admitted) = admitted {
        settle(&session, admitted, status, reason_code, result);
    }
    let state = match header_state {
        "completedInterrupted" => TurnState::Interrupted,
        "failed" => TurnState::Failed,
        _ => TurnState::Completed,
    };
    TurnReport {
        lines,
        state,
        final_text,
    }
}

/// `formatLifecycleHookAdditionalContextBody`ï¼šStop ç»­è·‘çš„ä¸Šä¸‹æ–‡å¸¦ç¼–å·ä¸Žæ ‡é¢˜ã€‚
fn format_stop_hook_context(contexts: &[String]) -> String {
    let body = contexts
        .iter()
        .enumerate()
        .map(|(index, context)| format!("#{}\n{}", index + 1, context.trim()))
        .collect::<Vec<_>>()
        .join("\n\n");
    wrap_hook_context(&[format!("Stop hook additional context: \n{body}")])
}

/// hook è¿½åŠ çš„ä¸Šä¸‹æ–‡ä»¥ system-reminder å›´æ æ³¨å…¥æ¨¡åž‹è¾“å…¥ï¼ˆä¸Ž TS çš„æ³¨å…¥å½¢çŠ¶ä¸€è‡´ï¼‰ã€‚
fn wrap_hook_context(contexts: &[String]) -> String {
    let body = contexts
        .iter()
        .map(|context| context.trim())
        .filter(|context| !context.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    if body.is_empty() {
        return String::new();
    }
    format!("<system-reminder>\n{body}\n</system-reminder>\n")
}

fn input_accepted_result(command_id: &str) -> Value {
    json!({
        "type": "inputAccepted",
        "delivery": "startNow",
        "inputId": command_id,
    })
}

/// é€æ¡è¿½åŠ æœ¬è½®å¢žé‡ï¼Œç¬¬ä¸€æ¡å¤±è´¥å°±è¿”å›žè¯¥é”™è¯¯ï¼ˆåŽç»­æ¶ˆæ¯ä¸å†å°è¯•â€”â€”å†…å­˜ä¸Žç£ç›˜å·²ç»
/// åˆ†å‰ï¼Œç»§ç»­å†™åªä¼šæŠŠã€Œç¼ºäº†å“ªä¸€æ®µã€å˜å¾—æ›´éš¾è§£é‡Šï¼‰ã€‚
fn persist_history_increment(
    session: &Arc<Session>,
    new_messages: &[Message],
) -> Result<(), crate::store::StoreError> {
    for message in new_messages {
        session.append_history(message.clone())?;
    }
    Ok(())
}

/// ä¼šè¯è®°å¿†ä¸å¯ç”¨ï¼ˆåŽ†å²é”ä¸­æ¯’ï¼‰æ—¶çš„ fail-closed å‡ºå£ï¼šæŠ•å½±å¤±è´¥ç»ˆæ€å¹¶ settleï¼Œ
/// **ä¸**å‘èµ·ä»»ä½•æ¨¡åž‹è°ƒç”¨ã€‚ä¸Žå…¶å®ƒå¤±è´¥è·¯å¾„å…±ç”¨åŒä¸€å¥—ç»ˆæ€å½¢çŠ¶ã€‚
#[allow(clippy::too_many_arguments)]
fn fail_history_turn(
    session: &Arc<Session>,
    admitted: Option<Admitted>,
    row_id: u64,
    response_id: &str,
    model_label: Option<&str>,
    turn_id: &str,
    source_command_id: &str,
    streamed_text: String,
    mut lines: Vec<String>,
) -> TurnReport {
    let info = snapshot::session_error_info(
        FAULT_HISTORY_NOT_PERSISTED,
        "conversation history is unavailable; this turn was not run",
        false,
        "runtime",
        now_ms(),
    );
    session.set_last_error(Some(info));
    lines.extend(session.project_assistant_final(
        row_id,
        response_id,
        &streamed_text,
        "failed",
        model_label,
        None,
    ));
    // ç»ˆæ€æ”¶å£å¤ç”¨ `finish_turn`ï¼šè¡Œç»ˆæ€ã€ç›¸ä½ã€revision ä¸Ž state.updated å¸§çš„é¡ºåº
    // åªæœ‰ä¸€ä»½å®žçŽ°ï¼Œå¤±è´¥è½®ä¸ä¼šå› ä¸ºå°‘æŠ•å½±ä¸€å¸§è€Œè®© revision ä¸Žå®¢æˆ·ç«¯æ°´ä½åˆ†å‰ã€‚
    finish_turn(
        session,
        turn_id,
        source_command_id,
        "failed",
        "error",
        model_label,
        &mut lines,
    );
    if let Some(admitted) = admitted {
        settle(
            session,
            admitted,
            CommandStatus::Failed,
            Some(FAULT_HISTORY_NOT_PERSISTED.to_string()),
            None,
        );
    }
    TurnReport {
        lines,
        state: TurnState::Failed,
        final_text: String::new(),
    }
}

/// ä¸€æ¡æ–°æ¶ˆæ¯åŒæ—¶è¿›æœ¬è½®å·¥ä½œå‰¯æœ¬ä¸Žæœ¬è½®å¢žé‡è¡¨ã€‚
///
/// ä¸¤ä¸ªä¸‹æ¸¸å½¢çŠ¶ä¸åŒã€ä¸èƒ½åªç•™ä¸€ä»½ï¼š`history` ç»„è£…ä¸‹ä¸€æ¬¡ provider è¯·æ±‚ä½“
/// ï¼ˆæ¨¡åž‹å¿…é¡»çœ‹åˆ°åˆšç”Ÿæˆçš„ tool_calls/tool_resultï¼‰ï¼Œ`new_messages` æ˜¯ durable
/// å¢žé‡ï¼ˆåªå«æœ¬è½®æ–°äº§ç”Ÿçš„æ¶ˆæ¯ï¼‰ã€‚**å”¯ä¸€è¿½åŠ ç‚¹**æ˜¯æœ¬å‡½æ•°â€”â€”æ¼æŽ‰ä»»ä½•ä¸€å¤„ push
/// éƒ½ä¼šè®©ã€Œæ¨¡åž‹çœ‹åˆ°çš„ã€ä¸Žã€ŒæŒä¹…åŒ–çš„ã€åˆ†å‰ï¼Œè€Œé‚£æ­£æ˜¯ session memory è¦æ¶ˆç­çš„
/// é‚£ç§ä¸ä¸€è‡´ã€‚
fn push_turn_message(
    history: &mut Vec<Message>,
    new_messages: &mut Vec<Message>,
    message: Message,
) {
    history.push(message.clone());
    new_messages.push(message);
}

/// ç”Ÿæ•ˆé‰´æƒæ ·å¼ï¼ˆé…ç½®åŠ è½½æ—¶å·²æ ¡éªŒï¼›è¿™é‡Œæ˜¯çºµæ·±é˜²å¾¡ï¼šåæ ·å¼é€€å›ž kind åŽŸç”Ÿå¹¶å‘Šè­¦ï¼‰ã€‚
pub(crate) fn resolved_auth_style(
    config: &ProviderConfig,
    provider_kind: ProviderKind,
) -> &'static str {
    match config.auth_style() {
        Ok(style) => style,
        Err(error) => {
            eprintln!("[zcode-host] invalid authStyle ({error}); using provider default");
            match provider_kind {
                ProviderKind::Anthropic => crate::provider_config::AUTH_STYLE_X_API_KEY,
                ProviderKind::OpenaiCompatible => crate::provider_config::AUTH_STYLE_BEARER,
            }
        }
    }
}

/// å¤šå›žåˆå¾ªçŽ¯ï¼šæ¨¡åž‹å›žåˆ â†’ å·¥å…·å›žåˆ â†’ æ¨¡åž‹å›žåˆâ€¦â€¦ç›´åˆ°æ— å·¥å…·è°ƒç”¨æˆ– typed faultã€‚
///
/// `history` æ˜¯æœ¬è½®çš„**å·¥ä½œå‰¯æœ¬**ï¼Œä¸æ˜¯ä¼šè¯äº‹å®žçš„å”¯ä¸€æ¥æºï¼šå”¯ä¸€æ‰€æœ‰è€…åœ¨
/// `Session`ï¼ˆsession memory è§„åˆ™ 1ï¼‰ã€‚æ¯æ¡æ–°æ¶ˆæ¯åŒæ—¶è¿› `history`ï¼ˆç»„è£…ä¸‹ä¸€æ¬¡
/// è¯·æ±‚ä½“ç”¨ï¼‰å’Œ `new_messages`ï¼ˆæœ¬è½®å¢žé‡ï¼Œè½ç›˜ç”¨ï¼‰ï¼Œä¸¤è€…é  `push_turn_message`
/// ä¿æŒåŒæ­¥ã€‚åŽ‹ç¼©åªæ”¹ `history`ï¼Œå¹¶åœ¨ `compacted` é‡Œå›žæŠ¥å®ƒç¡®å®žé‡å†™äº†â€”â€”è°ƒç”¨æ–¹
/// æ®æ­¤å†³å®šæ˜¯ã€Œè¿½åŠ å¢žé‡ã€è¿˜æ˜¯ã€Œæ•´ä½“æ›¿æ¢ã€ï¼Œä¸éœ€è¦æŒ‰ä½ç½®çŒœå·®é›†ã€‚
#[allow(clippy::too_many_arguments)]
/// Caps auto-indexed turn text so one huge response cannot dominate the store.
fn truncate_index_text(text: &str) -> String {
    const MAX_CHARS: usize = 8_000;
    if text.chars().count() <= MAX_CHARS {
        text.to_string()
    } else {
        text.chars().take(MAX_CHARS).collect()
    }
}

/// 工具披露投影（specs「Tool disclosure」）：
/// - 无 `ToolSearch`（tests / 全量档）：注册表全量定义，行为与 ENTRY 170 一致；
/// - 有 `ToolSearch`：core 常驻 + 本会话已激活工具。目录工具的 schema 不进请求，
///   模型通过 `ToolSearch` 自主检索；命中即激活（幂等、per-session、只增）。
/// 每轮重算：激活集只在轮间增长，投影结果单调扩张。
fn project_tool_surface(deps: &TurnDeps) -> Vec<ToolDefinition> {
    let search = deps.tool_search.as_deref();
    let defs = crate::tools::tool_search::projected_tool_definitions(&deps.registry, search);
    let Some(search) = search else {
        return defs;
    };
    // W4 遥测：披露档位的实际负载可观测（bytes ≈ name+desc+schema 的 JSON 字节数；
    // ToolDefinition 未实现 Serialize，用各字段长度估算，与请求体同量级）。
    let tools_bytes: usize = defs
        .iter()
        .map(|def| {
            def.name.len()
                + def.description.as_deref().map(str::len).unwrap_or_default()
                + def.input_schema.to_string().len()
        })
        .sum();
    crate::telemetry_spans::record_event(
        "tools.disclosure",
        json!({
            "tools.arrayBytes": tools_bytes,
            "tools.advertised": defs.len(),
            "tools.activated": search.activated_count(),
            "tools.searchCalls": search.search_calls(),
        }),
    );
    defs
}
// The agent loop mirrors the TS turn pipeline argument-for-argument; a params
// struct is a deliberate follow-up refactor, not an oversight.
#[allow(clippy::too_many_arguments)]
async fn run_agent_loop(
    session: &Arc<Session>,
    config: &ProviderConfig,
    deps: &TurnDeps,
    turn_id: &str,
    history: &mut Vec<Message>,
    new_messages: &mut Vec<Message>,
    compacted: &mut bool,
    streamed_text: &mut String,
    final_throughput: &mut Option<Value>,
    row_id: u64,
    lines: &mut Vec<String>,
) -> Result<(), AdapterError> {
    // 工具披露：无 ToolSearch = 全量（ENTRY 170 行为不变）；有 = core 常驻 +
    // 会话激活集增长式投影。tools 数组每轮重算（激活只增不减）。
    let mut tools;
    let mut last_signature: Option<String> = None;
    let mut repeated = 0usize;
    let mut stop_hook_count: u32 = 0;

    let max_rounds = deps.max_tool_rounds.unwrap_or(MAX_TOOL_ROUNDS);
    for _round in 0..max_rounds {
        if session.take_cancel() {
            return Ok(());
        }
        // 1) æœºæ¢° microcompactï¼šé˜ˆå€¼å†…ç›´æŽ¥è£å‰ªæ—§å·¥å…·ç»“æžœï¼ˆæ— éœ€æ¨¡åž‹ï¼‰ã€‚å°±åœ°ä¿®æ”¹æœ¬è½®å·¥ä½œ
        //    å‰¯æœ¬â€”â€”`microcompact_messages` è¿”å›žã€Œå®žé™…åŽ‹ç¼©äº†å‡ æ¡ã€ï¼Œæ‰€ä»¥æ— éœ€å…ˆå…‹éš†
        //    å†æ¯”è¾ƒï¼ˆæ—©æœŸç‰ˆæœ¬æ¯è½®å…‹éš†æ•´ä»½åŽ†å²ï¼Œé•¿ä¼šè¯ä¸Šæ˜¯æ¯è½® O(n) åˆ†é…ï¼‰ã€‚
        //    è®°è´¦ï¼ˆcompacted=trueï¼‰ä¾›è°ƒç”¨æ–¹åšä¸€æ¬¡ durable æ›¿æ¢ï¼Œé¿å…æ¯è½®å†™ä¸€æ¡ã€‚
        if turn_context::microcompact_messages(history) > 0 {
            *compacted = true;
        }
        // 2) LLM æ‘˜è¦åŽ‹ç¼©ï¼šåŽ†å²è¶…é˜ˆå€¼æ—¶ç”¨åŒä¸€æ¨¡åž‹æ‘˜è¦æ—§åŽ†å²ï¼ˆä¿ç•™æœ€è¿‘è‹¥å¹²æ¡ï¼‰ã€‚
        //    æ‘˜è¦å¤±è´¥**ä¸é™é»˜**ï¼šä¿ç•™åŽŸåŽ†å²ç»§ç»­æœ¬è½®ï¼ˆå®å¯é•¿ï¼Œä¸ä¸¢ä¸Šä¸‹æ–‡ï¼‰ã€‚
        if history.len() > COMPACT_HISTORY_THRESHOLD_MESSAGES {
            let cancel_probe: Arc<dyn Fn() -> bool + Send + Sync> = {
                let session = Arc::clone(session);
                Arc::new(move || session.cancel.load(std::sync::atomic::Ordering::SeqCst))
            };
            // ç»‘å®šåä¸Žå¤–å±‚ `compacted: &mut bool` åˆ»æ„åŒºåˆ†ï¼š`summary` æ˜¯æ–°åŽ†å²ï¼Œ
            // `compacted` æ˜¯ã€Œæœ¬è½®åŽ†å²è¢«é‡å†™è¿‡ã€è¿™ä¸ªæ ‡å¿—ã€‚
            if let Ok(summary) =
                crate::compact::compact_history(config, &deps.context, history, cancel_probe).await
            {
                if summary.len() < history.len() {
                    *history = summary;
                    *compacted = true;
                }
            }
        }
        tools = project_tool_surface(deps);
        let round = run_model_roundtrip(
            session, config, deps, &tools, history, row_id, turn_id, lines,
        )
        .await?;
        if round.throughput.is_some() {
            *final_throughput = round.throughput.clone();
        }
        if !round.text.is_empty() {
            streamed_text.push_str(&round.text);
            // `run_model_roundtrip` already projects the assistant delta into
            // `lines` (turn.rs:1512). Projecting `round.text` again duplicated the
            // answer in headless stdout and in every consumer of the turn lines.
        }
        if round.tool_calls.is_empty() {
            // Stop hookï¼šTS åœ¨åŒä¸€ product turn å†…è·‘ï¼ˆ`finishModelStepWithoutToolCalls`ï¼‰ã€‚
            // `continue:true` + éžç©º additionalContext + æœªè¶…è¿‡ 3 å±‚ â†’ æŠŠä¸Šä¸‹æ–‡ä½œä¸º
            // user æ¶ˆæ¯æ³¨å…¥åŽ†å²å¹¶ç»§ç»­ä¸‹ä¸€æ¬¡æ¨¡åž‹è¯·æ±‚ï¼›`stop_hook_active` æ ‡è®°ç»­è·‘ã€‚
            if stop_hook_count < MAX_STOP_HOOK_CONTINUATIONS {
                let hook_input = crate::workspace_hooks::runtime::HookInput {
                    session_id: session.id.clone(),
                    cwd: session.workspace_root.to_string_lossy().to_string(),
                    mode: session.collaboration_mode(),
                    response_text: Some(streamed_text.clone()),
                    stop_hook_active: Some(stop_hook_count > 0),
                    ..Default::default()
                };
                let outcome = session
                    .run_hook_event_blocking(
                        crate::workspace_hooks::HookEventName::Stop,
                        None,
                        hook_input,
                        turn_id.to_string(),
                        "assistantWork",
                        None,
                    )
                    .await;
                let should_continue = outcome.hook_error.is_none()
                    && outcome.result.stop_should_continue == Some(true)
                    && !outcome.result.additional_contexts.is_empty();
                if should_continue {
                    stop_hook_count += 1;
                    let body = format_stop_hook_context(&outcome.result.additional_contexts);
                    push_turn_message(
                        history,
                        new_messages,
                        Message::text(MessageRole::User, body),
                    );
                    continue;
                }
            }
            // ç»ˆæ€å›žç­”ä¹Ÿæ˜¯åŽ†å²ï¼ˆè§„åˆ™ 3ï¼‰ï¼šå¦åˆ™ä¸‹ä¸€è½®é—®ã€Œä½ åˆšè¯´äº†ä»€ä¹ˆã€åªèƒ½é‡è¯»
            // å·¥ä½œåŒºã€‚
            if !streamed_text.is_empty() {
                push_turn_message(
                    history,
                    new_messages,
                    Message::text(MessageRole::Assistant, streamed_text.clone()),
                );
            }
            return Ok(());
        }

        // assistant å›žåˆå¸¦ tool_calls å…¥å²ï¼ˆprovider è¯·æ±‚ä½“å›žçŒçš„å¿…éœ€å½¢çŠ¶ï¼‰ã€‚
        // æ­£æ–‡ä¸é‡å¤å…¥å²ï¼šæœ¬è½®ä¸­é€”çš„æ¨¡åž‹æ–‡å­—åªæ˜¯å·¥å…·å›žåˆçš„å‰å¥ï¼Œå·¥å…·å›žåˆçš„
        // tool_use block ç”± tool_calls æ‰¿è½½ï¼Œé¢å¤–å†å¡žä¸€æ¡æ–‡æœ¬ä¼šè®©ä¸‹ä¸€è½®è¯·æ±‚ä½“
        // å‡ºçŽ°ã€Œæœ‰æ–‡æœ¬å´æ— å¯¹åº” tool_useã€çš„æ‚¬ç©º assistant å›žåˆã€‚
        push_turn_message(
            history,
            new_messages,
            Message {
                role: MessageRole::Assistant,
                parts: Vec::new(),
                tool_call_id: None,
                tool_calls: to_tool_call_requests(&round.tool_calls),
                reasoning: Vec::new(),
            },
        );

        for call in &round.tool_calls {
            let signature = format!("{}::{}", call.name, call.input);
            if last_signature.as_deref() == Some(signature.as_str()) {
                repeated += 1;
            } else {
                repeated = 1;
                last_signature = Some(signature);
            }
            if repeated >= REPEATED_TOOL_CALL_LIMIT {
                return Err(AdapterError::new(
                    ModelErrorCode::InvalidModelRequest,
                    format!(
                        "{FAULT_REPEATED_TOOL_CALL}: {REPEATED_TOOL_CALL_LIMIT} identical consecutive calls to {}",
                        call.name
                    ),
                ));
            }

            let input_text = call.input.to_string();
            lines.extend(session.project_tool_call(
                turn_id,
                &call.id,
                &call.name,
                "running",
                &input_text,
                None,
                None,
                None,
                None,
            ));
            // PreToolUseï¼šdeny/block æ—¶å·¥å…·**ä¸æ‰§è¡Œ**ï¼ˆæ¨¡åž‹æ”¶åˆ°çš„æ˜¯ä¸€æ¡é”™è¯¯ç»“æžœï¼‰ï¼Œ
            // allow æ—¶è·³è¿‡ permission è¯¢é—®ï¼›updatedInput è¦†ç›–æ¨¡åž‹ç»™çš„å‚æ•°ã€‚
            let mut hook_input = crate::workspace_hooks::runtime::HookInput {
                session_id: session.id.clone(),
                cwd: session.workspace_root.to_string_lossy().to_string(),
                mode: session.collaboration_mode(),
                tool_name: Some(call.name.clone()),
                tool_input: Some(call.input.clone()),
                tool_call_id: Some(call.id.clone()),
                ..Default::default()
            };
            let pre = session
                .run_hook_event_blocking(
                    crate::workspace_hooks::HookEventName::PreToolUse,
                    Some(call.name.clone()),
                    hook_input.clone(),
                    turn_id.to_string(),
                    "toolBefore",
                    Some(call.id.clone()),
                )
                .await;
            let mut effective_call = call.clone();
            if let Some(updated) = &pre.result.updated_input {
                if updated.is_object() {
                    effective_call.input = updated.clone();
                }
            }
            let pre_denied = pre.result.block_requested
                || pre.result.permission_behavior
                    == Some(crate::workspace_hooks::runtime::PermissionBehavior::Deny);
            let pre_allowed = pre.result.permission_behavior
                == Some(crate::workspace_hooks::runtime::PermissionBehavior::Allow);
            let pre_context = wrap_hook_context(&pre.result.additional_contexts);
            let output = if let Some(error) = &pre.hook_error {
                Err(ToolError::new(
                    ToolErrorCode::ExecutionFailed,
                    format!("workspace hook failed: {error}"),
                ))
            } else if pre_denied {
                Err(ToolError::new(
                    ToolErrorCode::PermissionDenied,
                    format!(
                        "blocked by workspace hook: {}",
                        pre.result
                            .stop_reason
                            .as_deref()
                            .unwrap_or("no reason given")
                    ),
                ))
            } else {
                execute_tool(&effective_call, session, deps, turn_id, pre_allowed).await
            };
            let (status, error) = match &output {
                Ok(_) => ("success".to_string(), None),
                Err(error) => (
                    if matches!(error.code, ToolErrorCode::Cancelled) {
                        "cancelled".to_string()
                    } else {
                        "error".to_string()
                    },
                    Some((error.code.as_str().to_string(), error.message.clone())),
                ),
            };
            let error_ref = error
                .as_ref()
                .map(|(code, message)| (code.as_str(), message.as_str()));
            let output_text = match &output {
                Ok(text) => Some(text.as_str()),
                // The error message is the row's visible output too; the UI renders
                // `output.text` for both success and failure.
                Err(error) => Some(error.message.as_str()),
            };
            let display = output.as_ref().ok().and_then(|text| {
                if let Some(tool) = deps.registry.get(&call.name) {
                    tool.result_display_for(&effective_call.input, text)
                } else {
                    deps.registry
                        .get_async(&call.name)
                        .and_then(|tool| tool.result_display_for(&effective_call.input, text))
                }
            });
            let work_id = output
                .as_ref()
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .and_then(|value| {
                    value["workId"]
                        .as_str()
                        .or_else(|| value["agentId"].as_str())
                        .or_else(|| value["backgroundTaskId"].as_str())
                        .map(str::to_string)
                });
            lines.extend(session.project_tool_call(
                turn_id,
                &call.id,
                &call.name,
                &status,
                &input_text,
                error_ref,
                output_text,
                display,
                work_id.as_deref(),
            ));
            // TodoWrite owns session state, not a workspace file: persist it here so a
            // restart can read the list back (TS `sessionStore.updateTodos`).
            if call.name == "TodoWrite" && output.is_ok() {
                if let Err(error) = session.persist_todos() {
                    eprintln!("[zcode-host] TodoWrite persistence failed ({turn_id}): {error}");
                }
            }

            // PostToolUse / PostToolUseFailureï¼šé™„åŠ ä¸Šä¸‹æ–‡ï¼ˆå«é˜»æ–­ç†ç”±ï¼‰éšå·¥å…·ç»“æžœå›žçŒã€‚
            hook_input.tool_response = output
                .as_ref()
                .ok()
                .map(|text| serde_json::Value::String(text.clone()));
            hook_input.error = output
                .as_ref()
                .err()
                .map(|error| json!({"message": error.message, "code": error.code.as_str()}));
            let post_event = if output.is_ok() {
                crate::workspace_hooks::HookEventName::PostToolUse
            } else {
                crate::workspace_hooks::HookEventName::PostToolUseFailure
            };
            let post = session
                .run_hook_event_blocking(
                    post_event,
                    Some(call.name.clone()),
                    hook_input,
                    turn_id.to_string(),
                    "toolAfter",
                    Some(call.id.clone()),
                )
                .await;
            let mut result_text = match &output {
                Ok(text) => text.clone(),
                Err(error) => error.to_model_text(),
            };
            if !pre_context.is_empty() {
                result_text = format!("{result_text}\n\n{pre_context}");
            }
            let post_context = wrap_hook_context(&post.result.additional_contexts);
            if !post_context.is_empty() {
                result_text = format!("{result_text}\n\n{post_context}");
            }
            if let Some(error) = &post.hook_error {
                result_text = format!("{result_text}\n\n[workspace hook failed] {error}");
            }
            let result_text = model_budgeted_result(deps, &call.name, result_text);
            let mut tool_message = Message::text(MessageRole::Tool, result_text);
            tool_message.tool_call_id = Some(call.id.clone());
            push_turn_message(history, new_messages, tool_message);
        }
    }

    Err(AdapterError::new(
        ModelErrorCode::ModelRequestFailed,
        format!(
            "{FAULT_TOOL_ROUND_LIMIT}: {max_rounds} model/tool rounds without a terminal answer"
        ),
    ))
}

/// Apply the tool's `maxModelBytes` / `previewDirection` to the text that enters the
/// model context. The row projection keeps the full output; only the model-facing
/// copy is bounded, and the truncation is announced (never silent).
fn model_budgeted_result(deps: &TurnDeps, tool_name: &str, text: String) -> String {
    let contract = deps
        .registry
        .get(tool_name)
        .map(|tool| tool.contract())
        .or_else(|| {
            deps.registry
                .get_async(tool_name)
                .map(|tool| tool.contract())
        });
    let Some(contract) = contract else {
        return text;
    };
    let max = contract.max_model_bytes.max(1);
    if text.len() <= max {
        return text;
    }
    let tag = format!("[Tool output truncated by resultBudget: maxModelBytes={max}]");
    if contract.preview_direction == "tail" {
        let budget = max.saturating_sub(tag.len() + 1);
        let mut start = text.len().saturating_sub(budget);
        while start > 0 && !text.is_char_boundary(start) {
            start -= 1;
        }
        format!("{tag}\n{}", &text[start..])
    } else {
        let budget = max.saturating_sub(tag.len() + 1);
        let mut end = budget.min(text.len());
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}\n{tag}", &text[..end])
    }
}

fn to_tool_call_requests(calls: &[ModelToolCall]) -> Vec<ToolCallRequest> {
    calls
        .iter()
        .map(|call| ToolCallRequest {
            id: call.id.clone(),
            name: call.name.clone(),
            input: call.input.clone(),
        })
        .collect()
}

/// æƒé™é—¸é—¨ + æ‰§è¡Œã€‚é”™è¯¯ä»¥ç¨³å®šæ–‡æœ¬å›žçŒæ¨¡åž‹ï¼ˆæ¨¡åž‹éœ€è¦èƒ½æ®æ­¤ä¿®æ­£ï¼Œè€Œä¸æ˜¯çŒœï¼‰ã€‚
/// 文件编辑族工具（edit 模式免审批面，specs/permission-mode-gate.md 规则表）。
/// 按名称分类与契约解耦是有意的：这三个工具的全部调用形态都是写文件，
/// 不存在「同名只读调用」需要 is_read_only_invocation 细分的情形。
pub(crate) fn is_file_edit_tool_name(name: &str) -> bool {
    matches!(name, "Write" | "Edit" | "ApplyPatch")
}

/// 生效授权（按调用现算）= 进程启动 flag 或会话级一次性授权或协作模式豁免：
/// - yolo：全部非只读工具免审批；
/// - edit：仅文件编辑族免审批，其余（Bash 等）照常走审批闸门；
/// - plan/build/auto/autoEdit：无模式豁免（plan 的拒绝规则在闸门内更靠前）。
/// auto/autoEdit 在实时闸门中刻意按 build 语义处理——它们不可用户切换，
/// headless 自动化场景的语义需先对齐产品规则（见 spec「明确不做」）。
pub(crate) fn effective_full_access(
    spawn_full_access: bool,
    session_grant: bool,
    mode: &str,
    tool_name: &str,
) -> bool {
    spawn_full_access
        || session_grant
        || mode == "yolo"
        || (mode == "edit" && is_file_edit_tool_name(tool_name))
}

async fn execute_tool(
    call: &ModelToolCall,
    session: &Arc<Session>,
    deps: &TurnDeps,
    turn_id: &str,
    hook_allowed: bool,
) -> Result<String, ToolError> {
    let sync_tool = deps.registry.get(&call.name);
    let async_tool = deps.registry.get_async(&call.name);
    if sync_tool.is_none() && async_tool.is_none() {
        // 失败模型（specs「Tool disclosure」）：目录里的工具未激活时，错误要
        // 给出恢复路径（ToolSearch），而不是只报“不存在”。
        let hint = if deps.tool_search.is_some() {
            "; it may be in the tool catalog — call ToolSearch with a short query to activate it"
        } else {
            ""
        };
        return Err(ToolError::new(
            ToolErrorCode::InvalidInput,
            format!("no tool named {} in this host increment{hint}", call.name),
        ));
    }
    let host = deps.host.get().and_then(|weak| weak.upgrade());
    let ctx = ToolContext {
        workspace_root: session.workspace_root.clone(),
        // ç”Ÿæ•ˆæŽˆæƒ = å¯åŠ¨ flag æˆ–ç”¨æˆ·åœ¨ permission äº¤äº’é‡ŒæŽˆäºˆçš„ä¼šè¯çº§æŽˆæƒã€‚
        // 修复（specs/permission-mode-gate.md）：协作模式此前从不进入授权闸门——
        // yolo/edit 在 UI 可切换、会话 meta 也持久化，但闸门只看启动 flag 与一次性
        // 会话授权，导致 Full access 模式下每次工具调用仍弹审批。模式是可逆开关，
        // 必须按调用现算（切换模式下一个调用即生效），不能折叠进一次性 flag。
        full_access: effective_full_access(
            deps.full_access,
            session.full_access_granted(),
            &session.collaboration_mode(),
            &call.name,
        ),
        // æœ‰è®¢é˜…è€…æ‰å¯èƒ½æœ‰äººåº”ç­” permissionï¼›headless æ—¶å·¥å…·å±‚ fail-closedã€‚
        interactive: session.has_subscribers(),
        trace_id: session.log_epoch(),
        turn_id: turn_id.to_string(),
        session_id: session.id.clone(),
        model_ref: deps
            .provider_config
            .as_ref()
            .map(|config| config.model.clone()),
        tool_call_id: Some(call.id.clone()),
        plan_mode: session.is_plan_mode(),
        read_state: Arc::clone(&session.read_state),
        cancel: Arc::clone(&session.cancel),
        todos: Arc::clone(&session.todos),
        provider_config: deps.provider_config.clone(),
        ask_user: host.as_ref().map(|_| {
            Arc::new(crate::tools::ask_user::AskUserPrompter::new(Arc::clone(
                session,
            )))
        }),
        plan: host.as_ref().map(|host| {
            Arc::new(crate::tools::plan::PlanController::new(
                Arc::clone(host),
                Arc::clone(session),
            ))
        }),
        subagent: host.as_ref().map(|host| {
            Arc::new(crate::subagent::SubagentRunner::new(
                Arc::clone(host),
                Arc::clone(session),
            ))
        }),
        background: Some(Arc::clone(&session.background)),
        sessions: host.as_ref().map(|host| {
            Arc::new(crate::tools::read_session_context::HostSessionContext::new(
                Arc::clone(host),
            )) as Arc<dyn crate::tools::read_session_context::SessionContextPort>
        }),
        workflow: host.as_ref().and_then(|host| host.workflow_port()),
        automation: host.as_ref().and_then(|host| host.automation_port()),
        browser: host.as_ref().and_then(|host| host.browser_port()),
        computer: host.as_ref().and_then(|host| host.computer_port()),
        zvec: host.as_ref().and_then(|host| host.zvec_service()),
        offpeak: None,
        kernel: deps.kernel.clone(),
    };
    let authorization = match (&sync_tool, &async_tool) {
        (Some(tool), _) => deps.registry.authorize(tool.as_ref(), &call.input, &ctx),
        (None, Some(tool)) => deps
            .registry
            .authorize_async(tool.as_ref(), &call.input, &ctx),
        (None, None) => unreachable!("checked above"),
    };
    match authorization {
        crate::tools::Authorization::Allow => {}
        // PreToolUse hook æ˜Žç¡® allowï¼šè·³è¿‡è¯¢é—®ï¼ˆhook å°±æ˜¯è¿™æ¬¡çš„æŽˆæƒå†³å®šï¼‰ã€‚
        crate::tools::Authorization::Ask if hook_allowed => {}
        crate::tools::Authorization::Ask => {
            // PermissionRequest hookï¼šallow/deny æ˜¯æœ€ç»ˆå†³å®šï¼›æœªè¡¨æ€æ‰è¿› brokerã€‚
            let permission_hook = session
                .run_hook_event_blocking(
                    crate::workspace_hooks::HookEventName::PermissionRequest,
                    Some(call.name.clone()),
                    crate::workspace_hooks::runtime::HookInput {
                        session_id: session.id.clone(),
                        cwd: session.workspace_root.to_string_lossy().to_string(),
                        mode: session.collaboration_mode(),
                        tool_name: Some(call.name.clone()),
                        tool_input: Some(call.input.clone()),
                        tool_call_id: Some(call.id.clone()),
                        ..Default::default()
                    },
                    turn_id.to_string(),
                    "toolBefore",
                    Some(call.id.clone()),
                )
                .await;
            if let Some(error) = &permission_hook.hook_error {
                return Err(ToolError::new(
                    ToolErrorCode::ExecutionFailed,
                    format!("workspace hook failed: {error}"),
                ));
            }
            match permission_hook.result.permission_behavior {
                Some(crate::workspace_hooks::runtime::PermissionBehavior::Deny) => {
                    return Err(ToolError::new(
                        ToolErrorCode::PermissionDenied,
                        format!(
                            "{} was denied by a workspace hook{}",
                            call.name,
                            permission_hook
                                .result
                                .permission_decision_reason
                                .as_deref()
                                .map(|reason| format!(": {reason}"))
                                .unwrap_or_default()
                        ),
                    ));
                }
                Some(crate::workspace_hooks::runtime::PermissionBehavior::Allow) => {}
                _ => {}
            }
            if permission_hook.result.permission_behavior
                == Some(crate::workspace_hooks::runtime::PermissionBehavior::Allow)
            {
                // hook å·²æŽˆæƒï¼Œè·³è¿‡ brokerã€‚
            } else {
                let summary = format!("{} requires your approval", call.name);
                match session
                    .request_permission(&call.id, &call.name, &summary, &call.input)
                    .await
                {
                    crate::host_interactions::PermissionOutcome::Allowed => {}
                    crate::host_interactions::PermissionOutcome::Denied => {
                        return Err(ToolError::new(
                            ToolErrorCode::PermissionDenied,
                            format!("{} was denied by the user", call.name),
                        ));
                    }
                    crate::host_interactions::PermissionOutcome::Cancelled => {
                        return Err(ToolError::new(
                            ToolErrorCode::Cancelled,
                            format!("{} approval was cancelled", call.name),
                        ));
                    }
                }
            }
        }
        crate::tools::Authorization::Deny(message) => {
            return Err(ToolError::new(ToolErrorCode::PermissionDenied, message));
        }
    }
    // æ–‡ä»¶å˜æ›´å°è´¦ï¼šå¿…é¡»åœ¨æ‰§è¡Œ**ä¹‹å‰**æŠ“"æ”¹åŠ¨å‰"å¿«ç…§â€”â€”å·¥å…·è½ç›˜ä¹‹åŽå°±å†ä¹Ÿæ‹¿ä¸åˆ°
    // æ—§å†…å®¹ï¼Œè€Œæ²¡æœ‰æ—§å†…å®¹å°±æ²¡æœ‰å®‰å…¨çš„å›žæ»šï¼ˆrewind ä¼šæŠŠå®ƒåˆ¤æˆä¸å¯å›žæ»šï¼‰ã€‚
    let contract = sync_tool
        .as_ref()
        .map(|tool| tool.contract())
        .or_else(|| async_tool.as_ref().map(|tool| tool.contract()))
        .expect("a tool was selected above");
    let pending_change = crate::file_ledger::capture_before(
        &ctx,
        contract.read_only,
        contract.side_effect_scope,
        &contract.name,
        &call.input,
    );
    let input = call.input.clone();
    // Span for this tool call: chains the UI trace_id down to the actual work
    // and measures the real duration (plan W4). Recorded on drop/finish.
    let tool_span = crate::telemetry_spans::SpanGuard::start(
        &ctx.trace_id,
        None,
        &format!("tool/{}", contract.name),
        "tool",
    );
    let result = if let Some(tool) = sync_tool {
        // é˜»å¡žæ± ï¼šåŒæ­¥å·¥å…·ä¼šè·‘å­è¿›ç¨‹ / nc-tools Kernel / HTTPï¼Œä¸èƒ½å ä½ turn çš„
        // async è¿è¡Œæ—¶çº¿ç¨‹ï¼›ä¸²è¡Œè¯­ä¹‰ç”±è°ƒç”¨ç‚¹ä¿è¯ã€‚
        let tool = Arc::clone(&tool);
        tokio::task::spawn_blocking(move || tool.execute(&input, &ctx))
            .await
            .map_err(|error| {
                ToolError::new(
                    ToolErrorCode::ExecutionFailed,
                    format!("tool task failed: {error}"),
                )
            })?
    } else if let Some(tool) = async_tool {
        // äº¤äº’/å­ä»£ç†/å·¥ä½œæµå·¥å…·å¿…é¡»ç­‰å¾…è¿è¡Œæ—¶äº‹ä»¶ï¼Œä¸èƒ½è¿›é˜»å¡žæ± ã€‚
        tool.execute(&input, &ctx).await
    } else {
        unreachable!("checked above")
    };
    match &result {
        Ok(_) => tool_span.finish("ok"),
        Err(error) => tool_span.fail(&error.message),
    }
    // åªæœ‰å·¥å…·çœŸçš„æˆåŠŸæ‰è®°è´¦ï¼šå¤±è´¥çš„è°ƒç”¨æ²¡æœ‰æ”¹å˜å·¥ä½œåŒºï¼Œè®°è¿›åŽ»ä¼šè®© rewind
    // åŽ»"æ¢å¤"ä¸€ä¸ªä»Žæœªå­˜åœ¨è¿‡çš„ç‰ˆæœ¬ã€‚
    if let (Some(pending), Ok(_)) = (pending_change, &result) {
        // è®°è´¦å¤±è´¥ä¸æŽ¨ç¿»æœ¬è½®ï¼šæ–‡ä»¶å·²ç»çœŸçš„æ”¹äº†ï¼Œå·¥å…·ç»“æžœä¹Ÿå·²ç»æ˜¯çœŸçš„ã€‚ä½†å°è´¦ç¼ºä¸€å—
        // å°±æ„å‘³ç€è¿™ä¸€æ¡æ°¸è¿œå›žæ»šä¸äº†ï¼Œæ‰€ä»¥å¿…é¡»å‡ºå£°ï¼ˆtyped fault åè¿› stderrï¼‰ã€‚
        if let Err(error) = crate::file_ledger::record_after(
            session.file_ledger(),
            turn_id,
            &call.id,
            &contract.name,
            pending,
        ) {
            eprintln!(
                "[zcode-host] fault.fileLedgerNotPersisted ({turn_id}/{contract_name}):                  the file changed but cannot be rewound: {error}",
                contract_name = contract.name
            );
        }
    }
    result
}

/// å•æ¨¡åž‹å›žåˆï¼ˆå« provider executor çš„é‡è¯•/åˆ†ç±»/æµå¼æ‹¼è£…ï¼‰ã€‚
#[allow(clippy::too_many_arguments)]
async fn run_model_roundtrip(
    session: &Arc<Session>,
    config: &ProviderConfig,
    deps: &TurnDeps,
    tools: &[ToolDefinition],
    history: &[Message],
    row_id: u64,
    turn_id: &str,
    lines: &mut Vec<String>,
) -> Result<RoundResult, AdapterError> {
    let response_id = format!("resp-{turn_id}");
    let provider_kind = config.provider_kind().map_err(|error| {
        AdapterError::new(ModelErrorCode::ProviderNotConfigured, error.to_string())
    })?;
    let options = RequestBodyOptions {
        model: &config.model,
        system: &deps.context.system_blocks,
        messages: history,
        tools,
        max_tokens: config.max_tokens,
        stream: config.stream,
    };
    let body = match provider_kind {
        ProviderKind::Anthropic => build_anthropic_messages_body(&options),
        ProviderKind::OpenaiCompatible => build_openai_compatible_body(&options),
    }?;
    let body_json = serde_json::to_string(&body).map_err(|error| {
        AdapterError::new(ModelErrorCode::InvalidModelRequest, error.to_string())
    })?;

    let mut headers = auth_headers(&config.api_key, resolved_auth_style(config, provider_kind));
    // è‡ªå®šä¹‰å¤´ï¼ˆTS `api.headers` â†’ `ProviderConfig.headers`ï¼‰åœ¨é‰´æƒå¤´ä¹‹åŽè¿½åŠ ï¼›
    // åŒåå¤´åŽè€…èƒœå‡ºï¼ˆå¤§å°å†™ä¸æ•æ„Ÿï¼‰ï¼Œå¯¹é½ `mergeModelRequestHeaders`ã€‚
    for (name, value) in &config.headers {
        let name = name.trim().to_string();
        let value = value.trim().to_string();
        if name.is_empty() || value.is_empty() {
            continue;
        }
        let lower = name.to_lowercase();
        headers.retain(|(existing, _)| existing.to_lowercase() != lower);
        headers.push((name, value));
    }
    let transport_request = TransportRequest {
        url: config.endpoint_url(),
        // é‰´æƒå¤´æŒ‰ config çš„ authStyle é€‰æ‹©ï¼ˆç¼ºçœ kind åŽŸç”Ÿï¼šanthropic â†’ x-api-key +
        // anthropic-versionï¼Œopenai-compatible â†’ Authorization: Bearerï¼‰ã€‚
        headers,
        body: body_json,
    };
    let stream_request = StreamRequest {
        transport_request,
        provider_kind,
        retry: nc_code_provider::retry::RetryOptions::default(),
        retry_budget: None,
        off_peak: false,
        preserve_provider_stream_boundaries: false,
        stream_idle_timeout_base_ms: None,
        stream_idle_timeout_retry_number: None,
        is_cancelled: Arc::new({
            let session = Arc::clone(session);
            move || session.cancel.load(std::sync::atomic::Ordering::SeqCst)
        }),
    };

    let timing = nc_code_provider::timing::StreamTiming::new();
    let mut transport =
        nc_code_provider::timing::TimedTransport::new(HttpTransport::new(), timing.clone());
    let clock = RealClock;
    session.record_model_request();
    let execution = executor::execute(&mut transport, &clock, &stream_request).await;
    let request_id = format!("req-{turn_id}");
    if let Some(host) = deps.host.get().and_then(|weak| weak.upgrade()) {
        host.ttft_mark_request(
            turn_id,
            &request_id,
            &config.base_url,
            &config.model,
            &execution.traces,
        );
    }
    if let Some(failure) = execution.failure {
        session.record_model_error();
        return Err(failure);
    }

    let mut text = String::new();
    let mut tool_calls = Vec::new();
    let mut usage: Option<ModelUsage> = None;
    let mut first_output_marked = false;
    // å½“å‰æ‰“å¼€çš„ reasoning è¡Œï¼š(rowId, ç´¯è®¡æ­£æ–‡, å¼€å¯æ—¶åˆ» ms)ã€‚
    let mut reasoning: Option<(u64, String, i64)> = None;
    for event in &execution.events {
        match event {
            ModelStreamEvent::TextDelta { text: chunk, .. } => {
                text.push_str(chunk);
                if !first_output_marked {
                    first_output_marked = true;
                    if let Some(host) = deps.host.get().and_then(|weak| weak.upgrade()) {
                        host.ttft_mark_first_output(turn_id, "text");
                    }
                }
            }
            ModelStreamEvent::ReasoningStart { .. } => {
                if let Some((row_id, acc, started)) = reasoning.take() {
                    lines.extend(session.project_reasoning_final(
                        row_id,
                        turn_id,
                        &response_id,
                        &acc,
                        "complete",
                        Some(now_ms() - started),
                    ));
                }
                let (row_id, mut open_lines) =
                    session.project_reasoning_start(turn_id, &response_id);
                lines.append(&mut open_lines);
                reasoning = Some((row_id, String::new(), now_ms()));
            }
            ModelStreamEvent::ReasoningDelta { text: delta, .. } => {
                if reasoning.is_none() {
                    let (row_id, mut open_lines) =
                        session.project_reasoning_start(turn_id, &response_id);
                    lines.append(&mut open_lines);
                    reasoning = Some((row_id, String::new(), now_ms()));
                }
                if let Some((row_id, acc, _)) = reasoning.as_mut() {
                    acc.push_str(delta);
                    let row_id = *row_id;
                    lines.extend(session.project_reasoning_delta(row_id, delta));
                }
            }
            ModelStreamEvent::ReasoningEnd { .. } => {
                if let Some((row_id, acc, started)) = reasoning.take() {
                    lines.extend(session.project_reasoning_final(
                        row_id,
                        turn_id,
                        &response_id,
                        &acc,
                        "complete",
                        Some(now_ms() - started),
                    ));
                }
            }
            ModelStreamEvent::ToolCall { tool_call } => tool_calls.push(tool_call.clone()),
            ModelStreamEvent::Finish {
                usage: finish_usage,
                ..
            } => {
                // ç´¯åŠ è€Œéžè¦†ç›–ï¼šå¤šè½® tool loop æ¯è½®éƒ½æœ‰ Finishï¼Œè¦†ç›–ä¼šä¸¢å‰å‡ è½®ç”¨é‡ã€‚
                session.accumulate_usage(&cumulative_usage(finish_usage));
                usage = Some(finish_usage.clone());
            }
            ModelStreamEvent::Error { error } => {
                if let Some((row_id, acc, started)) = reasoning.take() {
                    lines.extend(session.project_reasoning_final(
                        row_id,
                        turn_id,
                        &response_id,
                        &acc,
                        "interrupted",
                        Some(now_ms() - started),
                    ));
                }
                return Err(AdapterError::new(
                    ModelErrorCode::InvalidModelResponse,
                    error.to_string(),
                ));
            }
            _ => {}
        }
    }
    // æµç»“æŸæ—¶ä»æ‰“å¼€çš„ reasoning æ”¶å£ä¸º completeï¼ˆæ­£å¸¸è·¯å¾„ï¼‰ã€‚
    if let Some((row_id, acc, started)) = reasoning.take() {
        lines.extend(session.project_reasoning_final(
            row_id,
            turn_id,
            &response_id,
            &acc,
            "complete",
            Some(now_ms() - started),
        ));
    }
    if !text.is_empty() {
        lines.extend(session.project_assistant_delta(row_id, &text));
    }
    // The debug ledger observes this physical request: attempt traces are the
    // transport facts, `usage` is the provider's own Finish event.
    let started_at = execution
        .traces
        .first()
        .map(|trace| trace.started_at_ms)
        .unwrap_or(0);
    let ended_at = execution
        .traces
        .last()
        .and_then(|trace| trace.ended_at_ms)
        .unwrap_or(started_at);
    let provider_kind_name = match provider_kind {
        ProviderKind::Anthropic => "anthropic",
        ProviderKind::OpenaiCompatible => "openai-compatible",
    };
    if let Ok(mut ledger) = session.debug_ledger.lock() {
        ledger.record_request(
            &crate::session_debug::NetworkContext {
                trace_id: &session.log_epoch(),
                request_id: &request_id,
                query_source: "main",
                provider_id: config.provider_id.as_deref(),
                model_id: &config.model,
                provider_kind: provider_kind_name,
                base_url: &config.base_url,
                max_attempts: 1,
            },
            &execution.traces,
            Some(crate::session_debug::RoundInput {
                request_id: &request_id,
                started_at_ms: started_at,
                ended_at_ms: ended_at,
                first_content_at_ms: None,
                usage: usage.as_ref(),
            }),
        );
    }

    let throughput = measured_throughput(&timing, usage.as_ref());
    Ok(RoundResult {
        text,
        tool_calls,
        throughput,
    })
}

/// `specs/model-catalog-and-tps.md` Â§3: the host measures tok/s from the real
/// streaming window (firstâ†’last chunk) and the provider's own completion-token
/// usage; nothing is fabricated when the window is absent.
fn measured_throughput(
    timing: &nc_code_provider::timing::StreamTiming,
    usage: Option<&ModelUsage>,
) -> Option<Value> {
    let (_, _, _) = timing.window()?;
    let completion_tokens = usage.and_then(|usage| usage.output_tokens).unwrap_or(0);
    let elapsed_ms = timing.generation_ms();
    let tokens_per_second = if elapsed_ms > 0 {
        (completion_tokens as f64) * 1000.0 / (elapsed_ms as f64)
    } else {
        0.0
    };
    Some(json!({
        "completionTokens": completion_tokens,
        "elapsedMs": elapsed_ms,
        "tokensPerSecond": tokens_per_second,
        "windowSource": "generation",
        "estimated": false,
    }))
}

pub fn cumulative_usage(usage: &ModelUsage) -> Value {
    json!({
        "inputTokens": usage.input_tokens.unwrap_or(0),
        "outputTokens": usage.output_tokens.unwrap_or(0),
        "reasoningTokens": usage.reasoning_tokens.unwrap_or(0),
        "cacheReadTokens": usage.cache_read_tokens.unwrap_or(0),
        "cacheWriteTokens": usage.cache_write_tokens.unwrap_or(0),
    })
}

/// å‡ºç«™é‰´æƒå¤´ï¼šç”± `authStyle` å†³å®šï¼ˆ`bearer` â†’ Authorizationï¼›å¦åˆ™ x-api-key +
/// anthropic-versionï¼‰ã€‚kind åŽŸç”Ÿç¼ºçœåœ¨ `ProviderConfig::auth_style` é‡Œè§£æžï¼Œ
/// è¿™é‡Œåªè®¤æœ€ç»ˆæ ·å¼â€”â€”live endpoint å®žæµ‹æŠ“å‡ºçš„å½¢çŠ¶é”™è¯¯ï¼Œå›žå½’é”åœ¨æ­¤ã€‚
pub fn auth_headers(api_key: &str, auth_style: &str) -> Vec<(String, String)> {
    match auth_style {
        crate::provider_config::AUTH_STYLE_BEARER => vec![
            ("content-type".to_string(), "application/json".to_string()),
            ("authorization".to_string(), format!("Bearer {api_key}")),
        ],
        _ => vec![
            ("content-type".to_string(), "application/json".to_string()),
            ("x-api-key".to_string(), api_key.to_string()),
            ("anthropic-version".to_string(), "2023-06-01".to_string()),
        ],
    }
}

/// è½ç›˜æœ¬è½®ç”¨é‡äº‹å®žï¼ˆ`v4/usage/stats` çš„å”¯ä¸€ durable å†™è·¯å¾„ï¼‰ã€‚
///
/// äº‹å®žæ¥æºæ˜¯ä¼šè¯è‡ªèº«çš„ç´¯è®¡å™¨ä¸ŽæŠ•å½±è¡Œï¼štoken ç´¯è®¡æ¥è‡ªæ¯ä¸€è½® `Finish`ï¼ˆå¤šè½® tool
/// loop ç›¸åŠ ï¼‰ï¼Œå·¥å…·è°ƒç”¨/é”™è¯¯æ•°æ¥è‡ªæœ¬è½® toolCall è¡Œçš„ç¨³å®šçŠ¶æ€ï¼Œæ¨¡åž‹æ¥è‡ªä¼šè¯é…ç½®ï¼Œ
/// èµ·æ­¢æ—¶é—´æ¥è‡ª turnHeaderã€‚**åªå†™å·²æœ‰äº‹å®ž**ï¼šæ²¡æœ‰ usage çš„è½®æ¬¡ï¼ˆä¾‹å¦‚è¢« hook æ‹’ç»
/// åŽç«‹å³å¤±è´¥çš„è½®ï¼‰ç…§æ ·è½ä¸€æ¡ï¼Œtoken è®° 0â€”â€”è¯»é¢å› æ­¤èƒ½åŒºåˆ†"æ²¡æœ‰ç”¨é‡"ä¸Ž"ç¼ºäº‹å®ž"ã€‚
fn persist_usage_fact(
    session: &Arc<Session>,
    turn_id: &str,
    source_command_id: &str,
    header_state: &str,
    model_label: Option<&str>,
) {
    let usage = session.usage();
    let cumulative = usage
        .get("cumulative")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let field = |name: &str| cumulative.get(name).and_then(Value::as_u64).unwrap_or(0);
    let rows = session.rows_snapshot();
    let header = rows.iter().find(|row| {
        row.get("kind").and_then(Value::as_str) == Some("turnHeader")
            && row.get("sourceCommandId").and_then(Value::as_str) == Some(source_command_id)
    });
    let started_at = header
        .and_then(|row| row.get("startedAt").and_then(Value::as_i64))
        .unwrap_or_else(now_ms);
    let ended_at = header
        .and_then(|row| row.get("endedAt").and_then(Value::as_i64))
        .unwrap_or_else(now_ms)
        .max(started_at);
    let tool_rows: Vec<&Value> = rows
        .iter()
        .filter(|row| {
            row.get("kind").and_then(Value::as_str) == Some("toolCall")
                && row.get("turnId").and_then(Value::as_str) == Some(turn_id)
        })
        .collect();
    let tool_call_count = tool_rows.len() as u64;
    let tool_error_count = tool_rows
        .iter()
        .filter(|row| {
            row.get("status")
                .and_then(Value::as_str)
                .is_some_and(|status| status == "error" || status == "cancelled")
        })
        .count() as u64;
    // å·¥å…·æ€»è€—æ—¶ï¼šåªæœ‰ç»ˆæ€è¡Œå¸¦ startedAt/endedAtï¼Œç¼ºå¤±çš„æŒ‰ 0 è®¡ï¼ˆä¸çŒœï¼‰ã€‚
    let tool_total_ms: i64 = tool_rows
        .iter()
        .map(|row| {
            let start = row.get("startedAt").and_then(Value::as_i64).unwrap_or(0);
            let end = row.get("endedAt").and_then(Value::as_i64).unwrap_or(start);
            (end - start).max(0)
        })
        .sum();
    let model = session.model();
    let provider = session.provider();
    // The session's own model config is only populated by a `switchModelConfig` command;
    // a fresh session runs on the host provider config, which is the model actually
    // billed, so prefer the label the turn was executed with.
    let model = if model.is_empty() {
        model_label.unwrap_or_default().to_string()
    } else {
        model
    };
    // Per-tool rows: the aggregate ranks by name without re-scanning the transcript.
    // Built outside `json!` because the duration is a statement (a block is not a value).
    let tool_facts: Vec<Value> = tool_rows
        .iter()
        .map(|row| {
            let start = row.get("startedAt").and_then(Value::as_i64).unwrap_or(0);
            let end = row.get("endedAt").and_then(Value::as_i64).unwrap_or(start);
            json!({
                "name": row.get("toolName").and_then(Value::as_str).unwrap_or(""),
                "error": row
                    .get("status")
                    .and_then(Value::as_str)
                    .is_some_and(|status| status == "error" || status == "cancelled"),
                "durationMs": (end - start).max(0) as u64,
            })
        })
        .collect();
    let fact = json!({
        "turnId": turn_id,
        "sessionId": session.id,
        "state": header_state,
        "startedAt": started_at,
        "endedAt": ended_at,
        "durationMs": (ended_at - started_at).max(0),
        "modelId": if model.is_empty() { Value::Null } else { json!(model) },
        "providerId": if provider.is_empty() { Value::Null } else { json!(provider) },
        "inputTokens": field("inputTokens"),
        "outputTokens": field("outputTokens"),
        "reasoningTokens": field("reasoningTokens"),
        "cacheReadTokens": field("cacheReadTokens"),
        "cacheCreationTokens": field("cacheWriteTokens"),
        "toolCallCount": tool_call_count,
        "toolErrorCount": tool_error_count,
        "toolTotalMs": tool_total_ms,
        "modelRequestCount": session.turn_model_request_count(),
        "modelErrorCount": session.turn_model_error_count(),
        "tools": tool_facts,
    });
    if let Err(error) = session.append_usage_fact(&fact) {
        // durable å†™å¤±è´¥ä¸èƒ½è®©æœ¬è½®å¤±è´¥ï¼Œä½†å¿…é¡»å‡ºå£°ï¼šé™é»˜ä¸¢äº‹å®žä¼šè®©èšåˆè¯»é¢å°‘ä¸€æ®µã€‚
        eprintln!("[zcode-host] usage fact persistence failed ({turn_id}): {error}");
    }
}

fn finish_turn(
    session: &Arc<Session>,
    turn_id: &str,
    source_command_id: &str,
    header_state: &str,
    turn_phase: &str,
    model_label: Option<&str>,
    lines: &mut Vec<String>,
) {
    persist_usage_fact(
        session,
        turn_id,
        source_command_id,
        header_state,
        model_label,
    );
    lines.extend(session.project_turn_finished(turn_id, source_command_id, header_state));
    session.set_phase(turn_phase);
    // é˜Ÿåˆ—æš‚åœè¯­ä¹‰ï¼ˆTS queueState.pauseReasonï¼‰ï¼šstop â†’ stopped ä¸”æš‚åœé˜Ÿåˆ—ï¼›
    // turn é”™è¯¯ â†’ errorï¼›æˆåŠŸ â†’ æ¸…é™¤æš‚åœåŽŸå› ã€‚
    match header_state {
        "completedInterrupted" => {
            session.set_queue_auto_drain(false);
            session.set_queue_pause_reason(Some("stopped"));
        }
        "failed" => session.set_queue_pause_reason(Some("error")),
        _ => session.set_queue_pause_reason(None),
    }
    // WHY bump åœ¨æŠ•å½±**ä¹‹å‰**ï¼šrevision å¿…é¡»ä¸Žå®¢æˆ·ç«¯æ”¶åˆ°çš„æƒå¨æŠ•å½±åŒæ­¥å‰ç§»ã€‚
    // åŽŸæ¥ç”± `settle` åœ¨æ”¶å¸§ä¹‹åŽé™é»˜ +1ï¼Œå®¢æˆ·ç«¯æ°´ä½æ°¸è¿œè½åŽä¸€æ ¼ï¼Œç´§æŽ¥ç€çš„
    // CAS å‘½ä»¤ï¼ˆeditQueueItem / retryTurn / setAssistantFeedbackï¼‰ä¼šè¢«å…¨éƒ¨åˆ¤æˆ
    // `proto.staleRevision` â€”â€” e2e `branch_rerun_e2e` ç›´æŽ¥å¤çŽ°äº†è¿™ä¸ªå¤±è´¥ã€‚
    session.bump_revision();
    lines.extend(emit_state_update(Arc::clone(session)));
    // ç»ˆæ€å¼ºåˆ¶ flushï¼šturn çš„æœ€åŽä¸€å¸§ä¸ä¾èµ– ticker æ—¶åºï¼Œåè®®ä¸Šç¡®å®šæ€§æ”¶å£ã€‚
    lines.extend(session.project_deltas(Vec::new(), true));
}

/// control + revision + usage çš„ state.updated æŠ•å½±ï¼ˆå­—æ®µçº§æ•´ä½“æ›¿æ¢ï¼‰ã€‚
fn emit_state_update(session: Arc<Session>) -> Vec<String> {
    let phase = session.phase();
    let works = session.active_works();
    let control = snapshot::control(
        &phase,
        session.is_running(),
        session.cancel.load(std::sync::atomic::Ordering::SeqCst),
        session.last_error().as_ref(),
        &works,
    );
    let patch = json!({
        "control": control,
        "revision": session.revision(),
        "usage": session.usage(),
        "queue": session.queue_state(),
        "goal": session.goal_projection(),
        "availability": snapshot::availability(session.goal_status().as_deref()),
        "inputRouting": session.input_routing_value(),
    });
    session.project_deltas(vec![rows::state_updated(patch)], false)
}

/// æ‰‹åŠ¨åŽ‹ç¼©å‘½ä»¤ï¼ˆ`compact`ï¼‰ï¼šå¯¹ä¼šè¯åŽ†å²åš microcompact + LLM æ‘˜è¦åŽ‹ç¼©ï¼Œ
/// å¹¶ä»¥ `replace_history` æŒä¹…åŒ–ã€‚Rust ä¾§æ²¡æœ‰ TS çš„äº‹ä»¶/æŠ•å½±åŸºç¡€è®¾æ–½ï¼Œå› æ­¤
/// åªåšåŽ‹ç¼© + settleï¼Œä¸æŠ•å½± turn è¡Œï¼ˆä¸Ž Rust host çš„ç®€åŒ–æ¨¡åž‹ä¸€è‡´ï¼‰ã€‚
pub async fn run_compact(
    session: Arc<Session>,
    provider: Option<&ProviderConfig>,
    deps: &TurnDeps,
    admitted: Admitted,
) -> Vec<String> {
    let source_command_id = admitted.envelope.command_id.clone();
    // compact æ˜¯ç»´æŠ¤å‘½ä»¤ï¼Œä¸æ”¹ä¼šè¯ç”Ÿå‘½å‘¨æœŸç›¸ä½ï¼›ç»“æŸåŽæ¢å¤è¿›å…¥å‰çš„åˆæ³• phase
    // ï¼ˆsessionPhaseSchema æ²¡æœ‰ "idle"ï¼Œæ—§å®žçŽ°ç•™ä¸‹çš„ "idle" ä¼šè®©å®¢æˆ·ç«¯æ ¡éªŒå¤±è´¥ï¼‰ã€‚
    let previous_phase = session.phase();
    let mut lines: Vec<String> = Vec::new();
    session.set_phase("running");
    session.set_active_command(Some(source_command_id.clone()));
    session.set_eager_frames(true);

    let result: Result<(), AdapterError> = match provider {
        Some(config) => match session.history_snapshot() {
            Ok(mut history) => {
                let mut compacted = false;
                if turn_context::microcompact_messages(&mut history) > 0 {
                    compacted = true;
                }
                if history.len() > COMPACT_HISTORY_THRESHOLD_MESSAGES {
                    let cancel_probe: Arc<dyn Fn() -> bool + Send + Sync> = {
                        let session = Arc::clone(&session);
                        Arc::new(move || session.cancel.load(std::sync::atomic::Ordering::SeqCst))
                    };
                    if let Ok(summary) = crate::compact::compact_history(
                        config,
                        &deps.context,
                        &history,
                        cancel_probe,
                    )
                    .await
                    {
                        if summary.len() < history.len() {
                            history = summary;
                            compacted = true;
                        }
                    }
                }
                if compacted {
                    if let Err(error) = session.replace_history(&history) {
                        eprintln!(
                            "[zcode-host] {FAULT_HISTORY_NOT_PERSISTED} ({source_command_id}): {error}"
                        );
                        Err(AdapterError::new(
                            ModelErrorCode::ModelRequestFailed,
                            FAULT_HISTORY_NOT_PERSISTED.to_string(),
                        ))
                    } else {
                        Ok(())
                    }
                } else {
                    Ok(())
                }
            }
            Err(error) => {
                eprintln!("[zcode-host] {FAULT_HISTORY_NOT_PERSISTED}: {error}");
                Err(AdapterError::new(
                    ModelErrorCode::ModelRequestFailed,
                    FAULT_HISTORY_NOT_PERSISTED.to_string(),
                ))
            }
        },
        None => Err(AdapterError::new(
            ModelErrorCode::ProviderNotConfigured,
            "no provider configured; pass --provider-config to enable model calls",
        )),
    };

    match result {
        Ok(()) => {
            settle(
                &session,
                admitted,
                CommandStatus::Accepted,
                None,
                Some(json!({"type": "compact"})),
            );
        }
        Err(error) => {
            let code = if error.code == ModelErrorCode::ProviderNotConfigured {
                FAULT_PROVIDER_NOT_CONFIGURED.to_string()
            } else {
                FAULT_HISTORY_NOT_PERSISTED.to_string()
            };
            settle(&session, admitted, CommandStatus::Failed, Some(code), None);
        }
    }

    session.set_phase(&previous_phase);
    // compact æ”¹çš„æ˜¯æ¨¡åž‹åŽ†å²ï¼ˆå®¢æˆ·ç«¯ä¸æ¸²æŸ“ï¼Œä½†ç¡®å®žæ˜¯æƒå¨æŠ•å½±ï¼‰ï¼šä¸Ž turn åŒè§„åˆ™ï¼Œ
    // revision å¿…é¡»éšä¸€æ¡ `state.updated` ä¸€èµ·å‰ç§»ï¼Œä¸èƒ½é™é»˜ +1ã€‚
    session.bump_revision();
    lines.extend(emit_state_update(Arc::clone(&session)));
    lines
}

/// settleï¼šæŠŠç»ˆæ€å†™å›ž inbox å¹¶æŒä¹…åŒ–ï¼ˆå¹‚ç­‰é‡æçš„æƒå¨äº‹å®žï¼‰ã€‚
fn settle(
    session: &Arc<Session>,
    admitted: Admitted,
    status: CommandStatus,
    reason_code: Option<String>,
    result: Option<Value>,
) {
    let final_ = match (&status, &reason_code) {
        (CommandStatus::Accepted, _) => CommandFinal::accepted(),
        (_, Some(code)) => CommandFinal::with_reason(status, code.clone()),
        (_, None) => CommandFinal::accepted(),
    };
    let final_ = CommandFinal { result, ..final_ };
    let merged = nc_code_core::protocol::merge_final(&admitted.ack, &final_);
    let merged_value = serde_json::to_value(&merged).unwrap_or(Value::Null);
    if let Err(error) = session.persist_ack(&admitted.envelope.command_id, &merged_value) {
        eprintln!(
            "[zcode-host] persist_ack failed for {}: {error}",
            admitted.envelope.command_id
        );
    }
    let _ = session.inbox.settle(admitted.ticket, final_);
    // å‰å°æ‰§è¡Œç»“æŸï¼šæ¸…é™¤ stop æŠ¤æ çš„ç›®æ ‡ï¼Œé¿å…è¿Ÿåˆ°çš„ stop è¯¯æ€ä¸‹ä¸€è½®ï¼›
    // åŒæ—¶å…³é—­ eager å¸§æŠ•é€’ï¼ˆç»ˆæ€å¸§å·²åœ¨ finish_turn çš„ forced flush ä¸­æŠ•é€’ï¼‰ã€‚
    session.set_active_command(None);
    session.set_eager_frames(false);
    // æ³¨æ„ï¼šè¿™é‡Œ**ä¸**æŽ¨è¿› revisionã€‚revision ä¸Ž"å®¢æˆ·ç«¯å·²æ”¶åˆ°çš„æƒå¨æŠ•å½±"å¿…é¡»ä¸€ä¸€å¯¹åº”ï¼Œ
    // é™é»˜ +1 ä¼šè®©æ‰€æœ‰åŽç»­ CAS å‘½ä»¤ stale-by-oneï¼ˆè§ finish_turn çš„æ³¨é‡Šï¼‰ã€‚
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yolo_mode_bypasses_every_tool() {
        // specs/permission-mode-gate.md 场景 1：yolo 下任何工具（含非编辑族）免审批。
        for tool in ["Bash", "Write", "Edit", "ApplyPatch", "Read", "mcp_some_server"] {
            assert!(
                effective_full_access(false, false, "yolo", tool),
                "yolo must cover {tool}"
            );
        }
    }

    #[test]
    fn edit_mode_covers_only_file_edit_tools() {
        // 场景 2：edit 免文件编辑族审批，Bash 等非编辑族照常走闸门。
        for tool in ["Write", "Edit", "ApplyPatch"] {
            assert!(effective_full_access(false, false, "edit", tool), "edit must cover {tool}");
        }
        for tool in ["Bash", "Read", "mcp_some_server"] {
            assert!(
                !effective_full_access(false, false, "edit", tool),
                "edit must not cover {tool}"
            );
        }
    }

    #[test]
    fn build_mode_has_no_mode_exemption() {
        // 场景 3：build 维持原义——只有 flag/授权位能豁免。
        assert!(!effective_full_access(false, false, "build", "Write"));
        assert!(!effective_full_access(false, false, "build", "Bash"));
    }

    #[test]
    fn spawn_flag_and_session_grant_still_apply_in_any_mode() {
        // 既有两条豁免路径不受模式影响（含 build/plan）。
        assert!(effective_full_access(true, false, "build", "Bash"));
        assert!(effective_full_access(false, true, "build", "Bash"));
    }

    #[test]
    fn unknown_and_auto_modes_fall_back_to_build_semantics() {
        // auto/autoEdit/垃圾值：实时闸门按 build 处理（spec「明确不做」）。
        for mode in ["auto", "autoEdit", "garbage", ""] {
            assert!(!effective_full_access(false, false, mode, "Write"), "{mode} must not exempt");
            assert!(!effective_full_access(false, false, mode, "Bash"), "{mode} must not exempt");
        }
    }

    #[test]
    fn auth_headers_match_provider_shape() {
        let openai = auth_headers("k", crate::provider_config::AUTH_STYLE_BEARER);
        assert!(openai
            .iter()
            .any(|(name, value)| name == "authorization" && value == "Bearer k"));
        assert!(!openai.iter().any(|(name, _)| name == "x-api-key"));

        let anthropic = auth_headers("k", crate::provider_config::AUTH_STYLE_X_API_KEY);
        assert!(anthropic
            .iter()
            .any(|(name, value)| name == "x-api-key" && value == "k"));
        assert!(anthropic
            .iter()
            .any(|(name, value)| name == "anthropic-version" && value == "2023-06-01"));
        assert!(!anthropic.iter().any(|(name, _)| name == "authorization"));
    }

    #[test]
    fn auth_style_override_beats_kind_default() {
        let config = ProviderConfig {
            provider_id: None,
            kind: "anthropic".to_string(),
            base_url: "https://gw.example/v1".to_string(),
            api_key: "k".to_string(),
            model: "m".to_string(),
            max_tokens: 1024,
            auth_style: Some("bearer".to_string()),
            stream: true,
            extra_models: Vec::new(),
            reasoning_levels: Vec::new(),
            headers: Vec::new(),
        };
        assert_eq!(config.auth_style().expect("style"), "bearer");
        let headers = auth_headers(&config.api_key, config.auth_style().expect("style"));
        assert!(headers.iter().any(|(name, _)| name == "authorization"));
        // ç¼ºçœæ—¶ anthropic ç”¨åŽŸç”Ÿ x-api-keyã€‚
        let mut native = config.clone();
        native.auth_style = None;
        assert_eq!(native.auth_style().expect("style"), "x-api-key");
    }
}
