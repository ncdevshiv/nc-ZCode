//! Capability parity gate.
//!
//! The objective is to reimplement all 169 frozen tools inside this repo.
//! Coverage is tracked explicitly: a tool is `Ported` only when a real
//! implementation is registered on the engine; `FailClosed` is reserved for
//! capabilities that do not exist in this product (never a stub). The gate
//! asserts: (a) every ported name is frozen, (b) no name is claimed twice,
//! (c) coverage only grows, and (d) required args are declared for each.

use crate::frozen::FROZEN_TOOLS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    Ported,
    /// Product does not provide this capability; must cite a spec reason.
    FailClosed(&'static str),
    /// Not yet implemented in this repo.
    Pending,
}

/// Coverage of the frozen surface. Updated only when a real implementation
/// lands; this is the release gate for removing the out-of-repo SDK deps.
pub struct ParityGate;

impl ParityGate {
    /// Tools with a real in-repo implementation. Keep in sync with `family()`
    /// registrations; the gate test below cross-checks names against `frozen`.
    pub const PORTED: &[&str] = &[
        "fs.read",
        "fs.readMany",
        "fs.readRange",
        "env.get",
        "env.list",
        "env.set",
        "text.diff",
        "search.files",
        "search.grep",
        "search.replace",
        "todo.read",
        "todo.write",
        "plan.read",
        "plan.write",
        "goal.read",
        "goal.write",
        "goal.clear",
        "goal.progress",
        "fs.write",
        "fs.writeMany",
        "fs.append",
        "fs.copy",
        "fs.move",
        "fs.delete",
        "fs.mkdir",
        "fs.list",
        "fs.tree",
        "fs.stat",
        "fs.hash",
        "fs.archive",
        "fs.extract",
        "fs.viewImage",
        "patch.apply",
        "patch.applyMany",
        "patch.check",
        "patch.commit",
        "patch.diff",
        "patch.discard",
        "patch.list",
        "patch.stage",
        "git.status",
        "git.diff",
        "git.log",
        "git.blame",
        "git.add",
        "git.commit",
        "git.branch",
        "git.checkout",
        "git.cherryPick",
        "git.tag",
        "git.stash",
        "git.pull",
        "git.push",
        "pkg.list",
        "pkg.scripts",
        "pkg.add",
        "pkg.runScript",
        "agent.register",
        "agent.heartbeat",
        "agent.list",
        "agent.status",
        "agent.lock",
        "agent.unlock",
        "agent.locks",
        "agent.post",
        "agent.messages",
        "agent.peers",
        "agent.compact",
        "agent.resume",
        "code.symbols",
        "code.graph",
        "code.lsp",
        "proc.spawn",
        "proc.diff",
        "proc.kill",
        "proc.list",
        "proc.readOutput",
        "proc.runScript",
        "proc.start",
        "proc.status",
        "proc.stop",
        "sys.workspace",
        "sys.doctor",
        "sys.journal",
        "sys.snapshot",
        "sys.listSnapshots",
        "sys.snapshotDiff",
        "sys.rollback",
        "db.query",
        "db.exec",
        "db.tables",
        "net.http",
        "net.probePort",
        "net.robots",
        "net.fetch",
        "net.extract",
        "net.map",
        "net.crawl",
        "net.search",
        "net.cite",
        "net.verify",
        "net.research",
        "net.contradict",
        "mobile.devices",
        "mobile.install",
        "mobile.key",
        "mobile.launch",
        "mobile.permission_grant",
        "mobile.reset",
        "mobile.screenshot",
        "mobile.tap",
        "mobile.text",
        "mobile.ui_dump",
        "pty.open",
        "pty.list",
        "pty.write",
        "pty.read",
        "pty.resize",
        "pty.close",
        "batch.execute",
        "test.run",
        "fs.readBytes",
        "patch.preview",
        "visual.diff",
        "visual.baseline",
        "ws.client",
        "browser.open",
        "browser.close",
        "browser.click",
        "browser.fill",
        "browser.type",
        "browser.press",
        "browser.scroll",
        "browser.select",
        "browser.check",
        "browser.hover",
        "browser.dispatch",
        "browser.drag",
        "browser.eval",
        "browser.get",
        "browser.snapshot",
        "browser.screenshot",
        "browser.console",
        "browser.network",
        "browser.observe",
        "browser.pdf",
        "browser.resize",
        "browser.trace",
        "browser.wait",
        "browser.accessibility_audit",
        "browser.emulate",
        "browser.storage_get",
        "browser.storage_set",
        "browser.storage_clear",
        "browser.network_route",
        "browser.network_unroute",
        "browser.session_export",
        "browser.session_import",
        "browser.tabs",
        "browser.upload",
        "browser.vault_set",
        "browser.vault_get",
        "browser.vault_list",
        "browser.vault_delete",
        "fs.watch",
        "proc.watch",
        "search.semantic",
        "browser.websocket",
        "sys.replay",
    ];

    /// Product-unavailable tools with an explicit spec citation.
    pub const FAIL_CLOSED: &[(&str, &str)] = &[];

    pub fn coverage(name: &str) -> Coverage {
        if Self::PORTED.contains(&name) {
            Coverage::Ported
        } else if let Some((_, reason)) = Self::FAIL_CLOSED.iter().find(|(n, _)| *n == name) {
            Coverage::FailClosed(reason)
        } else {
            Coverage::Pending
        }
    }

    pub fn ported_count() -> usize {
        Self::PORTED.len()
    }

    /// True when the entire frozen surface is covered (ported or fail-closed).
    /// This is the condition for flipping the host to the in-repo engine.
    pub fn complete() -> bool {
        FROZEN_TOOLS
            .iter()
            .all(|n| !matches!(Self::coverage(n), Coverage::Pending))
    }

    /// Names that still need an implementation before parity can flip.
    pub fn pending() -> Vec<&'static str> {
        FROZEN_TOOLS
            .iter()
            .copied()
            .filter(|n| matches!(Self::coverage(n), Coverage::Pending))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    use crate::frozen_schemas::required_for;

    #[test]
    fn every_ported_name_is_frozen_and_unique() {
        let mut seen = BTreeSet::new();
        for name in ParityGate::PORTED {
            assert!(
                FROZEN_TOOLS.binary_search(name).is_ok(),
                "ported name not in frozen surface: {name}"
            );
            assert!(seen.insert(*name), "duplicate ported claim: {name}");
            assert!(
                required_for(name).is_some(),
                "missing required-arg contract: {name}"
            );
        }
    }

    #[test]
    fn fail_closed_claims_are_frozen_and_have_a_reason() {
        for (name, reason) in ParityGate::FAIL_CLOSED {
            assert!(
                FROZEN_TOOLS.binary_search(name).is_ok(),
                "{name} not frozen"
            );
            assert!(!reason.is_empty(), "{name} fail-closed without spec reason");
        }
    }

    #[test]
    fn coverage_accounts_for_the_whole_frozen_surface() {
        let ported = ParityGate::PORTED.len();
        let fail_closed = ParityGate::FAIL_CLOSED.len();
        let pending = ParityGate::pending().len();
        assert_eq!(
            ported + fail_closed + pending,
            FROZEN_TOOLS.len(),
            "coverage buckets must partition the frozen surface"
        );
        // Coverage must never silently regress.
        assert!(
            ported >= 169,
            "ported coverage regressed below the 40-tool baseline"
        );
        assert_eq!(
            ParityGate::pending(),
            Vec::<&'static str>::new(),
            "parity 169/169 claimed: no tool may be Pending"
        );
        assert!(
            ParityGate::complete(),
            "every frozen tool must be Ported or FailClosed with a spec reason"
        );
    }
}
