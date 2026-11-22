# Opt-in NC-UI desktop runtime

Status: proposed → implemented alongside the Tauri 2 runtime. This spec is the
behavioural contract for `nc-code-ncui-shell`; `docs/ncui-runtime-gaps.md` tracks
what NC-UI cannot yet provide and why.

## 1. Purpose and product rules

ZCode has one supported desktop runtime today: the Tauri 2 shell
(`native/crates/nc-code-shell`). This spec adds a **second, optional** runtime
built on NC-UI (`G:\nc-ui`, consumed as read-only path dependencies).

- Tauri remains the default. `dev:desktop`, `dev:tauri`, `build:desktop` and
  `build:tauri` keep their current meaning and implementation.
- The NC-UI runtime is selected explicitly with `dev:desktop:ncui` /
  `build:desktop:ncui`. There is no automatic switching, no environment probe,
  and no runtime that silently falls back to the other.
- The runtime selection is a build/launch decision, not a user preference
  stored in application state. The two runtimes share the same backend data
  directories and the same protocol; they are not concurrent.

## 2. Ownership and boundaries

| Concern | Owner |
| --- | --- |
| Window, WebView, page bridge, capability checks | NC-UI runtime (`ncui-runtime`, `ncui-webview-wry`) |
| Backend composition and loopback server | `nc-code-ncui-shell::backend` |
| Native command surface (Tauri-shaped names) | `nc-code-ncui-shell::commands` |
| Generated NC-UI application directory | `nc-code-ncui-shell::appdir` |
| Page-side transport selection and adapter | `packages/web/src/main.tsx` |

The new host crate lives in ZCode's native workspace. It reuses the same
backend crates as the Tauri shell (`nc-code-app`, `nc-code-server`,
`nc-code-services-agent`, `nc-code-orchestrator`, `nc-code-service-core`,
`nc-code-rpc`) rather than a second backend. It does **not** spawn the CLI host
over stdio: the backend is embedded in-process, matching
`native/crates/nc-code-shell/src/backend.rs:41-137`.

No file in `G:\nc-ui` is modified, deleted or removed by this feature.

## 3. Application package contract

`appdir` materialises an NC-UI application directory before launch:

- `ncui.app.json` is embedded in the host binary (`include_str!`) and written
  verbatim. It declares `entry: index.html`, `assets: public`, the capabilities
  the command set needs, and the `page_commands` the page may call.
- `public/` is a copy of the built `@zcode/web` dist. The copy is cached by
  comparing the newest source mtime with the generated directory mtime; a
  stale directory is regenerated before launch.
- The generated directory lives under the data/target directory, never inside
  the source tree or inside `G:\nc-ui`.
- The capability grant is the smallest set the page adapter actually calls
  (`process.spawn`, `clipboard`, `notifications`, `dialog`, `window`); a grant
  the page never uses is not asked for. `default_locale` is a validated BCP 47
  tag.
- Missing `public/index.html` is a hard startup error, matching the Tauri
  shell's rule (`native/crates/nc-code-shell/src/backend.rs:43-48`).

## 4. Backend and bootstrap contract

- The backend binds `127.0.0.1` on `ZCODE_SHELL_PORT` or 43117 by default,
  with `spa_fallback: true` and `server_id: "zcode-shell"`. A second instance
  that cannot bind fails with a named error rather than silently moving to an
  ephemeral port and losing the stable origin.
- The page is served by NC-UI's own loopback asset server (NC-UI restricts
  navigation to that origin), so the page cannot derive the backend origin
  from `window.location`. The host registers `zcode.backend_origin`, which
  returns the authoritative `http://127.0.0.1:<port>` origin.
- The page origin is pinned the same way: the asset server binds
  `ZCODE_NCUI_PAGE_PORT` (default 43118) through `Application::launch_with`'s
  port argument, and a bind conflict is a named startup error, not a silent
  move to a free port. A stable page origin keeps origin-scoped storage
  (`localStorage`, IndexedDB, service workers) across restarts.
- `packages/web` calls `zcode.backend_origin` before connecting, uses it for
  `/ws?client_mode=desktop-continuous` and `/api/server-info`, and fails with a
  named bootstrap error if the command is missing or the origin is malformed.
  A plain browser never gains the desktop-continuous mode from this path.

## 5. Command and event contract

- `commands` registers the Tauri-shaped names the existing `IPlatformService`
  adapter already calls: window controls, clipboard, `open_*`,
  `platform_info`, `system_locale`, tab/session sync, `desktop_command`,
  `get_device_id`, `zcode.backend_origin`, `save_file`, and the no-op-free
  ZCode-specific surface that has a real implementation. `save_file` composes
  NC-UI's `dialog.save_file` (which returns the path the person chose) with a
  host-side write of the supplied bytes, because NC-UI's dialog grants no write
  and its filesystem commands stay inside the application directory. Cancelling
  the dialog resolves `{success: true, canceled: true}`; it is not an error.
- Every registered command is backed by NC-UI's capability system. Commands
  without an NC-UI equivalent are **not registered**; the page receives the
  bridge's "unknown action" refusal. No fake success, no empty return value
  that looks like success.
- The web adapter is selected in the order Tauri → NC-UI → web. It calls
  `window.ncui.invoke` / `window.ncui.on` directly. There is no `__TAURI__`
  emulation.
- OS file drops arrive as the bridge's `drop` event (`{paths}`) and feed
  `onFileDropPaths`; NC-UI delivers no drop position, and the consumer already
  tolerates its absence. A picker the person cancels resolves to `null` (or an
  empty list), matching the Tauri adapter; only a real failure rejects, and a
  `dialog_cancelled` code is mapped rather than thrown.
- Native→page events that NC-UI cannot deliver are not simulated by polling
  loops hidden in components. Upstream now provides `Runtime::emit`/`emit_all`
  and `ncui.app.emit`, but `Application` exposes no emit passthrough to an
  embedder and this shell has no producer of a ZCode event, so listeners keep
  a working unsubscribe and no fabricated payload until a producer lands. If a
  feature needs such an event, it is listed in `docs/ncui-runtime-gaps.md` and
  the corresponding UI action fails closed.

## 6. Acceptance scenarios

1. `bun run dev:desktop:ncui` builds the web UI, builds the host only when its
   sources are newer, and opens a window showing the ZCode UI.
2. The UI connects to the in-process backend with `client_mode=desktop-continuous`
   and can create a task and stream its result.
3. Window controls, file pickers, `save_file` (picker plus a real write at
   the chosen path), clipboard and system notifications either work through
   NC-UI or return a named refusal; none of them silently no-ops. Dropping
   files on the window reaches `onFileDropPaths` with the dropped paths. A
   second instance fails with a named error on both pinned ports.
4. `bun run dev:desktop` still opens the unchanged Tauri shell.
5. Typecheck, lint, architecture check and the native test tier pass with
   real results; new Rust unit tests cover command-name parity, appdir
   generation and manifest validity.

## 7. Non-goals (tracked, not silently dropped)

Child webviews that are real embedded views (ADR-017 Phase 3 — closed
upstream 2026-11-22 with the engine binding, `ncui.window.child.*` dispatch
and the live-window test; Phase 2's host CDP transport landed the same day),
a folder picker (upstream
registers no `dialog.pick_folder` command), host-produced page events,
native menus, print-to-PDF, window screenshots, clickable notifications,
automatic updates/MSI installers, the macOS host, SPA asset transforms, OTLP
telemetry, Chrome data import, editor discovery, ZCode-format MCP config IO,
remote host discovery, crash reports, selftest modes and a long-lived stdio
NDJSON channel are documented with evidence and reasons in
`docs/ncui-runtime-gaps.md`. Closed by this spec's 2026-11-21 update: OS file
drag & drop (wired), custom drag regions (upstream; this window is decorated),
stable page origin (pinned here), device-id persistence (shell-owned
`get_device_id`). Closed upstream 2026-11-22 and available here: the CDP
WebSocket transport behind `ncui.cdp.send`, `ncui.window.zoom`, and
`ncui.window.devtools.open/close/state`. Devtools open/close work; the
Windows inspector state is honestly `unknown`. This runtime is Windows-first;
full Tauri 2 parity is not claimed.
