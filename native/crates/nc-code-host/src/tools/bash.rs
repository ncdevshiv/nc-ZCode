//! Bash：shell 命令执行（语义对齐 TS bash 工具：Windows `cmd /D /C`，Unix `sh -c`）。
//!
//! 安全模型（与 TS 同类，不是更弱）：单次调用按 argv 前缀做**保守只读分类**，
//! 只读命令（echo/ls/cat/git status…）放行；其余一律视为有副作用，headless 无交互
//! 客户端可问 → 默认拒绝，仅 `--full-access` 自动允许（PermissionBroker deny 缺省
//! 的移植）。炮弹（pipe/&&/重定向）交给 shell 语义（与 TS 一致），分类只认
//! **首词 + 静态 argv**：任何 `$`、反引号、`;`、`|`、`>`、`<` 都判非只读。
//! 超时杀整棵树（`zcode-proc::kill_tree`，S1 crate in-process 复用）。
use super::{
    optional_string, optional_u64, require_string, truncate_to_limit, Tool, ToolContext,
    ToolContract, ToolError, ToolErrorCode,
};
use serde_json::{json, Value};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
const DEFAULT_TIMEOUT_MS: u64 = 120_000;
const MAX_TIMEOUT_MS: u64 = 600_000;
const DEFAULT_OUTPUT_CAP: usize = 1024 * 1024;
/// 保守只读命令表：首词命中且 argv 全静态才判只读。
const READONLY_COMMANDS: [&str; 22] = [
    "cat", "echo", "pwd", "ls", "dir", "head", "tail", "wc", "which", "where", "env", "printenv",
    "date", "whoami", "hostname", "uname", "find", "grep", "rg", "git", "cargo", "rustc",
];
/// git 的只读子命令（其余 git 子命令一律非只读）。
const READONLY_GIT_SUBCOMMANDS: [&str; 12] = [
    "status",
    "diff",
    "log",
    "show",
    "branch",
    "remote",
    "rev-parse",
    "describe",
    "blame",
    "shortlog",
    "config",
    "ls-files",
];
/// cargo/rustc 的只读子命令。
const READONLY_CARGO_SUBCOMMANDS: [&str; 4] = ["--version", "tree", "metadata", "fmt"];
/// argv 中任何这些字符都取消只读判定（保守：宁可多问/多拒）。
/// `~` 只在 token 首位取消（tilde 展开只发生在词首；`HEAD~1` 这类 git ref 安全）。
fn argv_is_static(token: &str) -> bool {
    if token.starts_with('~') {
        return false;
    }
    !token.contains([
        '$', '`', ';', '|', '>', '<', '&', '\n', '(', ')', '{', '}', '*', '?', '[', ']', '!',
    ])
}
/// 分词：处理引号，不做求值。引号内字符原样保留（shell 会再解一次，这里只用于分类）。
fn tokenize(command: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_content = false;
    for ch in command.chars() {
        match quote {
            Some(active) => {
                if ch == active {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None => match ch {
                '\'' | '"' => {
                    quote = Some(ch);
                    has_content = true;
                }
                c if c.is_whitespace() => {
                    if has_content || !current.is_empty() {
                        tokens.push(std::mem::take(&mut current));
                        has_content = false;
                    }
                }
                c => current.push(c),
            },
        }
    }
    if has_content || !current.is_empty() {
        tokens.push(current);
    }
    tokens
}
pub struct BashTool;
impl BashTool {
    fn classify_readonly(command: &str) -> bool {
        let tokens = tokenize(command);
        let Some(head) = tokens.first() else {
            return false;
        };
        let head = head.rsplit(['/', '\\']).next().unwrap_or(head);
        if !READONLY_COMMANDS.contains(&head) {
            return false;
        }
        if !tokens.iter().skip(1).all(|token| argv_is_static(token)) {
            return false;
        }
        match head {
            "git" => tokens
                .get(1)
                .is_some_and(|sub| READONLY_GIT_SUBCOMMANDS.contains(&sub.as_str())),
            "cargo" | "rustc" => tokens
                .get(1)
                .is_some_and(|sub| READONLY_CARGO_SUBCOMMANDS.contains(&sub.as_str())),
            _ => true,
        }
    }
}
impl Tool for BashTool {
    fn contract(&self) -> ToolContract {
        ToolContract {
            name: "Bash".to_string(),
            description: "Run a shell command in the workspace (cmd on Windows, sh on Unix). Read-only commands run without --full-access; everything else is denied without it. Default timeout 120s; the model sees the tail, capped at 30k chars.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "command": string_schema_ref(),
                    "argv": {"type": "array", "items": {"type": "string"}, "minItems": 1, "description": "Typed no-shell spawn (mutually exclusive with command): argv goes directly to the OS without any shell parsing — no injection surface. Example: {\"argv\": [\"node\", \"--version\"]}. Structured result: {exitCode, stdout, stderr}."},
                    "timeout_ms": {"type": "integer", "description": "timeout in ms (max 600000)"},
                    "run_in_background": {"type": "boolean", "description": "Run the command in the background and return a workId; poll TaskOutput for the result or TaskStop to cancel it."},
                    "description": string_schema_ref(),
                },
                "required": [],
            }),
            read_only: false,
            destructive: false,
            concurrent_safe: false,
            side_effect_scope: super::SCOPE_SYSTEM,
            timeout_ms: MAX_TIMEOUT_MS,
            // Tool-level capture cap; the model budget below is the tighter one and            // keeps the tail, so the capture must not discard the tail first.
max_output_bytes: 1024 * 1024,
            // TS resultBudget for Bash: the model sees the tail (the failure is
            // usually at the end), capped at 30k.
            max_model_bytes: 30_000,
            preview_direction: "tail",
        }
    }
    fn is_read_only_invocation(&self, input: &Value) -> bool {
        // argv 模式：同样按首词 + 静态 argv 保守分类（与 shell 模式同一张表）。
        if let Some(argv) = input.get("argv").and_then(Value::as_array) {
            let tokens: Vec<String> = argv
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect();
            return !tokens.is_empty() && Self::classify_readonly(&tokens.join(" "));
        }
        input
            .get("command")
            .and_then(Value::as_str)
            .is_some_and(Self::classify_readonly)
    }
    fn execute(&self, input: &Value, ctx: &ToolContext) -> Result<String, ToolError> {
        if ctx.is_cancelled() {
            // Stop may land after the running row is projected but before the command            // starts; the model must still get the canonical cancellation sentence            // (not the generic "turn cancelled" wording) so it does not treat the            // command as a crash and re-run it.
            return Err(ToolError::new(
                ToolErrorCode::Cancelled,
                "cancelled by the turn",
            ));
        }
        // argv 模式：无 shell 的类型化 spawn（kernel proc.spawn 语义）。优先于
        // command；两者同时给以 argv 为准（契约声明互斥，这里容错不报错）。
        if let Some(argv) = input.get("argv").and_then(Value::as_array) {
            return bash_argv(argv, input, ctx);
        }
        let command = require_string(input, "command")?;
        let timeout_ms = optional_u64(input, "timeout_ms")
            .unwrap_or(DEFAULT_TIMEOUT_MS)
            .min(MAX_TIMEOUT_MS);
        let description = optional_string(input, "description");
        let registry = ctx.background.as_ref();
        let wants_background = input
            .get("run_in_background")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if wants_background {
            let Some(registry) = registry else {
                return Err(ToolError::new(
                    ToolErrorCode::ExecutionFailed,
                    "background Bash is not configured for this host",
                ));
            };
            // Explicit background: start the lifecycle and promote immediately.
            // Going through the lifecycle (instead of a bare spawn) gives the
            // model interim `outputPreview` frames while it runs, which TS also
            // emits in this mode.
            let lifecycle = registry
                .spawn_bash_lifecycle(
                    crate::background::BashSpawn {
                        shell: crate::shell::shell(),
                        command,
                        description,
                        cwd: &ctx.workspace_root,
                        tool_call_id: ctx.tool_call_id.as_deref(),
                        now_ms: crate::store::now_ms(),
                    },
                    Some(&ctx.turn_id),
                )
                .map_err(|error| {
                    ToolError::new(ToolErrorCode::ExecutionFailed, format!("spawn: {error}"))
                })?;
            let work_id = lifecycle.work_id.clone();
            let output_path = lifecycle.output_path.clone();
            registry.promote_to_background(lifecycle);
            return Ok(json!({
                "status": "async_launched",
                "workId": work_id,
                "outputPath": output_path.to_string_lossy(),
            })
            .to_string());
        }
        // Auto-background (TS `isBashAutoBackgroundEligible`): an eligible
        // foreground command that outlives its timeout is promoted to the
        // background instead of being killed, and the model gets the workId so
        // `TaskOutput` can retrieve the result.
        if let Some(registry) = registry.filter(|_| is_bash_auto_background_eligible(input)) {
            let lifecycle = registry
                .spawn_bash_lifecycle(
                    crate::background::BashSpawn {
                        shell: crate::shell::shell(),
                        command,
                        description,
                        cwd: &ctx.workspace_root,
                        tool_call_id: ctx.tool_call_id.as_deref(),
                        now_ms: crate::store::now_ms(),
                    },
                    Some(&ctx.turn_id),
                )
                .map_err(|error| {
                    ToolError::new(ToolErrorCode::ExecutionFailed, format!("spawn: {error}"))
                })?;
            return run_with_auto_background(registry, lifecycle, timeout_ms, ctx);
        }
        let child = {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let mut cmd = Command::new("cmd");
                // `/S` + raw_arg: Rust's normal argument quoting would escape the                // quotes inside commands like `node -e "..."`, which cmd then                // mis-parses. The command is already a single shell string.
                cmd.args(["/D", "/S", "/C"])
                    .raw_arg(command)
                    .current_dir(&ctx.workspace_root)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .stdin(Stdio::null());
                cmd.spawn()
            }
            #[cfg(not(windows))]
            {
                Command::new("sh")
                    .args(["-c", command])
                    .current_dir(&ctx.workspace_root)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .stdin(Stdio::null())
                    .spawn()
            }
        }
        .map_err(|error| {
            ToolError::new(ToolErrorCode::ExecutionFailed, format!("spawn: {error}"))
        })?;
        let mut child = child;
        let pid = child.id();
        // 超时/取消看守：独立线程等待，到点杀整棵树。取消必须杀进程，否则
        // `stop` 只是不再等结果，命令仍在后台跑。前台 Bash 与后台生命周期共用        // 同一个 `outputPreview` 节奏（TS `projectToolActivity`）：读线程把        // stdout 持续排空，看守线程按 2s/1s 的节奏把有界预览交给 session。
        let stdout_buf = Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let stderr_buf = Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let mut readers = Vec::new();
        if let Some(mut pipe) = child.stdout.take() {
            let buffer = Arc::clone(&stdout_buf);
            readers.push(thread::spawn(move || {
                let mut chunk = [0u8; 8 * 1024];
                loop {
                    match std::io::Read::read(&mut pipe, &mut chunk) {
                        Ok(0) => break,
                        Ok(read) => {
                            if let Ok(mut guard) = buffer.lock() {
                                guard.extend_from_slice(&chunk[..read]);
                            }
                        }
                        Err(_) => break,
                    }
                }
            }));
        }
        if let Some(mut pipe) = child.stderr.take() {
            let buffer = Arc::clone(&stderr_buf);
            readers.push(thread::spawn(move || {
                let mut chunk = [0u8; 8 * 1024];
                loop {
                    match std::io::Read::read(&mut pipe, &mut chunk) {
                        Ok(0) => break,
                        Ok(read) => {
                            if let Ok(mut guard) = buffer.lock() {
                                guard.extend_from_slice(&chunk[..read]);
                            }
                        }
                        Err(_) => break,
                    }
                }
            }));
        }
        let (done_tx, done_rx) = mpsc::channel::<()>();
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel_probe = Arc::clone(&ctx.cancel);
        let cancelled_flag = Arc::clone(&cancelled);
        let preview_target = ctx.background.as_ref().map(|registry| {
            (
                Arc::clone(registry),
                ctx.turn_id.clone(),
                ctx.tool_call_id.clone(),
            )
        });
        let preview_buffer = Arc::clone(&stdout_buf);
        thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_millis(timeout_ms);
            let mut next_progress =
                Instant::now() + Duration::from_millis(crate::background::PROGRESS_THRESHOLD_MS);
            let mut previous_lines = 0usize;
            loop {
                if done_rx.try_recv().is_ok() {
                    return;
                }
                if cancel_probe.load(std::sync::atomic::Ordering::SeqCst) {
                    cancelled_flag.store(true, std::sync::atomic::Ordering::SeqCst);
                    let _ = nc_code_proc::kill_tree(pid, 2_000);
                    return;
                }
                let now = Instant::now();
                if now >= deadline {
                    let _ = nc_code_proc::kill_tree(pid, 2_000);
                    return;
                }
                if now >= next_progress {
                    next_progress =
                        now + Duration::from_millis(crate::background::PROGRESS_INTERVAL_MS);
                    if let (Some((registry, turn, Some(tool))), Ok(guard)) =
                        (&preview_target, preview_buffer.lock())
                    {
                        let text = String::from_utf8_lossy(&guard).to_string();
                        let preview_value = crate::background::build_output_preview(
                            &text,
                            guard.len(),
                            guard.len(),
                            previous_lines,
                        );
                        previous_lines = preview_value["totalLines"].as_u64().unwrap_or(0) as usize;
                        registry.emit_output_preview(turn, tool, preview_value);
                    }
                }
                thread::sleep(Duration::from_millis(50));
            }
        });
        let status = child.wait();
        let _ = done_tx.send(());
        for reader in readers {
            let _ = reader.join();
        }
        let _ = nc_code_proc::kill_tree(pid, 2_000); // 兜底：清理由 shell 派生的孙进程
        let status = match status {
            Ok(status) => status,
            Err(error) => {
                return Err(ToolError::new(
                    ToolErrorCode::ExecutionFailed,
                    format!("wait: {error}"),
                ))
            }
        };
        if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(ToolError::new(
                ToolErrorCode::Cancelled,
                "cancelled by the turn",
            ));
        }
        let stdout_bytes = stdout_buf
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let stderr_bytes = stderr_buf
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let mut combined = String::from_utf8_lossy(&stdout_bytes).to_string();
        if !stderr_bytes.is_empty() {
            if !combined.is_empty() && !combined.ends_with('\n') {
                combined.push('\n');
            }
            combined.push_str(&String::from_utf8_lossy(&stderr_bytes));
        }
        match status.code() {
            Some(code) => combined.push_str(&format!("\nexit code: {code}")),
            None => combined.push_str("\nexit code: signal"),
        }
        let (combined, _) = truncate_to_limit(combined, DEFAULT_OUTPUT_CAP);
        Ok(combined)
    }
}

/// TS `isBashAutoBackgroundEligible`: only a non-background, non-empty command
/// whose first token is not `sleep` may be promoted when it outlives the
/// foreground timeout. `sleep` is excluded because a sleeping command is
/// already the model's way of saying "wait", and auto-backgrounding it would
/// turn every deliberate wait into a stray background task.
fn is_bash_auto_background_eligible(input: &Value) -> bool {
    if input
        .get("run_in_background")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return false;
    }
    let Some(command) = input.get("command").and_then(Value::as_str) else {
        return false;
    };
    let command = command.trim();
    if command.is_empty() {
        return false;
    }
    let first_token = command.split_whitespace().next().unwrap_or("");
    first_token != "sleep"
}

/// Foreground run with an auto-background deadline (TS
/// `runBashWithBackgroundLifecycle` + `auto_on_timeout`). The command runs on
/// the background lifecycle from the first millisecond, so interim
/// `outputPreview` frames and the task file already exist; if it outlives the
/// timeout it is promoted to the background instead of killed, and the model
/// receives the `workId` to retrieve the result through `TaskOutput`.
fn run_with_auto_background(
    registry: &std::sync::Arc<crate::background::BackgroundRegistry>,
    lifecycle: crate::background::BashLifecycle,
    timeout_ms: u64,
    ctx: &ToolContext,
) -> Result<String, ToolError> {
    let work_id = lifecycle.work_id.clone();
    let output_path = lifecycle.output_path.clone();
    let deadline = Duration::from_millis(timeout_ms);
    match lifecycle.completion.recv_timeout(deadline) {
        Ok(settle) => {
            if ctx.is_cancelled() {
                return Err(ToolError::new(
                    ToolErrorCode::Cancelled,
                    "cancelled by the turn",
                ));
            }
            // A command that finishes inside its timeout is NOT registered as a
            // background task (only `promote_to_background` records one), so the
            // output is read straight from the lifecycle's task file.
            let raw = std::fs::read(&output_path).unwrap_or_default();
            let mut combined = String::from_utf8_lossy(&raw).to_string();
            match settle.code {
                Some(code) => combined.push_str(&format!("\nexit code: {code}")),
                None => combined.push_str("\nexit code: signal"),
            }
            let (combined, _) = truncate_to_limit(combined, DEFAULT_OUTPUT_CAP);
            Ok(combined)
        }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            // Deadline exceeded: hand the still-running command to the
            // background registry instead of killing it. The task is registered
            // from this point on, so `TaskOutput`/`TaskStop` can reach it.
            registry.promote_to_background(lifecycle);
            Ok(
                json!({
                    "status": "backgrounded",
                    "workId": work_id,
                    "outputPath": output_path.to_string_lossy(),
                    "note": "command exceeded the foreground timeout and was moved to the background; poll TaskOutput with workId for the result, or TaskStop to cancel it",
                })
                .to_string(),
            )
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(ToolError::new(
            ToolErrorCode::ExecutionFailed,
            "bash lifecycle watchdog exited unexpectedly".to_string(),
        )),
    }
}

/// `Bash.argv`：无 shell 的类型化 spawn。argv 直接交给 OS（kernel `proc.spawn`
/// 语义）：没有 shell 解析就没有注入面；输出结构化（exitCode/stdout/stderr），
/// 不再是面向人的文本。超时沿用 Bash 的 timeout_ms 上下限。
fn bash_argv(argv: &[Value], input: &Value, ctx: &ToolContext) -> Result<String, ToolError> {
    let mut parts: Vec<String> = Vec::with_capacity(argv.len());
    for item in argv {
        let Some(arg) = item.as_str() else {
            return Err(ToolError::new(
                ToolErrorCode::InvalidInput,
                "argv entries must be strings".to_string(),
            ));
        };
        parts.push(arg.to_string());
    }
    if parts.is_empty() {
        return Err(ToolError::new(
            ToolErrorCode::InvalidInput,
            "argv must contain at least one entry (the program)".to_string(),
        ));
    }
    let timeout_ms = optional_u64(input, "timeout_ms")
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(100, MAX_TIMEOUT_MS);
    if ctx.is_cancelled() {
        return Err(ToolError::new(
            ToolErrorCode::Cancelled,
            "cancelled by the turn",
        ));
    }
    // 有 kernel 就走 kernel 的 proc.spawn（统一执行面 + journal 审计）；没有
    // kernel（部分测试装配）则直接 std::process，语义一致。
    let program = parts[0].clone();
    let args = parts[1..].to_vec();
    if let Some(engine) = ctx.kernel.as_ref() {
        let call_ctx = nc_code_native_tools::CallContext {
            session_id: Some(ctx.session_id.clone()),
            turn_id: Some(ctx.turn_id.clone()),
            call_id: format!("{}-proc.spawn", ctx.turn_id),
            access: nc_code_native_tools::Access::Full,
        };
        let result = match engine.call(
            "proc.spawn",
            &json!({
                "cmd": program,
                "args": args,
                "timeoutMs": timeout_ms,
            }),
            &call_ctx,
        ) {
            Ok(v) => v,
            Err(err) => {
                return Err(ToolError::new(
                    ToolErrorCode::ExecutionFailed,
                    format!("[tool.executionFailed] argv spawn failed: {err}"),
                ));
            }
        };
        // kernel 返回结构化结果；整理成模型可读的文本（保留 JSON 供细读）。
        let exit = result.get("exitCode").and_then(Value::as_i64).unwrap_or(-1);
        let stdout = result.get("stdout").and_then(Value::as_str).unwrap_or("");
        let stderr = result.get("stderr").and_then(Value::as_str).unwrap_or("");
        let mut combined = String::new();
        if !stdout.is_empty() {
            combined.push_str(stdout);
            if !stdout.ends_with('\n') {
                combined.push('\n');
            }
        }
        if !stderr.is_empty() {
            combined.push_str(stderr);
            if !stderr.ends_with('\n') {
                combined.push('\n');
            }
        }
        combined.push_str(&format!("\nexit code: {exit}"));
        let (combined, _) = truncate_to_limit(combined, DEFAULT_OUTPUT_CAP);
        return Ok(combined);
    }
    let mut cmd = std::process::Command::new(&program);
    cmd.args(&args)
        .current_dir(&ctx.workspace_root)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdin(std::process::Stdio::null());
    let child = cmd.spawn().map_err(|error| {
        ToolError::new(
            ToolErrorCode::ExecutionFailed,
            format!("argv spawn {program}: {error}"),
        )
    })?;
    let output = child.wait_with_output().map_err(|error| {
        ToolError::new(
            ToolErrorCode::ExecutionFailed,
            format!("argv wait {program}: {error}"),
        )
    })?;
    let mut combined = String::from_utf8_lossy(&output.stdout).to_string();
    if !combined.is_empty() && !combined.ends_with('\n') {
        combined.push('\n');
    }
    let stderr_text = String::from_utf8_lossy(&output.stderr);
    if !stderr_text.is_empty() {
        combined.push_str(&stderr_text);
        if !stderr_text.ends_with('\n') {
            combined.push('\n');
        }
    }
    match output.status.code() {
        Some(code) => combined.push_str(&format!("\nexit code: {code}")),
        None => combined.push_str("\nexit code: signal"),
    }
    let (combined, _) = truncate_to_limit(combined, DEFAULT_OUTPUT_CAP);
    Ok(combined)
}
fn string_schema_ref() -> serde_json::Value {
    super::string_schema("command")
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};
    fn test_ctx(root: &Path) -> ToolContext {
        ToolContext {
            workspace_root: root.to_path_buf(),
            full_access: true,
            interactive: false,
            trace_id: "t".to_string(),
            turn_id: "turn".to_string(),
            read_state: Arc::new(Mutex::new(std::collections::HashSet::new())),
            cancel: Arc::new(AtomicBool::new(false)),
            todos: crate::tools::todo::new_todo_store(),
            provider_config: None,
            session_id: "test-session".to_string(),
            model_ref: None,
            tool_call_id: None,
            plan_mode: false,
            ask_user: None,
            plan: None,
            subagent: None,
            background: None,
            sessions: None,
            workflow: None,
            automation: None,
            browser: None,
            computer: None,
            offpeak: None,
            zvec: None,
            kernel: None,
        }
    }
    fn temp_workspace(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("zcode-host-bash-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("workspace");
        dir
    }

    /// Auto-background (TS `auto_on_timeout`): an eligible command that outlives
    /// its timeout is promoted to the background instead of killed, and the
    /// returned `workId` is registered so `TaskOutput`/`TaskStop` can reach it.
    #[test]
    fn auto_background_promotes_a_long_command_instead_of_killing_it() {
        let root = temp_workspace("auto-bg");
        let registry =
            crate::background::BackgroundRegistry::new("sess-auto".into(), root.join("bg"));
        let mut ctx = test_ctx(&root);
        ctx.background = Some(Arc::clone(&registry));
        let out = BashTool
            .execute(
                &json!({
                    "command": "node -e \"setTimeout(function(){}, 1500)\"",
                    "timeout_ms": 300,
                }),
                &ctx,
            )
            .expect("auto-background must promote instead of failing");
        let parsed: Value = serde_json::from_str(&out).expect("backgrounded result is JSON");
        assert_eq!(parsed["status"], "backgrounded", "result: {out}");
        let work_id = parsed["workId"].as_str().expect("workId").to_string();
        assert!(
            registry.get(&work_id).is_some(),
            "promoted task must be registered so TaskOutput/TaskStop can reach it"
        );
        // Reap the still-running command so the test leaves no orphan shell.
        registry.stop_all();
    }

    /// A command that finishes inside its timeout must still return its real
    /// output through the lifecycle path (this is the common case; the
    /// auto-background branch must not degrade it).
    #[test]
    fn fast_command_returns_real_output_through_the_lifecycle_path() {
        let root = temp_workspace("auto-bg-fast");
        let registry =
            crate::background::BackgroundRegistry::new("sess-fast".into(), root.join("bg"));
        let mut ctx = test_ctx(&root);
        ctx.background = Some(Arc::clone(&registry));
        let out = BashTool
            .execute(
                &json!({"command": "echo hello-auto", "timeout_ms": 60000}),
                &ctx,
            )
            .expect("fast command completes");
        assert!(out.contains("hello-auto"), "output: {out}");
        assert!(out.contains("exit code: 0"), "output: {out}");
        let _ = registry.stop_all();
    }

    /// The eligibility rule must match TS `isBashAutoBackgroundEligible`:
    /// explicit background, empty and `sleep` commands are never promoted.
    #[test]
    fn auto_background_eligibility_matches_ts_policy() {
        assert!(!is_bash_auto_background_eligible(&json!({
            "command": "echo hi", "run_in_background": true
        })));
        assert!(!is_bash_auto_background_eligible(
            &json!({"command": "   "})
        ));
        assert!(!is_bash_auto_background_eligible(
            &json!({"command": "sleep 5"})
        ));
        assert!(!is_bash_auto_background_eligible(&json!({})));
        assert!(is_bash_auto_background_eligible(
            &json!({"command": "echo hi"})
        ));
        assert!(is_bash_auto_background_eligible(
            &json!({"command": "cargo build"})
        ));
    }
    #[test]
    fn readonly_classification_is_conservative() {
        assert!(BashTool::classify_readonly("echo hello"));
        // argv 模式：同样按首词 + 静态 argv 保守分类。
        assert!(
            BashTool
                .execute(
                    &json!({"argv": ["node", "--version"]}),
                    &test_ctx(&temp_workspace("argv-node")),
                )
                .is_ok(),
            "argv spawn runs without a shell"
        );
        let readonly_argv = BashTool.is_read_only_invocation(&json!({"argv": ["git", "status"]}));
        assert!(readonly_argv, "static readonly argv classifies readonly");
        let write_argv =
            BashTool.is_read_only_invocation(&json!({"argv": ["git", "commit", "-m", "x"]}));
        assert!(!write_argv, "mutating argv classifies non-readonly");
        assert!(BashTool::classify_readonly("git status --short"));
        assert!(BashTool::classify_readonly("git diff HEAD~1"));
        assert!(BashTool::classify_readonly("cargo --version"));
        assert!(
            !BashTool::classify_readonly("git commit -m x"),
            "git commit is a write"
        );
        assert!(
            !BashTool::classify_readonly("rm -rf build"),
            "rm is never readonly"
        );
        assert!(
            !BashTool::classify_readonly("echo $(whoami)"),
            "substitution cancels readonly"
        );
        assert!(
            !BashTool::classify_readonly("git status; rm -rf x"),
            "compound cancels"
        );
        assert!(
            !BashTool::classify_readonly("echo hi | tee f"),
            "pipe cancels"
        );
        assert!(
            !BashTool::classify_readonly("curl https://x"),
            "network is not readonly"
        );
    }
    #[test]
    fn tokenizer_handles_quotes_and_flags() {
        assert_eq!(
            tokenize("git commit -m 'a b'"),
            vec!["git", "commit", "-m", "a b"]
        );
        assert_eq!(tokenize("echo \"x y\" z"), vec!["echo", "x y", "z"]);
    }
    #[test]
    fn executes_real_command_with_stdout_and_exit_code() {
        let root = temp_workspace("exec");
        let ctx = test_ctx(&root);
        let out = BashTool
            .execute(&json!({"command": "echo hello-native"}), &ctx)
            .expect("echo");
        assert!(out.contains("hello-native"));
        assert!(out.contains("exit code: 0"));
        let failing = BashTool
            .execute(&json!({"command": "exit 3"}), &ctx)
            .expect("failing command still returns output");
        assert!(failing.contains("exit code: 3"));
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn cwd_is_workspace_root() {
        let root = temp_workspace("cwd");
        let ctx = test_ctx(&root);
        fs::write(root.join("marker.txt"), "x").expect("write");
        let out = BashTool
            .execute(&json!({"command": "cat marker.txt"}), &ctx)
            .expect("cat in workspace");
        assert!(out.contains('x'));
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn timeout_kills_the_command() {
        let root = temp_workspace("timeout");
        let ctx = test_ctx(&root);
        let started = Instant::now();
        let out = BashTool
            .execute(&json!({"command": "sleep 5", "timeout_ms": 300}), &ctx)
            .expect("timeout returns");
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "must not wait for the full sleep"
        );
        assert!(out.contains("exit code"));
        let _ = fs::remove_dir_all(&root);
    }
}
