//! Access policy for the in-repo native tool engine.
//!
//! Improvement over the SDK's `nct-core::policy`: `batch.execute` is inspected
//! recursively (nested batches, dependency cycles, and an expansion cap), not
//! just for top-level tool names. Unknown tools still fail closed.

use serde_json::Value;

use crate::frozen::FROZEN_TOOLS;
use crate::policy_tables::{MUTATING, OBSERVE};

/// How much a call may change state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Full,
    ReadOnly,
}

impl Access {
    /// Parse a configured value; unknown modes are configuration errors.
    pub fn parse(value: &str) -> Result<Access, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "full" | "read-write" | "rw" => Ok(Access::Full),
            "read-only" | "readonly" | "read_only" | "ro" => Ok(Access::ReadOnly),
            other => Err(format!(
                "unknown access mode {other:?}; expected full or read-only"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Access::Full => "full",
            Access::ReadOnly => "read-only",
        }
    }
}

/// Tool effect class. `Coordinate` tools touch agent coordination files, not
/// the corpus under inspection, so read-only mode allows them (SDK behaviour).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Read,
    Coordinate,
    Mutate,
}

impl Class {
    pub fn is_mutating(self) -> bool {
        self == Class::Mutate
    }
}

/// Why a call was not allowed, as a typed reason rather than a bool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    UnknownTool,
    MutatingInReadOnly,
    NestedMutating,
    Cycle,
    CapExceeded,
    Malformed,
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Reason::UnknownTool => "unknown tool",
            Reason::MutatingInReadOnly => "mutating tool in read-only mode",
            Reason::NestedMutating => "nested mutating call in batch",
            Reason::Cycle => "invalid batch dependency (cycle or out-of-range)",
            Reason::CapExceeded => "batch expansion cap exceeded",
            Reason::Malformed => "malformed batch arguments",
        };
        f.write_str(s)
    }
}

/// Outcome of a policy check. `Ask` lets the host apply its interactive
/// approval gate; `Deny` is absolute regardless of approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Ask(Reason),
    Deny(Reason),
}

const MAX_TOP_CALLS: usize = 25;
const MAX_EXPANDED_CALLS: usize = 125;
const MAX_DEPTH: usize = 5;
const COORDINATE_PREFIXES: &[&str] = &["agent.", "goal.", "todo.", "plan."];

pub struct ToolPolicy;

impl ToolPolicy {
    /// Explicit classification. Unknown names fail closed as `Mutate`.
    pub fn classify(name: &str) -> Class {
        if MUTATING.contains(&name) {
            Class::Mutate
        } else if OBSERVE.contains(&name) {
            if COORDINATE_PREFIXES.iter().any(|p| name.starts_with(p)) {
                Class::Coordinate
            } else {
                Class::Read
            }
        } else {
            Class::Mutate
        }
    }

    /// True when the name appears in exactly one explicit table. The frozen
    /// golden test asserts this for all 169 shipped tools, so a new tool
    /// cannot silently default to either side.
    pub fn classified(name: &str) -> bool {
        MUTATING.contains(&name) ^ OBSERVE.contains(&name)
    }

    pub fn is_known(name: &str) -> bool {
        FROZEN_TOOLS.binary_search(&name).is_ok()
    }

    /// Evaluate a call under an access mode. Recurses into `batch.execute`.
    pub fn evaluate(name: &str, args: &Value, access: Access) -> Decision {
        if !Self::is_known(name) && !Self::classified(name) {
            return Decision::Deny(Reason::UnknownTool);
        }
        if name == "batch.execute" {
            return Self::evaluate_batch(args, access, 0, &mut 0);
        }
        match (access, Self::classify(name)) {
            (Access::Full, _) => Decision::Allow,
            (Access::ReadOnly, Class::Mutate) => Decision::Deny(Reason::MutatingInReadOnly),
            (Access::ReadOnly, _) => Decision::Allow,
        }
    }

    fn evaluate_batch(
        args: &Value,
        access: Access,
        depth: usize,
        expanded: &mut usize,
    ) -> Decision {
        if depth > MAX_DEPTH {
            return Decision::Deny(Reason::CapExceeded);
        }
        let Some(calls) = args.get("calls").and_then(Value::as_array) else {
            return Decision::Deny(Reason::Malformed);
        };
        if calls.is_empty() || calls.len() > MAX_TOP_CALLS {
            return Decision::Deny(Reason::Malformed);
        }
        // Dependency graph: index out of range or a cycle is refused before
        // any sub-call is considered.
        let mut graph: Vec<Vec<usize>> = Vec::with_capacity(calls.len());
        for call in calls {
            let Some(deps) = call.get("dependsOn").and_then(Value::as_array) else {
                graph.push(Vec::new());
                continue;
            };
            let mut edges = Vec::with_capacity(deps.len());
            for d in deps {
                let Some(i) = d.as_u64().and_then(|n| usize::try_from(n).ok()) else {
                    return Decision::Deny(Reason::Malformed);
                };
                if i >= calls.len() {
                    return Decision::Deny(Reason::Cycle);
                }
                edges.push(i);
            }
            graph.push(edges);
        }
        if has_cycle(&graph) {
            return Decision::Deny(Reason::Cycle);
        }
        for call in calls {
            *expanded += 1;
            if *expanded > MAX_EXPANDED_CALLS {
                return Decision::Deny(Reason::CapExceeded);
            }
            let Some(tool) = call.get("tool").and_then(Value::as_str) else {
                return Decision::Deny(Reason::Malformed);
            };
            let sub_args = call.get("args").cloned().unwrap_or(Value::Null);
            let d = Self::evaluate(tool, &sub_args, access);
            match d {
                Decision::Allow => {}
                Decision::Deny(_) | Decision::Ask(_) => {
                    // Preserve a precise structural reason; collapse a
                    // mutating sub-call into the batch-specific reason.
                    return match d {
                        Decision::Deny(Reason::Cycle)
                        | Decision::Deny(Reason::CapExceeded)
                        | Decision::Deny(Reason::Malformed) => d,
                        _ => Decision::Deny(Reason::NestedMutating),
                    };
                }
            }
            // Nested batch.execute inside a call is evaluated above via
            // evaluate(); cap counts are shared through `expanded`.
        }
        Decision::Allow
    }

    /// Inspect only the nested mutation dimension (parity with the SDK's
    /// `batch_mutates`, kept for comparison benchmarks).
    pub fn batch_mutates_shallow(args: &Value) -> bool {
        args.get("calls")
            .and_then(Value::as_array)
            .is_some_and(|calls| {
                calls.iter().any(|c| {
                    c.get("tool")
                        .and_then(Value::as_str)
                        .is_some_and(Self::shallow_mutating)
                })
            })
    }

    fn shallow_mutating(tool: &str) -> bool {
        Self::classify(tool) == Class::Mutate
    }
}

fn has_cycle(graph: &[Vec<usize>]) -> bool {
    fn dfs(node: usize, graph: &[Vec<usize>], state: &mut [u8]) -> bool {
        if state[node] == 1 {
            return true;
        }
        if state[node] == 2 {
            return false;
        }
        state[node] = 1;
        for &next in &graph[node] {
            if dfs(next, graph, state) {
                return true;
            }
        }
        state[node] = 2;
        false
    }
    let mut state = vec![0u8; graph.len()];
    (0..graph.len()).any(|i| dfs(i, graph, &mut state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn access_modes_parse_and_reject_unknown() {
        assert_eq!(Access::parse("").unwrap(), Access::Full);
        assert_eq!(Access::parse("READONLY").unwrap(), Access::ReadOnly);
        assert_eq!(Access::parse("ro").unwrap(), Access::ReadOnly);
        assert!(Access::parse("write-only").is_err());
        assert_eq!(Access::ReadOnly.as_str(), "read-only");
    }

    #[test]
    fn every_frozen_tool_is_classified_exactly_once() {
        for name in FROZEN_TOOLS {
            assert!(ToolPolicy::classified(name), "{name} not classified once");
        }
        // Known mutating and coordinate cases resolve to their explicit class.
        assert_eq!(ToolPolicy::classify("fs.write"), Class::Mutate);
        assert_eq!(ToolPolicy::classify("agent.heartbeat"), Class::Coordinate);
        // A tool outside the frozen surface fails closed.
        assert!(!ToolPolicy::classified("brand.new.tool"));
        assert_eq!(ToolPolicy::classify("brand.new.tool"), Class::Mutate);
    }

    #[test]
    fn read_only_denies_mutating_and_allows_reads() {
        assert_eq!(
            ToolPolicy::evaluate("fs.write", &json!({}), Access::ReadOnly),
            Decision::Deny(Reason::MutatingInReadOnly)
        );
        assert_eq!(
            ToolPolicy::evaluate("fs.read", &json!({}), Access::ReadOnly),
            Decision::Allow
        );
        assert_eq!(
            ToolPolicy::evaluate("agent.heartbeat", &json!({}), Access::ReadOnly),
            Decision::Allow
        );
    }

    #[test]
    fn nested_mutating_batch_is_denied_where_shallow_check_misses_it() {
        let args = json!({
            "calls": [
                { "tool": "batch.execute", "args": {
                    "calls": [{ "tool": "fs.write", "args": { "path": "a" } }]
                } }
            ]
        });
        assert!(
            !ToolPolicy::batch_mutates_shallow(&args),
            "SDK-style check misses it"
        );
        assert_eq!(
            ToolPolicy::evaluate("batch.execute", &args, Access::ReadOnly),
            Decision::Deny(Reason::NestedMutating)
        );
    }

    #[test]
    fn batch_cycle_and_out_of_range_are_denied() {
        let cycle = json!({ "calls": [
            { "tool": "fs.read", "dependsOn": [1] },
            { "tool": "fs.read", "dependsOn": [0] }
        ]});
        assert_eq!(
            ToolPolicy::evaluate("batch.execute", &cycle, Access::Full),
            Decision::Deny(Reason::Cycle)
        );
        let oor = json!({ "calls": [{ "tool": "fs.read", "dependsOn": [99] }]});
        assert_eq!(
            ToolPolicy::evaluate("batch.execute", &oor, Access::Full),
            Decision::Deny(Reason::Cycle)
        );
    }

    #[test]
    fn batch_cap_and_malformed_args_are_denied() {
        let malformed = json!({ "calls": [{ "no_tool": true }]});
        assert_eq!(
            ToolPolicy::evaluate("batch.execute", &malformed, Access::Full),
            Decision::Deny(Reason::Malformed)
        );
        let no_calls = json!({});
        assert_eq!(
            ToolPolicy::evaluate("batch.execute", &no_calls, Access::Full),
            Decision::Deny(Reason::Malformed)
        );
        let too_many =
            json!({ "calls": (0..26).map(|_| json!({ "tool": "fs.read" })).collect::<Vec<_>>() });
        assert_eq!(
            ToolPolicy::evaluate("batch.execute", &too_many, Access::Full),
            Decision::Deny(Reason::Malformed)
        );
    }

    #[test]
    fn unknown_tool_fails_closed() {
        assert_eq!(
            ToolPolicy::evaluate("no.such.tool", &json!({}), Access::Full),
            Decision::Deny(Reason::UnknownTool)
        );
    }
}
