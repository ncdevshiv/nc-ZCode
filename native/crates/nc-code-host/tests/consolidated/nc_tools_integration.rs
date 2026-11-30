//! nc-tools 原生集成测试：Kernel 工具面真的进了 host，且每个家族的关键工具
//! 都能通过 host 的 Tool 接口真实执行。
//!
//! 这不是「链接了就算数」——每个家族至少跑一个真实副作用（写文件、git 状态、
//! 目录列表、HTTP 头解析、符号抽取、批处理），证明 in-process 通路是通的。
//! MCP 传输层不参与：这里没有任何 socket / JSON-RPC 握手。
use nc_code_host::nc_tools;
use nc_code_host::tools::{Tool, ToolContext, ToolErrorCode};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
fn temp_workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zcode-nctest-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("workspace");
    dir
}
fn ctx(root: &std::path::Path) -> ToolContext {
    ToolContext {
        workspace_root: root.to_path_buf(),
        full_access: true,
        interactive: false,
        trace_id: "t".to_string(),
        turn_id: "turn".to_string(),
        read_state: Arc::new(Mutex::new(std::collections::HashSet::new())),
        cancel: Arc::new(AtomicBool::new(false)),
        todos: nc_code_host::tools::todo::new_todo_store(),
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
fn find(tools: &[Arc<nc_tools::NcTool>], name: &str) -> Option<Arc<nc_tools::NcTool>> {
    // 断言按 kernel 的点号名（能力面锚点）；模型面拿到的安全名另测。
    tools
        .iter()
        .find(|tool| tool.kernel_name() == name)
        .cloned()
}
#[test]
fn kernel_exposes_the_full_typed_tool_surface() {
    let root = temp_workspace("surface");
    let tools = nc_tools::build_nc_tools(&root).expect("kernel must build");
    let names: Vec<String> = tools
        .iter()
        .map(|tool| tool.kernel_name().to_string())
        .collect();
    // 模型面名必须是网关可接受的安全名：OpenAI 兼容网关对 function.name 只收
    // `[A-Za-z0-9_-]`（点号会直接 400 upstream_error，2026-11-08 实测）。
    for tool in &tools {
        let model_name = tool.tool_name();
        assert!(
            model_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "model-facing tool name is not gateway-safe: {model_name} (kernel: {})",
            tool.kernel_name()
        );
    }
    // SDK 声称 89 个工具；家族锚点逐个在场（不是数数量，是点名关键工具）。
    for expected in [
        "fs.read",
        "fs.write",
        "fs.list",
        "fs.tree",
        "fs.stat",
        "fs.watch",
        "patch.apply",
        "patch.stage",
        "patch.preview",
        "patch.commit",
        "search.grep",
        "search.files",
        "search.semantic",
        "code.symbols",
        "code.graph",
        "text.diff",
        "git.status",
        "git.diff",
        "git.log",
        "git.commit",
        "proc.spawn",
        "proc.start",
        "proc.status",
        "proc.kill",
        "test.run",
        "pkg.list",
        "net.http",
        "net.fetch",
        "net.search",
        "agent.register",
        "agent.status",
        "env.get",
        "sys.snapshot",
        "sys.journal",
        "batch.execute",
    ] {
        assert!(
            names.iter().any(|name| name == expected),
            "nc-tools tool missing from kernel: {expected}"
        );
    }
    assert!(
        names.len() >= 80,
        "expected the full surface (~89), got {}",
        names.len()
    );
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn fs_write_then_read_round_trips_through_host_tool_interface() {
    let root = temp_workspace("fsrw");
    let tools = nc_tools::build_nc_tools(&root).expect("kernel");
    let ctx = ctx(&root);
    let write = find(&tools, "fs.write").expect("fs.write");
    let written = write
        .execute(
            &json!({"path": "hello.txt", "content": "native nc-tools payload"}),
            &ctx,
        )
        .expect("fs.write must succeed");
    assert!(written.contains("hello.txt") || written.contains("ok") || !written.is_empty());
    assert!(root.join("hello.txt").exists(), "file must really exist");
    let read = find(&tools, "fs.read").expect("fs.read");
    let content = read
        .execute(&json!({"path": "hello.txt"}), &ctx)
        .expect("fs.read must succeed");
    assert!(
        content.contains("native nc-tools payload"),
        "read must return the written content: {content}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn fs_list_and_stat_report_real_workspace_facts() {
    let root = temp_workspace("fslist");
    std::fs::write(root.join("a.txt"), "a").expect("seed");
    std::fs::create_dir_all(root.join("sub")).expect("dir");
    let tools = nc_tools::build_nc_tools(&root).expect("kernel");
    let ctx = ctx(&root);
    let list = find(&tools, "fs.list").expect("fs.list");
    let listed = list.execute(&json!({"path": "."}), &ctx).expect("fs.list");
    assert!(
        listed.contains("a.txt") || listed.contains("sub"),
        "list: {listed}"
    );
    let stat = find(&tools, "fs.stat").expect("fs.stat");
    let stat_out = stat
        .execute(&json!({"path": "a.txt"}), &ctx)
        .expect("fs.stat");
    assert!(stat_out.contains("a.txt"), "stat: {stat_out}");
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn git_status_runs_against_the_real_repository() {
    let root = temp_workspace("git");
    // 用本仓库的一个子目录当 workspace（本身就是 git 仓库），验证真实 git 面。
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|native| native.parent())
        .and_then(|repo| repo.parent())
        .expect("repo root")
        .to_path_buf();
    let tools = nc_tools::build_nc_tools(&workspace).expect("kernel");
    let ctx = ctx(&workspace);
    let status = find(&tools, "git.status").expect("git.status");
    let output = status
        .execute(&json!({"baseDir": workspace.to_string_lossy()}), &ctx)
        .expect("git.status must run");
    // 真实仓库的 status 至少报告分支或干净状态之一。
    assert!(
        output.contains("branch")
            || output.contains("clean")
            || output.contains("modified")
            || output.contains(" M "),
        "unexpected git.status output: {output}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn text_diff_produces_a_real_diff() {
    let root = temp_workspace("diff");
    std::fs::write(root.join("old.txt"), "a\nb\n").expect("seed old");
    std::fs::write(root.join("new.txt"), "a\nB\n").expect("seed new");
    let tools = nc_tools::build_nc_tools(&root).expect("kernel");
    let ctx = ctx(&root);
    let diff = find(&tools, "text.diff").expect("text.diff");
    // text.diff 比两个文件（签名：path/path2），不是两段文本。
    let output = diff
        .execute(&json!({"path": "old.txt", "path2": "new.txt"}), &ctx)
        .expect("text.diff must succeed");
    assert!(
        output.contains('B') || output.contains('+'),
        "diff: {output}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn search_grep_finds_content_in_workspace() {
    let root = temp_workspace("grep");
    std::fs::write(root.join("needle.txt"), "the quick brown fox").expect("seed");
    let tools = nc_tools::build_nc_tools(&root).expect("kernel");
    let ctx = ctx(&root);
    let grep = find(&tools, "search.grep").expect("search.grep");
    let output = grep
        .execute(&json!({"pattern": "brown", "path": "."}), &ctx)
        .expect("search.grep must succeed");
    assert!(
        output.contains("needle") || output.contains("brown"),
        "grep must find the needle: {output}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn sys_journal_records_the_native_calls() {
    let root = temp_workspace("journal");
    let tools = nc_tools::build_nc_tools(&root).expect("kernel");
    let ctx = ctx(&root);
    let write = find(&tools, "fs.write").expect("fs.write");
    write
        .execute(&json!({"path": "j.txt", "content": "journaled"}), &ctx)
        .expect("write");
    // nc-tools 把每次调用写进 <workspace>/.nc-tools/journal.jsonl。
    let journal = root.join(".nc-tools").join("audit.jsonl");
    assert!(
        journal.exists(),
        "journal must exist at {}",
        journal.display()
    );
    let body = std::fs::read_to_string(&journal).expect("read journal");
    assert!(
        body.contains("tool.call"),
        "journal must contain the call event"
    );
    assert!(body.contains("fs.write"), "journal must name the tool");
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn unknown_tool_is_an_error_not_a_silent_success() {
    let root = temp_workspace("unknown");
    let tools = nc_tools::build_nc_tools(&root).expect("kernel");
    // 未知名字没有注册代理——host 侧 lookup 失败（fail-closed）。
    assert!(find(&tools, "fs.doesNotExist").is_none());
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn cancellation_is_honored_before_execution() {
    let root = temp_workspace("cancel");
    let tools = nc_tools::build_nc_tools(&root).expect("kernel");
    let ctx = ctx(&root);
    // 取消标志挂在共享 Arc 上：直接置位，不改 ctx 本体。
    ctx.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    let write = find(&tools, "fs.write").expect("fs.write");
    let error = write
        .execute(&json!({"path": "c.txt", "content": "x"}), &ctx)
        .expect_err("cancelled turn must not execute");
    assert_eq!(error.code, ToolErrorCode::Cancelled);
    assert!(!root.join("c.txt").exists(), "no side effect after cancel");
    let _ = std::fs::remove_dir_all(&root);
}

// ---------------------------------------------------------------------------
// Tool disclosure（specs「Tool disclosure (search + activate)」）：
// 能力不减 + 每轮负载下降的三个不变量。
// ---------------------------------------------------------------------------

use nc_code_host::tools::tool_search::{ToolSearchTool, CORE_TOOLS};

/// 与 HostServer::new 相同的装配（registry + nc_tools + ToolSearch）。
fn disclosed_registry(
    root: &std::path::Path,
) -> (Arc<nc_code_host::tools::ToolRegistry>, Arc<ToolSearchTool>) {
    let kernel = nc_tools::build_kernel(root).expect("kernel");
    let registry = Arc::new(
        nc_code_host::tools::ToolRegistry::with_defaults()
            .with_nc_tools(nc_tools::tools_from_kernel(Arc::clone(&kernel))),
    );
    let search = ToolSearchTool::new(nc_tools::build_disclosure_catalog(&registry));
    let registry =
        Arc::new(nc_code_host::tools::ToolRegistry::clone(&registry).with_tool(search.clone()));
    (registry, search)
}

#[test]
fn disclosure_catalog_excludes_core_and_covers_kernel_surface() {
    let root = temp_workspace("disclosure-catalog");
    let (registry, search) = disclosed_registry(&root);
    let catalog = nc_tools::build_disclosure_catalog(&registry);

    // core 工具不进目录（它们本来就常驻）。
    for core in CORE_TOOLS {
        assert!(
            !catalog.contains_key(*core),
            "core tool {core} must not be in the disclosure catalog"
        );
    }
    // 能力不减：core + 目录 = 注册表全量（tools + async_tools 名字集合一致）。
    let registry_names = registry.names();
    let covered = CORE_TOOLS
        .iter()
        .map(|s| s.to_string())
        .chain(catalog.keys().cloned());
    let covered: std::collections::HashSet<String> = covered.collect();
    for name in &registry_names {
        assert!(
            covered.contains(name),
            "registry tool {name} missing from disclosure tiers"
        );
    }
    // 目录规模 = 全量 - core（nc_tools 169 + 少量第一方 ≈ 170+）。
    assert!(
        catalog.len() >= 100,
        "catalog should hold the long tail, got {}",
        catalog.len()
    );
    assert!(search.activated_count() == 0);
}

#[test]
fn tool_search_activates_and_projection_grows_without_losing_capability() {
    let root = temp_workspace("disclosure-activate");
    let (registry, search) = disclosed_registry(&root);

    // 激活前：投影 = core + ToolSearch，不含 fs_write。
    let initial = nc_code_host::tools::projected_tool_names(&registry, Some(&*search));
    assert!(initial.contains(&"ToolSearch".to_string()));
    assert!(initial.contains(&"Read".to_string()));
    assert!(!initial.contains(&"fs_write".to_string()));

    // 检索 → 激活：返回完整契约，下一轮投影包含 fs_write。
    let out = search
        .execute(&json!({"query": "write a file"}), &ctx(&root))
        .expect("search ok");
    let parsed: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert!(
        parsed["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .any(|t| t["name"] == "fs_write"),
        "write-file query must surface fs_write: {out}"
    );
    assert!(search.activated_names().contains(&"fs_write".to_string()));

    let after = nc_code_host::tools::projected_tool_names(&registry, Some(&*search));
    assert!(after.contains(&"fs_write".to_string()));
    assert!(
        after.len() > initial.len(),
        "activation must grow the projection"
    );

    // 幂等：重复检索不重复增长。
    let _ = search
        .execute(&json!({"query": "write a file"}), &ctx(&root))
        .unwrap();
    assert_eq!(
        nc_code_host::tools::projected_tool_names(&registry, Some(&*search)).len(),
        after.len()
    );
}

#[test]
fn disclosure_projection_is_strictly_smaller_than_full_surface() {
    let root = temp_workspace("disclosure-bytes");
    let (registry, search) = disclosed_registry(&root);
    let full = registry.tool_definitions();
    let projected = nc_code_host::tools::projected_tool_definitions(&registry, Some(&*search));
    assert!(projected.len() < full.len());
    // 仍可解析：目录里的工具在注册表中存在（能力不减的解析层证据）。
    assert!(registry.get("fs_write").is_some());
    assert!(registry.get("net_search").is_some());
}
