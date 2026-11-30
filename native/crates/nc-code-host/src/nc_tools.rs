//! nc-tools 原生集成：把本仓库 `nc-code-native-tools` 的 169 个 typed 工具
//! **进程内直接链接**进 host（不是 MCP server、不是 sidecar、不是子进程）。
//!
//! 工具面装配：`build_engine(root)` 把全部 in-repo 工具家族（fs/git/proc/
//! net/browser/mobile/code/basic/misc/patch/pkg/pty/sys/agent）注册到一个
//! 共享 `ToolEngine`，`SharedEngine::call` 是同步、串行、按调用审计的执行面
//! ——与 zcode-host 的 turn 串行语义天然一致。策略表与审计日志都在本仓库
//! 内（`policy_tables` / `AuditLog`），不再依赖 out-of-repo 的 nct-core。
//!
//! 工具名映射：模型看到的是点号名的安全化形式（`fs.read`→`fs_read`，
//! OpenAI 兼容网关只接受 `[A-Za-z0-9_-]`），点号名注册为解析别名。TS 侧
//! 同名工具（Read/Edit/Bash…）与 nc-tools 并存（能力超集，不是替换）。
//!
//! 工具面档位见 `NcToolset`（specs/rust-native-crates.md「nc-tools integration
//! policy」）：**默认 full**——模型可自主、独立、并行地调用内核注册的每一个
//! 工具；curated 只是显式 opt-in 的裁剪档（控制提示词成本时才用）。**engine
//! 本体不过滤**——WebSearch 后端等内部调用方仍通过共享 engine 调 `net.search`
//! 等完整能力。
//!
//! 隔离：每个会话一个 engine 实例（root = workspace_root），audit journal 落在
//! `<workspace>/.nc-tools/audit.jsonl`——工具调用天然可审计（与 zcode 的
//! transcript 是两条独立事实链）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nc_code_native_tools::engine::ToolEngine;
use nc_code_native_tools::AuditLog;
use serde_json::Value;

use crate::tools::{Tool, ToolContext, ToolContract, ToolError as HostToolError, ToolErrorCode};

/// 模型面 nc-tools 工具档位（specs/rust-native-crates.md「Toolset profiles」）。
///
/// 默认是 [`NcToolset::Full`]：模型自主、独立、并行地拿到内核注册的全部
/// 工具（能力不被档位藏起来）。[`NcToolset::Curated`] 是显式 opt-in 的
/// 裁剪档——只在需要控制提示词成本/工具选择噪音时启用；写入路径的单一性
/// 由权限层（`full_access` / approval）保证，不靠藏工具。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NcToolset {
    /// 默认：内核注册的全部工具（模型完全自主使用）。
    #[default]
    Full,
    /// 显式 opt-in 的核心开发家族裁剪档（patch/search/code/text/git/proc/
    /// sys/batch + fs 读侧）。仅用于压提示词成本的部署形态。
    Curated,
}

impl NcToolset {
    /// 解析 `--nc-toolset`（可选 flag）；未知值返回 None（调用方必须报错，
    /// 不得静默降级）。`default` 解析为 [`NcToolset::Full`]。
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "full" | "default" => Some(Self::Full),
            "curated" => Some(Self::Curated),
            _ => None,
        }
    }
}

/// curated 档包含的家族前缀（按点号名的家族段匹配）。
const CURATED_FAMILIES: &[&str] = &[
    "patch", "search", "code", "text", "git", "proc", "sys", "batch",
];
/// curated 档按精确名收录的 fs 读侧工具（fs 写侧留在 first-party
/// Write/Edit/ApplyPatch，避免第三条写入路径）。
const CURATED_FS_READS: &[&str] = &[
    "fs.read",
    "fs.readMany",
    "fs.readRange",
    "fs.readBytes",
    "fs.viewImage",
    "fs.list",
    "fs.tree",
    "fs.stat",
    "fs.hash",
    "fs.watch",
];

/// curated 档不收录的精确工具名：这些能力已被第一方工具吸收（Read 的
/// paths/range、Edit 的 dryRun/edits、Bash 的 argv），从模型面移除，避免
/// 同一能力两条入口。
const CURATED_ABSORBED: &[&str] = &[
    "fs.readMany",
    "fs.readRange",
    "fs.readBytes",
    "patch.check",
    "patch.applyMany",
    "proc.spawn",
];

fn enabled_in_toolset(tool_name: &str, toolset: NcToolset) -> bool {
    match toolset {
        NcToolset::Full => true,
        NcToolset::Curated => {
            if CURATED_ABSORBED.contains(&tool_name) {
                return false;
            }
            CURATED_FS_READS.contains(&tool_name)
                || CURATED_FAMILIES.iter().any(|family| {
                    tool_name == *family
                        || tool_name
                            .strip_prefix(family)
                            .is_some_and(|rest| rest.starts_with('.'))
                })
        }
    }
}

/// 每家族限额。注意：`timeout_ms` 目前是声明性元数据（turn 循环对所有工具都
/// 未强制超时），这里先修正语义，强制执行是后续独立工作。
struct NcLimits {
    timeout_ms: u64,
    max_output_bytes: usize,
}

fn limits_for(tool_name: &str) -> NcLimits {
    // net.research/crawl 端到端可能数分钟；browser/mobile 驱动外部应用，
    // 单步可能较慢；其余家族用引擎自身有界等待的默认值。
    let (timeout_ms, max_output_bytes) = if tool_name.starts_with("net.") {
        (300_000, 8 * 1024 * 1024)
    } else if tool_name.starts_with("browser.") || tool_name.starts_with("mobile.") {
        (180_000, 8 * 1024 * 1024)
    } else {
        (120_000, 4 * 1024 * 1024)
    };
    NcLimits {
        timeout_ms,
        max_output_bytes,
    }
}

fn build_contract(
    tool_name: &str,
    name: String,
    description: String,
    input_schema: Value,
) -> ToolContract {
    let limits = limits_for(tool_name);
    ToolContract {
        name,
        description,
        input_schema,
        // 诚实元数据：读写分类以本仓库的策略表（policy_tables.rs，未知工具按
        // mutating fail-closed）为准。batch.execute 例外：包装器可运行 mutating
        // 嵌套调用，契约层一律按「可能写入」申报；单次调用再用 batch_mutates
        // 细分（见 impl Tool）。
        read_only: tool_name != "batch.execute"
            && !nc_code_native_tools::ToolPolicy::classify(tool_name).is_mutating(),
        // 策略只有 mutating/read-only 两态；不编造更强的 destructive 断言，
        // 审批闸门走 needs_approval() = !read_only。
        destructive: false,
        concurrent_safe: false,
        side_effect_scope: crate::tools::SCOPE_WORKSPACE,
        timeout_ms: limits.timeout_ms,
        max_output_bytes: limits.max_output_bytes,
        max_model_bytes: 256 * 1024,
        preview_direction: "head",
    }
}

/// OpenAI-compatible gateways enforce `^[A-Za-z0-9_-]+$` on `function.name`
/// (probed 2026-11-08 against the open-design gateway: a single `agent.compact`
/// entry answers 400 `upstream_error`, the same entry renamed `agent_compact`
/// answers 200). nc-tools uses dotted names, so the model-facing name is the
/// sanitized form and the dotted name stays as a resolution alias.
pub fn model_facing_tool_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// 单个 nc-tools 工具的 host 侧代理。持有共享 engine（Arc）+ 工具名。
///
/// `tool_name` 是 engine 注册的点号名（`call` 用它）；`name` 是模型面的
/// 安全名（OpenAI 兼容网关只接受 `[A-Za-z0-9_-]`）。
pub struct NcTool {
    engine: Arc<ToolEngine>,
    tool_name: String,
    name: String,
    description: String,
    input_schema: Value,
}

impl NcTool {
    pub fn new(
        engine: Arc<ToolEngine>,
        tool_name: String,
        description: String,
        input_schema: Value,
    ) -> Self {
        Self {
            name: model_facing_tool_name(&tool_name),
            engine,
            tool_name,
            description,
            input_schema,
        }
    }

    /// 模型面安全名（OpenAI 兼容网关只接受 `[A-Za-z0-9_-]`）。
    /// 注意：这里返回的是 `name`，不是 engine 注册名；后者见 `kernel_name()`。
    #[allow(clippy::misnamed_getters)]
    pub fn tool_name(&self) -> &str {
        &self.name
    }

    /// engine 侧的点号名（`ToolRegistry` 把它注册成解析别名）。
    pub fn kernel_name(&self) -> &str {
        &self.tool_name
    }
}

impl Tool for NcTool {
    fn contract(&self) -> ToolContract {
        build_contract(
            &self.tool_name,
            self.name.clone(),
            self.description.clone(),
            self.input_schema.clone(),
        )
    }

    /// 单次调用级读写细分：目前只有 `batch.execute` 需要——契约层保守申报为
    /// 可能写入，纯读批处理据此免审批，含 mutating 嵌套调用的批处理照常走审批。
    fn is_read_only_invocation(&self, input: &Value) -> bool {
        if self.tool_name == "batch.execute" {
            return !nc_code_native_tools::ToolPolicy::batch_mutates_shallow(input);
        }
        false
    }

    fn execute(&self, input: &Value, ctx: &ToolContext) -> Result<String, HostToolError> {
        if ctx.is_cancelled() {
            return Err(HostToolError::new(
                ToolErrorCode::Cancelled,
                "turn cancelled",
            ));
        }
        // Tool::execute 是同步面（与仓库其余工具一致）。engine::call 同步且
        // 各 handler 内部有界等待（proc.start 走线程、net.http 有上限），所以
        // 这里直接调用；需要真超时的长操作由 nc-tools 自己的 handler 契约承担。
        // 取消只能做到调用前检查：同步调用无法中途打断（已知限制，见 spec）。
        let call_ctx = nc_code_native_tools::CallContext {
            session_id: Some(ctx.session_id.clone()),
            turn_id: Some(ctx.turn_id.clone()),
            call_id: format!("{}-{}", ctx.turn_id, self.tool_name),
            access: if ctx.full_access {
                nc_code_native_tools::Access::Full
            } else {
                nc_code_native_tools::Access::ReadOnly
            },
        };
        match self.engine.call(&self.tool_name, input, &call_ctx) {
            Ok(value) => Ok(serde_json::to_string(&value).unwrap_or_else(|_| "null".to_string())),
            Err(err) => Err(HostToolError::new(
                ToolErrorCode::ExecutionFailed,
                format!("nc-tools call failed: {err}"),
            )),
        }
    }
}

/// 构建 host 的 nc-tools 工具集（每个 workspace/session 一个 engine）。
///
/// 失败（engine 构造/audit journal 不可写）返回 Err：host 启动即失败，不做
/// "部分工具面"降级——工具面缺失会让模型以为能力不存在，比启动失败更危险。
pub fn build_kernel(workspace_root: &Path) -> Result<Arc<ToolEngine>, HostToolError> {
    let root: PathBuf = workspace_root.to_path_buf();
    let audit = AuditLog::new(root.join(".nc-tools").join("audit.jsonl")).map_err(|error| {
        HostToolError::new(
            ToolErrorCode::ExecutionFailed,
            format!("nc-tools audit init failed: {error}"),
        )
    })?;
    // compose returns the shared engine directly (batch.execute is registered
    // into the same Arc it recurses through).
    Ok(nc_code_native_tools::compose(root, audit))
}

/// 完整工具面（既有调用方：集成测试、tool_bench 基准）。
pub fn build_nc_tools(workspace_root: &Path) -> Result<Vec<Arc<NcTool>>, HostToolError> {
    let shared = build_kernel(workspace_root)?;
    Ok(tools_from_kernel(shared))
}

/// 完整工具面（不过滤）。会话默认面请用 [`tools_from_kernel_with_toolset`]。
pub fn tools_from_kernel(shared: Arc<ToolEngine>) -> Vec<Arc<NcTool>> {
    tools_from_kernel_with_toolset(shared, NcToolset::Full)
}

/// 按档位构建 host 的 nc-tools 工具集（只裁剪模型面注册表；engine 不过滤，
/// WebSearch 后端等内部调用方不受影响）。
pub fn tools_from_kernel_with_toolset(
    shared: Arc<ToolEngine>,
    toolset: NcToolset,
) -> Vec<Arc<NcTool>> {
    nc_code_native_tools::frozen::FROZEN_TOOLS
        .iter()
        .copied()
        .filter(|name| enabled_in_toolset(name, toolset))
        .map(|name| {
            Arc::new(NcTool::new(
                Arc::clone(&shared),
                name.to_string(),
                String::new(),
                serde_json::json!({ "type": "object" }),
            ))
        })
        .collect()
}

/// 工具披露目录（specs「Tool disclosure」）：从注册表契约构建，core 集排除。
/// 单一事实来源 = 注册表；这里只做投影，不复制工具实现。
pub fn build_disclosure_catalog(
    registry: &crate::tools::ToolRegistry,
) -> Arc<std::collections::BTreeMap<String, crate::tools::tool_search::CatalogEntry>> {
    crate::tools::tool_search::build_catalog(registry, crate::tools::tool_search::CORE_TOOLS)
}

/// 供 turn 投影与自省：engine 上的工具名（排序）。
pub fn nc_tool_names(_engine: &ToolEngine) -> Vec<String> {
    nc_code_native_tools::frozen::FROZEN_TOOLS
        .iter()
        .map(|s| s.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::ToolRegistry;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("zcode-nctools-unit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("workspace dir");
        dir
    }

    fn full_tool(kernel_name: &str) -> Arc<NcTool> {
        let kernel = build_kernel(&temp_root(&kernel_name.replace('.', "-"))).expect("kernel");
        tools_from_kernel(Arc::clone(&kernel))
            .into_iter()
            .find(|tool| tool.kernel_name() == kernel_name)
            .unwrap_or_else(|| panic!("{kernel_name} must exist in the kernel surface"))
    }

    fn ctx(dir: &Path) -> ToolContext {
        ToolContext {
            workspace_root: dir.to_path_buf(),
            full_access: true,
            interactive: false,
            trace_id: "t".to_string(),
            turn_id: "turn".to_string(),
            session_id: "session-1".to_string(),
            model_ref: None,
            tool_call_id: None,
            plan_mode: false,
            read_state: Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            todos: crate::tools::todo::new_todo_store(),
            provider_config: None,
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

    #[test]
    fn contracts_follow_the_policy_table() {
        for read_only_name in ["fs.read", "git.status", "search.grep", "code.lsp"] {
            let tool = full_tool(read_only_name);
            let contract = tool.contract();
            assert!(
                contract.read_only && !contract.needs_approval(),
                "{read_only_name} must classify as read-only"
            );
        }
        for mutating_name in [
            "fs.write",
            "fs.delete",
            "git.push",
            "patch.apply",
            "proc.kill",
        ] {
            let tool = full_tool(mutating_name);
            let contract = tool.contract();
            assert!(
                !contract.read_only && contract.needs_approval(),
                "{mutating_name} must classify as mutating (approval required)"
            );
        }
    }

    #[test]
    fn batch_execute_is_classified_per_invocation() {
        let tool = full_tool("batch.execute");
        assert!(
            !tool.contract().read_only,
            "the batch wrapper must declare potentially-mutating"
        );
        let pure = serde_json::json!({
            "calls": [{ "tool": "fs.read", "args": { "path": "a" } }]
        });
        let mutating = serde_json::json!({
            "calls": [
                { "tool": "fs.read", "args": { "path": "a" } },
                { "tool": "fs.write", "args": { "path": "a", "content": "x" } }
            ]
        });
        assert!(tool.is_read_only_invocation(&pure));
        assert!(!tool.is_read_only_invocation(&mutating));
    }

    #[test]
    fn curated_toolset_trims_the_long_tail() {
        let kernel = build_kernel(&temp_root("curated")).expect("kernel");
        let curated = tools_from_kernel_with_toolset(Arc::clone(&kernel), NcToolset::Curated);
        let full = tools_from_kernel(Arc::clone(&kernel));
        let curated_names: std::collections::HashSet<String> = curated
            .iter()
            .map(|tool| tool.kernel_name().to_string())
            .collect();
        let full_names: std::collections::HashSet<String> = full
            .iter()
            .map(|tool| tool.kernel_name().to_string())
            .collect();

        for kept in [
            "fs.read",
            "git.status",
            "git.commit",
            "patch.apply",
            "search.semantic",
            "code.lsp",
            "sys.snapshot",
            "batch.execute",
        ] {
            assert!(curated_names.contains(kept), "curated must keep {kept}");
        }
        // 已被第一方工具吸收的能力从 curated 模型面移除（Read.paths/range、
        // Edit.dryRun/edits、Bash.argv）。
        for trimmed in [
            "fs.readMany",
            "fs.readRange",
            "fs.readBytes",
            "patch.check",
            "patch.applyMany",
            "proc.spawn",
        ] {
            assert!(
                !curated_names.contains(trimmed),
                "curated must trim absorbed {trimmed}"
            );
            assert!(full_names.contains(trimmed), "full must keep {trimmed}");
        }
        for trimmed in [
            "fs.write",
            "fs.delete",
            "net.fetch",
            "browser.open",
            "pty.open",
            "pkg.add",
            "test.run",
            "env.set",
            "db.query",
            "todo.write",
            "plan.write",
            "mobile.install",
            "visual.diff",
            "ws.client",
            "agent.lock",
        ] {
            assert!(
                !curated_names.contains(trimmed),
                "curated must trim {trimmed}"
            );
            assert!(full_names.contains(trimmed), "full must keep {trimmed}");
        }
        assert!(full_names.len() > curated_names.len());
    }

    #[test]
    fn curated_registry_keeps_aliases_only_for_included_tools() {
        let kernel = build_kernel(&temp_root("registry")).expect("kernel");
        let registry = ToolRegistry::with_defaults().with_nc_tools(tools_from_kernel_with_toolset(
            Arc::clone(&kernel),
            NcToolset::Curated,
        ));
        // 模型面安全名与点号别名都只对收录工具可解析。
        assert!(registry.get("fs_read").is_some());
        assert!(registry.get("fs.read").is_some(), "dotted alias resolves");
        assert!(registry.get("batch_execute").is_some());
        assert!(registry.get("fs_write").is_none());
        assert!(registry.get("fs.write").is_none());
        assert!(registry.get("browser_open").is_none());
        // 吸收后的能力不再出现在 curated 模型面。
        assert!(registry.get("fs_readMany").is_none());
        assert!(registry.get("proc_spawn").is_none());
        assert!(registry.get("patch_check").is_none());
        let names = registry.names();
        assert!(names.contains(&"git_status".to_string()));
        assert!(!names.contains(&"net_fetch".to_string()));
    }

    #[test]
    fn toolset_parse_accepts_named_profiles_only() {
        assert_eq!(NcToolset::parse("full"), Some(NcToolset::Full));
        assert_eq!(NcToolset::parse("default"), Some(NcToolset::Full));
        assert_eq!(NcToolset::parse("CURATED"), Some(NcToolset::Curated));
        assert_eq!(NcToolset::parse("bogus"), None);
        assert_eq!(NcToolset::parse(""), None);
    }

    #[test]
    fn default_toolset_is_full() {
        // 默认=full：模型自主拿到全部内核工具（用户裁决，见 RUST-PORT-LOG ENTRY 170）。
        assert_eq!(NcToolset::default(), NcToolset::Full);
        let kernel = build_kernel(&temp_root("default-full")).expect("kernel");
        let default_surface =
            tools_from_kernel_with_toolset(Arc::clone(&kernel), NcToolset::default());
        let full = tools_from_kernel(Arc::clone(&kernel));
        assert_eq!(default_surface.len(), full.len());
    }

    #[test]
    fn limits_are_declared_per_family() {
        let net = full_tool("net.research").contract();
        let browser = full_tool("browser.open").contract();
        let fs = full_tool("fs.read").contract();
        assert_eq!(net.timeout_ms, 300_000);
        assert_eq!(net.max_output_bytes, 8 * 1024 * 1024);
        assert_eq!(browser.timeout_ms, 180_000);
        assert_eq!(fs.timeout_ms, 120_000);
        assert_eq!(fs.max_output_bytes, 4 * 1024 * 1024);
    }

    #[test]
    fn model_facing_names_stay_gateway_safe() {
        let kernel = build_kernel(&temp_root("names")).expect("kernel");
        for tool in tools_from_kernel(kernel) {
            let name = tool.tool_name();
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
                "model-facing name not gateway-safe: {name}"
            );
        }
    }

    #[test]
    fn fs_read_executes_through_the_shared_engine() {
        let dir = temp_root("execute");
        std::fs::write(dir.join("a.txt"), "hello-engine").unwrap();
        let kernel = build_kernel(&dir).expect("kernel");
        let tool = tools_from_kernel(Arc::clone(&kernel))
            .into_iter()
            .find(|t| t.kernel_name() == "fs.read")
            .unwrap();
        let out = tool
            .execute(&serde_json::json!({ "path": "a.txt" }), &ctx(&dir))
            .expect("fs.read through engine");
        let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(parsed["content"].as_str().unwrap().contains("hello-engine"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
