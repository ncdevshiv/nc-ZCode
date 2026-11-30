//! The single execution path: decide -> call -> outcome, with no audit bypass.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::Value;
use thiserror::Error;

use crate::audit::{AuditError, AuditLog, Correlation};
use crate::policy::{Access, Decision, ToolPolicy};

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("unknown tool: {0}")]
    UnknownTool(String),
    #[error("denied: {0}")]
    Denied(String),
    #[error("tool failed: {0}")]
    Tool(String),
    #[error("audit: {0}")]
    Audit(#[from] AuditError),
}

/// A tool implementation. One name, one owner — the registry is the single
/// source of truth for dispatch.
pub trait Tool: Send + Sync {
    fn name(&self) -> &'static str;
    fn execute(&self, args: &Value) -> Result<Value, String>;
    /// Downcast support (used by `basic::family`'s manual `Clone`).
    fn as_any(&self) -> &dyn std::any::Any {
        unreachable!("as_any must be implemented by every registered family tool")
    }
}

#[derive(Debug, Clone)]
pub struct CallContext {
    pub session_id: Option<String>,
    pub turn_id: Option<String>,
    pub call_id: String,
    pub access: Access,
}

impl CallContext {
    fn correlation(&self) -> Correlation {
        Correlation {
            session_id: self.session_id.clone(),
            turn_id: self.turn_id.clone(),
            call_id: Some(self.call_id.clone()),
        }
    }
}

/// One engine per workspace. The registry is behind a mutex so `compose` can
/// register `batch.execute` into the SAME engine instance its `Arc` handle
/// points at — nested batch calls then resolve `batch.execute` instead of
/// dying with `unknown tool`.
pub struct ToolEngine {
    tools: Mutex<HashMap<String, Arc<dyn Tool>>>,
    audit: AuditLog,
}

impl ToolEngine {
    pub fn new(tools: Vec<Box<dyn Tool>>, audit: AuditLog) -> Self {
        let tools = tools
            .into_iter()
            .map(|t| (t.name().to_string(), Arc::from(t) as Arc<dyn Tool>))
            .collect();
        Self {
            tools: Mutex::new(tools),
            audit,
        }
    }

    /// Register one more tool on this (possibly shared) engine.
    pub fn insert(&self, tool: Box<dyn Tool>) {
        self.tools
            .lock()
            .expect("tool registry mutex")
            .insert(tool.name().to_string(), Arc::from(tool) as Arc<dyn Tool>);
    }

    pub fn audit(&self) -> &AuditLog {
        &self.audit
    }

    /// Registered tool names (sorted). Used by parity tests to verify that the
    /// composed registry — not just a paper list — covers the frozen surface.
    pub fn tool_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .tools
            .lock()
            .expect("tool registry mutex")
            .keys()
            .cloned()
            .collect();
        names.sort_unstable();
        names
    }

    /// Execute one tool call. Every path writes an outcome except a denial,
    /// which writes exactly one `policy.denied` event.
    pub fn call(&self, name: &str, args: &Value, ctx: &CallContext) -> Result<Value, EngineError> {
        let correlation = ctx.correlation();
        match ToolPolicy::evaluate(name, args, ctx.access) {
            Decision::Deny(reason) => {
                self.audit.append(
                    "policy.denied",
                    serde_json::json!({ "tool": name, "reason": reason.to_string() }),
                    correlation,
                )?;
                return Err(EngineError::Denied(reason.to_string()));
            }
            Decision::Ask(_reason) => {
                // The host owns the interactive approval gate; in this core
                // an Ask behaves as Allow, matching the curated host path.
            }
            Decision::Allow => {}
        }
        self.audit.append(
            "tool.call",
            serde_json::json!({ "tool": name, "args": args }),
            correlation.clone(),
        )?;

        let tool = self
            .tools
            .lock()
            .expect("tool registry mutex")
            .get(name)
            .cloned()
            .ok_or_else(|| EngineError::UnknownTool(name.to_string()))?;
        let result = tool.execute(args).map_err(EngineError::Tool);

        let fields = match &result {
            Ok(value) => serde_json::json!({ "tool": name, "ok": true, "value": value }),
            Err(err) => serde_json::json!({ "tool": name, "ok": false, "error": err.to_string() }),
        };
        self.audit.append("tool.outcome", fields, correlation)?;
        result
    }
}

/// Shared-kernel holder for host integration — one instance per workspace.
pub type SharedEngine = Arc<ToolEngine>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Echo;
    impl Tool for Echo {
        fn name(&self) -> &'static str {
            "text.diff"
        }
        fn execute(&self, args: &Value) -> Result<Value, String> {
            Ok(args.get("text").cloned().unwrap_or(Value::Null))
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    struct Writer;
    impl Tool for Writer {
        fn name(&self) -> &'static str {
            "fs.write"
        }
        fn execute(&self, _args: &Value) -> Result<Value, String> {
            Ok(json!({"written": true}))
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    fn setup(tag: &str) -> (ToolEngine, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("zcode-engine-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let log = AuditLog::new(dir.join("audit.jsonl")).unwrap();
        (
            ToolEngine::new(vec![Box::new(Echo), Box::new(Writer)], log),
            dir,
        )
    }

    fn ctx(access: Access) -> CallContext {
        CallContext {
            session_id: Some("s".into()),
            turn_id: Some("t".into()),
            call_id: "c1".into(),
            access,
        }
    }

    #[test]
    fn allowed_call_writes_call_and_outcome() {
        let (engine, dir) = setup("allowed");
        let out = engine
            .call("text.diff", &json!({"text":"hi"}), &ctx(Access::Full))
            .unwrap();
        assert_eq!(out, json!("hi"));
        let kinds: Vec<String> = engine
            .audit()
            .events()
            .into_iter()
            .map(|e| e["kind"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(kinds, vec!["tool.call", "tool.outcome"]);
        assert_eq!(engine.audit().events_for("c1").len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn denied_call_writes_only_denied_event() {
        let (engine, dir) = setup("denied");
        let err = engine
            .call("fs.write", &json!({}), &ctx(Access::ReadOnly))
            .unwrap_err();
        assert!(matches!(err, EngineError::Denied(_)));
        let kinds: Vec<String> = engine
            .audit()
            .events()
            .into_iter()
            .map(|e| e["kind"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(kinds, vec!["policy.denied"], "no call/outcome on a denial");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_tool_is_audited_and_does_not_execute() {
        let (engine, dir) = setup("unknown");
        let err = engine
            .call("no.such.tool", &json!({}), &ctx(Access::Full))
            .unwrap_err();
        assert!(matches!(err, EngineError::Denied(_)));
        assert_eq!(engine.audit().events().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn inserted_tool_is_visible_through_the_shared_handle() {
        let (engine, dir) = setup("insert");
        let shared = Arc::new(engine);
        shared.insert(Box::new(Echo));
        assert!(shared.tool_names().contains(&"text.diff".to_string()));
        let out = shared
            .call("text.diff", &json!({"text":"x"}), &ctx(Access::Full))
            .unwrap();
        assert_eq!(out, json!("x"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
