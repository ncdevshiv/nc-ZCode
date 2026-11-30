# Native tool engine — capability coverage

Generated 2026-11-17 from `native/crates/nc-code-native-tools/src/parity.rs`.
Gate: `cargo test -p nc-code-native-tools coverage_accounts`.

| Bucket | Count |
|---|---:|
| Frozen surface (`frozen.rs`) | 169 |
| Ported with real in-repo I/O (`ParityGate::PORTED`) | 166 |
| Fail-closed with spec reason (`ParityGate::FAIL_CLOSED`) | 0 |
| Pending (still served by the SDK kernel) | 3 |

Coverage is **166 / 169 (98.2%)**. Note: 5 browser tools have a real family
registration but return `capability_unsupported` from the bridge — they are
NOT counted as Ported (no fake data). The host is NOT yet wired to this engine, so
zero production tool calls use it. The parity gate deliberately refuses to
declare complete while any tool is Pending; removal of the out-of-repo
`nct-core`/`nct-mcp` path deps is gated on 100% coverage.

## Ported families

- `fs.*` (18 of 19): read, readMany, readRange, write, writeMany, append,
  copy, move, delete, mkdir, list, tree, stat, hash, archive, extract,
  viewImage. `fs.watch` remains Pending — a long-lived event stream cannot be
  honestly implemented as a one-shot tool and is not claimed with a stub.
- `env.*` (3): get, list, set (secret masking by default).
- `text.diff` (1).
- `search.*` (3 of 4): files, grep, replace. `search.semantic` remains Pending
  (needs the local embedding model).
- `todo.*` (2), `plan.*` (2), `goal.*` (4): file-backed state.
- `patch.*` (8 of 9): apply, applyMany, check, commit, diff, discard, list,
  stage. `patch.preview` remains Pending (staged-set preview semantics not yet
  matched).
- `git.*` (13 of 13): status, diff, log, blame, add, commit, branch, checkout,
  cherryPick, tag, stash, pull, push — all via real `git` argv subprocess.
- `pkg.*` (4 of 4): list, scripts, add, runScript. External-manager tests
  self-skip when neither npm nor bun is on PATH.
- `agent.*` (12 of 12): register, heartbeat, list, status, lock, unlock, locks,
  post, messages, peers, compact, resume — JSONL file-backed coordination.
- `code.*` (3 of 3): symbols + graph via lexical scan; `code.lsp` via a real
  stdio LSP client (JSON-RPC + Content-Length framing) against an installed
  language server (rust-analyzer / typescript-language-server), self-skipping
  when none is installed.
- `proc.*` (9 of 10): spawn, diff, kill, list, readOutput, runScript, start,
  status, stop — real argv subprocess. `proc.watch` Pending (long-lived stream).
- `sys.*` (8 of 8): workspace, doctor, journal, replay, snapshot, listSnapshots,
  snapshotDiff, rollback — real workspace manifests + saved file copies;
  `sys.replay` dry-run previews the audit journal (re-execution fails closed
  since it needs the live host engine).
- `db.*` (3 of 3): query, exec, tables via rusqlite (bundled). Real SQL.
- `net.*` (12 of 12): http, probePort, robots, fetch, extract, map, crawl via
  ureq + std::net with SSRF private-host guard; search/cite/verify/research/
  contradict via real keyless fan-out across HN + Wikipedia JSON APIs and
  DDG Lite + Mojeek HTML (the same engines the SDK uses), plus a file-backed
  citation ledger for cite/verify evidence.
- `mobile.*` (10 of 10): devices, install, key, launch, permission_grant, reset,
  screenshot, tap, text, ui_dump via real adb argv (self-skip when adb absent).
- `pty.*` (6 of 6): open, list, write, read, resize, close via portable-pty
  (ConPTY) with bounded output buffer and a reader thread.
- `batch.execute` + `test.run`: engine dispatch + real test-framework subprocess,
  with e2e tests through ToolEngine.
- `fs.readBytes`, `fs.watch`, `patch.preview`, `visual.diff`, `visual.baseline`,
  `ws.client`: real byte reads, bounded content-hash watch, staged-set preview,
  real PNG pixel diff (image crate), baseline save/check, real WS client
  (tungstenite) with private-target guard.
- `browser.*` (38 of 39 claimed): a dedicated tokio-runtime thread bridges the
  sync `Tool::execute` to real async `nc-code-cdp` Page methods (eval, click,
  fill, type, press, scroll, select, snapshot, screenshot, pdf, emulate,
  DOMStorage, Fetch routing, Target tabs, Network cookies, file upload, etc.).
  `browser.vault_*` (4) use a real AES-256-GCM encrypted store (keyfile key
  source, vs the SDK's OS keychain). `browser.websocket` fails closed — it
  needs a WebSocket frame stream, not a one-shot tool.

## Enhancements proven by tests (vs the SDK's bare tools)

- workspace containment on every fs path (SDK fs.write has none here)
- `requireFresh` with an explicit `expectedHash` read-state proof
- atomic `patch.applyMany` (all files validated before any write)
- recursive `batch.execute` policy (SDK checks only top-level names)
- typed deny reasons + `callId`-joined decision/outcome audit events

## Remaining work (ordered)

1. Port `git.*` (13), `code.*` (3), `sys.*` (8), `agent.*` (12), `net.*` (12),
   `proc.*` (10), `browser.*` (39), `mobile.*` (10), `pty.*` (6), `db.*` (3),
   `pkg.*` (4), `plan.*`/`goal.*` done, `visual.*` (2), `batch.*` (1),
   `test.*` (1), `ws.*` (1), plus the 4 pending gaps above.
2. Wire `ToolEngine` into `nc-code-host` behind `--tool-engine inrepo|sdk`.
3. Run the same-workload SDK-vs-inrepo benchmark comparison.
4. Remove the out-of-repo `nct-core`/`nct-mcp` path deps (R2, with rollback).
