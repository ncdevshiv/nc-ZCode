# Spec: In-repo enhanced native tool engine

Owner: native workspace (agent tools)
Status: proposed — phase 0 (engine core) 2026-11-17
Governing: `specs/rust-native-crates.md` (crate map, nc-tools integration policy,
first-party absorption), `docs/engineering/resource-budget.md` (out-of-repo deps).

## 0. Goal and definition of done

Bring the **execution engine, policy engine, and audit engine** of the 169-tool
nc-tools SDK into this repository, then make the ZCode-native tools a strict
superset of both the current first-party tools and the SDK — measurably better,
with tests and benchmarks as the release gate.

Done means all of the following:

1. `native/crates/nc-code-native-tools` exists in this workspace, builds with
   `cargo check`, and has **zero** path dependencies outside the repository.
2. Policy: every frozen tool name is classified exactly once; unknown tools
   fail closed; `batch.execute` is inspected **recursively** with cycle and
   expansion-cap checks (the upstream SDK only inspects top-level names).
3. Audit: append-only, cross-process safe, sequence-continuous across restart
   and rotation, torn-tail repaired; every tool call writes a **decision** event
   and an **outcome** event carrying session/turn correlation.
4. Engine: one `ToolEngine` owns registry + policy + audit; each call flows
   through `decide -> execute -> audit`. No second write path to the journal.
5. Tests: unit + integration cover every acceptance scenario in §6; parity
   fixture pins the frozen 169 names.
6. Benchmarks: `cargo bench -p nc-code-native-tools` produces numbers for
   policy evaluation, journal append, and tail read; results recorded in
   `docs/engineering/native-tool-engine-bench.md` with the comparison protocol
   against the SDK and the current host tools.
7. The external `nct-core`/`nct-mcp` path dependency is removed only after a
   **capability parity gate** proves the in-repo engine covers the frozen
   surface (R2 deletion: better alternative, with rollback via the old commit).

This spec does **not** port 169 tool implementations in one change. It defines
the engine they plug into; each family is ported behind the parity gate.

## 1. Evidence — what exists today

| Capability | Current owner | Limitation being fixed |
| --- | --- | --- |
| 169 typed tools | `nct-core`/`nct-mcp` at `G:/nc-sdk/nc-tools` (out of repo) | build not reproducible; `nc-code-host/Cargo.toml:61-62` |
| Policy | `nct-core/src/policy.rs` | binary `mutating(name)`; `batch_mutates` checks only top-level `calls[].tool`, no recursion/cycle/cap |
| Audit | `nct-core/src/journal.rs` | no call-level correlation between a decision and its outcome |
| First-party policy | `nc_tools.rs:143` derives `read_only` from SDK policy | inherits the same limitations |
| Rewind ledger | `nc-code-host/src/file_ledger.rs` | separate from tool-call audit; no join key |
| Absorption | `specs/rust-native-crates.md:551-644` | 6 kernel tools hidden from Curated; engine still external |

Frozen surface: `G:/nc-sdk/nc-tools/conformance/golden/tools.json` — 169 tools
(browser 39, fs 19, git 13, agent 12, net 12, mobile 10, proc 10, patch 9,
sys 8, pty 6, goal 4, pkg 4, search 4, code 3, db 3, env 3, plan 2, todo 2,
visual 2, batch 1, test 1, text 1, ws 1). Pinned into this repo as names only.

## 2. Architecture

```
native/crates/nc-code-native-tools/
  src/lib.rs         crate root, public re-exports
  src/policy.rs      Access, Class, Decision, Reason, ToolPolicy
  src/audit.rs       AuditLog: append/tail/rotate/restore, correlation
  src/engine.rs      Tool trait, ToolContext, ToolEngine::call
  src/frozen.rs      169 frozen tool names (parity fixture)
  tests/engine_e2e.rs
  benches/engine.rs  criterion: policy, append, tail
```

Dependency direction: this crate depends only on `serde`, `serde_json`,
`chrono`, `thiserror`. `nc-code-host` depends on it. It must **not** depend on
`nct-core`, `nct-mcp`, `nc-code-host`, or any service crate. No cycle.

## 3. Contracts

### 3.1 Policy

```rust
enum Class { Read, Coordinate, Mutate }
enum Access { Full, ReadOnly }
enum Reason { UnknownTool, MutatingInReadOnly, NestedMutating, Cycle, CapExceeded, Malformed }
enum Decision { Allow, Deny(Reason), Ask(Reason) }
```

- `ToolPolicy::classify(name) -> Class`: explicit list per direction;
  unknown => `Mutate` (fail closed). `classified(name)` is the XOR gate used by
  the golden test.
- `ToolPolicy::evaluate(name, args, access) -> Decision`:
  - `Full` + non-mutating => `Allow`; `Full` + mutating => `Allow` (host still
    applies its own Ask/Deny gate via `needs_approval`).
  - `ReadOnly` + `Read`/`Coordinate` => `Allow`.
  - `ReadOnly` + `Mutate` => `Deny(MutatingInReadOnly)`.
  - `batch.execute` => recursively evaluate each `calls[].tool` with its args
    at increasing depth; any `Deny` => `Deny(NestedMutating)`; `dependsOn`
    index out of range or cycle => `Deny(Cycle)`; total expanded calls > 125
    (25 top-level x 5 nesting levels) => `Deny(CapExceeded)`; malformed JSON
    shape => `Deny(Malformed)`.
- `Access::parse` rejects unknown values; `as_str` round-trips.

### 3.2 Audit

`AuditLog::append(kind, fields, correlation)` writes one JSON line:
`{ts, seq, kind, correlation:{sessionId?,turnId?,callId?}, fields}`.

Invariants: seq strictly increasing and unique across processes; torn final
line truncated before append; rotation at `max_bytes` keeps `keep` segments
with continuous seq; `tail(n)` reads a bounded window and drops a partial
first line; `events_for(call_id)` joins decision + outcome.

### 3.3 Engine

`ToolEngine::call(name, args, ctx) -> Result<Value, ToolError>`:
1. `policy.evaluate(...)`; non-Allow => audit `policy.denied` + return typed error.
2. `audit.append("tool.call", {name,args}, correlation)`.
3. registry dispatch via one `Tool::execute` implementation.
4. `audit.append("tool.outcome", {ok,value|error}, correlation)`.
5. return value. No early return bypasses step 4.

## 4. Failure model

- Policy DB unavailable: no such state (compiled tables); unknown tool => deny.
- Journal write fails: `ToolEngine::call` returns `Err(JournalUnavailable)` and
  the tool does **not** execute (fail closed, matching host startup policy).
- Malformed batch: `Deny(Malformed)`, no sub-call executed.
- Panic inside a tool: caught at the registry boundary in a later phase; phase
  0 documents it as OPEN, not silently swallowed.

## 5. Migration and rollback

- Phase 0 adds the crate; no host wiring, so rollback is reverting the commit.
- Phase N flips `nc-code-host` from `nct-core::Kernel` to `ToolEngine` behind
  `--tool-engine inrepo|sdk` (default `sdk` until parity gate is green).
- Removal of the out-of-repo deps is the final step; recorded in the append-only
  log with path, reason (R2), evidence, replacement, rollback commit.

## 6. Acceptance scenarios (machine-gated, no mocks)

1. `cargo test -p nc-code-native-tools` — all unit tests green.
2. Frozen parity: all 169 names classify exactly once; adding a 170th without
   classification fails the golden test.
3. `evaluate("fs.write", {}, ReadOnly)` => `Deny(MutatingInReadOnly)`.
4. Nested batch containing `fs.write` two levels deep => `Deny(NestedMutating)`;
   upstream `batch_mutates` would miss it — this is the measurable enhancement.
5. `dependsOn:[99]` and a 2-cycle => `Deny(Cycle)`.
6. Two `AuditLog` instances on the same file append 8 events with strictly
   increasing unique seq; restart continues numbering; torn tail repaired.
7. `tail(10)` on a >256 KiB file with a 300k-char multi-byte event returns the
   last 10 events (no empty result, no torn UTF-8).
8. `ToolEngine::call` on a denied tool writes exactly one `policy.denied`
   event and zero `tool.outcome` events; on an allowed tool writes both.
9. `cargo clippy -p nc-code-native-tools --all-targets -- -D warnings` and
   `cargo fmt --manifest-path native/Cargo.toml --all -- --check` clean.
10. `cargo bench -p nc-code-native-tools` completes; numbers recorded.

## 7. Why this is "better" (to be proven, not asserted)

| Dimension | SDK | In-repo engine | Evidence |
| --- | --- | --- | --- |
| Batch safety | top-level only | recursive + cycle + cap | scenario 4/5 |
| Decision detail | bool | typed Reason + Ask | scenario 3 |
| Call audit | separate journal | decision+outcome joined by callId | scenario 8 |
| Reproducible build | path outside repo | zero external path dep | §0.1 |
| Performance | measured by SDK bench | measured by criterion, same workload | §0.6 |

No "faster/better" claim is accepted without the benchmark artifact.

## 8. Open items

- Porting the 169 implementations is a sequence of follow-up specs; this one
  gates only the engine core.
- `timeout_ms` enforcement (currently declarative in `nc_tools.rs:104-105`)
  belongs in the engine once tools are ported.
- Integration into `nc-code-host` is phase N, not phase 0.
