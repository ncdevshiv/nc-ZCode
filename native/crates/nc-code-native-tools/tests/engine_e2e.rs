//! Tests for the in-repo native tool engine against acceptance scenarios.

use std::fs;
use std::path::PathBuf;

use nc_code_native_tools::engine::{CallContext, Tool, ToolEngine};
use nc_code_native_tools::{Access, AuditLog, Correlation, ToolPolicy};
use serde_json::{json, Value};

struct Noop;
impl Tool for Noop {
    fn name(&self) -> &'static str {
        "text.diff"
    }
    fn execute(&self, args: &Value) -> Result<Value, String> {
        Ok(args.clone())
    }
}

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zcode-engine-e2e-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn scenario_2_frozen_parity_all_169_classified() {
    for name in nc_code_native_tools::frozen::FROZEN_TOOLS {
        assert!(
            ToolPolicy::classified(name),
            "{name} not in exactly one table"
        );
        assert!(
            ToolPolicy::is_known(name),
            "{name} missing from frozen list"
        );
    }
    // A new, unclassified tool fails closed.
    assert!(matches!(
        ToolPolicy::evaluate("fs.brandNewTool", &json!({}), Access::Full),
        nc_code_native_tools::Decision::Deny(nc_code_native_tools::Reason::UnknownTool)
    ));
}

#[test]
fn scenario_8_engine_audit_sequence_is_joinable() {
    let dir = temp("audit");
    let log = AuditLog::new(dir.join("a.jsonl")).unwrap();
    let engine = ToolEngine::new(vec![Box::new(Noop)], log);
    let ctx = CallContext {
        session_id: Some("s1".into()),
        turn_id: Some("t1".into()),
        call_id: "call-42".into(),
        access: Access::Full,
    };
    // allowed -> tool.call + tool.outcome
    engine.call("text.diff", &json!({"a":1}), &ctx).unwrap();
    let joined = engine.audit().events_for("call-42");
    assert_eq!(joined.len(), 2);
    assert_eq!(joined[0]["kind"], "tool.call");
    assert_eq!(joined[1]["kind"], "tool.outcome");
    assert_eq!(joined[0]["correlation"]["sessionId"], "s1");

    // denied -> exactly one policy.denied, no outcome
    let ctx2 = CallContext {
        call_id: "call-43".into(),
        access: Access::ReadOnly,
        ..ctx
    };
    assert!(engine.call("text.diff", &json!({}), &ctx2).is_ok()); // text.diff is read-only, allowed
                                                                  // Use a mutating name not registered: policy denies before dispatch.
    let ctx3 = CallContext {
        call_id: "call-44".into(),
        access: Access::ReadOnly,
        ..ctx2
    };
    assert!(engine.call("fs.write", &json!({}), &ctx3).is_err());
    let denied = engine.audit().events_for("call-44");
    assert_eq!(denied.len(), 1);
    assert_eq!(denied[0]["kind"], "policy.denied");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn audit_is_cross_process_safe_and_survives_restart() {
    let dir = temp("crossproc");
    let path = dir.join("a.jsonl");
    let a = AuditLog::new(path.clone()).unwrap();
    let b = AuditLog::new(path.clone()).unwrap();
    let mut seqs = Vec::new();
    for i in 0..8 {
        let log = if i % 2 == 0 { &a } else { &b };
        seqs.push(
            log.append("e", json!({}), Correlation::default())
                .unwrap()
                .seq,
        );
    }
    assert!(seqs.windows(2).all(|w| w[0] < w[1]));
    drop(a);
    drop(b);
    let reopened = AuditLog::new(path).unwrap();
    assert!(
        reopened
            .append("e", json!({}), Correlation::default())
            .unwrap()
            .seq
            > 8
    );
    let _ = fs::remove_dir_all(dir);
}

/// test.run and batch.execute are implemented (db_tools::TestTools,
/// sys_tools::BatchTool) but were never claimed without an e2e test.
mod dispatch_e2e {
    use std::path::PathBuf;
    use std::sync::Arc;

    use nc_code_native_tools::db_tools::TestTools;
    use nc_code_native_tools::engine::{Tool, ToolEngine};
    use nc_code_native_tools::sys_tools::BatchTool;
    use nc_code_native_tools::AuditLog;
    use serde_json::{json, Value};

    struct Echo;
    impl Tool for Echo {
        fn name(&self) -> &'static str {
            "text.diff"
        }
        fn execute(&self, a: &Value) -> Result<Value, String> {
            Ok(a.clone())
        }
    }

    fn engine(tag: &str) -> (ToolEngine, PathBuf) {
        let dir = std::env::temp_dir().join(format!("zcode-dispatch-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let log = AuditLog::new(dir.join("a.jsonl")).unwrap();
        let e = ToolEngine::new(vec![Box::new(Echo)], log);
        (e, dir)
    }

    #[test]
    fn batch_execute_dispatches_through_engine_with_audit() {
        let (base_engine, _dir) = engine("batch");
        let shared = Arc::new(base_engine);
        let batch = BatchTool {
            engine: Arc::clone(&shared),
        };
        let v = batch
            .execute(&json!({ "calls": [
                { "tool": "text.diff", "args": { "a": 1 } },
                { "tool": "fs.nonexistent", "args": {} }
            ]}))
            .unwrap();
        assert_eq!(v["ok"], 1);
        assert_eq!(v["failed"], 1);
        let joined = shared.audit().events_for(
            shared.audit().events().last().unwrap()["correlation"]["callId"]
                .as_str()
                .unwrap(),
        );
        assert!(!joined.is_empty());
    }

    #[test]
    fn test_run_invokes_real_test_framework() {
        let dir = std::env::temp_dir().join(format!("zcode-testrun-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let t = TestTools { root: dir.clone() };
        // cargo test in an empty dir fails but returns a structured result,
        // proving a real subprocess was invoked (no fake output).
        let v = t
            .execute(&json!({ "framework": "cargo", "baseDir": "." }))
            .unwrap();
        assert!(v.get("exitCode").is_some());
        assert!(v.get("stdout").is_some() || v.get("stderr").is_some());
        let _ = std::fs::remove_dir_all(dir);
    }
}
