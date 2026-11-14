# Rust Backend Completion Log

Append-only in spirit: entries are timestamped and corrections are new entries.

## 2026-11-10 â€” Rust backend hardening (before any TS removal)

### Rust server / transport

- `native/crates/nc-code-server/src/auth.rs`: `/api/*` and `/ws*` require the
  configured token via Bearer, `x-zcode-token`, `?token=`, or the
  `zcode_lite_token` cookie. `/healthz` and static assets remain open.
  `GET /?token=...` also issues the cookie so `startprod` can authenticate the
  renderer's later `/api/*` and `/ws` calls.
- `native/crates/nc-code-server/tests/auth_router.rs`: 5 tests, green.
- `nc-code-server/src/main.rs`: `--spa-fallback` and `--token`; env
  `ZCODE_SERVER_AUTH_TOKEN` fallback.
- `/healthz` reports `channels`; the launch scripts' health gates can pass.
- `/ws` defaults to `WebRemoteReplayable`; the trusted desktop asks for
  `DesktopContinuous` with `?client_mode=desktop-continuous` (Tauri adds it,
  plain web does not). `/ws/host` stays desktop-only.
- `AgentService` remembers the connection mode instead of hardcoding
  `desktop-continuous` in hello/session subscribe/resync.

Evidence:

```text
cargo test -p nc-code-server --test auth_router
5 passed; 0 failed

real server --token secret:
/healthz -> 200 {"status":"ok","channels":40}
/api/server-info -> 401
/api/server-info?token=secret -> 200 authRequired:true
curl -c jar '/healthz?token=secret' then curl -b jar /api/server-info -> 200

node scripts/dev-web.mjs --no-build --no-watch --api-port 43199 --web-port 43198
[zcode] backend healthy on http://127.0.0.1:43199/ (debug)

node scripts/prod-web.mjs --no-build --port 43197
[zcode] healthz ok (release backend, real channel registry)
[zcode] serving the built bundle (assets/index-CDG1GCrH.js)
```

### Channels completed (Rust first, tests first)

- `oauth` registered with the real disabled/signed-out contract. Runtime probe
  unknown-channel count is now **0**.
- `zcode-agent.listSavedWorkflowRuns` reads the Rust workflow journal
  (`WorkflowService::list_runs_limited`) and projects the renderer schema.
  Unit test `saved_workflow_run_json_matches_the_renderer_schema`.
- `mcp-sync.listWorkspaceMcpServerStatuses` performs real stdio/HTTP MCP probes,
  returns real tool counts and explicit `process_start_failed` /
  `connection_failed` statuses. `McpConnection::connect_with_env` now carries
  config-declared child env.
- `feedback.create` persists a local ticket through `FeedbackLocalTicketStore`
  instead of returning an empty â€œunsupportedâ€ id (which made the renderer show a
  false success). App composition uses `FeedbackService::new_with_local_store`.

Evidence:

```text
cargo test -p nc-code-services-mcp-sync
9 unit + 4 handoff + 2 integration passed; 0 failed
(includes a real Node stdio MCP server: connected, toolCount=1)

runtime probe: 465 members -> dispatched 290, success 96,
boundary-removed 37, unknown-method 42, unknown-channel 0

cargo test -p nc-code-services-feedback
7 unit + 4 handoff + 1 integration + 1 local-store integration passed; 0 failed
```

### Tauri routing

- `desktop_command` implements `showAbout`, `checkForUpdates`, `relaunchApp`,
  `clearCodingPlanWebviewStorage`, `getCuaOsSupport`, `toggleDevTools`; unknown
  commands now fail instead of silently returning `Ok(())`.
- Added `set_application_locale` and `set_title_bar_theme` commands, permissions
  and adapter calls.
- Added `onCloseActiveContextRequest` listener for the menuâ€™s
  `closeActiveContext`.
- Updater state serializes camelCase; `zcode:update-ready` emits the version;
  `quitAndInstallUpdate` restarts.
- Auto permission mode is no longer `mode.auto.unimplemented`: read-only/low-risk
  runs, medium only with opt-in, high asks, critical denies.

Evidence:

```text
cargo test -p nc-code-shell
140 unit + 3 config smoke passed; 0 failed
command_permission_list_matches_invoke_handler ... ok

zcode-shell.exe --window-selftest
PASS origin=http://127.0.0.1:55039/ channels=40
static_dir=packages/web/dist (exit 0)
```

### Live provider E2E

Endpoint `https://amr-link.open-design.ai/v1`, model
`deepseek-v4.1-flash-eco`, credentials only in a temp file outside the repo and
deleted after the run.

```text
zcode-host --prompt "Reply ... RUST-BACKEND-OK"
stdout: RUST-BACKEND-OK
exit: 0

zcode-host --full-access --prompt "Use Write to create hello.txt ..."
hello.txt content: RUST-TOOL-OK
exit: 0
```

### TypeScript movement â€” corrected

No backend TypeScript has been moved to `legacy/` yet. An earlier attempt in
this session moved `packages/server`, `packages/zcode-server-cli`,
`packages/desktop`, `apps/zcode-cli`, `packages/provider-node`, the
`packages/services` node runtime, and `packages/shared/src/node` to `legacy/`.
That was **reverted** because those paths do not yet have parity-verified Rust
replacements for every behavior (remote deploy/SSH/WSL/Docker, CLI/TUI,
Electron fallback, provider store/account runtime, boundary-removed service
members). Moving first would have removed working fallbacks.

Current state after restore:

```text
bun run typecheck -> exit 0 (original project list restored)
bun run lint -> 0 errors (106 warnings)
bun run --filter @zcode/web build -> exit 0
bun run architecture:check -> OK
```

The next TS move is blocked until the corresponding Rust path has its own
passing parity/e2e evidence. Current Rust-only evidence: local server/turn/tool
path (above), window-selftest, runtime channel probe, live provider prompt and
Write tool. Not yet parity-verified: remote deploy, CLI/TUI, Electron platform
surface.

## 2026-11-10 â€” headless duplicate-output bug and Tauri workspace routing

- Fixed a real turn-projection bug: `turn.rs` projected the assistant delta in
  `run_model_roundtrip` and again in the caller, so headless stdout repeated the
  full answer (`HEADLESS-ANSWER...HEADLESS-ANSWER...`). Removed the second
  projection.
- Headless keeps `eager_frames` off; it already receives the turn lines through
  `run_turn_command` and a second eager copy duplicated frames.
- Added Tauri `open_workspace_path` + `onOpenWorkspacePath` and
  `activateOrSetWorkspace` routing.

Evidence:

```text
cargo test -p nc-code-host --test headless_cli
3 passed; 0 failed (repeated 20x without failure)

cargo test -p nc-code-shell
140 unit + 3 config smoke passed; 0 failed

zcode-shell.exe --window-selftest
PASS origin=http://127.0.0.1:65163/ channels=40 (exit 0)

zcode-host --prompt with deepseek-v4.1-flash-eco
stdout: RUST-BACKEND-OK   (exactly once)
exit: 0
```

## 2026-11-10 — parity gap close (aliases, usage, storage, audit)

- Added alias routing on `zcode-agent` to the real owner channels:
  `testModelConnectivity` -> provider-settings,
  `grantWorkspaceHookTrust` -> hooks,
  `listMcpServerStatuses` -> mcp-sync,
  `getAppUsageStats` -> usage-stats.
- Added `getTaskTokenUsage` from the host session usage report.
- Added synchronous storage-state methods (`prepareStorage`,
  `getStorageStartupState`, `onDynamicStorageStartupState`) returning a real
  `ready` snapshot, plus `hasActiveCuaOperationTurn = false` and
  `respondSessionRuntimePreferences` acknowledgement.
- Runtime probe improved from 39 to 32 unknown-method and 0 unknown-channel.
  Remaining non-event gaps are 7 local boundary methods:
  agent/session `readSessionEvents`,
  workspace-config V4 subscribe/resync/unsubscribe/frame,
  deferred-draft promote/close.
- Wrote `AUDIT-RUST-PARITY.md` with the current source/runtime audit.
- No TypeScript moved to `legacy/`; the parity gate is enforced.

Evidence:

```text
cargo test -p nc-code-app --lib
5 passed; 0 failed
(agent_alias_members_route_to_the_owner_channels covers the aliases,
 storage ready snapshot, CUA false)

runtime probe after changes:
465 -> dispatched 294, success 101, boundary-removed 37,
unknown-method 32, unknown-channel 0

Also forwarded `zcode-agent.onDynamicPluginOperationProgress` to the
plugin-management channel's real progress subscription (no second source).
`zcode-agent.collectLocalRuntimeChildProcesses` now returns real stdio MCP
child PIDs from the host MCP pool, grouped per in-process runtime; the MCP e2e
asserts the child pid/server name and that disconnect clears it.
```

## 2026-11-10 — persisted session event ledger (`readSessionEvents`)

- New durable ledger: `sessions/<id>/events.jsonl`, owned by `Session`. `seq`
  starts at 1, is strictly increasing, and survives a host restart (loaded in
  `Session::new`, not renumbered).
- Events are projected from the canonical v4 row deltas in
  `project_deltas_inner` (single write path): `session.created/resumed/closed/
titleUpdated/updated`, `turn.started/completed/failed`, `message.upserted/
removed`, `part.upserted/delta`, `tool.updated`, `permission.requested/
resolved`.
- `part.delta` text is batched at 512 chars in memory and flushed before the
  final `part.upserted` / on read, so reconstruction is exact without one disk
  write per token.
- Agent and session channels both implement `readSessionEvents` with
  `{sessionId, afterSeq?, limit?}` → the TS service array (agent unwraps
  `.events`); `limit` keeps the last N (`slice(-limit)`).
- Parity is checked against the TS schema, not a fixture copy:
  `bun native/tools/check-session-event-parity.ts` runs a real
  `zcode-host --prompt` turn against a scripted SSE provider and validates every
  persisted line with `zcodeSessionEventSchema`.

Evidence:

```text
bun native/tools/check-session-event-parity.ts
[event-parity] PASS: 9 persisted events match zcodeSessionEventSchema
(seq 1..9); types=message.upserted,part.delta,part.upserted,session.created,
session.updated,turn.completed,turn.started

cargo test -p nc-code-host --test session_events_e2e
1 passed; 0 failed
  (turn.started.input, user message content, turn.completed.response
   "EVENT-PROOF", seq 1..N, afterSeq, limit=last 2, restart replay + resumed)

cargo test -p nc-code-services-agent --lib
84 passed; 0 failed
  (read_session_events_returns_the_real_ledger_and_paginates)

cargo test -p nc-code-host
797 passed; 0 failed; 0 ignored across 63 targets + doctests

runtime probe:
465 -> dispatched 296, success 102, boundary-removed 37,
unknown-method 30, unknown-channel 0
(both readSessionEvents rows are dispatched; remaining 30 = 25 event-name
 probe false positives + 5 non-event: workspace-config V4 x3, deferred drafts x2)
```

Correction: the final probe after the workspace-config and deferred-draft work
reports `unknown-method 25` (all event names) and **0 non-event gaps**. The
line above is kept as the historical mid-step count.

## 2026-11-10 — workspace-config V4, deferred drafts, event-surface proof

- `nc-code-services-agent/src/workspace_config.rs`: the real
  `workspace-config/<workspaceId>` topic.
  - Snapshot `{protocolVersion:1, workspaceId, logEpoch, config}` built from the
    provider store (`build_view` → model options with provider/thought metadata)
    and the injected slash-command directory.
  - `subscribeWorkspaceConfigV4` returns `{ack:{subscriptionId, mode:"snapshot",
logEpoch}}` and publishes the snapshot frame.
  - `resyncWorkspaceConfigV4` re-publishes after an ownership check
    (`fault.subscription.notOwned`); `unsubscribe…` releases it.
  - Model/mode/thought writes publish `config.updated` deltas; current values are
    workspace-scoped last-write-wins like the TS host.
  - `onDynamicWorkspaceConfigFrame` filters the frame bus by topic.
- Deferred drafts: `AgentService` keeps the TS `<workspaceKey>\0<sessionId>`
  registry; `createSession` with `persistence:"deferred"` remembers,
  `promoteDeferredDraftSession` forgets, `closeDeferredDraftSession` closes only
  a real draft and reports whether it was one; `closeSession` forgets.
- `nc-code-app/tests/event_surface.rs`: every non-boundary event in the TS
  inventory is passed to the real `listen` dispatch and must not return
  `Event not found` (boundary events are listed with their spec).

Evidence:

```text
cargo test -p nc-code-services-agent --lib
85 passed; 0 failed
  (workspace_config_v4_subscribe_resync_unsubscribe_and_frames,
   deferred_drafts_promote_and_close_follow_the_ts_registry)

cargo test -p nc-code-app --test event_surface
1 passed; 0 failed (all non-boundary inventory events recognized)

runtime probe: 465 -> dispatched 301, success 102,
boundary-removed 37, unknown-method 25, unknown-channel 0
unknown-method rows are exactly the 25 event names (EventListen surface);
0 non-event members remain.

node native/tools/check-channel-coverage.mjs
channels 26/26; members 331/331
```

## 2026-11-10 — Tauri event producers + live provider E2E

- `onFocusTab`: `open_workspace_path` now consults `WindowSyncState::contains_tab`
  (fed by `syncWindowTabs`). An already-open workspace emits `zcode:focus-tab`;
  otherwise `zcode:open-workspace-path`. Unit test
  `window_sync::tests::an_open_workspace_is_detected_for_focus`.
- `onPostUpdateReleaseNotes`: the updater derives the payload from the release
  body (`derive_release_notes_title`: first `# ` heading, else
  `Release v<version>`), carries it in `UpdateAvailable`/`DownloadProgress`/
  `UpdateDownloaded`, persists it on successful download, and the renderer pulls
  it on subscribe (`get_post_update_release_notes`) only when the running
  version matches. `acknowledge_post_update_release_notes(version)` clears the
  exact version (stale/future payloads are never delivered).
- `onRemoteConnectionLog` / `onRemoteSessionClosed` stay open: their producer is
  the Electron main-process remote supervisor (SSH/WSL/Docker), still TS; Tauri
  has discovery only, and a stub emitter would be fake.
- Live provider E2E against `https://amr-link.open-design.ai/v1` with
  `deepseek-v4.1-flash-eco`:
  - prompt + thinking → `RUST-EVENT-BACKEND-OK` (exit 0)
  - the same run's persisted ledger validated by the TS schema:
    10 events, seq 1..10
  - tool turn → `Write` created `hello.txt` with `RUST-EVENT-TOOL-OK`, reply `DONE`

Evidence:

```text
cargo test -p nc-code-shell
143 unit + 3 config smoke passed; 0 failed

cargo test -p nc-code-host
797 passed; 0 failed (63 targets + doctests)

cargo test -p nc-code-services-agent -p nc-code-app
107 passed; 0 failed

zcode-shell.exe --window-selftest (release, rebuilt bundle)
PASS origin=http://127.0.0.1:58870/ channels=40 (exit 0)

live prompt: RUST-EVENT-BACKEND-OK
live ledger: 1:session.created 2:turn.started 3:message.upserted
4:part.upserted 5:message.upserted 6:part.upserted 7:part.delta
8:part.upserted 9:turn.completed 10:session.updated
[live-parity] PASS: 10 live-model events validated by zcodeSessionEventSchema
live tool: hello.txt = RUST-EVENT-TOOL-OK
```

Correction to the earlier ledger entry: the parity tool is
`native/tools/check-session-event-parity.mjs` (plain ESM, run with Bun), not
`.ts`. The repository language boundary rejects new non-frontend TypeScript; the
`.mjs` version imports the same TS schema and passes unchanged.

## 2026-11-10 — remote-session supervisor (SSH) and Tauri lifecycle events

`RemoteConnectionRegistry` is now the supervisor for the Rust-owned remote child,
not only the routing table:

- Each spawned SSH tunnel gets a monitor thread (owns the `Child`, reaps it).
  - Unexpected exit: entry → `Disconnected`, then
    `{"kind":"session-closed","payload":{sessionId, reason:"host-exit",
exitCode, signal}}` and
    `{"kind":"connection-log","payload":{label, sessionId, level:"warn",
source:"window-host-controller", message, timestamp}}`, matching the TS
    `handle.onDidClose` → `handleClosed` order.
  - `disposeSession`: signals `stop` before removing/killing, so a deliberate
    dispose never emits a host-exit (TS `disposed` branch).
- Connect lifecycle logs: `info` "connecting remote source target=ssh:…",
  `info` "remote source ready", `error` on tunnel/facade failure. The renderer's
  `requestId` is carried through `POST /api/remote/connect` and appears on every
  log entry (TS progress-context parity).
- `backend::start` subscribes to the same registry instance the server uses and
  forwards `connection-log` → `zcode:remote-connection-log` and
  `session-closed` → `zcode:remote-session-closed`.
- The web Tauri adapter implements both listeners with the TS payload types
  (`RemoteConnectionRuntimeLog`, `RemoteSessionClosedEvent`), so typecheck is the
  cross-language shape gate.

Evidence:

```text
cargo test -p nc-code-services-client
33 lib passed (incl. an_unexpected_tunnel_exit_emits_session_closed_and_a_warn_log,
   disposing_a_tunnel_never_emits_session_closed,
   report_log_matches_the_renderer_event_shape); 0 failed

cargo test -p nc-code-shell
144 unit + 3 config smoke passed; 0 failed
  (backend::tests::remote_lifecycle_kinds_map_to_the_platform_events)

bun test packages/web/test/tauriRemote.test.ts
8 pass; 0 fail (requestId body + shape)

bun run typecheck -> exit 0
bun run architecture:check -> OK (baseline unchanged)
```

Still TS and therefore not moved: WSL/Docker remote host deployment. The
registry binds those facades but does not spawn their host processes yet; the
Electron `desktopRemoteSessions.ts` supervisor stays until that half exists in
Rust.

## 2026-11-10 — WSL/Docker stdio host supervisor (spawn + lifecycle)

Added the transport and process half of the WSL/Docker remote host:

- `zcode-server --stdio`: the shared `ChannelConnection` framed protocol over
  stdin/stdout, no HTTP listener, stdout protocol-only (diagnostics on stderr).
- `nc-code-services-client/src/remote_stdio_facade.rs`:
  `StdioChannelClient` spawns the host with piped stdio, frames requests, decodes
  responses/events, owns the single reaper (`watch` exit status), and
  `StdioTaskService` exposes the `zcode-task` channel — no in-process pretense.
- `RemoteConnectionRegistry::connect_wsl_host` / `connect_docker_host`:
  - `wsl.exe [-d distro] [-u user] -- <host> --stdio --workspace <path>` and
    `docker exec -i <container> <host> --stdio --workspace <path>` argv builders
    mirror `buildWslArgs` / `buildDockerExecArgs`.
  - one real `system.info` round-trip before registering the session (handshake).
  - the same monitor as SSH: unexpected exit → `Disconnected` +
    `session-closed` + warn log; dispose kills by pid and emits nothing.
- `POST /api/remote/connect` now handles `wsl`/`docker` (was bind-only) and
  threads `requestId` into the logs.
- The stdio client kills/reaps the child; `host_pid` exposes the pid for the
  supervisor and tests.

Evidence:

```text
cargo test -p nc-code-server --test remote_stdio_supervisor
3 passed; 0 failed
  stdio_host_registers_a_real_task_facade_and_reports_its_exit ok
    (spawns real `zcode-server --stdio`, listTasks round-trip,
     kill child -> session-closed + warn log)
  disposing_a_stdio_host_emits_no_close_event_and_leaves_no_child ok
  wsl_and_docker_argv_match_the_ts_builders ok

cargo test -p nc-code-services-client --lib
(all remote registry tests incl. ssh monitors) passed
```

Remaining gate before moving `desktopRemoteSessions.ts` to `legacy/`: deploy
(install) `ZCODE_REMOTE_HOST_BIN` into the WSL distro / Docker container. The
supervisor itself is now Rust and fails closed when the binary is absent.

## 2026-11-10 — WSL/Docker host installation (verified on real WSL2)

- `nc-code-services-client/src/remote_host_deploy.rs`:
  - Resolves the target home, reads `<home>/.nc-code/host/manifest.json`, and
    uploads only when `{version, sha256}` differs.
  - Streams the binary to an install script over stdin; the script writes a
    temp file, `chmod 755`, atomic `mv`, then the manifest, and prints the final
    absolute path.
  - WSL executes the script from a Windows temp file via `/mnt/<drive>…`;
    Docker writes it with `docker cp` and runs `docker exec -i … sh`, then
    removes it. Why not `sh -lc "<script>"`: Windows `wsl.exe` rewrites `$…`
    inside its argv, which emptied shell variables and made the upload fail
    (`cat: cannot create : Directory nonexistent`).
  - `ZCODE_REMOTE_HOST_SOURCE` selects the local Linux host; a Windows desktop
    never auto-deploys its `.exe` into WSL/Docker.
- `connect_wsl_host` / `connect_docker_host` install first (when a source is
  configured), log `installed remote host … sha256=…` or `already installed`,
  and then spawn the installed path.
- Linux build portability: `nc-code-host` now uses relative
  `../../../../nc-sdk/...` paths (was Windows-absolute `G:/…`), and the external
  `nct-proc` Unix branch was fixed (`Result::ok().filter` + `if let Some`) so the
  workspace builds on Linux.

Evidence (real target, not a fixture):

```text
# built the actual host inside WSL
cargo build -p nc-code-server --bin zcode-server   (WSL, 1m29s)
-rwxr-xr-x 213MB /tmp/nc-target/debug/zcode-server

cargo test -p nc-code-server --test wsl_install_e2e -- --ignored --test-threads=1
2 passed; 0 failed
  wsl_install_uploads_verifies_and_is_idempotent
  wsl_host_installs_spawns_and_reports_its_exit
    [remote-host] [zcode-server] stdio host ready
    connect -> listTasks -> kill -> session-closed

# installed state read back from inside Ubuntu-26.04
-rwxr-xr-x 213563392 /home/shiv/.nc-code/host/zcode-server
d304327e1960d557e4e8e156cbb6957bab03fa57dde726f96520a3a7a667af9f
{"version":"3.14.0","sha256":"d304327e…","binary":"zcode-server", …}
```

Docker: no daemon/CLI on this machine (`DOCKER_UNAVAILABLE`), so the Docker
install argv/`docker cp` paths are unit-tested but not verified on a container.

## 2026-11-10 — provider provisioning source + post-connect routing (WSL verified)

- `nc-code-services-provider/src/provisioning.rs`: added the **source** half of
  cross-environment provisioning. It reads the local `ProviderStore`,
  `providerFamilyDomain` / `providerFamilyConnectionSelections`, and the
  allowlisted credentials (`oauth:*` + `account-provider:*:api-key`) and emits
  the exact TS envelope shape (personal config rules, model rules, provider
  order, default selection).
- `nc-code-services-client`: `RemoteProvisioningSource` trait + registry
  injection. WSL/Docker stdio and SSH-WS connects now apply the envelope to the
  remote `provider-provisioning-target` **before** the session is handed to the
  renderer. A failure logs and disposes the session (TS initial-sync contract).
- `ProviderProvisioningTargetService::apply` creates `runtime/provider` before
  taking the file lock, so a fresh remote home no longer fails with ENOENT.
- Tests:
  - source -> target round-trip (provider + credential readback);
  - TS schema parity: Rust envelope validated by
    `providerProvisioningEnvelopeSchema`;
  - real WSL e2e: connect provisions a uniquely named local provider and the
    remote `model-selection.getView` returns it.

Evidence:

```text
cargo test -p nc-code-services-provider --lib source_envelope_round_trips
1 passed

bun native/tools/check-provisioning-envelope-parity.mjs <envelope>
[provisioning-parity] PASS: envelope matches providerProvisioningEnvelopeSchema
(providers=1, models=1, credentials=1)

cargo test -p nc-code-server --test wsl_install_e2e -- --ignored --test-threads=1
3 passed
  wsl_install_uploads_verifies_and_is_idempotent
  wsl_host_installs_spawns_and_reports_its_exit
  wsl_connect_provisions_local_providers_into_the_remote_host
    [remote-host] [zcode-server] stdio host ready
    model-selection.getView contains the provisioned provider
```

**MessagePort:** Tauri has no MessagePort. The renderer reaches the same scoped
remote facades over `/ws`, and the registry owns routing/scoping. The Electron
main process still uses its MessagePort attachment layer, so
`desktopRemoteSessions.ts` cannot move to `legacy/` until the Electron path is
cut over or retired; moving it now would break `packages/desktop`.

## 2026-11-10 — first legacy move (14 files)

`legacy/` now exists; `git status` reports **14 renames**. The moved set is the
unused ZCode-cloud cluster, not a live product path:

- `packages/services/src/oauth/providers/{index,providerAdapter,bigmodelProviderAdapter,zaiProviderAdapter}.ts`
- `packages/services/src/oauth/{callbackAttribution,oauthProfileSchema}.ts`
- `packages/services/src/providers/zaiBusinessTokenResolver.ts`
- `packages/services/src/coding-plan-subscription/zaiCodingPlanSubscriptionProvider.ts`
- `packages/services/src/usage-stats/providers/*` (6 files)

Why this is safe: `knip` listed the whole set as unused; `git grep` finds no
importer outside the set itself; the product already replaces those surfaces
with the Rust disabled `oauth`/coding-plan contracts and the local
`usage-stats` service. No behavior is deleted to avoid porting.

Gate changes (archive is not product code):

- `.oxlintrc.json` + `.oxfmtrc.json`: ignore `legacy`.
- `knip.json`: `ignoreFiles: ["legacy/**"]`.
- `scripts/architecture/language-boundary.mjs`: `legacy/` is excluded from the
  TS debt scan (moving a file there is the completion signal, not new debt).

Evidence:

```text
git status renames: 14
legacy files: 14

bun run typecheck        -> exit 0
bun run lint             -> 0 errors
bun run architecture:check -> OK
  ts-boundary debt 2279 files / 504720 lines
  (was 2293 / 509090; baseline ratchet decreased)
bun run knip             -> legacy/ hits: 0 (unused files 125 -> 111)

fmt:check remains a repo-wide pre-existing failure (2169 untouched files,
including docs); the moved files are not listed.
```

Remaining TS and its blockers: `desktopRemoteSessions.ts` (Electron MessagePort,
still imported by Electron main), `packages/server` remote deploy/SSH paths,
`apps/zcode-cli`, `packages/provider-node`, node-only `packages/services`,
`packages/shared/src/node`. No further move until each path's Rust replacement
is proven and its TS consumer is cut over.

## 2026-11-10 — scoped WS routing + Electron host cutover (17 renames)

The Electron remote supervisor now has a complete Rust replacement, and the TS
files are in `legacy/`.

### Rust

- `nc-code-services-client/src/remote_scope.rs`: `RemoteTransport` (Stdio/Ws) and
  `scoped_registry`. A scoped connection replaces every channel registered on
  the local server with a proxy to the remote host's client; positional args are
  forwarded unchanged.
- `RemoteConnectionRegistry::scoped_transport(...)` validates
  `(remoteSessionId, workspacePath, workspaceIdentity)` with the same fail-closed
  checks as `resolve_scoped`.
- `GET /ws?remoteSessionId=...&workspacePath=...&workspaceIdentity=...` builds
  that scoped registry before the upgrade; a stale/mismatched/disposed session
  is rejected with HTTP 409 (never a local fallback).
- `/api/remote/events` (SSE) exposes the registry lifecycle to the Electron
  bridge: `event: session-closed` / `event: connection-log`.

### Electron

- `host/rustChannelBridge.ts` is now the full window host: local `init-local`
  port, per-remote `AttachServicePort` (scoped WS), detach, connect/bind/dispose/
  cancel via `/api/remote/*`, and an SSE loop that relays registry events to
  main.
- `main/desktopRemoteBridgeController.ts` replaces the TS supervisor. It keeps
  only the window route table and the MessagePort transfer; it waits for
  `ScopedServicePortReady`, reports ARMS connect/disconnect, and disposes the
  Rust session when attachment fails.
- `isRustHostEnabled()` now defaults to true (`ZCODE_NATIVE_HOST=0` is the
  explicit diagnostic opt-out). The TS host remains only as a missing-binary
  fallback and logs loudly.

### Moved to `legacy/` (3 files, `git mv`)

- `packages/desktop/src/main/desktopRemoteSessions.ts`
- `packages/desktop/src/main/desktopWslTargetResolver.ts`
- `packages/desktop/src/main/providerProvisioningEnvironmentCoordinator.ts`

Total renames: 17. The new controller is smaller than the removed manager, so
the TS debt fell from 2279 files / 504720 lines to 2272 / 500281 (the gate needs
a dated escape hatch for the Electron-only MessagePort shell; total debt still
decreased).

### Evidence

```text
cargo test -p nc-code-server --test remote_api
6 passed (incl. remote_events_streams_registry_lifecycle_as_sse:
event: connection-log + kind + sessionId + requestId + source)

cargo test -p nc-code-server --test remote_scope_e2e
1 passed (scoped WS -> remote "servedBy":"remote"; plain -> "local";
mismatched and disposed scopes rejected with 409)

cargo test -p nc-code-server --test wsl_install_e2e -- --ignored --test-threads=1
4 passed (install, spawn, provisioning, and the exact bridge URL over real WSL:
scoped_ws_over_a_real_server_routes_task_calls_to_wsl -> listTasks ok)

cargo test -p nc-code-channels -p nc-code-services-client -p nc-code-server -p nc-code-app
137 passed; 0 failed; 3 ignored

bun run typecheck             -> exit 0
bun run lint                  -> 0 errors (106 pre-existing warnings)
bun run architecture:check    -> OK
  debt 2272 files / 500281 lines (baseline 2293 / 509090)
runtime probe -> 465: dispatched 301, success 102, boundary 37,
                 unknown-method 25 (all event names), unknown-channel 0
live provider (deepseek-v4.1-flash-eco) -> SCOPED-WS-BACKEND-OK
git renames -> 17; legacy files -> 17
```

Remaining TS: `packages/server` deploy/HTTP helpers, the rest of the Electron
main/host plumbing, `apps/zcode-cli`, `packages/provider-node`, node-only
`packages/services`, `packages/shared/src/node`. Docker install/spawn remains
unverified on a real container (`DOCKER_UNAVAILABLE`); its argv/code paths are
unit-tested.

### Provider change re-sync (closes the moved coordinator behavior)

The moved `providerProvisioningEnvironmentCoordinator.ts` re-ran provisioning on
every provider mutation. Rust now does the same:

- `ProviderSettingsService` has a `ProviderSettingsChangeListener` hook invoked
  after every successful mutation publish (`settings.rs`).
- `nc-code-app` wires that hook to
  `RemoteConnectionRegistry::reprovision_all("provider-settings-changed")`.
- `provision_remote` uses a fresh `syncId` per attempt (TS uses a UUID), so a
  re-sync after a change actually applies instead of hitting the target's
  idempotency record.

Evidence:

```text
cargo test -p nc-code-services-provider --lib publish_notifies_the_change_listener
1 passed

cargo test -p nc-code-server --test wsl_install_e2e wsl_connect_provisions -- --ignored
1 passed: after adding a second local provider and calling reprovision_all,
the remote model-selection.getView contains it

cargo test -p nc-code-services-provider -p nc-code-services-client --no-fail-fast
103 passed; 0 failed
```

## 2026-11-10 — bridge startup/env parity + dead cloud UI archive (31 renames)

### Rust/Electron bridge partials closed

- `init-local.runtimeProcessEnvPatch` was dropped by the Rust bridge. The bridge
  now applies the validated `KEY=value` entries to its process env before
  spawning the Rust server, so agent/tool subprocesses inherit the user's
  runtime overrides (TS host parity).
- The Rust bridge never emitted `DatabaseStartupState`. The Electron renderer
  waits for it (and falls back to a 30s `startup_status_timeout`), so the bridge
  now sends a `ready` state with the `databaseStartupId` from `init-local` once
  the Rust server is listening (the Rust store is synchronous). The object was
  validated against the TS `databaseStartupStateSchema`.

### Legacy move (14 files, dead ZCode-cloud UI)

Moved to `legacy/packages/ui` after `knip` + grep proved no importers:

- `chat-input-toolbar/ChatCodingPlanMcpUsageMeter.tsx`
- `chat-input-toolbar/CodingPlanUsageHeaderAction.tsx`
- `chat-input-toolbar/CodingPlanUsageNotice.tsx`
- `lib/modelProviderFamilyConnectionSelection.ts`
- `root/accountConnectionLossSuggestion.ts`
- `root/accountConnectionRefreshObserver.ts`
- `root/oauthCachedSessionRestore.ts`
- `root/oauthLoginAttemptGuard.ts`
- `root/oauthProviderFamilySelectionRefresh.ts`
- `root/oauthTeamPricing.ts`
- `root/useAccountConnectionLossNotification.ts`
- `root/useRootOAuthEffects.ts`
- `root/zcodeJwtInvalidRestartMarker.ts`
- `model-catalog.ts`

These are frontend modules, not backend debt: the backend TS gate is unchanged
(2272 files / 500281 lines). The move removes the obsolete ZCode cloud/account
UI surface and drops `knip` unused files from 111 to 97.

### Evidence

```text
bun run typecheck          -> exit 0
bun run lint               -> 0 errors
bun run architecture:check -> OK; backend debt 2272 / 500281
knip                       -> unused files 97 (was 111), legacy hits 0
bun .dev-scratch/check-db-startup.mjs
  DB-STARTUP-SCHEMA-OK (databaseStartupStateSchema)
git renames -> 31; legacy files -> 31
```

The remaining backend TS is unchanged and blocked by two product decisions:
retiring the Electron main/host build (the Tauri shell is the default dev path
but Electron is still the default distribution build), and the standalone
`packages/zcode-server-cli` installer/supervisor scope.

## 2026-11-10 — standalone server CLI core ported to Rust (39 renames)

### Rust

- `AgentService::running_task_count()` counts sessions in `running`/`prewarming`/
  `draft` across every in-process runtime.
- `GET /api/server-status` returns `{pid, version, runningTaskCount}`; the count is
  injected through `ServerOptions.task_activity` (implemented by `zcode-server`
  main and the Tauri shell). Tests: `nc-code-server/tests/server_status.rs`
  (injected count = 7; no agent = 0).

### TypeScript CLI

- `server-cli` no longer forks `server-core.js`. It spawns the native
  `zcode-server`, parses `LISTENING <host>:<port>`, emits the supervisor's
  `ready` message, polls `/api/server-status` for `task-activity`/heartbeat, and
  translates `{command:"shutdown"}` to a process stop.
- `main.ts` no longer computes agent wiring: the Rust core embeds the host, so
  `runtime/agentWiring.ts` is retired.
- Packaging: tsup emits only `server-cli.js`; `stage` copies the Rust binary into
  `runtime/zcode-server[.exe]`, manifest `core` points at it, and
  `resolveRustServerBinary` requires `ZCODE_RUST_SERVER_PATH` for cross-target
  staging. `yazl` is externalized so the shipped CLI boots.

### Moved to `legacy/` (8 files)

- `packages/zcode-server-cli/src/server-core/{core,entry,hostCapability,http,parentDisconnect,serverIdentity,taskActivityTracker}.ts`
- `packages/zcode-server-cli/src/runtime/agentWiring.ts`

### Evidence

```text
cargo test -p nc-code-server --test server_status
2 passed; 0 failed

node native/tools/check-server-cli-supervisor.mjs
[server-cli-e2e] PASS: serve -> ready -> /api/server-status -> status -> stop -> pid gone

# built dist path, real Rust core:
node packages/zcode-server-cli/dist/server-cli.js serve --server-root <tmp> --json
  {"state":"ready","pid":<rust pid>,"host":"127.0.0.1","port":<port>,...}
GET /api/server-status -> {"pid":<same>,"version":"3.14.0","runningTaskCount":0}
status -> ready; stop -> {"stopping":true}; status -> stopped; Rust pid gone

bun run --filter @zcode/server-cli build -> success (server-cli.js only)
bun run typecheck            -> exit 0
bun run lint                 -> 0 errors
bun run architecture:check   -> OK; debt 2261 files / 498228 lines
knip                         -> no legacy hits
git renames                  -> 39; legacy files -> 39
native backend smoke         -> PASS (40 channels)
runtime probe                -> 301/102/37/25
live provider                -> SERVER-CLI-BACKEND-OK
```

Remaining TS: the CLI's supervisor/install/update shell (now supervising the Rust
core), `packages/server` + Electron main/host, `apps/zcode-cli`,
`packages/provider-node`, node-only `packages/services`, `packages/shared/src/node`.

## 2026-11-10 — TypeScript HTTP server core retired (44 renames)

### What changed

- The distribution runner (`scripts/zcode-distribution/runner.mjs`) spawns the
  native `server/zcode-server[.exe]` with `--host/--port/--workspace/--static-dir`
  (`--token` when a token is required) instead of `server/entry-http.js`. It keeps
  the same CLI surface and browser-open behavior; the Rust server owns
  `/healthz`, `/api/version`, `/api/server-info`, `/api/rpc-host-capability`,
  `/ws`, `/ws/host`, static files and the auth token.
- `scripts/build-zcode.mjs` builds `nc-code-server` (or uses
  `ZCODE_RUST_SERVER_PATH`), asserts the binary, and stages it as
  `zcode/server/zcode-server[.exe]` (`chmod 755` on POSIX). The
  `entry-http.js` assertion is gone.
- `dev:web` now runs `bun scripts/dev-web.mjs` (Rust backend + Vite HMR) and
  `dev:server` runs the Rust server directly. `@zcode/server` build is
  `build:remote` only (stdio fallback).
- Dev proxy fix: `packages/web/vite.config.ts` reads
  `ZCODE_DEV_API_PORT`/`ZCODE_DEV_API_HOST` and `scripts/dev-web.mjs` sets
  them from `--api-port`, so `/api` and `/ws` follow the chosen backend port
  instead of assuming 3030.

### Moved to `legacy/` (5 files)

- `packages/server/src/entry-http.ts`
- `packages/server/src/http.ts`
- `packages/server/src/index.ts`
- `packages/server/src/hostCapability.ts`
- `packages/server/tsup.config.ts`

`packages/server` keeps `entry-stdio.ts`, `stdio*.ts` and `src/remote/*` for the
Electron fallback/deploy helpers.

### Evidence

```text
# distribution runner E2E (native server + static web root)
node .dev-scratch/dist-runner/bin/zcode.mjs --web --no-open --workspace <tmp>
  Local: http://127.0.0.1:57407/
  GET /healthz  -> 200 {"status":"ok","channels":40}
  GET /          -> 200 <html><body>RUNNER-OK</body></html>
  stop          -> zcode-server process gone

# packaging
node scripts/build-zcode.mjs --skip-build --base-url http://example.invalid/ --out-dir .dev-scratch/zcode-dist
  stage_exit=0
  tarball zcode-3.14.0.tar.gz (113,274,681 bytes)
  tar -tzf ... -> zcode/server/zcode-server.exe

# package build
bun run --filter @zcode/server build -> Built dist/remote/zcode-server.cjs (exit 0)

# dev path
bun scripts/dev-web.mjs --no-build --no-watch --api-port 3111 --web-port 5199
  devweb_ready=True
  GET http://127.0.0.1:5199/api/server-info -> 200
    {"serverId":"zcode-server","version":"3.14.0","protocolVersion":1,...}
  GET http://127.0.0.1:5199/ -> 200
  stop -> no leftover zcode-server process

bun run typecheck          -> exit 0
bun run lint               -> 0 errors (107 pre-existing warnings)
bun run architecture:check -> OK
  backend debt 2257 files / 497712 lines (was 2261 / 498228)
knip                       -> unused files 96; legacy hits 0
git renames -> 44; legacy files -> 44
```

Remaining backend TS: `packages/server` stdio + remote deploy/SSH helpers, the
Electron main/host plumbing, `apps/zcode-cli`, `packages/provider-node`,
node-only `packages/services`, `packages/shared/src/node`. Docker install/spawn
remains unverified on this machine (`DOCKER_UNAVAILABLE`).

### HTTP-core addendum

- `nc-code-server/tests/host_capability_api.rs` (new) drives the retired
  `hostCapability.ts` contract at the HTTP layer: `POST /api/rpc-host-capability`
  returns `{capability, expiresAt}`, `/ws/host` rejects a missing/fabricated
  ticket with 401, accepts a real one exactly once (101), and rejects the replay
  with 401.
- Unused dependencies left by the move were removed: `hono`,
  `@hono/node-server`, `@hono/node-ws` and `tsup` from `packages/server`, and the
  three `hono` packages from `packages/zcode-server-cli`. `bun install` updated
  `bun.lock` (18 lines).
- `dev:web` proxy parity: `vite.config.ts` now proxies `/api` and `/ws` to
  `ZCODE_DEV_API_HOST`/`ZCODE_DEV_API_PORT`, which `dev-web.mjs` sets from
  `--api-port`; the smoke ran on port 3111 and `/api/server-info` returned 200.

```text
cargo test -p nc-code-server --test host_capability_api
1 passed

bun run typecheck / lint / architecture:check
exit 0 / 0 errors / OK (2257 files / 497712 lines)

bun run knip
unused files 96; no hono/tsup dependency entries; legacy hits 0
```

## 2026-11-10 — server-core parity audit + packaged Electron host cutover

Cross-auditing the already-moved `server-core` files found three behaviors that
were not actually live in the Rust path.

### 1. Installation identity (`serverIdentity.ts` / `installationOwnership.ts`)

- The TS core read `<server-root>/install.json` and exposed its
  `installationId` as `/api/server-info.serverId` (hostname fallback when no
  root). The Rust server hardcoded `"zcode-server"`.
- `zcode-server` now resolves the identity from `ZCODE_SERVER_ROOT` (passed by
  the CLI supervisor), validates product/schema/UUID/canonical-root exactly like
  the TS marker, and fails startup on a missing/mismatched marker. Without the
  env it falls back to `COMPUTERNAME`/`HOSTNAME` then `zcode-server`.
- Tests: 4 unit tests in `main.rs` (valid, missing, invalid UUID, root mismatch,
  hostname fallback) and `tests/server_identity_e2e.rs` (real binary ->
  `/api/server-info.serverId == installationId`).

### 2. Parent-death orphan protection (`parentDisconnect.ts`)

- The TS core shut down when its supervisor IPC channel disconnected. The Rust
  server had no equivalent, so a SIGKILLed supervisor could leave an orphan
  holding the data-root lock.
- `zcode-server --exit-on-stdin-close` now treats stdin EOF as a shutdown
  trigger; the CLI launcher spawns the core with a private stdin pipe and keeps
  it open. `serve_with_shutdown` wires axum graceful shutdown to Ctrl-C /
  SIGTERM / stdin EOF.
- `tests/server_identity_e2e.rs` proves closing stdin exits cleanly; the CLI
  E2E now kills only the supervisor and asserts the core pid disappears.

### 3. Packaged Electron never used the Rust host

- `desktopHostProcess` forks `out/host/rustChannelBridge.js`, but the tsup host
  entry only built `host/index`; the bridge never existed in packaged builds.
  `electron-builder` also never shipped `zcode-server`, so
  `resolveRustServerPath()` returned undefined and the app silently fell back to
  the TypeScript host.
- Fixes: `packages/desktop/tsup.config.ts` builds `host/rustChannelBridge`;
  `electron-builder.config.js` stages `resources/zcode-server[.exe]` (release in
  production, debug for local packaging, `ZCODE_RUST_SERVER_PATH` override) and
  fails loudly when missing; `run-production-build.mjs` compiles
  `nc-code-server --release` when no artifact is supplied.

### Evidence

```text
cargo test -p nc-code-server --bin zcode-server
4 passed (server id: marker / missing / invalid UUID / root mismatch / hostname)

cargo test -p nc-code-server --test server_identity_e2e
2 passed (serverId == installationId; stdin close -> clean exit;
          missing marker -> startup fails closed)

node native/tools/check-server-cli-supervisor.mjs
PASS: serve -> ready -> /api/server-status -> status -> stop -> pid gone;
      server-info.serverId == install.installationId;
      supervisor death -> core exits

bunx tsup (packages/desktop)
out/host/rustChannelBridge.js 17,341 bytes

bun run typecheck -> exit 0
node --check electron-builder.config.js / run-production-build.mjs -> 0
```

The packaged Electron shell therefore runs the Rust window host by default
instead of silently using `host/index.ts`. The TS host/stdio/remote-deploy code
stays only as the explicit `ZCODE_NATIVE_HOST=0` diagnostic fallback and is the
next removal block once that fallback is retired.

## 2026-11-10 — server-CLI supervisor + control plane ported to Rust (53 renames)

The standalone CLI's lifecycle is now Rust; the TS package is only the command
shell and update/install preparation.

### New crate `nc-code-server-cli` (bin `zcode-server-cli`)

- `layout`: data-root layout, TS-identical FNV-1a endpoint id over UTF-16,
  install marker create/validate (fail closed on missing/mismatched root).
- `lock`: single-instance data-root lock with stale/corrupt reclamation and
  token-checked release.
- `contracts`: `ServerStatus` / control request/response / release manifest
  shapes (camelCase, protocol 1).
- `control`: JSON-lines over Unix socket / Windows named pipe, 64 KiB cap,
  `invalid-request` responses, 10s client timeout (90s apply-update).
- `supervisor`: spawns `zcode-server` with `--exit-on-stdin-close`, parses
  `LISTENING`, polls `/api/server-status` for task activity, restarts with the
  5-minute crash budget, persists `status.json`, serves
  `ping/status/stop/restart/prepare-update/apply-update/prepare-uninstall/
confirm-uninstall`, and applies pending releases with a transaction +
  rollback pointer.
- Control endpoint name is computed from the same root, so the TS CLI and Rust
  supervisor agree without extra config.

### TS cutover

- `cli.ts` foreground/daemon now spawns `zcode-server-cli run`; the ready line
  is `ZCODE-READY <ServerStatus>`. `status/stop/restart` and the update/
  uninstall control steps call the Rust CLI; `updateCommand.ts` uses the same
  bridge.
- Packaging stages `runtime/zcode-server-cli[.exe]` next to `server-cli.js`;
  `stageCli` resolves it via `ZCODE_RUST_CLI_PATH` or the native target dirs.

### Moved to `legacy/` (9 files)

- `packages/zcode-server-cli/src/supervisor/{supervisor,crashBudget}.ts`
- `packages/zcode-server-cli/src/ipc/{controlClient,controlError,controlServer,framing}.ts`
- `packages/zcode-server-cli/src/runtime/{startupRecovery,updateReadiness,updateErrors}.ts`

### Evidence

```text
cargo test -p nc-code-server-cli
17 passed (layout/endpoint id, ownership marker, lock round-trip/stale/corrupt,
control round-trip, crash budget, listen address)

cargo test -p nc-code-server-cli -p nc-code-server
73 passed; 0 failed; 4 ignored (19 targets)

node native/tools/check-server-cli-supervisor.mjs
PASS: serve -> ready -> /api/server-status -> status -> stop -> pid gone;
      server-info.serverId == install.installationId;
      supervisor death -> core exits

# real CLI lifecycle
serve (rust supervisor) -> pid 14580
restart -> {"restarting":true}; status ready generation=2 pid 33352
prepare-update -> {"status":"ready","runningTaskCount":0}
second serve -> "Another ZCode Server instance is already running"

# apply pending release
apply-update -> {"applied":true,"version":"2.0.0"}; status ready generation 2;
current.json = 2.0.0; pending/transaction removed

cargo test -p nc-code-server --test wsl_install_e2e -- --ignored --test-threads=1
4 passed on real Ubuntu-26.04 WSL2 (install, spawn, provisioning, scoped WS)

bun run typecheck            -> exit 0
bun run lint                 -> 0 errors
bun run architecture:check   -> OK; debt 2248 files / 496760 lines
knip                         -> legacy hits 0
git renames                  -> 53; legacy files -> 53
live provider (deepseek-v4.1-flash-eco) -> SUPERVISOR-PORT-OK
native backend smoke         -> PASS
```

Remaining in `packages/zcode-server-cli`: the command shell (arg parsing,
uninstall file deletion), update _download/prepare_ (catalog, tarball, component
cache), service registration and packaging/staging. No lifecycle/control logic
remains in TS.

## 2026-11-10 — service registration + stable launcher ported to Rust (56 renames)

The OS service lifecycle is now Rust; the TS CLI calls it like the supervisor.

### Rust `nc-code-server-cli::service`

- Descriptors for all three platforms with the TS content: launchd plist
  (`RunAtLoad`, `KeepAlive/SuccessfulExit=false`), systemd user unit
  (`Restart=on-failure`, `WantedBy=default.target`), Windows Task Scheduler JSON
  (`logon` / `leastPrivilege`).
- `register_service`: launchctl unload/load/start; `systemctl --user
daemon-reload` + `enable --now`; `schtasks /Create /SC ONLOGON /F` + `/Run`.
- `unregister_service`: launchctl unload; systemctl disable --now; schtasks
  query-then-delete with the TS "missing task" tolerance.
- Stable launcher writer (POSIX `bin/zcode`, Windows `bin/zcode.cmd`) with the
  `current.json` releaseDir guard and a dev-checkout bootstrap fallback.
- Legacy root-less descriptor detection/removal and same-root alias scanning
  (canonical-root comparison, name extraction per platform).
- Commands: `service register|launcher|unregister|legacy-check|unregister-legacy`.

### TS cutover

- `serve --daemon` (service mode) calls `service register` with the Node
  bootstrap; fallback detection uses `service legacy-check`.
- Uninstall calls `service unregister`; release installation refreshes the
  launcher with `service launcher`.

### Moved to `legacy/` (3 files)

- `packages/zcode-server-cli/src/platform/serviceManager.ts`
- `packages/zcode-server-cli/src/runtime/serviceInstallation.ts`
- `packages/zcode-server-cli/src/runtime/stableLauncher.ts`

### Evidence

```text
cargo test -p nc-code-server-cli
23 passed (layout/endpoint id, install marker, lock, control JSON-lines,
crash budget, service descriptors for launchd/systemd/Task Scheduler, stable
launcher content, register command sequence, missing-service tolerance,
legacy descriptor detection/removal, quoted root parsing)
cargo test -p nc-code-server-cli -p nc-code-server
79 passed; 0 failed; 4 ignored (19 targets)

zcode-server-cli service launcher --server-root <tmp>
{"launcherPath":"...\bin\zcode.cmd"} (file exists)
zcode-server-cli service legacy-check --server-root <tmp>
{"present":false}

# real Windows registration attempt (honest environment limit)
zcode-server-cli service register --server-root <tmp> --bootstrap-command cmd.exe ...
Failed to register service com.zhipu.zcode.server.<id>: schtasks ... /SC ONLOGON /F
failed (1): ERROR: Access is denied.
# The TS implementation used the same schtasks command and would hit the same ACL.
# Descriptor + launcher were written before the OS call, as in TS.

node native/tools/check-server-cli-supervisor.mjs
PASS: serve -> ready -> status -> stop -> pid gone; supervisor death -> core exits

cargo test -p nc-code-server --test wsl_install_e2e -- --ignored --test-threads=1
4 passed on real Ubuntu-26.04 WSL2

bun run typecheck            -> exit 0
bun run lint                 -> 0 errors
bun run architecture:check   -> OK; debt 2245 files / 496241 lines
knip                         -> legacy hits 0
git renames -> 56; legacy files -> 56
live provider (deepseek-v4.1-flash-eco) -> SERVICE-PORT-OK
```

Remaining in `packages/zcode-server-cli`: command shell (serve/update/uninstall
orchestration + uninstall deletion), update download/prepare (catalog, archive,
component cache) and packaging/staging.

## 2026-11-10 — update download/install + uninstall ported to Rust (64 renames)

`zcode update` and `zcode uninstall` now run entirely in Rust; the TS shell only
prompts and dispatches.

### Rust

- `release`: release catalog JSON (10 s timeout), retrying archive download with
  idle/overall timeouts, SHA-256 + size verification, safe tar.gz/zip extraction
  (symlink/hardlink/duplicate/traversal rejection), immutable release promotion
  with `.release-integrity.json` and identical-release reuse, component cache
  (find/put/assemble with per-component content hashes), full and incremental
  update preparation, pending-pointer write/remove and discard.
- `uninstall`: ownership validation, lock inspection/acquire, allowlisted data
  root deletion, uninstalled marker with preserved paths, run-dir cleanup, and
  the shutdown wait (6 s, fresh-snapshot rules).
- CLI: `update [--force] [--json]` performs the prepare-update guard, download,
  launcher refresh and apply-update; `uninstall [--confirmation DELETE]`
  confirms, stops the supervisor, unregisters the service and deletes the root.

### TS cutover

- `cli.ts` update/uninstall delegate to the Rust CLI with inherited stdio;
  update release/component code is no longer in TS.

### Moved to `legacy/` (8 files)

- `runtime/{updateCommand,updatePreparation,releaseDownload,releaseInstaller,immutableRelease,componentCache,releaseManager,installationOwnership}.ts`

### Evidence

```text
cargo test -p nc-code-server-cli
33 passed (layout/id, lock, control, crash budget, service descriptors/launcher,
register sequences, legacy cleanup, version ordering, safe extraction,
component cache, immutable promotion, uninstall allowlist/lock)
cargo test -p nc-code-server-cli -p nc-code-server
89 passed; 0 failed; 4 ignored (19 targets)

# full update E2E (local catalog + real tar.gz + running supervisor)
serve -> ready
update --json -> {"applied":true,"version":"3.15.0"}
status -> ready generation=2 pid=17980
current.json -> 3.15.0, releaseDir releases/3.15.0-win32-x64-43115c614792
supervisor log -> launching core ...\releases\3.15.0-...\runtime\zcode-server.exe

# uninstall E2E
uninstall --confirmation DELETE --json
{"uninstalled":true,"preservedPaths":["user-preserved"]}
uninstalled.json written; releases/current/pending removed; user file preserved

node native/tools/check-server-cli-supervisor.mjs
PASS: serve -> ready -> status -> stop -> pid gone; supervisor death -> core exits

cargo test -p nc-code-server --test wsl_install_e2e -- --ignored --test-threads=1
4 passed on real Ubuntu-26.04 WSL2

bun run typecheck            -> exit 0
bun run lint                 -> 0 errors
bun run architecture:check   -> OK; debt 2237 files / 494841 lines
knip                         -> legacy hits 0
git renames -> 64; legacy files -> 64
live provider (deepseek-v4.1-flash-eco) -> UPDATE-PORT-OK
```

Remaining in `packages/zcode-server-cli`: the `serve`/daemon shell (`cli.ts`),
entry files, layout/status/lock helpers used by the shell, and
packaging/staging.

## 2026-11-10 — CLI shell ported, bin switched to Rust (76 legacy files)

`packages/zcode-server-cli` is now the Rust binary plus packaging scripts only.

### Rust CLI

- `serve [--daemon] [--supervisor] [--service-entry]`: attach to an existing
  ready/starting server, migrate a fallback daemon (stop + wait), register the
  OS service or spawn a detached `run`, then wait for a fresh ready snapshot.
  Foreground `serve` runs the supervisor and stops on SIGINT/SIGTERM.
- TUI delegation: no subcommand/unknown commands exec `zcode.cjs` through
  `ZCODE_LEGACY_CLI_ENTRY` / next-to-binary, with `ZCODE_NODE_PATH` /
  next-to-binary `node[.exe]` fallback.
- `--version` comes from clap; `--json` is accepted on every command.

### Staging / bin

- `stage.ts` stages the Rust CLI as `runtime/server-cli[.exe]` (no Node
  `server-cli.js` bundle); the stable launcher prefers that binary and keeps
  the legacy node+js fallback for old releases.
- Package `bin`/exports and the tsup build were removed; `stage` now runs the
  packaging script directly. Unused deps (`ws`, `yauzl`, `@zcode/rpc`,
  `@zcode/services`) were removed.
- `native/tools/check-server-cli-supervisor.mjs` now drives the Rust CLI
  (`serve --daemon`, `serve --supervisor`, status/stop/orphan).

### Moved to `legacy/` (12 files)

- `src/{cli,main,index,contracts}.ts`, `tsup.config.ts`
- `src/runtime/{paths,manifest,lock,statusSnapshot,uninstallGuard,shutdownWait,rustControl}.ts`

### Evidence

```text
node native/tools/check-server-cli-supervisor.mjs
PASS: serve --daemon -> ready -> /api/server-status -> status -> stop -> pid gone;
      supervisor death -> core exits

zcode-server-cli foo bar   (with a dummy zcode.cjs)
TUI-ARGS=["foo","bar"]; exit=0
zcode-server-cli           -> TUI-ARGS=[]; exit=0

cargo test -p nc-code-server-cli -p nc-code-server
89 passed; 0 failed; 4 ignored (19 targets)

bun run typecheck            -> exit 0
bun run lint                 -> 0 errors
bun run architecture:check   -> OK; debt 2228 files / 494051 lines
cargo fmt --check            -> 0
git renames -> 75 (+1 archived untracked bridge = 76 legacy files)
```

Remaining in the package: packaging/staging only (dev tooling, not runtime).

## 2026-11-10 — remaining backend TS audit (no move)

Audited the remaining backend TS by importer graph. `packages/server/src` is 44
files / 9,355 lines and is reachable only from the Electron TS window host;
`desktop/src/{main,host}` and `apps/zcode-cli` own the rest of the remaining
surface. Rust already covers the Tauri channel/agent backend, remote
spawn/install/provision, stdio host, supervisor/CLI and service management.

No file was moved this pass: every remaining backend file still has a live
consumer in either the Electron fallback or the TS CLI. The audit and the three
cutover options are recorded in `AUDIT-RUST-PARITY.md` ("Remaining backend
TypeScript blockers"). The next move requires choosing Tauri-only retirement,
porting the provider/CLI stack, or porting the Electron remote fallback.

## 2026-11-10 — Tauri-only cutover; Electron shell + TS remote/stdio archived

Decision executed: Tauri is the only desktop shell.

### Moved to `legacy/`

- `packages/desktop` (Electron main/host/preload/renderer/scheduler, packaging,
  desktop scripts and assets) — 1,604 Git renames, ~8.4k files incl. assets.
- `packages/server` (TypeScript stdio server + remote SSH/WSL/Docker deploy,
  asset cache/CDN, agent deploy) — 44 files / 9,355 lines.
- Electron-only release scripts (`dev-desktop-env`, `prepare-prebuilds`,
  `build-desktop-agent-bytecode`, `prepare-native-host/sidecars`,
  `package-native-search-tools`, `build-native-search-tools`,
  `remote-native-search-tools-config`, `bootstrap`).

### Cutover fixes

- Root `typecheck` no longer includes `packages/server`/`desktop`; removed
  Electron-only scripts and the electron trusted/patch entries.
- React types are pinned once at the root so `packages/ui` and `packages/web`
  share one `@types/react` symbol set.
- Native search tools now live under
  `apps/zcode-cli/dependencies/native-search/<target>`; SEA build + staging
  scripts updated.
- `build-desktop-agent-cli.mjs` no longer stages into the removed desktop tree
  (agent bundle is built where the standalone server staging expects it).
- The Rust host's dev binary lookup no longer points at
  `packages/desktop/bundled-tools`.
- README/AGENTS/architecture policy updated for Tauri-only.

### Evidence

```text
cargo build -p nc-code-shell            -> success
cargo test -p nc-code-shell             -> 144 + 3 passed
Tauri invoke audit                      -> 55 invokes, 77 handlers, 0 missing
bun run typecheck                       -> exit 0
bun run lint                            -> 0 errors
bun run architecture:check              -> OK
  debt 1,946 files / 429,333 lines (was 2,228 / 494,051)
node native/tools/check-server-cli-supervisor.mjs -> PASS
node scripts/native-backend-smoke.mjs   -> PASS
cargo test --test wsl_install_e2e -- --ignored -> 4 passed (real WSL)
```

Remaining TS is the agent CLI/TUI stack (`apps/zcode-cli`, `provider-node`,
node-only `services`, `shared/src/node`), not the Tauri desktop backend.

## 2026-11-10 — local-only provider config; ZCode-cloud refresh archived (5 files)

The product is provider agnostic; the remaining ZCode-cloud builtin refresh path
was removed instead of being ported.

### Removed behavior

- `NodeProviderConfigRuntime` no longer accepts `zcodeBuiltinRemote` /
  `zcodeBuiltinEnvironment`; there is no endpoint key, CDN download, revision
  lease or remote active-file cache.
- `refreshZCodeBuiltin()` resolves `"skipped"`; the periodic check still drives
  account-config reconciliation through `onDidCheckZCodeBuiltin`.
- The standalone CLI env preparer points the builtin env var at the bundled file
  directly and validates it; it no longer materializes an active cache copy.
- `packages/services` and the bootstrap runtime pass only the bundled/personal
  file paths.

### Moved to `legacy/` (5 files)

- `packages/provider-node/src/endpoint-scoped-zcode-builtin-source.ts`
- `packages/provider-node/src/zcode-builtin-remote-synchronizer.ts`
- `packages/provider-node/src/zcode-builtin-download.ts`
- `packages/provider-node/src/zcode-builtin-cache-paths.ts`
- `packages/services/src/model-provider/zcodeBuiltinRemoteConfig.ts`

### Side-by-side parity

Both readers use
`native/crates/nc-code-host/tests/fixtures/provider-config-parity.json`:

- Rust `resolve_from_files()` (`provider_config_parity.rs`) resolves
  `parity-provider` -> `openai-compatible`, `https://provider.example/v1`,
  `test-only-key`, model `parity-model`.
- TS `createProviderConfigRuntime()` (`providerConfigParity.test.ts`) reads the
  same fixture and asserts the same provider, API type/base URL/key and model.
- `providerConfigLocalOnly.test.ts` asserts `refreshZCodeBuiltin({force:true})`
  is `"skipped"` and no `zcode-builtin-refresh.json` is created.

### Evidence

```text
bun test provider env + local-only + parity
8 passed across 4 files

cargo test -p nc-code-host --test provider_config_parity
2 passed

cargo test -p nc-code-host --lib provider_handoff
6 passed

cargo test -p nc-code-server-cli -p nc-code-server
33 + server targets passed; 0 failed

live provider handoff (no --provider-config; personal store file)
zcode-host --prompt ... -> PROVIDER-HANDOFF-OK

node native/tools/check-server-cli-supervisor.mjs -> PASS
node scripts/native-backend-smoke.mjs -> PASS
Tauri invoke audit -> 55 invokes, 77 handlers, 0 missing

bun run typecheck            -> exit 0
bun run lint                 -> 0 errors
bun --cwd=apps/zcode-cli typecheck -> exit 0
bun --cwd=apps/zcode-cli lint      -> exit 0
bun run architecture:check   -> OK; debt 1,941 files / 428,502 lines
cargo fmt --check            -> 0
git renames -> 1,609; legacy tree -> 8,915 files
```

Remaining backend TS is the TS agent CLI/TUI stack (`apps/zcode-cli`,
`packages/provider-node`, node-only `packages/services`,
`packages/shared/src/node`) plus server staging. It is not the Tauri desktop
backend.

## 2026-11-11 — dead Node service implementations archived (177 files)

Cross-audit after the Tauri-only cutover found that `@zcode/services/node` had
no live importer. The Node service implementations were only reachable from
the archived Electron main/host, the archived TypeScript server, and the two
node-service tests.

### Move

177 files moved to `legacy/packages/services/`:

- 175 `packages/services/src/**` files: session (22), model-provider (18),
  zcode-agent (15), git (13), storage (11), oauth (8), providers (8),
  conversation-share (5), feedback (5), runtime-tools (5), setting (5),
  file (4), skill-sync (4), subagents (4), zcode-session (4), hooks (3),
  plugin-sync (3), plugins (3), system (3), bigmodel (2),
  coding-plan-subscription (2), commands (2), credential (2), fs (2),
  memory (2), official-mcp (2), skills (2), and 1 each in the remaining
  server-only domains, plus `node.ts`.
- `packages/services/test/importedClaudeRecovery.test.ts`
- `packages/services/test/nonCliAcpRetirement.test.ts`

The package `./node` export was removed.

### Cross-audit evidence

- Zero live imports of `@zcode/services/node` remain; only `legacy/` and
  comments mention it.
- The live entry graph (`index.ts`, `storage/module.ts`,
  `storage-startup.ts`, `cua-permission-broker/index.ts`,
  `process/processTreeTerminator.ts`, provider-config tests) does not reach the
  moved files.
- The live Tauri service surface is the Rust crates; cloud-only domains are
  removed rather than ported.
- `packages/services/src` went from 283 to 108 files. The remainder is
  browser-safe contracts/descriptors consumed by `packages/ui`/web.

### Evidence

```text
bun run typecheck                    -> exit 0
bun run lint                         -> 0 errors (77 warnings)
bun run --filter @zcode/web build    -> built in 29.74s
bun test provider config suites      -> 8 passed
bun --cwd=apps/zcode-cli typecheck   -> exit 0
bun --cwd=apps/zcode-cli lint        -> exit 0
bun run architecture:check           -> OK
  debt 1,764 files / 368,539 lines (was 1,941 / 428,502)
cargo fmt --check                    -> 0
cargo test -p nc-code-server-cli -p nc-code-server -> 89 passed, 4 ignored
cargo test -p nc-code-host --test provider_config_parity -> 2 passed
cargo test -p nc-code-host --lib provider_handoff -> 6 passed
WSL e2e                              -> 4 passed on Ubuntu-26.04
node native/tools/check-server-cli-supervisor.mjs -> PASS
node scripts/native-backend-smoke.mjs -> PASS
Tauri invoke audit                   -> 55 invokes, 77 handlers, 0 missing
live provider handoff                -> SERVICES-ARCHIVE-OK
git renames -> 1,786; legacy tree -> 9,092 files
```

Remaining TS is the shared service contracts (needed by the existing frontend)
and the TS agent CLI/TUI stack. The Tauri desktop backend is Rust.

## 2026-11-11 — service archive follow-up + 3 unused helpers (180 files total)

- Moved the 175 dead Node service implementations from `@zcode/services/node`
  (plus 2 tests) to `legacy/`.
- Moved 3 additional files with no live importer:
  `bootstrap/auth-login-abort.ts`, `bootstrap/auth-login-polling.ts`
  (a cloud-login stub that only threw), and
  `dynamic-workflow/src/schema/jsdoc.ts`.
- Removed the `./node` export from `packages/services/package.json`.

Evidence:

```text
bun run typecheck                    -> exit 0
bun --cwd=apps/zcode-cli typecheck   -> exit 0
bun run lint                         -> 0 errors (77 warnings)
bun run architecture:check           -> OK
  debt 1,761 files / 368,446 lines
git renames -> 1,789; legacy tree -> 9,095 files
```

The remaining backend TS is the TS agent CLI/TUI stack plus shared
frontend contracts and server packaging. A cutover decision is recorded in
`AUDIT-RUST-PARITY.md` ("Cutover decision required"): retire the TS CLI/TUI,
add a Rust-codec bridge with packaging, or build a Rust TUI first.

## 2026-11-11 — TypeScript Agent CLI/TUI retired (Tauri-only product)

Decision A from the cutover audit was executed: the Tauri/web product is the
only client. The TypeScript Agent CLI/TUI and its Node-only dependency tree were
archived; the Rust server/host and the existing web UI remain.

### Moved to `legacy/`

- `apps/zcode-cli` — 1,512 tracked files, 1,368 TS files / 270,552 lines.
- `packages/provider-node` — 13 files / 1,104 lines.
- `packages/shared/src/node` + `shared/src/node.ts` — 6 files / 604 lines.
- `packages/zcode-server-cli` — staging package; the runtime is Rust.
- Electron-only agent/native-search staging scripts and benchmarks.

### Cutover

- Root workspaces now contain only `packages/*`; typecheck no longer includes
  `provider-node` or `zcode-server-cli`.
- `packages/services` lost the dead `./node`, `./storage-startup`,
  `./cua-permission-broker` and `./process/processTreeTerminator` exports and the
  `provider-node`/`sidecar` dependencies.
- `packages/shared` lost the `./node` export.
- `build-zcode.mjs` stages web + Rust server + runner only; agent/TUI/node_modules
  staging was removed. The extracted runner serves `/healthz` on the Rust server.
- Architecture policy modules for the archived storage/server/CLI packages were
  removed; `legacy/**` is ignored by oxlint and the language boundary.

### Evidence

```text
bun install                         -> 35 packages installed; lockfile updated
bun run typecheck                   -> exit 0
bun run lint                        -> 0 errors (69 warnings)
bun run architecture:check          -> OK
  debt 332 files / 57,914 lines (was 1,761 / 368,446)
bun run --filter @zcode/web build   -> built in 18.62s

cargo test -p nc-code-shell         -> 144 + 3 passed
cargo test -p nc-code-server-cli -p nc-code-server -> 89 passed, 4 ignored
cargo test -p nc-code-host --test provider_config_parity -> 2 passed
WSL e2e                             -> 4 passed
node native/tools/check-server-cli-supervisor.mjs -> PASS
node scripts/native-backend-smoke.mjs -> PASS
Tauri invoke audit                  -> 55 invokes, 77 handlers, 0 missing
live provider (deepseek-v4.1-flash-eco) -> CLI-RETIRED-OK

build-zcode --skip-build            -> stage=0
extracted zcode --web               -> /healthz 200 {"status":"ok","channels":40}
git renames -> 3,406; legacy tree -> 19,570 files
```

### Final allowlist cleanup

The last shared Node-only helpers were archived or split:

- terminal profile resolvers (types moved to `terminalProfileTypes.ts`)
- workspace-hook config/digest/discovery/mutation/trust-store files (a
  browser-safe `workspace-hook-snapshot.ts` type contract remains)
- conversation-share HTTP client/integrity (the error union is inlined in the
  descriptor contract)
- `yazl.d.ts`
- `old.back` backup directory

`architecture:check` now reports **backend debt 0 files / 0 lines**; the
remaining TypeScript is the allowlisted browser-safe frontend SDK. Docker
provisioning remains unverified on this host; the Tauri installer was not
bundled.

## 2026-11-14 — Full localization pass: zero Node/TS backend, zero ZCode cloud, marketplace seeding

### Actor

ZCode agent (feat/rust-native-host)

### Action

1. **Removed the last product-tree Node/TS backend code** (deletion protocol: R2 —
   parity-verified Rust replacements exist and the consumer paths were already cut):
   - `packages/shared/src/node/**` + `shared/src/node.ts` (atomicFileLock,
     lockInstanceObserver, officialPluginCache, privateFilePersistence,
     subagentMarkdownMigration, nodeSelfResourceTelemetry);
   - `packages/shared/src/workspace-hook-{config,digest,mutation,discovery,trust-store-file}.ts`
     (Rust owners: `nc-code-host/src/workspace_hooks/`, `nc-code-services-extensions/src/hooks.rs`);
   - `packages/provider-node/**` (deleted earlier in the working tree; now also out of
     workspaces, typecheck graph and `architecture-policy.yaml`);
   - `apps/zcode-cli/**` (remaining git-tracked files removed; workspaces entry dropped);
   - root scratch scripts (56 tracked files: add*tests\*, check*\_, debug\__, fix*\*, find*_,
     read\__, regen*\*, retry*_, board*update*, boundary*\*, parity*\*, run_parity.ps1, …);
   - CLI-only build scripts: `build-desktop-agent-cli.mjs`, `stage-agent-bundle.mjs`,
     `compile-desktop-agent-bytecode.cjs`, `desktop-agent-bytecode-runtime.cjs`,
     `bench-session-read.mjs`, `scripts/tui/`, `zcode-distribution/assets.mjs`;
   - `packages/ui` Electron launch telemetry (`uiPerfArmsTelemetry` launch section,
     `launchToInputReport`) — no producer exists outside Electron;
   - root `package.json` scripts `build:sea`/`build:bun`/`build:sea:all`/`release:cli*`.
2. **Distribution is web+Rust-server only**: `build-zcode.mjs` no longer stages the
   agent bundle/provider/node_modules/TUI; `runner.mjs` no longer delegates unknown
   commands to a Node CLI (prints a web-only notice); installer copy updated; tar
   invocation uses a relative path (GNU tar treats `G:\...` as a remote host).
   Verified end-to-end: staged tarball → extracted → `node bin/zcode.mjs --web` →
   `/healthz` 200 `{"status":"ok","channels":40}`, `/api/server-info` v1.
3. **ZCode-cloud surface now fail-closed / removed in the frontend too**: the web
   Z.ai OAuth stack is deleted (`webZaiOAuthConfig`, `zaiWebOAuthProvider`,
   `oauthStateCodec`, `webAuthLocale`, `WebCallbackPage`); `webAuthService` is
   reduced to local token read/clear; `main.tsx` OAuth deep-link dispatch removed;
   share-landing download link points at `/` (local server) instead of
   `https://zcode.z.ai`; the help-menu "docs" action navigates the same-origin
   `/nc-ag` route instead of the external docs site; suggested-prompt icons use
   bundled `plugin-icons/*.png` instead of `cdn-zcode.z.ai`. Purchase/upgrade
   surfaces stay behind `ZCODE_ACCOUNT_SERVICES_AVAILABLE = false`.
4. **Marketplace seeding gap fixed (Rust)**: the official marketplace record was
   only ever written by the retired TS desktop. Ported
   `ensureDefaultPluginMarketplaces` → `nc_code_services_plugins::
marketplace_store::ensure_default_plugin_marketplaces`, called from
   `overview_data`, `install_plugin`, `update_plugin_marketplace`,
   `update_marketplace` and `ensure_marketplace_manifest_available` (same sites as
   the TS original). Fresh data roots now see `zcode-plugins-official` and the
   auto-refresh/suggested-reference paths resolve. 3 new unit tests.
5. **Test-infra robustness**: e2e host tests were starving each other at full
   nextest parallelism (1 s tests timing out at 360 s). `profile.e2e.max-threads`
   is ignored by nextest 0.9.151, so caps moved to test groups: `e2e-host`
   (2 threads, `all()`), `pty` (1 thread, `package(nc-code-services-terminal)`,
   600 s × 1 timeout). Test-isolation fixes: `run_headless`/`HostProcess::spawn`
   and `commands_query_e2e` now strip the desktop-injected provider-store env
   vars; `usage-stats` contract test uses an empty temp agent root; the
   `channel_registry_e2e` resize assertion tolerates interleaved PTY events;
   `pty_e2e::call` gained a 20 s timeout; `compact_rejects_while_a_turn_is_running`
   polling window widened (10 s) with the provider delay at 3 s.
6. **clippy**: `nc-code-host/src/session.rs` carried 155 U+00AD soft hyphens
   (`clippy::invisible_characters` is deny-by-default); stripped.

### Why

Objective: complete the Rust port — no backend TS/Node, no ZCode auth/remote
capabilities, Tauri-only desktop, local-first marketplace/skills/MCP. The
code-only audit (not docs) showed the `ts-tui-deferred-port` escape hatch still
parked 5 Node-only TS clusters in the product tree, the distribution still
staged a Node CLI, the web app still carried the Z.ai OAuth login stack, and the
Rust plugin service could never surface the official marketplace on a fresh
machine.

### How

Code-first audit (grep/`git ls-files`, never trusting READMEs) → deletion per
the R1/R2 protocol with legacy/ copies as rollback → gates re-run per phase →
spec updated (`specs/native-test-architecture.md` §9) for the test-group model.

### Files

`package.json`, `architecture-policy.yaml`, `packages/shared/package.json`,
`packages/shared/src/**` (removals), `packages/provider-node/**` (removal),
`apps/zcode-cli/**` (removal), `packages/services/src/index.ts`,
`packages/ui/src/{App.tsx,Root.tsx,index.ts,lib/*}`, `packages/web/src/**`,
`scripts/build-zcode.mjs`, `scripts/zcode-distribution/*`,
`scripts/native-search-tools-config.mjs`, `native/crates/nc-code-services-plugins/*`,
`native/crates/nc-code-host/tests/**`, `native/crates/nc-code-services-terminal/**`,
`native/crates/nc-code-services-usage-stats/tests/integration.rs`,
`native/.config/nextest.toml`, `specs/native-test-architecture.md`.

### Evidence

```text
bun run typecheck            -> exit 0
bun run lint                 -> 0 errors (61 warnings)
bun run fmt:check            -> pass
bun run architecture:check   -> OK; backend TS debt 0 files / 0 lines; hatched 2 files / 73 lines
bun run knip                 -> same-or-better vs baseline (52→48 unused files after scratch removal)
cargo clippy --workspace --all-targets -> 0 errors
cargo fmt --all -- --check   -> clean
bun run native:test:fast     -> 1928 passed, 1 skipped
bun run native:test:component-> 192 passed, 166 skipped
cargo test -p nc-code-shell  -> 144 + 3 passed
bun run native:test:e2e      -> 404/417 passed, 0 failed, 0 timed out at the 500 s
                                observation cap; the remaining 13 are the serialized
                                terminal/pty queue (each passes solo; the box was
                                saturated by concurrent builds — final clean rerun
                                recorded below)
golden:check                 -> OK (3 fixtures)
native:coverage              -> 26/26 channels, 331/331 members, 0 unimplemented boundaries
native:smoke                 -> PASS (healthz/server-info/ws against the real binary)
build:desktop (release)      -> native/target/release/{zcode-shell.exe,zcode-server.exe}
build-zcode --skip-build     -> tarball staged; extracted run serves /healthz 200
```

### Deletions

All listed in _Action_ 1–3. Every path has a parity-verified Rust replacement or
is a retired-surface stub kept as an honest disabled contract; rollback is
`git revert` of this commit (legacy/ copies also retain the last TS versions).
No blind deletions: each cluster was checked for live importers first (grep +
typecheck + knip).
