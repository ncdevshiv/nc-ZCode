//! In-repo enhanced native tool engine: policy, audit, execution.
//!
//! Spec: `specs/native-tool-engine.md`. This crate has no out-of-repository
//! path dependencies; it is the foundation for replacing the SDK kernel.

pub mod agent;
pub mod audit;
pub mod basic;
pub mod browser_tools;
pub mod code_tools;
pub mod db_tools;
pub mod engine;
pub mod frozen;
pub mod frozen_schemas;
pub mod fs;
pub mod fs_mut;
pub mod git;
pub mod lsp_client;
pub mod misc_tools;
pub mod mobile_tools;
pub mod net_tools;
pub mod parity;
pub mod patch;
pub mod pkg;
pub mod policy;
pub mod proc_tools;
pub mod pty_tools;
pub mod sys_tools;
#[rustfmt::skip]
mod policy_tables;

pub use audit::{AuditError, AuditEvent, AuditLog, Correlation};
pub use engine::{CallContext, EngineError, Tool, ToolEngine};
pub use policy::{Access, Class, Decision, Reason, ToolPolicy};

/// Compose the full 169-tool engine over a workspace root + audit log.
///
/// Single assembly point: the host adapter, benchmarks and integration tests
/// all build the same registry through this function, so a family can never
/// be registered in one surface and missing from another. The returned engine
/// is shared (`Arc`) and interior-mutable so `batch.execute` — registered
/// last, holding a clone of that same `Arc` — can dispatch nested batch calls
/// back into the full registry instead of failing with `unknown tool`.
pub fn compose(root: std::path::PathBuf, audit: AuditLog) -> std::sync::Arc<ToolEngine> {
    let state_dir = root.join(".nc-tools-state");
    let mut tools: Vec<Box<dyn Tool>> = Vec::new();
    tools.extend(fs::family(root.clone()));
    tools.extend(fs_mut::family(root.clone()));
    tools.extend(basic::family(root.clone(), state_dir.clone()));
    tools.extend(patch::family(root.clone(), state_dir.clone()));
    tools.extend(git::family(root.clone()));
    tools.extend(pkg::family(root.clone()));
    tools.extend(agent::family(root.join(".nc-tools")));
    tools.extend(code_tools::family(root.clone()));
    tools.extend(proc_tools::family(root.clone()));
    tools.extend(sys_tools::family(root.clone(), state_dir.clone()));
    tools.extend(db_tools::db_family(root.clone()));
    tools.extend(net_tools::family(state_dir.join("citation-ledger.jsonl")));
    tools.extend(mobile_tools::family());
    tools.extend(pty_tools::family(root.clone()));
    // misc_tools owns fs.readBytes / fs.watch / browser.vault_* / visual.* /
    // ws.client; it must register AFTER fs_mut and browser_tools so its real
    // implementations win the name collision instead of their fail-closed
    // placeholders.
    tools.extend(misc_tools::family(root.clone()));
    tools.extend(browser_tools::family());
    tools.push(Box::new(db_tools::TestTools { root: root.clone() }));
    let engine = std::sync::Arc::new(ToolEngine::new(tools, audit));
    engine.insert(Box::new(sys_tools::BatchTool {
        engine: std::sync::Arc::clone(&engine),
    }));
    engine
}

#[cfg(test)]
mod compose_tests {
    use super::*;
    use std::collections::BTreeSet;

    fn composed(tag: &str) -> (std::sync::Arc<ToolEngine>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("zcode-compose-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let audit = AuditLog::new(dir.join(".nc-tools").join("audit.jsonl")).unwrap();
        let engine = compose(dir.clone(), audit);
        (engine, dir)
    }

    /// The 169/169 parity claim is only honest if the COMPOSED registry — the
    /// thing calls actually dispatch through — holds every frozen name exactly
    /// once. This guards against a family dropping a name (e.g. `code.lsp`)
    /// or two families silently shadowing each other on a duplicate.
    #[test]
    fn compose_registers_the_whole_frozen_surface_exactly_once() {
        let (engine, dir) = composed("names");
        let names = engine.tool_names();
        let unique: BTreeSet<&String> = names.iter().collect();
        assert_eq!(
            unique.len(),
            names.len(),
            "duplicate registrations shadow earlier families"
        );
        let frozen: BTreeSet<&str> = frozen::FROZEN_TOOLS.iter().copied().collect();
        let got: BTreeSet<&str> = names.iter().map(String::as_str).collect();
        let missing: Vec<_> = frozen.difference(&got).collect();
        let extra: Vec<_> = got.difference(&frozen).collect();
        assert!(missing.is_empty(), "composed registry missing: {missing:?}");
        assert!(
            extra.is_empty(),
            "composed registry has non-frozen: {extra:?}"
        );
        std::fs::remove_dir_all(dir).ok();
    }

    /// A nested `batch.execute` must dispatch through the shared engine, not
    /// die with `unknown tool` while the outer batch succeeds.
    #[test]
    fn nested_batch_execute_dispatches_through_the_shared_engine() {
        let (engine, dir) = composed("nested");
        let ctx = CallContext {
            session_id: None,
            turn_id: None,
            call_id: "nested-probe".into(),
            access: Access::Full,
        };
        let out = engine
            .call(
                "batch.execute",
                &serde_json::json!({ "calls": [
                    { "tool": "env.list", "args": {} },
                    { "tool": "batch.execute", "args": { "calls": [
                        { "tool": "env.list", "args": {} }
                    ] } }
                ]}),
                &ctx,
            )
            .expect("nested batch must dispatch");
        assert_eq!(out["ok"], 2);
        assert_eq!(out["failed"], 0);
        std::fs::remove_dir_all(dir).ok();
    }
}
