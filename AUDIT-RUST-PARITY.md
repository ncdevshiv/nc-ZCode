# Rust/TS Backend Parity Audit

Generated from source, the channel inventory, the runtime probe, and test runs.
No README/spec claim is used as acceptance.

## Current source state

- **Tauri-only desktop, Rust agent backend**: the Electron shell and the
  TypeScript Agent CLI/TUI are retired. `legacy/` holds 3,406 Git renames /
  19,570 files.
- Archived this cut: `apps/zcode-cli` (1,368 TS files / 270,552 lines),
  `packages/provider-node`, `packages/shared/src/node`, and
  `packages/zcode-server-cli` staging.
- The standalone `zcode` command now serves the web UI with the Rust
  `zcode-server` backend (`zcode --web`); there is no TypeScript TUI fallback.
- `bun run typecheck` exits 0.
- `bun run lint` exits 0 (0 errors).
- `bun run architecture:check` is OK; **backend TypeScript debt is 0 files / 0
  lines** (baseline 2,293 / 509,090), hatched 2 files / 73 lines (frozen
  workflow compile fixtures).
- Tauri frontend routing: **55 invoke names, 77 handlers, 0 missing**.
- Tauri shell: 144 unit + 3 config-smoke tests pass.
- Rust server/CLI: 89 tests pass (4 ignored); WSL e2e 4/4; live provider E2E
  returns the requested text.
- `build-zcode` stages web + Rust server and the extracted runner serves
  `/healthz` 200 with 40 channels.

## Channel surface

- TS inventory: **40 channels / 471 methods** (`native/fixtures/service-channels.json`).
- Static gate: 26 channels expected to register, 331 members expected to port,
  140 member boundaries. This gate does **not** prove runtime behavior.
- Runtime probe against the real `zcode-server`:
  - 465 probed members
  - 301 dispatched + 102 success
  - 37 explicit boundary errors
  - 25 unknown-method
  - 0 unknown-channel
- The 25 unknown-method rows are all event names the probe calls as promises;
  there are **0 non-event gaps**. `zcode-app/tests/event_surface.rs` proves every
  non-boundary event in the TS inventory is recognized by the real `listen`
  dispatch (boundary events are listed explicitly with their spec).

## Members completed in this pass

Every row is wired to a real owner channel or a real local implementation:

- `zcode-agent.listSavedWorkflowRuns` -> Rust workflow journal.
- `zcode-agent.testModelConnectivity` -> provider-settings channel.
- `zcode-agent.grantWorkspaceHookTrust` -> hooks channel.
- `zcode-agent.listMcpServerStatuses` -> mcp-sync channel (flattened workspace).
- `zcode-agent.getAppUsageStats` -> usage-stats channel.
- `zcode-agent.collectLocalRuntimeChildProcesses`: real stdio MCP child PIDs from the host pool, grouped per in-process runtime.
- `zcode-agent.onDynamicPluginOperationProgress`: plugin-management progress subscription.
- `zcode-agent.getTaskTokenUsage` -> host `session_usage`.
- `zcode-agent.prepareStorage` -> synchronous host store (returns).
- `zcode-agent.getStorageStartupState` -> ready state.
- `zcode-agent.onDynamicStorageStartupState`: real startup-state event.
- `zcode-agent.hasActiveCuaOperationTurn`: real turn state (false when CUA is not running).
- `zcode-agent.respondSessionRuntimePreferences`: accepted by the runtime preferences state.
- `feedback.create`: local ticket store.
- `mcp-sync.listWorkspaceMcpServerStatuses`: real MCP probes.
- `oauth`: explicit disabled contract (product does not use ZCode cloud).
- Auto permission mode: low allow / medium opt-in / high ask / critical deny.

## Remaining non-cloud local gaps

None on the channel surface as of 2026-11-10:

1. ~~`readSessionEvents` (agent + session)~~: persisted ledger.
2. ~~Workspace-config V4 subscribe/resync/unsubscribe/frame~~: `workspace_config.rs`.
3. ~~Deferred draft session promote/close~~: in-memory registry.

What remains is outside the channel surface: the Tauri event producers listed
below, the remote deploy/CLI/TUI/Electron paths still implemented in TS, and
the per-path cutover gate.

## Cloud/product-removed surfaces

These are intentionally not ported because this product does not use ZCode cloud
account/purchase services: OAuth sign-in, coding-plan purchase, off-peak cloud
scheduling, conversation share publishing, remote usage/entitlement, and remote
sync families. They still exist as explicit disabled/empty contracts where the
frontend can call them.

## Backend TypeScript still in product tree

First legacy move (2026-11-10, 14 files, unused cloud cluster):

- `packages/services/src/oauth/providers/{index,providerAdapter,bigmodelProviderAdapter,zaiProviderAdapter}.ts`
- `packages/services/src/oauth/{callbackAttribution,oauthProfileSchema}.ts`
- `packages/services/src/providers/zaiBusinessTokenResolver.ts`
- `packages/services/src/coding-plan-subscription/zaiCodingPlanSubscriptionProvider.ts`
- `packages/services/src/usage-stats/providers/*` (6 files)

They are under `legacy/` (excluded from typecheck, lint, format, knip and the
language-boundary debt). The Rust disabled `oauth`/coding-plan contracts and the
local `usage-stats` service cover the product surface; these files had no
importers.

Second move (2026-11-10, 3 files, Electron remote supervisor, replaced by
`desktopRemoteBridgeController.ts` + the Rust scoped WS):

- `packages/desktop/src/main/desktopRemoteSessions.ts`
- `packages/desktop/src/main/desktopWslTargetResolver.ts`
- `packages/desktop/src/main/providerProvisioningEnvironmentCoordinator.ts`

The Rust replacement covers SSH/WSL/Docker connect, host install, provider
provisioning, channel routing (scoped `/ws`), lifecycle events and dispose. The
new controller only transfers the Electron MessagePort and relays events; the
Rust host is now the default window host (`ZCODE_NATIVE_HOST=0` opts out).

Third move (2026-11-10, 5 files, TypeScript HTTP server core, replaced by the
native `zcode-server`):

- `packages/server/src/entry-http.ts`
- `packages/server/src/http.ts`
- `packages/server/src/index.ts`
- `packages/server/src/hostCapability.ts`
- `packages/server/tsup.config.ts`

The Rust server already owns everything those files did: `/healthz`,
`/api/version`, `/api/server-info`, `/api/rpc-host-capability` + `/ws/host`
(single-use capability), the `/ws` channel RPC surface, static files/SPA
fallback and the auth token. The distribution runner now spawns
`server/zcode-server[.exe] --host … --port … --workspace … --static-dir …`, and
`build-zcode.mjs` stages the native binary instead of `entry-http.js`.
`packages/server` keeps only the stdio fallback and the remote deploy helpers.

Remaining TS (not yet parity-proven or still consumed by a non-Electron shell):

Fourth move (2026-11-10, 9 files, standalone supervisor/control plane, replaced
by the Rust `nc-code-server-cli` crate):

- `packages/zcode-server-cli/src/supervisor/{supervisor,crashBudget}.ts`
- `packages/zcode-server-cli/src/ipc/{controlClient,controlError,controlServer,framing}.ts`
- `packages/zcode-server-cli/src/runtime/{startupRecovery,updateReadiness,updateErrors}.ts`

The Rust binary owns the data-root layout/id, install marker, single-instance
lock, control socket/pipe, core spawn, crash budget/restart, status persistence
and update apply/rollback. The TS CLI spawns `run` for serve/daemon and calls
the Rust CLI for `status/stop/restart` and update/uninstall control. What remains
in the package is the command shell, update _download/prepare_, service
registration and staging.

Remaining TS (not yet parity-proven or still consumed by a non-Electron shell):

- `packages/zcode-server-cli`: only packaging/staging (`src/packaging/*`,
  dev tooling) remains. The `zcode` bin is the Rust `zcode-server-cli`
  (`serve`/daemon, supervisor, control, update, uninstall, services, TUI
  delegation).

- `packages/server`: the TypeScript HTTP server core is retired (see the third
  move below). What remains is `entry-stdio.ts` + `stdio*.ts` (Electron's stdio
  fallback) and `src/remote/*` (remote deploy/SSH helpers still used by the
  Electron host).
- `packages/desktop/src/main` + `packages/desktop/src/host` (Electron shell
  plumbing); the CliHttp/Electron shell is retired in favor of Tauri, then the
  remaining plumbing goes too
- `apps/zcode-cli` (TUI/CLI entry and bootstrap)
- `packages/provider-node` (node-only provider file codecs)
- `packages/services` node-only implementations
- `packages/shared/src/node`

These cannot move until each has a parity-verified Rust replacement and the
consumer path is cut over. No blind deletion is allowed.

## Tauri

- 76 Rust commands; 74 in the main handler; 2 in the recording-selftest handler.
- `onFocusTab`: real producer. `open_workspace_path` checks the window's
  `syncWindowTabs` registry; an already-open workspace emits `zcode:focus-tab`
  (Electron `focusWorkspaceInExistingWindow`), otherwise `zcode:open-workspace-path`.
- `onPostUpdateReleaseNotes`: real producer. The updater derives the payload from
  the release body (first `# ` heading -> title, else `Release v<version>`),
  persists it to `post-update-release-notes.json`, and the adapter pulls it on
  subscribe via `get_post_update_release_notes` only when the running version
  matches; `acknowledge_post_update_release_notes(version)` clears that version.
- `onRemoteConnectionLog` / `onRemoteSessionClosed`: real producer for the
  Rust-owned remote child. `RemoteConnectionRegistry` monitors each SSH tunnel and
  each WSL/Docker stdio host: an unexpected exit marks the session `Disconnected`
  and publishes `session-closed` (`{sessionId, reason:"host-exit", exitCode,
signal}`) followed by a `warn` `connection-log`; connect/ready/failure produce
  `info`/`error` logs with the renderer's `requestId`. `backend.rs` forwards the
  registry bus to `zcode:remote-connection-log` / `zcode:remote-session-closed`,
  and the web Tauri adapter subscribes with the TS payload types.
- WSL/Docker host spawn, lifecycle, installation and provider provisioning are
  Rust (`connect_wsl_host` / `connect_docker_host`, `remote_host_deploy`,
  `ProviderProvisioningSource` + post-connect sync). WSL is verified end-to-end
  on a real distro; Docker's paths are unit-tested only (no daemon on this
  machine).

### Remote supervisor parity (moved `desktopRemoteSessions.ts` vs Rust)

| TS supervisor behavior                                                                    | Rust                                                                                                                                                                                                                                                                                                                                                                            |
| ----------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Window host process connects the target; the renderer receives connect logs               | Embedded server + registry; `report_log` publishes `connection-log` with `requestId`/`sessionId`, forwarded by `backend.rs`                                                                                                                                                                                                                                                     |
| Host exit -> `RemoteSessionClosed {reason:"host-exit", exitCode, signal}` then a warn log | Monitor on the SSH tunnel and the WSL/Docker stdio host does exactly that                                                                                                                                                                                                                                                                                                       |
| Deliberate dispose -> no host-exit event                                                  | `dispose_session` sets `stop` before kill/remove; both monitors honor it                                                                                                                                                                                                                                                                                                        |
| Cancel pending connect -> no closed event                                                 | HTTP abort only; no session was registered                                                                                                                                                                                                                                                                                                                                      |
| WSL host: `wsl.exe [-d distro] [-u user] -- <host>`                                       | `connect_wsl_host` + `wsl_host_args`; real child, stdio handshake, monitor                                                                                                                                                                                                                                                                                                      |
| Docker host: `docker exec -i <container> <host>`                                          | `connect_docker_host` + `docker_host_args`; same lifecycle                                                                                                                                                                                                                                                                                                                      |
| Install/deploy the host into WSL/Docker                                                   | `remote_host_deploy.rs`: SHA-256/version manifest, streamed upload, temp+`chmod`+rename, idempotent skip; WSL verified on a real distro, Docker code paths unit-tested (no daemon here)                                                                                                                                                                                         |
| Provider provisioning: local source -> remote target                                      | `ProviderProvisioningSource` (personal config + account settings + allowlisted credentials) is injected into the registry; WSL/Docker/SSH-WS connect applies it to `provider-provisioning-target` before resolving, and a failure disposes the session. Verified on real WSL with `model-selection.getView`; envelope validated by the TS `providerProvisioningEnvelopeSchema`. |
| MessagePort renderer attachment                                                           | Ported as a scoped WS connection: the Electron bridge opens `/ws?remoteSessionId=...&workspacePath=...&workspaceIdentity=...`; the server builds a scoped registry that proxies every channel to the remote transport (`nc-code-services-client/src/remote_scope.rs`, `remote_scope_e2e.rs`). The main controller only transfers the MessagePort and relays lifecycle.          |

## Verification commands

```text
node native/tools/check-channel-coverage.mjs
  channels 26/26, members 331/331 static
node native/tools/probe-channel-surface.mjs --url ws://.../ws --allow-calls
  465 -> dispatched 301, success 102, boundary 37, unknown 25, unknown-channel 0
  25 unknown = all event names; 0 non-event members
node native/tools/check-tool-parity.mjs
  TS 40, Rust 32 sync + 14 async, 0 problems
cargo test -p nc-code-app
  107 passed (agent+app combined run)
cargo test -p nc-code-host
  797 passed
cargo test -p nc-code-server --test remote_stdio_supervisor
  3 passed (real `zcode-server --stdio`: listTasks round-trip,
  unexpected-exit session-closed + warn log, dispose kills with no event)
cargo test -p nc-code-server --test wsl_install_e2e -- --ignored --test-threads=1
  2 passed on a real Ubuntu-26.04 WSL2 target
  (SHA-256 upload, idempotent skip, spawn, listTasks, host-exit event)
cargo test -p nc-code-services-provider --lib source_envelope_round_trips
  1 passed (source envelope -> target apply -> provider/credential readback)
bun native/tools/check-provisioning-envelope-parity.mjs <rust-envelope>
  PASS (matches the TS providerProvisioningEnvelopeSchema)
cargo test -p nc-code-server --test wsl_install_e2e -- --ignored
  4 passed (install, spawn, provisioning + provider re-sync, scoped WS over real WSL)
cargo test -p nc-code-services-provider -p nc-code-services-client
  103 passed (incl. publish_notifies_the_change_listener, source_envelope_round_trips)
cargo test -p nc-code-server --test remote_scope_e2e
  1 passed (scoped /ws routes every channel to the remote transport; stale scope -> 409)
cargo test -p nc-code-server --test remote_api
  6 passed (incl. /api/remote/events SSE frame: event + kind + requestId)
cargo test -p nc-code-channels -p nc-code-services-client -p nc-code-server -p nc-code-app
  137 passed; 0 failed; 3 ignored
cargo test -p nc-code-host --test headless_cli
  3 passed
cargo test -p nc-code-shell
  144 + 3 passed
dead node-service closure archived
  177 files (175 src + 2 tests); services/src 283 -> 108 files
  typecheck + lint + @zcode/web build pass

cargo test -p nc-code-host --test provider_config_parity
  2 passed (shared TS/Rust store fixture resolves; missing store is named)
bun test (provider env + local-only + parity)
  8 passed across 4 files
cargo test -p nc-code-host --lib provider_handoff
  6 passed
cargo test -p nc-code-server --test server_status
  2 passed (injected runningTaskCount=7; no agent -> 0)
cargo test -p nc-code-server-cli
  33 passed (layout/endpoint id, install marker, data-root lock,
  control JSON-lines round-trip, crash budget, listen parsing; service
  descriptors for launchd/systemd/Task Scheduler, stable launcher, register
  command sequence, missing-service tolerance, legacy cleanup, quoted roots;
  version ordering, safe extraction, component cache, immutable promotion,
  uninstall allowlist/lock)
cargo test -p nc-code-server --test host_capability_api
  1 passed (issue -> 401 without/fabricated -> 101 once -> 401 replay)
cargo test -p nc-code-server --bin zcode-server
  4 passed (install-marker identity; fail-closed marker validation)
cargo test -p nc-code-server --test server_identity_e2e
  2 passed (serverId == installationId; stdin close -> clean exit)
node native/tools/check-server-cli-supervisor.mjs
  PASS (serve -> ready -> status -> stop; serverId == installationId;
  supervisor death -> core exits)
node scripts/dev-web.mjs --no-build --no-watch --api-port 3111 --web-port 5199
  proxy /api/server-info 200; Vite root 200; no leftover zcode-server
bun run typecheck
  exit 0
bun run architecture:check
  OK (2257 files / 497712 lines)
```

## Live provider

`zcode-host --prompt` against the requested OpenAI-compatible endpoint with
`deepseek-v4.1-flash-eco` returned `RUST-BACKEND-OK` exactly once; the `Write`
tool E2E created `hello.txt` with `RUST-TOOL-OK`. Credentials were kept in a
temp file outside the repository and deleted.

Fifth move (2026-11-10, 5 files, ZCode-cloud provider refresh, replaced by
local-only bundled/snapshot provider config):

- `packages/provider-node/src/endpoint-scoped-zcode-builtin-source.ts`
- `packages/provider-node/src/zcode-builtin-remote-synchronizer.ts`
- `packages/provider-node/src/zcode-builtin-download.ts`
- `packages/provider-node/src/zcode-builtin-cache-paths.ts`
- `packages/services/src/model-provider/zcodeBuiltinRemoteConfig.ts`

The remaining `NodeZCodeBuiltinProviderConfigSource` reads the bundled config
directly, validates it, and keeps the personal store; `refreshZCodeBuiltin()`
returns `"skipped"` (there is no CDN/endpoint source). The TS CLI env preparer
points `ZCODE_BUILTIN_PROVIDER_CONFIG_FILE` at the bundled file instead of a
cache path. `applyRemoteRelease()`, the active-file cache and the
`zcodeBuiltinActiveFilePath` option were removed as well; the source now only
watches the bundled file. The Rust `provider_handoff` reads the same
personal-store shape.

Sixth move (2026-11-11, 177 files, dead Node-only service implementations,
cross-audited after the Tauri cutover):

```text
session 22, model-provider 18, zcode-agent 15, git 13, storage 11,
oauth 8, providers 8, conversation-share 5, feedback 5, runtime-tools 5,
setting 5, file 4, skill-sync 4, subagents 4, zcode-session 4,
hooks 3, plugin-sync 3, plugins 3, system 3, bigmodel 2,
coding-plan-subscription 2, commands 2, credential 2, fs 2, memory 2,
official-mcp 2, skills 2, and 1 each in the remaining server-only domains,
plus node.ts and the two tests that exercised the archived implementations.
```

Why this is not blind deletion:

- `@zcode/services/node` had **zero live importers**; the only references are in
  `legacy/` and comments. The package export `./node` was removed.
- The moved files were unreachable from `packages/services/src/index.ts`,
  `storage/module.ts`, `storage-startup.ts`, `cua-permission-broker/index.ts`,
  `process/processTreeTerminator.ts` and the live provider-config tests.
- The live Tauri service surface is Rust (`nc-code-services-*`,
  `nc-code-service-core`, `nc-code-proc`). ZCode-cloud-only domains
  (`oauth`, `bigmodel`, `coding-plan-subscription`) are intentionally removed,
  not ported.
- `bun run typecheck`, `bun run lint` and `bun run --filter @zcode/web build`
  pass after the move, so no live web/Tauri import was cut.

The 108 remaining files under `packages/services/src` are shared
interfaces/descriptors and their browser-safe helpers used by `packages/ui` and
the web build, plus the provider-config tests' closure. They are contract code,
not the archived Node runtime.

Seventh move (2026-11-11, 3 files, unused cloud-login/schema helpers):

- `apps/zcode-cli/packages/bootstrap/src/auth-login-abort.ts`
- `apps/zcode-cli/packages/bootstrap/src/auth-login-polling.ts` (a stub that
  only threw "ZCode OAuth login is disabled")
- `apps/zcode-cli/packages/dynamic-workflow/src/schema/jsdoc.ts`

None had a live importer (verified by grep and the CLI typecheck); the first two
belong to the retired ZCode-cloud login path.

## Cutover executed: TS Agent CLI/TUI retired

The Tauri-only decision was extended to the terminal client. The TypeScript
`apps/zcode-cli` stack and its Node-only dependencies were archived; the Rust
`zcode-server` / `zcode-host` backend and the existing web UI are the product
surface. The interactive terminal TUI is no longer shipped.

What remains in TypeScript is the browser-safe frontend SDK/contract layer:
`packages/services` descriptors, `packages/shared` protocol/types,
`packages/rpc`, `packages/provider` schemas and `packages/client`. These are
consumed by `packages/ui`/`packages/web`, not by the Rust backend.

Eighth move (2026-11-11, Tauri-only CLI retirement):

- `apps/zcode-cli` (1,512 tracked files, 1,368 TS files / 270,552 lines)
- `packages/provider-node` (13 TS files / 1,104 lines)
- `packages/shared/src/node` + `shared/src/node.ts` (6 files / 604 lines)
- `packages/zcode-server-cli` (staging package, runtime is Rust)
- Electron-only agent/native-search staging scripts

The standalone distribution now stages only `web/`, `server/zcode-server`,
`bin/zcode.mjs` and notices. `zcode --web` starts the Rust server; unknown
commands print a web-only notice instead of loading `zcode.cjs`.

## Remaining TypeScript: allowlisted frontend SDK only

No backend TypeScript remains. The Rust server, host, supervisor, update/uninstall,
remote supervisor and desktop shell own the backend. All replaced backend
TypeScript is under `legacy/`.

The remaining TypeScript is browser-safe frontend/SDK contract code consumed by
the existing `packages/ui`/`packages/web` frontend:

- `packages/services` descriptors/contracts
- `packages/shared` protocol/types
- `packages/rpc`, `packages/provider`, `packages/client`
- `packages/model-option-map`, `packages/formal-proof`

These packages contain no `node:*` imports after the final cleanup; they are in
the `frontend-webview` allowlist and `architecture:check` reports zero backend
debt. The Rust backend does not import them.
