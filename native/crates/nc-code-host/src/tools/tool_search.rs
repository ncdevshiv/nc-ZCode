//! Tool disclosure：core 常驻 + 目录索引 + 按需激活（specs/rust-native-crates.md
//! 「Tool disclosure (search + activate)」）。
//!
//! 目标：不减少任何已注册工具（能力不变），但把每轮请求里的 `tools` 负载从
//! 「全部 schema」降到「core + ToolSearch + 已激活」。模型用 `ToolSearch`
//! 自主检索目录里的长尾工具；命中后 host 把它们的**完整契约**返回给模型，
//! 并写入会话激活集，下一轮起它们就是普通可调用工具。
//!
//! 所有权：目录索引由 host 装配时从注册表契约构建（单一事实来源，不是第二份
//! 工具表）；激活集是 per-session 状态，宿主在 turn 开始时注入。

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use super::{Tool, ToolContext, ToolContract, ToolError, ToolErrorCode};

/// 目录条目：一行用途 + 完整契约（完整契约仅在命中时返回/展示）。
#[derive(Debug, Clone)]
pub struct CatalogEntry {
    /// 模型面安全名（`fs.read` → `fs_read`）。
    pub name: String,
    /// 点号 kernel 名（若与安全名不同），便于模型理解命名对应关系。
    pub kernel_name: Option<String>,
    /// 一行用途（来自契约 description 的首行/截断）。
    pub summary: String,
    /// 完整契约（激活时原样返回）。
    pub contract: ToolContract,
}

impl CatalogEntry {
    /// 目录行：`name (kernel.name): summary`。
    pub fn catalog_line(&self) -> String {
        match &self.kernel_name {
            Some(kernel) if *kernel != self.name => {
                format!("{} ({}): {}", self.name, kernel, self.summary)
            }
            _ => format!("{}: {}", self.name, self.summary),
        }
    }
}

/// 从契约推导一行摘要：取 description 首句，超长截断（目录行必须便宜）。
fn summarize(description: &str) -> String {
    const MAX_CHARS: usize = 96;
    let first_line = description.lines().next().unwrap_or("").trim();
    let mut chars = first_line.chars();
    if first_line.chars().count() <= MAX_CHARS {
        return first_line.to_string();
    }
    let mut out = String::new();
    for _ in 0..MAX_CHARS {
        out.push(chars.next().unwrap_or_default());
    }
    out.push('…');
    out
}

/// `ToolSearch` 工具：只读元工具。执行 = 查目录 + 把命中写入会话激活集。
pub struct ToolSearchTool {
    catalog: Arc<BTreeMap<String, CatalogEntry>>,
    activations: Mutex<ActivatedTools>,
    /// 累计检索次数（telemetry tools.searchCalls；进程内单调计数）。
    search_calls: std::sync::atomic::AtomicU64,
}

/// 会话激活集：本会话内被 `ToolSearch` 激活过的模型面工具名。
#[derive(Default)]
pub struct ActivatedTools {
    names: std::collections::BTreeSet<String>,
}

impl ActivatedTools {
    pub fn insert(&mut self, name: &str) {
        self.names.insert(name.to_string());
    }
    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }
    pub fn names(&self) -> Vec<String> {
        self.names.iter().cloned().collect()
    }
    pub fn len(&self) -> usize {
        self.names.len()
    }
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

impl ToolSearchTool {
    /// `catalog`: host 装配时从注册表全量契约构建（core 工具不进目录）。
    pub fn new(catalog: Arc<BTreeMap<String, CatalogEntry>>) -> Arc<Self> {
        Arc::new(Self {
            catalog,
            activations: Mutex::new(ActivatedTools::default()),
            search_calls: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// 命中即激活：返回本轮命中条目（含完整契约）。
    fn search_and_activate(&self, query: &str) -> Vec<CatalogEntry> {
        self.search_calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let matches = search_catalog(&self.catalog, query);
        let mut activations = self.activations.lock().expect("tool-search activations");
        for entry in &matches {
            activations.insert(&entry.name);
        }
        matches
    }

    pub fn activated_count(&self) -> usize {
        self.activations
            .lock()
            .expect("tool-search activations")
            .len()
    }

    pub fn activated_names(&self) -> Vec<String> {
        self.activations
            .lock()
            .expect("tool-search activations")
            .names()
    }

    /// telemetry `tools.searchCalls`：模型发起目录检索的累计次数。
    pub fn search_calls(&self) -> u64 {
        self.search_calls.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// 供披露投影：把自身契约转成 provider ToolDefinition。
    pub fn contract_as_definition(&self) -> nc_code_provider::request::ToolDefinition {
        let contract = self.contract();
        nc_code_provider::request::ToolDefinition {
            name: contract.name,
            description: Some(contract.description),
            input_schema: contract.input_schema,
            strict: false,
        }
    }
}

/// 简单、确定性的目录检索：大小写不敏感的子串/词元匹配，按名字排序。
/// 不引入 embedding 依赖——目录只有 ~150 行，词元交集足够且完全可复现。
fn search_catalog(catalog: &BTreeMap<String, CatalogEntry>, query: &str) -> Vec<CatalogEntry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let tokens: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(usize, &CatalogEntry)> = Vec::new();
    for entry in catalog.values() {
        let hay = format!("{} {}", entry.name, entry.summary).to_lowercase();
        // 简单打分：名字精确/前缀 > 全部词元命中 > 部分词元命中。
        let name_hit = entry.name.to_lowercase().contains(&q);
        let token_hits = tokens
            .iter()
            .filter(|t| hay.contains(**t) || entry.name.to_lowercase().contains(**t))
            .count();
        if name_hit || token_hits > 0 {
            let score = if name_hit { 1000 } else { token_hits * 10 };
            scored.push((score, entry));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    scored.into_iter().map(|(_, entry)| entry.clone()).collect()
}

const TOOL_SEARCH_NAME: &str = "ToolSearch";

impl Tool for ToolSearchTool {
    fn contract(&self) -> ToolContract {
        let entries: Vec<String> = self
            .catalog
            .values()
            .map(|entry| entry.catalog_line())
            .collect();
        // 目录作为 schema description 的一部分：模型不调用也能看到全量名录。
        let description = format!(
            "Search the workspace tool catalog and activate matching tools for this session. \
Use this before giving up on a capability: the full development toolset (git, filesystem, \
network, browser, databases, packages, processes, terminals, visual diffing, agent \
coordination, ...) is available even when not listed in this request. Call with a short \
natural-language query (e.g. 'run tests', 'query sqlite database', 'crawl a website'); \
matched tools are returned with full schemas and become callable immediately.\n\nTool catalog:\n{}",
            entries.join("\n")
        );
        ToolContract {
            name: TOOL_SEARCH_NAME.to_string(),
            description,
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "minLength": 1,
                        "description": "What capability you need, in a few words."
                    }
                },
                "required": ["query"],
                "additionalProperties": false
            }),
            read_only: true,
            destructive: false,
            concurrent_safe: true,
            side_effect_scope: super::SCOPE_NONE,
            timeout_ms: 5_000,
            max_output_bytes: 1024 * 1024,
            max_model_bytes: 256 * 1024,
            preview_direction: "head",
        }
    }

    fn is_read_only_invocation(&self, _input: &Value) -> bool {
        true
    }

    fn always_allowed_by_name(&self) -> bool {
        true
    }

    fn execute(&self, input: &Value, _ctx: &ToolContext) -> Result<String, ToolError> {
        let query = input
            .get("query")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .ok_or_else(|| {
                ToolError::new(
                    ToolErrorCode::InvalidInput,
                    "query: required non-empty string",
                )
            })?;
        let matches = self.search_and_activate(query);
        let payload = json!({
            "query": query,
            "matched": matches.len(),
            "tools": matches.iter().map(|entry| {
                json!({
                    "name": entry.name,
                    "kernelName": entry.kernel_name,
                    "summary": entry.summary,
                    "schema": entry.contract.input_schema,
                    "readOnly": entry.contract.read_only,
                })
            }).collect::<Vec<_>>(),
            "hint": if matches.is_empty() {
                "No catalog match. Try broader words (e.g. 'git', 'http', 'database', 'test').".to_string()
            } else {
                "Activated for this session: call them directly now.".to_string()
            },
        });
        serde_json::to_string(&payload)
            .map_err(|error| ToolError::new(ToolErrorCode::ExecutionFailed, error.to_string()))
    }
}

/// 从注册表现有工具构建目录（core 集排除；单一事实来源 = 注册表契约）。
pub fn build_catalog(
    registry: &super::ToolRegistry,
    core_tools: &[&str],
) -> Arc<BTreeMap<String, CatalogEntry>> {
    let core: std::collections::HashSet<&str> = core_tools.iter().copied().collect();
    let mut catalog = BTreeMap::new();
    for name in registry.names() {
        if core.contains(name.as_str()) || name == TOOL_SEARCH_NAME {
            continue;
        }
        let contract = match (registry.get(&name), registry.get_async(&name)) {
            (Some(tool), _) => tool.contract(),
            (None, Some(tool)) => tool.contract(),
            _ => continue,
        };
        catalog.insert(
            name.clone(),
            CatalogEntry {
                name: contract.name.clone(),
                kernel_name: None,
                summary: summarize(&contract.description),
                contract,
            },
        );
    }
    Arc::new(catalog)
}

/// 披露投影（名字版）：core + 已激活。`search=None` = 全量（ENTRY 170 行为）。
/// turn.rs 的 `project_tool_surface` 与集成测试共用此实现（单一事实来源）。
pub fn projected_tool_names(
    registry: &super::ToolRegistry,
    search: Option<&ToolSearchTool>,
) -> Vec<String> {
    let Some(search) = search else {
        return registry.names();
    };
    let mut names: Vec<String> = CORE_TOOLS.iter().map(|name| name.to_string()).collect();
    names.extend(search.activated_names());
    names.sort();
    names.dedup();
    names
}

/// 披露投影（定义版）：core + 已激活 + ToolSearch 本身；`None` = 全量。
pub fn projected_tool_definitions(
    registry: &super::ToolRegistry,
    search: Option<&ToolSearchTool>,
) -> Vec<nc_code_provider::request::ToolDefinition> {
    let Some(search) = search else {
        return registry.tool_definitions();
    };
    let names = projected_tool_names(registry, Some(search));
    let mut defs = registry.only(&names).tool_definitions();
    if !defs.iter().any(|def| def.name == TOOL_SEARCH_NAME) {
        defs.push(search.contract_as_definition());
        defs.sort_by(|left, right| left.name.cmp(&right.name));
    }
    defs
}

/// core 常驻集：无论披露档位如何，这些工具永远以完整 schema 出现在请求里。
pub const CORE_TOOLS: &[&str] = &[
    "AskUserQuestion",
    "Bash",
    "Browser",
    "EnterPlanMode",
    "ExitPlanMode",
    "Read",
    "Write",
    "Edit",
    "ApplyPatch",
    "Glob",
    "Grep",
    "Task",
    "TodoWrite",
    "TodoRead",
    "WebFetch",
    "WebSearch",
    "Skill",
    "ToolSearch",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, summary: &str) -> CatalogEntry {
        CatalogEntry {
            name: name.to_string(),
            kernel_name: None,
            summary: summary.to_string(),
            contract: ToolContract {
                name: name.to_string(),
                description: summary.to_string(),
                input_schema: json!({"type": "object"}),
                read_only: true,
                destructive: false,
                concurrent_safe: true,
                side_effect_scope: super::super::SCOPE_NONE,
                timeout_ms: 1_000,
                max_output_bytes: 1024,
                max_model_bytes: 1024,
                preview_direction: "head",
            },
        }
    }

    #[test]
    fn catalog_line_prefers_kernel_name_when_different() {
        let mut e = entry("fs_read", "read a file");
        e.kernel_name = Some("fs.read".to_string());
        assert_eq!(e.catalog_line(), "fs_read (fs.read): read a file");
        assert_eq!(
            entry("Bash", "run a command").catalog_line(),
            "Bash: run a command"
        );
    }

    #[test]
    fn summarize_takes_first_line_and_caps_length() {
        assert_eq!(summarize("First line.\nSecond line."), "First line.");
        let long = summarize(&"x".repeat(200));
        assert!(long.chars().count() <= 97);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn search_is_case_insensitive_and_scored() {
        let mut catalog = BTreeMap::new();
        catalog.insert(
            "net_search".to_string(),
            entry("net_search", "search the web"),
        );
        catalog.insert(
            "db_query".to_string(),
            entry("db_query", "query a database"),
        );
        let catalog = Arc::new(catalog);
        let hits = search_catalog(&catalog, "DATABASE");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "db_query");
        // 名字精确命中优先于词元部分命中。
        let hits = search_catalog(&catalog, "net_search");
        assert_eq!(hits.first().map(|e| e.name.as_str()), Some("net_search"));
        assert!(search_catalog(&catalog, "").is_empty());
    }

    #[test]
    fn execute_activates_matches_and_returns_contracts() {
        let mut catalog = BTreeMap::new();
        catalog.insert(
            "db_query".to_string(),
            entry("db_query", "query a database"),
        );
        let tool = ToolSearchTool::new(Arc::new(catalog));
        let ctx = test_ctx();
        let out = tool
            .execute(&json!({"query": "database"}), &ctx)
            .expect("search ok");
        let parsed: Value = serde_json::from_str(&out).expect("json");
        assert_eq!(parsed["matched"], 1);
        assert_eq!(parsed["tools"][0]["name"], "db_query");
        assert!(parsed["tools"][0]["schema"].is_object());
        assert_eq!(tool.activated_count(), 1);
        assert!(tool.activated_names().contains(&"db_query".to_string()));
        // 再次检索是幂等激活。
        let _ = tool.execute(&json!({"query": "database"}), &ctx).unwrap();
        assert_eq!(tool.activated_count(), 1);
    }

    #[test]
    fn execute_rejects_empty_query() {
        let tool = ToolSearchTool::new(Arc::new(BTreeMap::new()));
        let error = tool
            .execute(&json!({"query": "   "}), &test_ctx())
            .expect_err("empty query rejected");
        assert_eq!(error.code, ToolErrorCode::InvalidInput);
    }

    fn test_ctx() -> ToolContext {
        ToolContext {
            workspace_root: std::path::PathBuf::from("."),
            full_access: false,
            interactive: false,
            trace_id: "t".to_string(),
            turn_id: "turn".to_string(),
            session_id: "s".to_string(),
            model_ref: None,
            tool_call_id: None,
            plan_mode: false,
            read_state: Arc::default(),
            cancel: Arc::default(),
            todos: Arc::default(),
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
            zvec: None,
            offpeak: None,
            kernel: None,
        }
    }
}
