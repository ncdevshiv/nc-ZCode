# Data-sync / source-server port scope

Status: **local half complete + verified; SSH-transport foundation built; UserConfigSync collect+push (subagents/commands/hooks) built and e2e-tested against a live host; SourceServerWorkspace identity+resolution+migration ported; SourceServerManagement transport-level daemon lifecycle (start/stop/restart/status) built and e2e-tested.**

This record tracks the reference data-sync / source-server subsystem port. It was updated after the
live-SSH fixture, the hooks port, the SourceServerWorkspace port, and the daemon lifecycle landed
(see `CHANGELOG.md` `[3.14.0-ssh-transport-foundation]`, `[3.14.0-user-config-sync]`,
`[3.14.0-remote-flows-e2e]`).

## What is ported and tested e2e (complete)

| Piece | Files | Evidence |
|---|---|---|
| `source-server` store (Rust) | `native/crates/nc-code-services-source-server/` | `cargo test -p nc-code-services-source-server` 8/8 |
| `device-sync-state` channel (Rust) | `native/crates/nc-code-services-data-sync/` | `cargo test -p nc-code-services-data-sync` 4/4 |
| composition-root registration + e2e | `native/crates/nc-code-app/` | `cargo test -p nc-code-app --test basic` 3/3 (`source_server_channel_round_trips_a_profile`, `device_sync_state_channel_round_trips_a_push_result`, registry) |
| shared TS contract | `packages/shared/src/{remote-sync,channels}.ts` | `packages/shared/test/source-server.test.ts` (in 18 shared passing) |
| `ISourceServerManagementService` facade | `packages/services/src/source-server/sourceServer.ts` + accessor/index/RemoteServiceAccess wiring | `tsc -b packages/services packages/client` exit 0 |
| `DataSyncSection` UI + device-row derivation | `packages/ui/src/data-sync/`, `hooks/useSourceServerSnapshot.ts` | `packages/ui/test/dataSyncDeviceRows.test.ts` 5/5 (in 102 UI passing) |
| settings section + i18n | `settingsNavigation.ts`, `settingsPageConfig.ts`, `SettingsPage.tsx`, `locales/{en-US,zh-CN}.ts` | `tsc -b packages/ui` exit 0; oxlint 0/0 |

## What is built since (SSH transport foundation — `[3.14.0-ssh-transport-foundation]`)

The "no SSH layer" blocker from the first assessment is now partially closed with a real backend:

- **`nc-code-services-remote-transport`** (new crate): a pure, unit-tested planning layer
  (`resolve_ssh_connect_config`, `build_remote_command`) + an isolated `russh` 0.65 client adapter
  (`SshTransport`) behind a `RemoteTransport` trait, with **fail-closed host-key verification**
  (`known_hosts_verifier` — accepts only `~/.ssh/known_hosts` matches; no implicit TOFU).
- **Live `probeVersion`** on the `source-server` channel: resolves the profile's SSH target and
  runs the real version probe over SSH through the packaged registry, failing typed when the host
  is unreachable / unknown / keyless — never fabricating a version.

## What is built since (UserConfigSync collect + push — `[3.14.0-user-config-sync]`)

- **`nc-code-services-user-config-sync`** (new crate) registered as the `user-config-sync` channel:
  - `collect` — a pure, fixture-testable layer for the two config categories that map onto the
    v3.17.2 on-disk layout: `collect_subagents` (top-level `*.md`, key=name lowercased) and
    `collect_commands` (recursive `**.md`, key=/relativePath lowercased, dot-entries skipped,
    symlinked dirs not followed). Tested against fixture dirs, no host needed.
  - `push` — real transport-backed remote write of each item to `$HOME/.zcode` via an atomic
    base64 `printf | base64 -d > tmp && mv` command (shell-single-quoted) over the SSH transport
    with the strict `known_hosts_verifier`.
  - Hooks collection **is now assembled** (see `[3.14.0-remote-flows-e2e]`) — see below.

## What is built since (live-SSH fixture + remaining flows — `[3.14.0-remote-flows-e2e]`)

- **Live SSH fixture** (`native/e2e-ssh-fixture/`): a real, unprivileged WSL2 Ubuntu sshd
  (monolithic OpenSSH 9.6p1) on 127.0.0.1:2222, keypair auth, mirrored localhost networking.
  Gated e2e via `ZCODE_E2E_SSH=1` + target env; tests report "skipped" (and pass) in CI without a
  host. This is what let the flows below be genuinely exercised end-to-end rather than
  compile-verified.
- **UserConfigSync push e2e** — 4 live `russh` tests push subagents/commands/hooks to the live
  host and read them back. The live host surfaced and fixed a **real bug** in
  `remote_write_command` (missing `/` between dir and filename made `mv` see two destinations).
- **UserConfigSync hooks** (`src/hooks.rs`) — faithful port of reference hookDataSync: 7 workspace
  hook events, sha256 `to_hook_key`/`hash_hook_definition`, canonical `collect_hook_entries`, and
  the `plan_import`/`apply_import_item` merge engine (createOnly/overwrite; created/updated/
  conflict/failed) + channel `collect`/`push` "hooks" arms (read remote `config.json` → merge →
  atomic write-back). Hooks no longer returns a typed "not available" error.
- **SourceServerWorkspace** (new crate `nc-code-services-source-server-workspace`):
  `identity.rs` (route-independent `remote:server:<id>:<path>` identity, parse/build/normalize) +
  the resolution decision engine (abandoned-frozen, alias-merge, hint-required, single/multi-
  variant lexicographic election + merge, conflict→failed migration) + the channel
  (resolveWorkspace/getMigrationReport/abandonFailedWorkspace/retryWorkspaceMigration) with
  atomic persistence. Wired into the composition root + shared channel id + app e2e.
- **SourceServerManagement transport-level daemon lifecycle** — `DaemonStatus/Start/Stop/Restart`
  operations (pid-file-driven, idempotent, `nohup` start capturing `$!`) + a `daemon_lifecycle`
  path on the source-server channel (`start`/`stop`/`restart`/`status`). E2e'd against the live
  host driving a real process through start→running→restart(new pid)→stopped.
- **SourceServerManagement transport-level `deploy`** — `build_deploy_command(archive)`: base64
  upload of a release archive → fail-closed `sha256sum -c` verify → atomic install to
  `$HOME/.zcode/bin/zcode` (same-dir `.deploy-new` temp → `chmod +x` → `mv`). Wired as the `deploy`
  command on the source-server channel (parses `releaseArchiveBase64`; non-zero remote exit ⇒ typed
  `remote_deploy_failed`). E2e'd against the live host: deploy → version probe runs the deployed
  bytes → deploy a distinct release → probe reports the new version.

## What is still deferred (architecture-bound, not portable to the Rust backend)

1. **`SourceServerManagement` full `connect` / `connectProfile`** — the connection-state machine
   that opens an HTTP/WS session to a *running ZCode Server daemon*. The portable transport-level
   primitives (probe/deploy/start/stop/restart/status) are built and e2e'd; what remains is the
   product daemon handshake + release/deployment infrastructure (a running ZCode Server to connect
   *to*), which does not exist in nc-code's Rust backend. These stay typed
   `SourceServerRemoteTransportNotAvailable` errors — never fake success.
