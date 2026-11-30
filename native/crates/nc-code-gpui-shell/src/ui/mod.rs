pub mod composer;
pub mod git;
pub mod interactions;
pub mod onboarding;
pub mod render;
pub mod settings;
pub mod sidebar;
pub mod terminal;
pub mod trajectory;
pub mod widgets;

use std::collections::HashMap;

use gpui::FocusHandle;
use serde_json::Value;

use crate::diff::{self, DiffLine};
use crate::rpc;
use crate::theme::{Theme, ThemeMode};

/// One sidebar task row, parsed leniently from the `zcode-task.listTasks` rows.
#[derive(Clone, Debug)]
pub struct TaskRow {
    pub id: String,
    pub title: String,
    pub status: String,
    /// Project/workspace label the task belongs to (sidebar grouping).
    pub project: Option<String>,
    /// Last-updated epoch millis for the row's relative timestamp.
    pub updated_at: i64,
}

/// Which outstanding RPC call a response id belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PendingKind {
    ListTasks,
    CreateTask,
    SendPrompt,
    GetSnapshot,
    CreateTerminal,
    Terminal,
    ListenData,
    ListenExit,
    GitSummary,
    GitChangesStaged,
    GitChangesUnstaged,
    SettingsGet,
    SettingsUpdate,
    OnboardingShould,
    CredentialLoad,
    CredentialSave,
    OnboardingAppend,
    OnboardingSync,
    ListenTaskEvents,
    /// v4 command ack (`sendConversationCommandV4` on the `zcode-agent` channel).
    V4Command,
    /// Fire-and-forget v4/channel acks (handshake, conversation subscribe).
    V4Ignored,
    /// Git write action (stage/unstage/discard/commit/push) — refreshes status on ack.
    GitAction,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TurnRole {
    User,
    Assistant,
}

/// A tool call rendered as an expandable card inside an assistant turn.
#[derive(Clone, Debug)]
pub struct ToolChip {
    pub name: String,
    pub status: String,
    pub input: Value,
    pub error: Option<String>,
}

/// One trajectory turn, parsed leniently from the `getTaskSnapshot` messages
/// (`ZCodePersistedMessage` projection — see
/// `native/crates/nc-code-services-agent/src/task_snapshot.rs`).
#[derive(Clone, Debug)]
pub struct ChatTurn {
    pub role: TurnRole,
    pub content: String,
    pub thought: Option<String>,
    pub tools: Vec<ToolChip>,
    pub timestamp: i64,
}

/// One changed file with its precomputed unified line diff.
#[derive(Clone, Debug)]
pub struct FileChange {
    pub path: String,
    pub lines: Vec<DiffLine>,
    pub added: usize,
    pub removed: usize,
}

/// A turn group of changed files (the snapshot's `fileChanges[]`).
#[derive(Clone, Debug)]
pub struct FileChangeGroup {
    pub turn_index: usize,
    pub files: Vec<FileChange>,
}

/// Repository summary from `git.getRepositorySummary`.
#[derive(Clone, Debug, Default)]
pub struct GitSummary {
    pub branch: String,
    pub tracking: Option<String>,
    pub ahead: i64,
    pub behind: i64,
    pub dirty: bool,
    pub is_repository: bool,
    pub git_available: bool,
}

/// One changed path from `git.getChanges`.
#[derive(Clone, Debug)]
pub struct GitChange {
    pub path: String,
}

/// A pending interaction projected in the task snapshot's runtime section
/// (`pendingPermissions` / `pendingElicitations`; shapes per
/// `nc-code-services-agent/src/snapshot.rs::pending_permissions`).
#[derive(Clone, Debug)]
pub struct PendingInteraction {
    pub kind: String,
    pub id: String,
    /// The v4 session the interaction belongs to (`snapshot.session.sessionId`).
    pub session_id: String,
    pub title: String,
    pub reason: String,
    pub options: Vec<(String, String)>,
}

/// Root GPUI model: the app shell state. All backend data arrives through
/// `rpc::Event`s drained on the GPUI executor; nothing here is faked.
pub struct ZcApp {
    pub client: rpc::Client,
    pub status: rpc::ConnectionStatus,
    pub mode: ThemeMode,
    pub tasks: Vec<TaskRow>,
    pub selected_task: Option<String>,
    pub turns: Vec<ChatTurn>,
    pub turns_loading: bool,
    pub composer: String,
    pub composer_focus: FocusHandle,
    pub pending_prompt: Option<String>,
    pub pending_task_id: Option<String>,
    pub busy: bool,
    pub error: Option<String>,
    pub next_request_id: u32,
    pub pending: HashMap<u32, PendingKind>,
    /// The full request for every pending call, so a failed one can be retried.
    pub pending_args: HashMap<u32, (String, String, Value)>,
    /// The last failed call, offered back to the user by the error banner.
    pub last_failed: Option<(PendingKind, String, String, Value)>,
    pub home_workspace: String,
    /// Files changed across the selected task's turns.
    pub file_changes: Vec<FileChangeGroup>,
    /// Keys of the tool-call cards currently expanded (`turn-index/tool-index`).
    pub expanded_tools: std::collections::HashSet<String>,
    /// Bottom terminal dock state (real PTY through the `terminal` channel).
    pub terminal_open: bool,
    pub terminal_id: Option<String>,
    pub terminal_lines: Vec<String>,
    pub terminal_tail: String,
    pub terminal_focus: FocusHandle,
    pub terminal_data_listen: Option<u32>,
    pub terminal_exit_listen: Option<u32>,
    /// Git dock state (branch/status through the `git` channel).
    pub git_open: bool,
    pub git_summary: Option<GitSummary>,
    pub git_staged: Vec<GitChange>,
    pub git_unstaged: Vec<GitChange>,
    pub git_loading: bool,
    /// Settings dock state (the `setting` channel's durable AppSettings).
    pub settings_open: bool,
    pub settings: Option<Value>,
    pub settings_loading: bool,
    pub settings_expanded: std::collections::HashSet<String>,
    /// Pending permission/elicitation interactions from the task snapshot.
    pub pending_interactions: Vec<PendingInteraction>,
    /// Onboarding/login state: `None` until `shouldOnboard` answered.
    pub onboarding_required: Option<bool>,
    pub onboarding_occupation: Option<String>,
    pub onboarding_interface_mode: String,
    pub onboarding_memory: bool,
    pub onboarding_proactive: bool,
    pub device_mid: Option<String>,
    /// `onDynamicTaskEvent` subscription id for the selected task.
    pub task_events_listen: Option<u32>,
    /// Set when a task event arrives; the poll loop refetches, debounced.
    pub snapshot_dirty: bool,
    pub last_snapshot_at: Option<std::time::Instant>,
    /// Runtime theme engine: the active definition id (`"zai"` = the
    /// hand-ported exact tokens) and the installed catalogue (built-ins plus
    /// any imported JSON).
    pub active_theme_id: String,
    pub installed_themes: Vec<crate::theme_engine::ThemeDefinition>,
    /// Paste field for importing a theme definition JSON.
    pub theme_import_draft: String,
    pub theme_import_focus: FocusHandle,
    /// i18n: resolved against the host language when `System`.
    pub locale_preference: crate::i18n::LocalePreference,
    pub system_locale: crate::i18n::Locale,
    /// Stable v4 command client id (`client-<uuid>`, commandFactory.ts).
    pub client_id: String,
    /// Git dock commit-message draft + its focus handle.
    pub git_commit_draft: String,
    pub git_commit_focus: FocusHandle,
}

impl ZcApp {
    pub fn new(origin: String, cx: &mut gpui::Context<Self>) -> Self {
        let client = rpc::spawn(origin);
        // The workspace the server registered: the user's home directory, same
        // as the Tauri/NC-UI shells.
        let home_workspace = home_dir();
        let composer_focus = cx.focus_handle();
        // Poll the RPC event channel on the GPUI background executor.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(40))
                    .await;
                if this.update(cx, |app, cx| app.drain_events(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            client,
            status: rpc::ConnectionStatus::Connecting,
            mode: ThemeMode::Dark,
            tasks: Vec::new(),
            selected_task: None,
            turns: Vec::new(),
            turns_loading: false,
            composer: String::new(),
            composer_focus,
            pending_prompt: None,
            pending_task_id: None,
            busy: false,
            error: None,
            next_request_id: 1,
            pending: HashMap::new(),
            pending_args: HashMap::new(),
            last_failed: None,
            home_workspace,
            expanded_tools: std::collections::HashSet::new(),
            file_changes: Vec::new(),
            terminal_open: false,
            terminal_id: None,
            terminal_lines: Vec::new(),
            terminal_tail: String::new(),
            terminal_focus: cx.focus_handle(),
            terminal_data_listen: None,
            terminal_exit_listen: None,
            git_open: false,
            git_summary: None,
            git_staged: Vec::new(),
            git_unstaged: Vec::new(),
            git_loading: false,
            settings_open: false,
            settings: None,
            settings_loading: false,
            settings_expanded: std::collections::HashSet::new(),
            pending_interactions: Vec::new(),
            onboarding_required: None,
            onboarding_occupation: None,
            onboarding_interface_mode: "coding".to_string(),
            onboarding_memory: true,
            onboarding_proactive: false,
            device_mid: None,
            task_events_listen: None,
            snapshot_dirty: false,
            last_snapshot_at: None,
            active_theme_id: "zai".to_string(),
            installed_themes: crate::theme_engine::builtin_definitions(),
            theme_import_draft: String::new(),
            theme_import_focus: cx.focus_handle(),
            locale_preference: crate::i18n::LocalePreference::System,
            system_locale: crate::i18n::system_locale(),
            client_id: format!("client-{}", uuid::Uuid::new_v4()),
            git_commit_draft: String::new(),
            git_commit_focus: cx.focus_handle(),
        }
    }

    /// The active locale (IntlProvider: preference resolved against the host
    /// system language).
    pub fn locale(&self) -> crate::i18n::Locale {
        crate::i18n::resolve_locale(self.locale_preference, self.system_locale)
    }

    /// Translate a catalog message in the active locale.
    pub fn t(&self, msg: crate::i18n::Msg) -> String {
        crate::i18n::format_message(self.locale(), msg, &[])
    }

    /// Apply the persisted locale from `setting.get()` (IntlProvider reads
    /// `settings.localePreference`, falling back to `settings.locale`).
    pub fn apply_stored_locale(&mut self, settings: &Value) {
        let preference = settings
            .get("localePreference")
            .and_then(Value::as_str)
            .and_then(crate::i18n::LocalePreference::parse)
            .or_else(|| {
                settings
                    .get("locale")
                    .and_then(Value::as_str)
                    .and_then(crate::i18n::Locale::from_code)
                    .map(crate::i18n::LocalePreference::Fixed)
            });
        if let Some(preference) = preference {
            self.locale_preference = preference;
        }
    }

    /// Switch the UI language and persist it through `setting.update` — the
    /// same `{locale, localePreference}` patch IntlProvider writes.
    pub fn set_locale_preference(&mut self, preference: crate::i18n::LocalePreference) {
        self.locale_preference = preference;
        let resolved = self.locale();
        self.call(
            "setting",
            "update",
            serde_json::json!({
                "locale": resolved.code(),
                "localePreference": preference.code(),
            }),
            PendingKind::SettingsUpdate,
        );
    }

    /// Cycle System → English → 中文 → System for the sidebar language pill.
    pub fn cycle_locale(&mut self) {
        let next = match self.locale_preference {
            crate::i18n::LocalePreference::System => {
                crate::i18n::LocalePreference::Fixed(crate::i18n::Locale::EnUs)
            }
            crate::i18n::LocalePreference::Fixed(crate::i18n::Locale::EnUs) => {
                crate::i18n::LocalePreference::Fixed(crate::i18n::Locale::ZhCn)
            }
            crate::i18n::LocalePreference::Fixed(crate::i18n::Locale::ZhCn) => {
                crate::i18n::LocalePreference::System
            }
        };
        self.set_locale_preference(next);
    }

    /// Short label for the language pill.
    pub fn locale_label(&self) -> &'static str {
        match self.locale_preference {
            crate::i18n::LocalePreference::System => "Sys",
            crate::i18n::LocalePreference::Fixed(crate::i18n::Locale::EnUs) => "EN",
            crate::i18n::LocalePreference::Fixed(crate::i18n::Locale::ZhCn) => "中文",
        }
    }

    /// Send a v4 command through the same channel face the web client uses
    /// (`zcode-agent.sendConversationCommandV4({workspacePath, envelope})` —
    /// agentConversationTransport.ts:350-367 → service.rs:1711-1719).
    pub fn send_v4_command(
        &mut self,
        command_type: &str,
        session_id: &str,
        payload: Value,
        kind: PendingKind,
    ) {
        let envelope =
            build_v4_envelope(&self.client_id, session_id, command_type, payload, now_ms());
        let workspace = self.home_workspace.clone();
        self.call(
            "zcode-agent",
            "sendConversationCommandV4",
            serde_json::json!({ "workspacePath": workspace, "envelope": envelope }),
            kind,
        );
    }

    /// `resolveInteraction` — first-writer-wins; the host re-answers with the
    /// authoritative pendingInteractions either way, and the snapshot refetch
    /// reconciles the dialog away.
    pub fn resolve_interaction(&mut self, interaction: &PendingInteraction, answer: Value) {
        if interaction.session_id.is_empty() || interaction.id.is_empty() {
            self.error = Some("Cannot resolve: missing session/interaction id".to_string());
            return;
        }
        self.send_v4_command(
            "resolveInteraction",
            &interaction.session_id,
            serde_json::json!({ "interactionId": interaction.id, "answer": answer }),
            PendingKind::V4Command,
        );
    }

    /// A git write action on the `git` channel; the workspace is always the
    /// shell's registered workspace (same as the read paths).
    pub fn git_action(&mut self, method: &str, params: Value) {
        let mut params = params;
        if let Some(object) = params.as_object_mut() {
            object.insert(
                "workspacePath".to_string(),
                Value::String(self.home_workspace.clone()),
            );
        }
        self.call("git", method, params, PendingKind::GitAction);
    }

    pub fn stage_paths(&mut self, paths: Vec<String>) {
        self.git_action("stagePaths", serde_json::json!({ "paths": paths }));
    }

    pub fn unstage_paths(&mut self, paths: Vec<String>) {
        self.git_action("unstagePaths", serde_json::json!({ "paths": paths }));
    }

    pub fn discard_paths(&mut self, paths: Vec<String>, staged: bool) {
        self.git_action(
            "discardPaths",
            serde_json::json!({ "paths": paths, "staged": staged }),
        );
    }

    pub fn commit_staged(&mut self, message: &str) {
        self.git_action(
            "commit",
            serde_json::json!({ "message": message, "stagedOnly": true }),
        );
    }

    pub fn push_branch(&mut self) {
        self.git_action("push", serde_json::json!({}));
    }

    /// Key handling for the focused git commit-message field.
    pub fn git_commit_key(&mut self, event: &gpui::KeyDownEvent, cx: &mut gpui::Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        match key {
            "enter" => self.submit_git_commit(),
            "backspace" => {
                self.git_commit_draft.pop();
            }
            "space" => self.git_commit_draft.push(' '),
            "escape" => {}
            _ if modifiers.control || modifiers.alt => {}
            _ => {
                if key.len() == 1 {
                    let ch = key.chars().next().expect("single-char key");
                    self.git_commit_draft.push(ch);
                }
            }
        }
        cx.notify();
    }

    pub fn submit_git_commit(&mut self) {
        let message = self.git_commit_draft.trim().to_string();
        if message.is_empty() || self.git_staged.is_empty() {
            return;
        }
        self.git_commit_draft.clear();
        self.commit_staged(&message);
    }

    /// Toggle the settings dock (also closes the other docks).
    pub fn toggle_settings(&mut self) {
        self.settings_open = !self.settings_open;
        if self.settings_open {
            self.git_open = false;
            self.terminal_open = false;
            self.close_terminal();
            self.request_settings();
        }
    }

    /// Read the durable AppSettings through the `setting` channel.
    /// Submit the onboarding answers: `appendRecord` then
    /// `syncSettingsFromRecord`, exactly like the TypeScript onboarding flow.
    pub fn complete_onboarding(&mut self) {
        let Some(device_mid) = self.device_mid.clone() else {
            return;
        };
        let Some(occupation) = self.onboarding_occupation.clone() else {
            return;
        };
        let completed_at = crate::ui::onboarding::iso_now();
        self.call(
            "onboarding-record",
            "appendRecord",
            serde_json::json!([
                device_mid,
                {
                    "occupation": occupation,
                    "interfaceMode": self.onboarding_interface_mode.clone(),
                    "memoryEnabled": self.onboarding_memory,
                    "proactiveSuggestionsEnabled": self.onboarding_proactive,
                    "completedAt": completed_at,
                }
            ]),
            PendingKind::OnboardingAppend,
        );
        self.call(
            "onboarding-record",
            "syncSettingsFromRecord",
            serde_json::json!({}),
            PendingKind::OnboardingSync,
        );
    }

    pub fn set_onboarding_occupation(&mut self, occupation: String) {
        self.onboarding_occupation = Some(occupation);
    }

    pub fn set_onboarding_interface_mode(&mut self, mode: String) {
        self.onboarding_interface_mode = mode;
    }

    pub fn set_onboarding_memory(&mut self, enabled: bool) {
        self.onboarding_memory = enabled;
    }

    pub fn set_onboarding_proactive(&mut self, enabled: bool) {
        self.onboarding_proactive = enabled;
    }

    pub fn request_settings(&mut self) {
        self.settings_loading = true;
        self.call(
            "setting",
            "get",
            serde_json::json!({}),
            PendingKind::SettingsGet,
        );
    }

    /// Flip one boolean setting through `setting.update`; the pane re-reads
    /// afterwards so the row always reflects persisted state.
    pub fn set_boolean_setting(&mut self, key: String, value: bool) {
        self.call(
            "setting",
            "update",
            serde_json::json!({ key: value }),
            PendingKind::SettingsUpdate,
        );
    }

    /// Toggle the git dock. The two docks share one slot: opening one closes
    /// the other (and disposes its PTY, so no orphan shell stays behind).
    pub fn toggle_git(&mut self) {
        self.git_open = !self.git_open;
        if self.git_open {
            self.settings_open = false;
            self.terminal_open = false;
            self.close_terminal();
            self.request_git();
        }
    }

    /// Refresh branch/status/changes through the `git` channel.
    pub fn request_git(&mut self) {
        let workspace = self.home_workspace.clone();
        self.git_loading = true;
        self.call(
            "git",
            "getRepositorySummary",
            serde_json::json!({ "workspacePath": workspace }),
            PendingKind::GitSummary,
        );
        let workspace = self.home_workspace.clone();
        self.call(
            "git",
            "getChanges",
            serde_json::json!({ "workspacePath": workspace, "sourceId": "staged" }),
            PendingKind::GitChangesStaged,
        );
        let workspace = self.home_workspace.clone();
        self.call(
            "git",
            "getChanges",
            serde_json::json!({ "workspacePath": workspace, "sourceId": "unstaged" }),
            PendingKind::GitChangesUnstaged,
        );
    }

    /// Toggle the bottom terminal dock. Opening creates a fresh PTY shell
    /// through the `terminal` channel; closing disposes it (no orphan shells).
    pub fn toggle_terminal(&mut self) {
        self.terminal_open = !self.terminal_open;
        if self.terminal_open {
            self.git_open = false;
            self.settings_open = false;
            if self.terminal_id.is_none() {
                let cwd = self.home_workspace.clone();
                self.call(
                    "terminal",
                    "create",
                    serde_json::json!({ "cols": 100, "rows": 30, "cwd": cwd }),
                    PendingKind::CreateTerminal,
                );
            }
        } else {
            self.close_terminal();
        }
    }

    fn listen_terminal(&mut self, id: String) {
        let data_id = self.next_request_id;
        self.next_request_id += 1;
        self.pending.insert(data_id, PendingKind::ListenData);
        self.terminal_data_listen = Some(data_id);
        let _ = self.client.cmd_tx.send(rpc::Cmd::Listen {
            id: data_id,
            channel: "terminal".to_string(),
            event: "onDynamicData".to_string(),
            arg: serde_json::json!(id.clone()),
        });
        let exit_id = self.next_request_id;
        self.next_request_id += 1;
        self.pending.insert(exit_id, PendingKind::ListenExit);
        self.terminal_exit_listen = Some(exit_id);
        let _ = self.client.cmd_tx.send(rpc::Cmd::Listen {
            id: exit_id,
            channel: "terminal".to_string(),
            event: "onDynamicExit".to_string(),
            arg: serde_json::json!(id),
        });
    }

    pub fn close_terminal(&mut self) {
        if let Some(id) = self.terminal_id.take() {
            self.call(
                "terminal",
                "dispose",
                serde_json::json!({ "id": id }),
                PendingKind::Terminal,
            );
        }
        self.terminal_lines.clear();
        self.terminal_tail.clear();
        self.terminal_data_listen = None;
        self.terminal_exit_listen = None;
    }

    pub fn write_terminal(&mut self, data: String) {
        if let Some(id) = self.terminal_id.clone() {
            self.call(
                "terminal",
                "write",
                serde_json::json!({ "id": id, "data": data }),
                PendingKind::Terminal,
            );
        }
    }

    pub fn toggle_tool(&mut self, key: String) {
        if !self.expanded_tools.remove(&key) {
            self.expanded_tools.insert(key);
        }
    }

    pub fn theme(&self) -> Theme {
        if self.active_theme_id != "zai"
            && let Some(definition) = self
                .installed_themes
                .iter()
                .find(|definition| definition.id == self.active_theme_id)
            && let Some(resolved) = crate::theme_engine::resolve_definition(definition, self.mode)
        {
            return resolved;
        }
        Theme::for_mode(self.mode)
    }

    /// Activate an installed theme by id.
    pub fn activate_theme(&mut self, id: &str) {
        if id == "zai" || self.installed_themes.iter().any(|d| d.id == id) {
            self.active_theme_id = id.to_string();
        }
    }

    /// Import a theme definition from JSON text: parse + validate, then
    /// replace any existing definition with the same id or append it.
    pub fn install_theme_json(&mut self, text: &str) -> Result<String, String> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|error| format!("Invalid JSON: {error}"))?;
        let definition = crate::theme_engine::parse_theme_definition(&value)?;
        let id = definition.id.clone();
        if let Some(existing) = self
            .installed_themes
            .iter_mut()
            .find(|existing| existing.id == id)
        {
            *existing = definition;
        } else {
            self.installed_themes.push(definition);
        }
        Ok(id)
    }

    /// Export a theme definition as pretty JSON (the app's export path).
    pub fn export_theme_json(&self, id: &str) -> Option<String> {
        let definition = self.installed_themes.iter().find(|d| d.id == id)?;
        serde_json::to_string_pretty(definition).ok()
    }

    fn call(&mut self, channel: &str, method: &str, arg: Value, kind: PendingKind) {
        let id = self.next_request_id;
        self.next_request_id += 1;
        self.pending.insert(id, kind);
        self.pending_args
            .insert(id, (channel.to_string(), method.to_string(), arg.clone()));
        let sent = self
            .client
            .cmd_tx
            .send(rpc::Cmd::Call {
                id,
                channel: channel.to_string(),
                method: method.to_string(),
                arg,
            })
            .is_ok();
        if !sent {
            self.pending.remove(&id);
            self.pending_args.remove(&id);
            self.error = Some("the RPC client thread has stopped".to_string());
        }
    }

    /// Re-issue the last failed call (the error banner's Retry button).
    pub fn retry_last_failed(&mut self) {
        if let Some((kind, channel, method, arg)) = self.last_failed.take() {
            self.error = None;
            self.call(&channel, &method, arg, kind);
        }
    }

    pub fn request_tasks(&mut self) {
        let workspace = self.home_workspace.clone();
        self.call(
            "zcode-task",
            "listTasks",
            serde_json::json!({ "workspacePath": workspace }),
            PendingKind::ListTasks,
        );
    }

    /// Fetch the conversation transcript of the selected task.
    pub fn request_snapshot(&mut self, task_id: String) {
        let workspace = self.home_workspace.clone();
        self.last_snapshot_at = Some(std::time::Instant::now());
        self.call(
            "zcode-task",
            "getTaskSnapshot",
            serde_json::json!({
                "taskId": task_id,
                "workspacePath": workspace,
                "messageLimit": 200,
            }),
            PendingKind::GetSnapshot,
        );
    }

    pub fn select_task(&mut self, id: String) {
        self.selected_task = Some(id.clone());
        self.turns.clear();
        self.turns_loading = true;
        self.file_changes.clear();
        self.pending_interactions.clear();
        self.error = None;
        // The web client subscribes the conversation before reading a possibly
        // cold session — without this ownership the host's readSession rejects
        // older tasks with fault.subscription.notOwned. Same-connection frame
        // ordering guarantees the subscribe lands before the snapshot read.
        let workspace = self.home_workspace.clone();
        self.call(
            "zcode-agent",
            "subscribeConversationV4",
            serde_json::json!({
                "workspacePath": workspace,
                "sessionId": id,
                "deliveryKind": "continuous",
            }),
            PendingKind::V4Ignored,
        );
        self.subscribe_task_events(id.clone());
        self.request_snapshot(id);
    }

    /// Subscribe to the task's live events; any event marks the snapshot dirty
    /// and the poll loop refetches (debounced) so the timeline grows live.
    fn subscribe_task_events(&mut self, task_id: String) {
        if let Some(old) = self.task_events_listen.take() {
            let _ = self.client.cmd_tx.send(rpc::Cmd::Dispose { id: old });
        }
        let listen_id = self.next_request_id;
        self.next_request_id += 1;
        self.pending
            .insert(listen_id, PendingKind::ListenTaskEvents);
        self.task_events_listen = Some(listen_id);
        let _ = self.client.cmd_tx.send(rpc::Cmd::Listen {
            id: listen_id,
            channel: "zcode-task".to_string(),
            event: "onDynamicTaskEvent".to_string(),
            arg: serde_json::json!({
                "workspacePath": self.home_workspace,
                "taskId": task_id,
            }),
        });
    }

    pub fn new_task(&mut self) {
        self.selected_task = None;
        self.turns.clear();
        self.turns_loading = false;
        self.file_changes.clear();
        self.pending_interactions.clear();
        self.error = None;
    }

    pub fn toggle_theme(&mut self) {
        self.mode = match self.mode {
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Light,
        };
    }

    pub fn dismiss_error(&mut self) {
        self.error = None;
    }

    /// Enter pressed in the composer: send the prompt to the selected task, or
    /// create a new task first. Real calls only — no optimistic fakes.
    pub fn submit_composer(&mut self) {
        let text = self.composer.trim().to_string();
        if text.is_empty() || self.busy {
            return;
        }
        self.busy = true;
        self.pending_prompt = Some(text.clone());
        self.composer.clear();
        match self.selected_task.clone() {
            Some(task_id) => {
                self.pending_task_id = Some(task_id.clone());
                self.call(
                    "zcode-task",
                    "sendPrompt",
                    serde_json::json!({ "taskId": task_id, "content": text }),
                    PendingKind::SendPrompt,
                );
            }
            None => {
                let workspace = self.home_workspace.clone();
                self.call(
                    "zcode-task",
                    "createTask",
                    serde_json::json!({ "workspacePath": workspace }),
                    PendingKind::CreateTask,
                );
            }
        }
    }

    fn drain_events(&mut self, cx: &mut gpui::Context<Self>) {
        let mut changed = false;
        while let Ok(event) = self.client.event_rx.try_recv() {
            match event {
                rpc::Event::Status(status) => {
                    if status != self.status {
                        let connected = matches!(status, rpc::ConnectionStatus::Connected);
                        self.status = status;
                        changed = true;
                        if connected {
                            self.request_tasks();
                            // Resolve the persisted locale at startup (the
                            // settings dock refetches on open).
                            self.request_settings();
                            // v4 handshake parity: the web transport greets
                            // before its first command (ensureHandshake).
                            self.call(
                                "zcode-agent",
                                "helloConversationV4",
                                serde_json::json!({ "workspacePath": self.home_workspace }),
                                PendingKind::V4Ignored,
                            );
                            if self.onboarding_required.is_none() {
                                self.call(
                                    "onboarding-record",
                                    "shouldOnboard",
                                    serde_json::json!({}),
                                    PendingKind::OnboardingShould,
                                );
                            }
                        }
                    }
                }
                rpc::Event::Response { id, result } => {
                    let call = self.pending_args.remove(&id);
                    if let Some(kind) = self.pending.remove(&id) {
                        // Every failed RPC is retryable from the error banner
                        // (the handshake no-op excepted).
                        if result.is_err()
                            && let Some((channel, method, arg)) = call
                            && kind != PendingKind::V4Ignored
                        {
                            self.last_failed = Some((kind, channel, method, arg));
                        }
                        self.handle_response(kind, result);
                        changed = true;
                    }
                }
                rpc::Event::Fire { id, data } => {
                    if Some(&id) == self.terminal_data_listen.as_ref() {
                        if let Some(text) = data.as_str() {
                            terminal::append_output(
                                &mut self.terminal_lines,
                                &mut self.terminal_tail,
                                text,
                            );
                            changed = true;
                        }
                    } else if Some(&id) == self.terminal_exit_listen.as_ref() {
                        let code = data.as_i64().unwrap_or(-1);
                        self.terminal_lines
                            .push(format!("-- process exited ({code}) --"));
                        // The shell is gone; a fresh one is created on next open.
                        self.terminal_id = None;
                        self.terminal_data_listen = None;
                        self.terminal_exit_listen = None;
                        changed = true;
                    } else if Some(&id) == self.task_events_listen.as_ref() {
                        // Any task event (stream chunk, tool update, state change)
                        // marks the snapshot dirty; `refresh_dirty_snapshot` turns
                        // that into a bounded refetch.
                        self.snapshot_dirty = true;
                        changed = true;
                    }
                }
            }
        }
        if changed {
            cx.notify();
        }
        self.refresh_dirty_snapshot();
    }

    /// Event-triggered snapshot refetch, debounced to at most one per 800ms so
    /// stream chunks coalesce into bounded refetches.
    fn refresh_dirty_snapshot(&mut self) {
        if !self.snapshot_dirty || self.selected_task.is_none() {
            return;
        }
        let due = self
            .last_snapshot_at
            .map(|at| at.elapsed() >= std::time::Duration::from_millis(800))
            .unwrap_or(true);
        if !due {
            return;
        }
        self.snapshot_dirty = false;
        if let Some(task_id) = self.selected_task.clone() {
            self.request_snapshot(task_id);
        }
        self.request_tasks();
    }

    fn handle_response(&mut self, kind: PendingKind, result: Result<Value, String>) {
        match kind {
            PendingKind::ListTasks => match result {
                Ok(value) => {
                    self.tasks = parse_tasks(&value);
                }
                Err(error) => {
                    self.error = Some(format!("listTasks failed: {error}"));
                }
            },
            PendingKind::CreateTask => match result {
                Ok(value) => {
                    let task_id = value
                        .get("taskId")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    let prompt = self.pending_prompt.take();
                    match (task_id, prompt) {
                        (Some(task_id), Some(content)) => {
                            self.pending_task_id = Some(task_id.clone());
                            self.call(
                                "zcode-task",
                                "sendPrompt",
                                serde_json::json!({ "taskId": task_id, "content": content }),
                                PendingKind::SendPrompt,
                            );
                        }
                        _ => {
                            self.busy = false;
                            self.error =
                                Some("createTask returned no taskId; prompt not sent".to_string());
                        }
                    }
                    self.request_tasks();
                }
                Err(error) => {
                    self.busy = false;
                    self.pending_prompt = None;
                    self.error = Some(format!("createTask failed: {error}"));
                }
            },
            PendingKind::SendPrompt => {
                self.busy = false;
                self.pending_prompt = None;
                match result {
                    Ok(_) => {
                        let target = self
                            .pending_task_id
                            .take()
                            .or_else(|| self.selected_task.clone());
                        if let Some(task_id) = target {
                            self.selected_task = Some(task_id.clone());
                            // The user's prompt (and later the reply) live in the snapshot.
                            self.request_snapshot(task_id);
                        }
                        self.request_tasks();
                    }
                    Err(error) => {
                        self.pending_task_id = None;
                        self.error = Some(format!("sendPrompt failed: {error}"));
                    }
                }
            }
            PendingKind::GetSnapshot => {
                self.turns_loading = false;
                match result {
                    Ok(value) => {
                        self.turns = parse_turns(&value);
                        self.file_changes = parse_file_changes(&value);
                        self.pending_interactions = parse_pending_interactions(&value);
                    }
                    Err(error) => {
                        self.error = Some(format!("getTaskSnapshot failed: {error}"));
                    }
                }
            }
            PendingKind::CreateTerminal => match result {
                Ok(value) => match value.get("id").and_then(Value::as_str).map(str::to_string) {
                    Some(id) => {
                        self.terminal_id = Some(id.clone());
                        self.listen_terminal(id);
                    }
                    None => {
                        self.error = Some("terminal create returned no id".to_string());
                    }
                },
                Err(error) => {
                    self.terminal_open = false;
                    self.error = Some(format!("terminal create failed: {error}"));
                }
            },
            PendingKind::Terminal => {
                if let Err(error) = result {
                    self.error = Some(format!("terminal call failed: {error}"));
                }
            }
            PendingKind::ListenData | PendingKind::ListenExit => {
                if let Err(error) = result {
                    self.error = Some(format!("terminal subscribe failed: {error}"));
                }
            }
            PendingKind::GitSummary => {
                self.git_loading = false;
                match result {
                    Ok(value) => self.git_summary = Some(parse_git_summary(&value)),
                    Err(error) => {
                        self.error = Some(format!("getRepositorySummary failed: {error}"))
                    }
                }
            }
            PendingKind::GitChangesStaged => match result {
                Ok(value) => self.git_staged = parse_changes(&value),
                Err(error) => self.error = Some(format!("getChanges(staged) failed: {error}")),
            },
            PendingKind::GitChangesUnstaged => {
                self.git_loading = false;
                match result {
                    Ok(value) => self.git_unstaged = parse_changes(&value),
                    Err(error) => {
                        self.error = Some(format!("getChanges(unstaged) failed: {error}"))
                    }
                }
            }
            PendingKind::SettingsGet => {
                self.settings_loading = false;
                match result {
                    Ok(value) => {
                        self.apply_stored_locale(&value);
                        self.settings = Some(value);
                    }
                    Err(error) => self.error = Some(format!("setting.get failed: {error}")),
                }
            }
            PendingKind::SettingsUpdate => match result {
                Ok(_) => self.request_settings(),
                Err(error) => self.error = Some(format!("setting.update failed: {error}")),
            },
            PendingKind::V4Command => match result {
                Ok(_) => {
                    // The interaction is settled server-side; refetch the
                    // selected snapshot so the dialog reconciles away.
                    if let Some(task_id) = self.selected_task.clone() {
                        self.request_snapshot(task_id);
                    }
                }
                Err(error) => self.error = Some(format!("v4 command failed: {error}")),
            },
            PendingKind::V4Ignored => {
                // Handshake/subscribe ack; nothing to reconcile.
            }
            PendingKind::GitAction => match result {
                // A write landed — refresh the whole git view (summary + lists).
                Ok(_) => self.request_git(),
                Err(error) => self.error = Some(format!("git action failed: {error}")),
            },
            PendingKind::OnboardingShould => {
                match result {
                    Ok(value) => {
                        let required = value.as_bool().unwrap_or(false);
                        self.onboarding_required = Some(required);
                        if required {
                            // The device id is persisted in the credential store.
                            self.call(
                                "credential",
                                "load",
                                serde_json::json!("deviceMid"),
                                PendingKind::CredentialLoad,
                            );
                        }
                    }
                    Err(error) => {
                        self.error = Some(format!("shouldOnboard failed: {error}"));
                    }
                }
            }
            PendingKind::CredentialLoad => match result {
                Ok(Value::String(device_mid)) => {
                    self.device_mid = Some(device_mid);
                }
                _ => {
                    let device_mid = uuid::Uuid::new_v4().to_string();
                    self.device_mid = Some(device_mid.clone());
                    self.call(
                        "credential",
                        "save",
                        serde_json::json!(["deviceMid", device_mid]),
                        PendingKind::CredentialSave,
                    );
                }
            },
            PendingKind::CredentialSave | PendingKind::OnboardingAppend => {
                if let Err(error) = result {
                    self.error = Some(format!("onboarding save failed: {error}"));
                }
            }
            PendingKind::OnboardingSync => match result {
                Ok(_) => self.onboarding_required = Some(false),
                Err(error) => self.error = Some(format!("onboarding sync failed: {error}")),
            },
            PendingKind::ListenTaskEvents => {
                if let Err(error) = result {
                    self.error = Some(format!("task event subscribe failed: {error}"));
                }
            }
        }
    }
}

fn home_dir() -> String {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".to_string())
}

fn parse_tasks(value: &Value) -> Vec<TaskRow> {
    let rows = match value {
        Value::Array(rows) => Some(rows),
        Value::Object(map) => map.get("tasks").and_then(Value::as_array),
        _ => None,
    };
    let Some(rows) = rows else {
        return Vec::new();
    };
    rows.iter()
        .enumerate()
        .map(|(index, item)| {
            let id = item
                .get("taskId")
                .or_else(|| item.get("id"))
                .or_else(|| item.get("sessionId"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("task-{index}"));
            let title = item
                .get("title")
                .or_else(|| item.get("name"))
                .or_else(|| item.get("prompt"))
                .and_then(Value::as_str)
                .filter(|title| !title.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_default();
            let status = item
                .get("status")
                .or_else(|| item.get("state"))
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string();
            // Sidebar grouping key: the workspace the task belongs to (the
            // React sidebar groups by project/workspace name).
            let project = item
                .get("workspaceName")
                .or_else(|| item.get("projectName"))
                .or_else(|| item.get("workspacePath"))
                .and_then(Value::as_str)
                .map(|name| {
                    name.trim()
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or(name)
                        .to_string()
                })
                .filter(|name| !name.is_empty());
            let updated_at = item
                .get("updatedAt")
                .or_else(|| item.get("lastActivityAt"))
                .or_else(|| item.get("updated_at"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            TaskRow {
                id,
                title,
                status,
                project,
                updated_at,
            }
        })
        .collect()
}

/// Leniently project the snapshot's `messages` into trajectory turns. The
/// server shape is pinned by `task_snapshot::rows_to_messages`; unknown fields
/// are ignored, missing ones default (the UI never fabricates content).
fn parse_turns(snapshot: &Value) -> Vec<ChatTurn> {
    let Some(messages) = snapshot.get("messages").and_then(Value::as_array) else {
        return Vec::new();
    };
    messages
        .iter()
        .filter_map(|message| {
            let role = match message.get("role").and_then(Value::as_str) {
                Some("user") => TurnRole::User,
                Some("assistant") => TurnRole::Assistant,
                _ => return None,
            };
            let content = message
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let thought = message
                .get("thought")
                .and_then(Value::as_str)
                .filter(|text| !text.trim().is_empty())
                .map(str::to_string);
            let tools: Vec<ToolChip> = message
                .get("tools")
                .and_then(Value::as_array)
                .map(|tools| {
                    tools
                        .iter()
                        .map(|tool| ToolChip {
                            name: tool
                                .get("toolName")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown")
                                .to_string(),
                            status: tool
                                .get("status")
                                .and_then(Value::as_str)
                                .unwrap_or("completed")
                                .to_string(),
                            input: tool.get("input").cloned().unwrap_or(Value::Null),
                            error: tool
                                .get("error")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let timestamp = message
                .get("timestamp")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            if content.is_empty() && thought.is_none() && tools.is_empty() {
                return None;
            }
            Some(ChatTurn {
                role,
                content,
                thought,
                tools,
                timestamp,
            })
        })
        .collect()
}

fn parse_file_changes(snapshot: &Value) -> Vec<FileChangeGroup> {
    let Some(groups) = snapshot.get("fileChanges").and_then(Value::as_array) else {
        return Vec::new();
    };
    groups
        .iter()
        .enumerate()
        .filter_map(|(group_index, group)| {
            let turn_index = group
                .get("turnIndex")
                .and_then(Value::as_u64)
                .unwrap_or(group_index as u64) as usize;
            let files: Vec<FileChange> = group
                .get("snapshots")
                .and_then(Value::as_array)
                .map(|files| {
                    files
                        .iter()
                        .filter_map(|file| {
                            let path = file.get("path").and_then(Value::as_str)?.to_string();
                            let before = file
                                .get("beforeContent")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            let after = file
                                .get("afterContent")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            let lines = diff::diff_lines(before, after);
                            let (added, removed) = diff::diff_stats(&lines);
                            // Identical before/after is not a change; do not
                            // render an empty diff card for it.
                            if added + removed == 0 {
                                return None;
                            }
                            Some(FileChange {
                                path,
                                lines,
                                added,
                                removed,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            if files.is_empty() {
                None
            } else {
                Some(FileChangeGroup { turn_index, files })
            }
        })
        .collect()
}

/// Lenient projection of the `git.getRepositorySummary` response.
fn parse_git_summary(value: &Value) -> GitSummary {
    GitSummary {
        branch: value
            .get("branchName")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        tracking: value
            .get("trackingBranchName")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_string),
        ahead: value.get("ahead").and_then(Value::as_i64).unwrap_or(0),
        behind: value.get("behind").and_then(Value::as_i64).unwrap_or(0),
        dirty: value
            .get("isDirty")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        is_repository: value
            .get("isRepository")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        git_available: value
            .get("isGitAvailable")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

/// Lenient projection of the `git.getChanges` rows.
fn parse_changes(value: &Value) -> Vec<GitChange> {
    let Some(rows) = value.as_array() else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| {
            let path = row.get("path").and_then(Value::as_str)?.to_string();
            Some(GitChange { path })
        })
        .collect()
}

/// Lenient projection of the snapshot runtime's pending interaction lists.
fn parse_pending_interactions(snapshot: &Value) -> Vec<PendingInteraction> {
    let runtime = match snapshot.get("runtime") {
        Some(runtime) => runtime,
        None => return Vec::new(),
    };
    // The v4 session these interactions belong to (envelope.sessionId).
    let session_id = snapshot
        .get("session")
        .and_then(|session| session.get("sessionId"))
        .or_else(|| snapshot.get("sessionId"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut out = Vec::new();
    for (list, kind) in [
        ("pendingPermissions", "permission"),
        ("pendingElicitations", "elicitation"),
    ] {
        let Some(items) = runtime.get(list).and_then(Value::as_array) else {
            continue;
        };
        for item in items {
            let id = item
                .get("requestId")
                .or_else(|| item.get("interactionId"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let title = item
                .get("toolName")
                .or_else(|| item.get("title"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if id.is_empty() && title.is_empty() {
                continue;
            }
            let reason = item
                .get("reason")
                .or_else(|| item.get("question"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let options = item
                .get("options")
                .and_then(Value::as_array)
                .map(|options| {
                    options
                        .iter()
                        .filter_map(|option| {
                            let id = option.get("optionId").and_then(Value::as_str)?.to_string();
                            let name = option
                                .get("name")
                                .or_else(|| option.get("label"))
                                .and_then(Value::as_str)
                                .unwrap_or(&id)
                                .to_string();
                            Some((id, name))
                        })
                        .collect()
                })
                .unwrap_or_default();
            out.push(PendingInteraction {
                kind: kind.to_string(),
                id,
                session_id: session_id.clone(),
                title,
                reason,
                options,
            });
        }
    }
    out
}

/// Current wall-clock milliseconds (envelope `issuedAt`, commandFactory's
/// `Date.now()`).
pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// Build a v4 command envelope — the exact field set of
/// `createCommandEnvelope` (packages/ui/src/v4/commandFactory.ts:51-70):
/// `{commandId, clientId, sessionId, type, payload, issuedAt}`. `commandId`
/// is a fresh uuid per submission; `clientId` is stable per process.
pub fn build_v4_envelope(
    client_id: &str,
    session_id: &str,
    command_type: &str,
    payload: Value,
    issued_at: i64,
) -> Value {
    serde_json::json!({
        "commandId": uuid::Uuid::new_v4().to_string(),
        "clientId": client_id,
        "sessionId": session_id,
        "type": command_type,
        "payload": payload,
        "issuedAt": issued_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v4_envelope_matches_the_command_factory_shape() {
        let envelope = build_v4_envelope(
            "client-abc",
            "sess-1",
            "resolveInteraction",
            serde_json::json!({"interactionId": "i1", "answer": {"optionId": "allow"}}),
            1_700_000_000_000,
        );
        let object = envelope.as_object().expect("envelope object");
        for key in [
            "commandId",
            "clientId",
            "sessionId",
            "type",
            "payload",
            "issuedAt",
        ] {
            assert!(object.contains_key(key), "missing {key}");
        }
        assert_eq!(envelope["clientId"], serde_json::json!("client-abc"));
        assert_eq!(envelope["sessionId"], serde_json::json!("sess-1"));
        assert_eq!(envelope["type"], serde_json::json!("resolveInteraction"));
        assert_eq!(
            envelope["issuedAt"],
            serde_json::json!(1_700_000_000_000i64)
        );
        // commandId is a fresh uuid per submission.
        let again = build_v4_envelope(
            "client-abc",
            "sess-1",
            "resolveInteraction",
            serde_json::json!({}),
            1,
        );
        assert_ne!(envelope["commandId"], again["commandId"]);
    }

    #[test]
    fn parses_lenient_task_rows() {
        let value = serde_json::json!({
            "tasks": [
                {"taskId": "t1", "title": "Fix the bug", "status": "running"},
                {"id": "t2", "name": "", "state": "idle"},
                {"unrelated": true},
            ]
        });
        let rows = parse_tasks(&value);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].id, "t1");
        assert_eq!(rows[0].title, "Fix the bug");
        assert_eq!(rows[0].status, "running");
        assert_eq!(rows[1].id, "t2");
        assert_eq!(rows[1].title, "");
        assert_eq!(rows[1].status, "idle");
        assert_eq!(rows[2].id, "task-2");
    }

    #[test]
    fn parses_snapshot_turns_with_thought_and_tools() {
        let snapshot = serde_json::json!({
            "messages": [
                {"role": "user", "content": "Fix the failing test", "timestamp": 1_700_000_000_000i64},
                {
                    "role": "assistant",
                    "content": "I read the test and fixed the import.",
                    "thought": "The import path changed upstream.",
                    "timestamp": 1_700_000_060_000i64,
                    "tools": [
                        {"toolName": "Bash", "status": "completed", "input": {}},
                        {"toolName": "Edit", "status": "failed", "input": {}, "error": "no match"},
                    ],
                },
                {"role": "assistant", "content": "", "timestamp": 3},
                {"role": "system", "content": "ignored"},
            ]
        });
        let turns = parse_turns(&snapshot);
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].role, TurnRole::User);
        assert_eq!(turns[0].content, "Fix the failing test");
        assert_eq!(turns[0].timestamp, 1_700_000_000_000);
        assert_eq!(turns[1].role, TurnRole::Assistant);
        assert_eq!(
            turns[1].thought.as_deref(),
            Some("The import path changed upstream.")
        );
        assert_eq!(turns[1].tools.len(), 2);
        assert_eq!(turns[1].tools[0].name, "Bash");
        assert_eq!(turns[1].tools[0].status, "completed");
        assert_eq!(turns[1].tools[1].status, "failed");
        assert_eq!(turns[1].tools[1].error.as_deref(), Some("no match"));
        assert_eq!(turns[1].tools[1].input, serde_json::json!({}));
        // An assistant row with no content/thought/tools is dropped, not faked.
        assert_eq!(turns.len(), 2);
    }

    #[test]
    fn empty_snapshot_yields_no_turns() {
        assert!(parse_turns(&serde_json::json!({})).is_empty());
        assert!(parse_turns(&serde_json::json!({"messages": []})).is_empty());
    }

    #[test]
    fn parses_file_changes_with_precomputed_diffs() {
        let snapshot = serde_json::json!({
            "fileChanges": [
                {"turnIndex": 0, "fileState": "applied", "snapshots": [
                    {"path": "src/lib.rs", "beforeContent": "a\nb", "afterContent": "a\nB\nc", "writeCount": 1},
                    {"path": "untouched.txt"},
                ]},
                {"snapshots": []},
            ]
        });
        let groups = parse_file_changes(&snapshot);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].turn_index, 0);
        assert_eq!(groups[0].files.len(), 1);
        let file = &groups[0].files[0];
        assert_eq!(file.path, "src/lib.rs");
        assert_eq!((file.added, file.removed), (2, 1));
        assert!(file.lines.iter().any(|l| l.text == "B"));
    }

    #[test]
    fn no_file_changes_yields_empty_groups() {
        assert!(parse_file_changes(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn parses_pending_interactions_from_runtime() {
        let snapshot = serde_json::json!({
            "runtime": {
                "pendingPermissions": [
                    {"requestId": "i1", "toolName": "Bash", "reason": "run ls", "options": [
                        {"optionId": "allowOnce", "name": "Allow once"},
                        {"optionId": "deny", "name": "Deny"},
                    ]},
                ],
                "pendingElicitations": [
                    {"interactionId": "i2", "title": "Question", "question": "Pick one"},
                ],
            }
        });
        let pending = parse_pending_interactions(&snapshot);
        assert_eq!(pending.len(), 2);
        assert_eq!(pending[0].kind, "permission");
        assert_eq!(pending[0].id, "i1");
        assert_eq!(pending[0].title, "Bash");
        assert_eq!(pending[0].options.len(), 2);
        assert_eq!(pending[1].kind, "elicitation");
        assert_eq!(pending[1].id, "i2");
        assert_eq!(pending[1].reason, "Pick one");
        assert!(parse_pending_interactions(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn parses_git_summary_and_changes_leniently() {
        let summary = parse_git_summary(&serde_json::json!({
            "branchName": "feat/rust-native-host",
            "trackingBranchName": "origin/feat/rust-native-host",
            "ahead": 11,
            "behind": 0,
            "isDirty": true,
            "isGitAvailable": true,
            "isRepository": true,
        }));
        assert_eq!(summary.branch, "feat/rust-native-host");
        assert_eq!(summary.ahead, 11);
        assert!(summary.dirty);
        assert!(summary.is_repository);
        assert_eq!(
            summary.tracking.as_deref(),
            Some("origin/feat/rust-native-host")
        );

        let changes = parse_changes(&serde_json::json!([
            {"path": "src/lib.rs", "status": "modified"},
            {"noPath": true},
        ]));
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].path, "src/lib.rs");
        assert!(parse_changes(&serde_json::json!({})).is_empty());
    }
}
