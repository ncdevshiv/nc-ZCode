# Gortex native integration

Status: v1 implemented (shell lifecycle commands, desktop bridge, settings dashboard,
agent MCP injection + auto-track, startup auto-install). Verification state: unit tests
for spec parsing (nc-code-host) and the repos-table parser (nc-code-shell) pass; gates
green. The desktop end-to-end flow (invoke bridge → dashboard render) is compile-verified
but not yet eyeball-verified in a running app — first `dev:desktop` run should open
Settings → Code intelligence and confirm the dashboard against the local daemon.
Owners: nc-code-shell (lifecycle/process), nc-code-services-agent (agent default-use), packages/services + packages/ui (dashboard)

## Product rules

1. ZCode treats [gortex](https://github.com/zzet/gortex) as its native code-intelligence
   layer: when available, agent sessions receive the gortex MCP tool surface by default,
   and workspaces are tracked by the gortex daemon automatically.
2. Gortex is machine-local infrastructure: the binary, daemon and index live on the
   machine that hosts the workspace files. v1 scope covers the **desktop-local** machine
   only; remote-host gortex is a documented follow-up, not silently wrong.
3. If the binary is missing on desktop, ZCode installs it automatically in the background
   (official installer per platform), never blocking startup or failing the session.
   The dashboard surfaces progress and failure honestly.
4. The Settings page has a dedicated **Gortex** section acting as the management
   dashboard: install state, daemon state, tracked workspaces with graph statistics,
   and the management actions (install, start/stop daemon, track/untrack, open web UI,
   re-index).
5. Everything is best-effort and degradable: a missing/broken gortex must never block
   agent sessions, task creation, or settings rendering. Failures are visible in the
   dashboard, silent in the agent path.

## State owners

| State | Owner | Notes |
|---|---|---|
| Binary presence/version | `nc-code-shell` gortex commands | detection: well-known paths + PATH lookup |
| Daemon lifecycle | gortex itself (it self-manages); shell only invokes CLI | daemon is user-machine-wide, not per-window |
| Tracked repos / graph stats | gortex daemon; shell reads via CLI JSON | no copy in zcode state |
| Agent MCP injection | `nc-code-services-agent` composition root | decided per host spawn, best-effort |
| Dashboard UI state | hook-local (`useGortexStatus`) in packages/ui | refresh-on-mount + manual refresh; no zustand store (no cross-surface sync need) |

Single-write-path rule: only the shell ever spawns gortex processes for the desktop
machine; the agent composition root only spawns `gortex mcp` stdio children (owned by
the MCP pool) and fire-and-forget `gortex track` calls.

## Interfaces

### Shell bridge (Rust → window.zcode)

New Tauri commands in `nc-code-shell`, exposed through the existing bridge and
consumed via `IPlatformService` (never `window.zcode` directly from UI):

- `gortexGetStatus()` → `{ state: "installed" | "missing" | "installing" | "unsupported", version?, binaryPath?, daemon: { running, state?, repos: [{ path, files?, nodes?, edges?, status? }] }, agentIntegration: { active: boolean, detail: string } }`
- `gortexInstall()` → idempotent; no-op when present; runs platform installer, returns final status
- `gortexDaemon(action: "start" | "stop" | "restart")` → best-effort result string
- `gortexTrack(path)` / `gortexUntrack(path)` → best-effort result (bridge-only;
  untrack is intentionally not exposed as a dashboard button in v1 because the CLI
  requires a path and may gate destructive plans behind `--confirm`)
- `gortexOpenDashboard()` → opens `gortex ui` web interface or daemon URL in browser

CLI execution uses async tokio `Command` with timeouts; JSON-parsed stdout, non-zero
exit surfaced as structured error strings, never panic.

### Platform service

`IPlatformService` gains a `gortex` surface mirroring the above. Web/remote
implementation returns `state: "unsupported"` with reason; desktop implements via bridge.

### Agent default-use (Rust)

`nc-code-services-agent/src/runtime.rs` composition root:

- resolve gortex binary once (well-known paths + PATH)
- when found: append `{ command: "<gortex>", args: ["mcp"] }` stdio spec to the
  host's MCP server list → every session gains graph tools through the existing
  mcp_pool machinery; `gortex mcp` auto-starts the daemon as needed
- fire-and-forget `gortex track <workspace-path>` per workspace open (idempotent in gortex)
- when absent: no-op (install is a shell/dashboard concern; agent path never blocks)

## Acceptance scenarios

1. Fresh machine, desktop first run: binary missing → auto-install completes in
   background → dashboard shows installed state with version; agent sessions spawned
   after install include gortex MCP tools.
2. Machine with gortex installed and daemon running: dashboard shows daemon state,
   repo rows with files/nodes/edges counts; start/stop buttons reflect live state.
3. Opening a workspace: `gortex track` fires once per workspace; repo appears in the
   daemon's tracked list (visible in dashboard after refresh).
4. Gortex binary deleted mid-session: agent sessions still spawn and run normally;
   dashboard shows missing state with install button; no error dialogs anywhere else.
5. Web/remote client: dashboard section renders in the unsupported state with an
   explanatory copy; no failed bridge calls.
6. Daemon stopped: dashboard shows stopped state, start button re-launches it;
   agent `gortex mcp` stdio children still work (they auto-spawn the daemon).

## Explicitly not in v1

- Remote-host gortex management (install/manage on SSH hosts) — follow-up.
- Surfacing per-symbol graph data inside zcode UI beyond the dashboard stats.
- Settings-synced user preference to disable integration (v1 is always-on when present;
  honest opt-out design is a follow-up if requested).
- Hook installation for external agents (that is `gortex install`'s own job, machine-wide,
  already done outside the product).
