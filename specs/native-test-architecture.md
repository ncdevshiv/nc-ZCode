# Spec: Native test tiers, nextest profiles, and timing

Owner: native workspace (architecture)
Status: active — phase 1 (config, tiers, timing), 2026-11-11
Date: 2026-11-11
Governing specs: `specs/rust-native-crates.md` (S1 per-island E2E),
`specs/rust-pure-native-roadmap.md`, `docs/engineering/resource-budget.md`

## 1. Why this exists

The native workspace exposes one command, `cargo test --workspace`, which builds
and runs every test target in the workspace. Measured on 2026-11-11:

- 54 workspace packages, 235 Cargo targets.
- 162 integration-test targets + 53 lib targets + 13 bin targets = **228 test
  binaries**. Cargo also invokes **53 doctest targets**, so a full run emits
  **281 `test result:` lines**.
- 2,546 `#[test]` / `#[tokio::test]` attributes; 7 are `#[ignore]`d.
- The last recorded full-suite runs (268/269 targets) spent **133.7 s, 141.4 s,
  and 280.9 s** executing tests. The slowest target was
  `nc-code-orchestrator/tests/e2e_scenarios.rs` at **147.56 s**; three of its
  tests ran for more than 60 s.
- `native/target/debug/deps` held **1,368 PDBs / 31.3 GB** and **1,274 test
  binaries / 18.0 GB** before the 2026-11-11 cleanup. `native/target` totalled
  **156.0 GB** (142.3 GB debug, including 65.0 GB of incremental sessions, plus
  13.5 GB release); the external nc-tools caches added 30.7 GB. All 186.7 GB were
  removed; see `docs/engineering/resource-budget.md` §1.
- After the phase-2/3 consolidation (2026-11-11): 55 packages, **209 test
  binaries**, 54 doctest targets = **263 result lines**. `nc-code-server` is one
  `main` target; 10 single-test host files are one `consolidated` target. The 38
  host files that share `tests/common/mod.rs` remain separate until that module
  has a shared-crate form.

Consequence: the 40-minute wall clock is dominated by compile/link and PDB
generation, not by test execution. `cargo-nextest` alone parallelises the small
phase; it does not reduce the number of test binaries that must be linked. The
fix is a tier model plus a cheaper test profile plus affected-only selection,
with nextest providing per-test timeouts, filtering, and parallel execution.

Measured after the cleanup, lld test profile and consolidation: the cold full
`cargo test --workspace --no-fail-fast` took **686.9 s (11.4 min)**; the second
run took **281.7 s (4.7 min)**, 263 result lines, 2,540 passed, 0 failed, 7
ignored. The old 40-minute figure is no longer representative.

This spec does **not** replace `cargo test --workspace` as the release command.
It defines the faster tiers that run before it.

## 2. Tier model

| Tier      | Scope                                                               | Command                         | Budget (warm)           | Gate                  |
| --------- | ------------------------------------------------------------------- | ------------------------------- | ----------------------- | --------------------- |
| unit      | lib + bin unit tests only (66 binaries, 1,920 tests measured)       | `bun run native:test:fast`      | test execution ≤ 60 s   | pre-push / PR         |
| component | integration tests that do not spawn external services               | `bun run native:test:component` | ≤ 120 s                 | PR                    |
| e2e       | real `zcode-host` / `zcode-server`, PTY, MCP, session, orchestrator | `bun run native:test:e2e`       | ≤ 6 min                 | merge queue / nightly |
| external  | WSL, Docker, Tauri, ignored live tests                              | `bun run native:test:external`  | separate runner         | nightly / release     |
| doc       | doctests for all 53 lib targets                                     | `bun run native:test:doc`       | ≤ 2 min                 | nightly / release     |
| full      | every test target, including doctests                               | `bun run native:test`           | no budget; release gate | release               |

Budgets are **test execution only** and assume a warm `target/`. A cold build is
not part of the fast tier's budget; measure it with
`bun run native:test:build-timings`.

Measured 2026-11-11 after the profile change, via
`native:test:ci --profile fast`: **1,925 tests in 44.0 s** (1,925 passed, 1
skipped, 3 slow). The slowest tests were three `nc-code-node-repl` output tests
at ~36.7 s each; the 60 s cap leaves ~1.6× headroom. This is the number to watch
when adding unit tests.

The unit tier deliberately uses `--lib --bins`. The integration-test count is
small in test count (622) but large in binary count (162), and it contains the
real-server suites; it does not belong in the per-keystroke loop.

## 3. nextest profiles

Config lives at `native/.config/nextest.toml` because the Cargo workspace root is
`native/`. Install the runner once with `bun run native:test:setup`
(`cargo install cargo-nextest --locked`).

| Profile     | fail-fast | retries | slow-timeout      | Selection                                          |
| ----------- | --------- | ------- | ----------------- | -------------------------------------------------- |
| `default`   | true      | 0       | 120 s × 3 = 360 s | everything                                         |
| `fast`      | true      | 0       | 30 s × 2 = 60 s   | lib/bin unit tests only                            |
| `component` | true      | 0       | 60 s × 2 = 120 s  | integration tests only, excluding E2E/external     |
| `e2e`       | false     | 0       | 120 s × 3 = 360 s | E2E binaries/tests, excludes external              |
| `external`  | false     | 1       | 300 s × 2 = 600 s | all `#[ignore]`d tests (WSL/live/host interaction) |

Timeout rationale: the measured 147.56 s orchestrator target must pass the `e2e`
profile. The fast tier's 60 s limit is above the slowest measured unit tests
(three `nc-code-node-repl` output tests at ~36.7 s each). Do not lower the `e2e`
limit below 180 s without re-measuring `e2e_scenarios.rs`.

Retries: none for `fast`, `component`, or `e2e`. A flaky merge-gate test must be
fixed or quarantined explicitly, not retried. `external` may retry once because
WSL, Docker, and live providers are environment-dependent.

Doctests: **cargo-nextest cannot run doctests.** `native:test:doc` is a separate
mandatory step; a release gate that runs only `cargo nextest run --workspace` is
incomplete. On 2026-11-11 all 53 targets reported `running 0 tests`, so the
current cost is rustdoc startup, not test execution; keep the step anyway so
new examples are not silently dropped.

## 4. Selection rules

- Selection is by test-binary name and test name, not by package. A tier that
  used package names would put `nc-code-host`'s unit tests and its real-server
  tests in the same bucket.
- External tests stay `#[ignore]`d in the source. The external tier runs them with
  `--run-ignored only`; the PR tiers never run them. Tests that self-skip on
  missing credentials instead of being `#[ignore]`d (the live-provider harnesses)
  remain in the full suite and report a skip without failing.
- `specs/rust-native-crates.md` S1 requires every island to keep
  `tests/e2e_stdio.rs` spawning the real binary. This spec does not merge or
  delete those files. Consolidation keeps the file stem as the module name, so
  `test(/e2e/)` filters still work when the binary name changes.
  `nc-code-server` tests run as `--test main <module>::`; the consolidated host
  tests run as `--test consolidated <module>::`.
- The 38 host files that share `tests/common/mod.rs` remain separate targets.
  Merging them requires moving `common` into a shared crate or a per-module
  `#[path]` include; that is a follow-up, not a link-count quick win.
- A test that needs a network provider must either self-skip on missing
  credentials (current pattern) or live in the external tier. It must not make
  the unit or component tier depend on the environment.

## 5. Build profile

`native/Cargo.toml` sets `[profile.test] debug = 0`:

- Test binaries no longer carry line/type info. The measured PDB cost was 1,368
  PDBs / 31.3 GB. A tiny crate's two test targets went from 3.0 MB + 3.6 MB at
  `debug = 1` to 2.9 MB + 3.1 MB at `debug = 0`.
- `debug = 0` alone does **not** stop MSVC `link.exe` from emitting a minimal
  PDB. The CI wrapper `scripts/native-test-ci.mjs` adds
  `-C link-arg=/DEBUG:NONE`; a v4-wire build with that flag produced no new PDBs.
- Backtraces on test failure still work, but line tables are absent. For a
  one-off debugging session, set `CARGO_PROFILE_TEST_DEBUG=1` and rebuild the
  affected package.
- Incremental compilation stays enabled for `[profile.dev]` (the iterative
  server/host loop) but is **disabled for `[profile.test]`**: the measured
  `target/debug/incremental` volume was 65 GB, and test-target sessions are not
  reused across binary-hash changes. CI/release builds set `CARGO_INCREMENTAL=0`;
  the profile does not override dev.
- Existing PDBs are not deleted automatically. `bun run native:cache:gc` prunes
  orphans; `bun run native:cache:clean` is the full reset.

## 6. Timing and affected-only selection

- `bun run native:test:build-timings` runs
  `cargo build --workspace --tests --timings` and writes an HTML report under
  `native/target/cargo-timings/`.
- `bun run native:test:timings` runs that build and then a nextest profile,
  printing build time, test time, total time, and the report path.
- `bun run native:test:affected` maps changed native files to packages and their
  reverse dependency closure, then runs the fast (unit) profile for that subset.
  Any change outside `native/`, or to workspace-level manifests/config, selects
  all packages. Pass `--profile component` (or `e2e`) to widen the subset, and
  `--base origin/main` in CI so committed changes are visible. This is an
  optimisation; it does not replace the full gate.
- `bun run native:test:ci` sets `CARGO_INCREMENTAL=0` and, on Windows-MSVC,
  appends `-C link-arg=/DEBUG:NONE` to `RUSTFLAGS`. The tier scripts
  (`native:test:fast`, `:component`, `:e2e`, `:external`) call this wrapper with
  `--lld`. It is the CI entry point; the flags change the artifact hash, so do
  not share its cache with plain `cargo test` builds.
  `scripts/native-lld.mjs` copies `rust-lld.exe` into
  `native/target/tools/lld-link.exe` and sets the Cargo linker env var. It is
  opt-in because a hard-coded linker path would break other machines.

## 7. Status owners

- `native/.config/nextest.toml`, profiles, and tier scripts: native workspace.
- `native/Cargo.toml` test profile: native workspace + resource budget.
- CI workflow: `.github/workflows/native-tests.yml` runs unit + component on
  PRs, E2E on `main`/nightly, and the external tier only by manual dispatch on a
  self-hosted Windows runner with WSL. It has not been exercised on GitHub yet.
  `verify:pre-push:native` remains available for local opt-in.

## 8. Acceptance scenarios

1. `cargo nextest list --manifest-path native/Cargo.toml --workspace --lib --bins --profile fast`
   lists only lib/bin tests and does not list `e2e_scenarios`.
2. `... --profile e2e` lists `e2e_scenarios`, `ws_e2e`, `ws_channel_live`, and
   the server E2E suites, and does **not** list `wsl_install_e2e` or
   `live_provider_e2e`.
3. `... --profile external --run-ignored only` lists the four WSL tests, the
   live web-search test, and the two ignored host interaction tests.
4. `bun run native:test:doc` executes the 53 doctest targets.
5. `bun run native:test:build-timings` produces a `cargo-timing-*.html` file.
6. A local `[profile.test] debug = 0` build of a small crate produces a smaller
   PDB than the previous `debug = 1` build; `native:test:ci` produces none.
7. `node scripts/native-affected.mjs --list` prints a reverse-dependency closure
   and exits 0.
8. `bun run native:test:ci --package nc-code-v4-wire` emits no new `.pdb` file.

## 9. Open items

- **Phase 2 (testkit): complete.** `nc-code-testkit` provides `TestWorkspace`,
  `ChildGuard`, `SpawnedServer`, `spawn_and_wait`, `wait_until`,
  `assert_eventually!`, and `free_port`. `ws_channel_live` is migrated to it.
- **Phase 3 (consolidation): partially complete.** `nc-code-server`'s 13 test
  files are one `tests/main.rs` target; 10 single-test host files are one
  `tests/consolidated.rs` target. The 38 host files that share
  `tests/common/mod.rs` remain separate; consolidating them needs a shared
  common module, and the historical `--test <file>` commands in the audit/log
  documents are superseded by `--test main <module>::` / `--test consolidated
<module>::`.
- **Phase 4 (CI):** `.github/workflows/native-tests.yml` now wires the tiers:
  unit + component on PRs, e2e on `main`/nightly, external manual-only. Validate
  the workflow on GitHub before making it a required check.
- **Parity:** the provider-config fixture is the only provider parity case. A
  table-driven fixture set (valid, future-version, invalid-provider,
  invalid-model, legacy-manual) belongs in a separate parity spec; this change
  only fixes the stale path to the archived TypeScript half.

## 10. References

- `native/Cargo.toml` — `[profile.test]`.
- `.cargo/config.toml` — incremental and linker policy.
- `docs/engineering/resource-budget.md` — PDB/incremental budgets.
- `specs/rust-native-crates.md` §Per-stage acceptance — S1 E2E requirement.
- `native/tools/check-tool-parity.mjs` — separate tool-surface parity gate.

## 9. 2026-11-14 update: concurrency caps and real-shell budgets

Measured on the Windows dev box (12 logical cores, desktop apps running):
real-process e2e tests spawn a `zcode-host`/shell per test; at full nextest
parallelism they starve each other and tests that pass in ~1 s solo time out at
360 s. ConPTY + `pwsh` startup alone can take 100–300 s under load.

- `profile.e2e.max-threads` is **not a recognized key** in nextest 0.9.151 (the
  runner warns and ignores it). Concurrency is capped with test groups instead.
- `test-groups.e2e-host` (`max-threads = 2`) catches every e2e test via an
  `all()` override.
- `test-groups.pty` (`max-threads = 1`) is declared **after** the `all()`
  override and matches `package(nc-code-services-terminal)`; first match wins,
  so the real-shell terminal tests serialize. Their override also raises the
  timeout to 600 s × 1 (measured solo runs: `channel_registry_e2e` 197–521 s,
  `pty_e2e` 98–198 s under load).
- `session.rs` carried 155 U+00AD soft hyphens that trip
  `clippy::invisible_characters` (deny-by-default); they were stripped.

Commands: `bun run native:test:fast|component|e2e|external|doc` (see §2). The
full gate remains `bun run native:test` plus `native:test:doc`.

## 11. 2026-11-14 — Granularity, real-shell cost, and determinism plan

Code-first audit of the 2026-11-14 runs (404/417 e2e passed; every failure was a
real-shell terminal test timing out at 360 s) produced this improvement plan.
Measured facts behind it:

- The consolidated host binary runs each of its 171 tests as a separate nextest
  process, so the single-binary consolidation does **not** serialize tests. The
  earlier starvation theory was wrong; the real costs are per-test process work:
  spawning `zcode-host` (~50 ms), the scripted SSE provider, and — for the
  terminal suites — a real ConPTY + `pwsh` shell.
- A blocking `write`/`resize` on the tokio current-thread test runtime stalled
  every other promise for the duration of a slow ConPTY syscall (measured
  300–550 s under load). Fixed in `nc-code-services-terminal`: `write` and
  `resize` now run on the blocking pool like `create`
  (`terminal.rs` `BlockingHandle`).
- `channel_registry_e2e` did not answer ConPTY's `ESC[6n` cursor query; the
  shell's PSReadLine blocked until it got `ESC[1;1R`, which is why one test
  consumed 200–570 s. It now answers the query during warm-up, like `pty_e2e`.
- `dispose_all_terminates_every_live_terminal` asserted "subscription closed"
  while pre-kill bytes were still buffered on the bus; it now drains buffered
  frames before asserting `None`.

### 11.1 Implemented in this pass

1. Test groups in `native/.config/nextest.toml`: `e2e-host` (2 threads, all e2e)
   and `pty` (1 thread, `package(nc-code-services-terminal)`, 600 s × 1
   timeout). `profile.e2e.max-threads` is ignored by nextest 0.9.151 — do not
   reintroduce it.
2. Blocking-pool `write`/`resize` (above) and the cursor-handshake /
   drain-before-close fixes in the two terminal suites.
3. Environment isolation: `host_command()` strips the desktop-injected provider
   env vars; `protocol_methods_e2e::compact_rejects…` widened its in-flight
   window to 10 s with a 3 s provider delay (load-robust).

### 11.2 Next increments (ordered by value/risk)

1. **Split the consolidated host binary by cost class.** Keep
   `tests/consolidated.rs` for the cheap stdio tests, but move the five
   real-shell terminal tests into their own target (or keep them in
   `nc-code-services-terminal`, where they already live). This keeps the 360 s
   default budget honest for everything that is not a real shell.
2. **Testkit adoption for the consolidated suites.** `nc-code-testkit` already
   provides `TestWorkspace`/`SpawnedServer`/`wait_until`; `tests/common/mod.rs`
   still hand-rolls `HostProcess`/`Client`/`ScriptedResponder`. Reusing the
   testkit removes ~700 lines of duplicated harness and gives one place to
   enforce the env-isolation rules added this pass.
3. **Warm-shell reuse for terminal tests.** Each terminal test pays ConPTY +
   `pwsh` startup (0.3 s idle, minutes under load). A shared fixture that spawns
   one shell per test binary and recycles it between tests (with explicit
   reset) would cut the terminal tier from minutes to seconds. Requires care:
   cursor-query answering and per-test state reset must stay deterministic.
4. **JUnit + timing output for nextest.** `--final-status-level` and the JSON
   reporter would let CI publish per-test timings, making budget regressions
   visible without hand-reading logs.
5. **Defender/first-launch cost.** Every rebuilt test binary is a fresh hash for
   Windows Defender; the 100–500 s first-shell latency correlates with that.
   If it persists, add the repo to Defender exclusions on dev machines (ops
   action, not a code change) or pre-warm shells in the external tier.
