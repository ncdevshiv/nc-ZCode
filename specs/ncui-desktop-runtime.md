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
- `packages/web` calls `zcode.backend_origin` before connecting, uses it for
  `/ws?client_mode=desktop-continuous` and `/api/server-info`, and fails with a
  named bootstrap error if the command is missing or the origin is malformed.
  A plain browser never gains the desktop-continuous mode from this path.

## 5. Command and event contract

- `commands` registers the Tauri-shaped names the existing `IPlatformService`
  adapter already calls: window controls, dialogs, clipboard, `open_*`,
  `reveal_path`, `save_file`, `platform_info`, `system_locale`, tab/session
  sync, `desktop_command`, `get_device_id`, `zcode.backend_origin`, and the
  no-op-free ZCode-specific surface that has a real implementation.
- Every registered command is backed by NC-UI's capability system. Commands
  without an NC-UI equivalent are **not registered**; the page receives the
  bridge's "unknown action" refusal. No fake success, no empty return value
  that looks like success.
- The web adapter is selected in the order Tauri → NC-UI → web. It calls
  `window.ncui.invoke` / `window.ncui.on` directly. There is no `__TAURI__`
  emulation.
- Native→page events that NC-UI cannot deliver are not simulated by polling
  loops hidden in components. If a feature needs such an event, it is listed in
  `docs/ncui-runtime-gaps.md` and the corresponding UI action fails closed.

## 6. Acceptance scenarios

1. `bun run dev:desktop:ncui` builds the web UI, builds the host only when its
   sources are newer, and opens a window showing the ZCode UI.
2. The UI connects to the in-process backend with `client_mode=desktop-continuous`
   and can create a task and stream its result.
3. Window controls, directory/file pickers, `save_file`, clipboard and system
   notifications either work through NC-UI or return a named refusal; none of
   them silently no-ops.
4. `bun run dev:desktop` still opens the unchanged Tauri shell.
5. Typecheck, lint, architecture check and the native test tier pass with
   real results; new Rust unit tests cover command-name parity, appdir
   generation and manifest validity.

## 7. Non-goals (tracked, not silently dropped)

Child webviews/CDP and the Browser tool, host-defined page events, OS file
drag & drop, custom drag regions, native menus, devtools, print-to-PDF, window
screenshots, clickable notifications, zoom, automatic updates/MSI installers,
macOS window host, stable asset-server origin, SPA asset transforms, OTLP
telemetry bridge, device-id persistence, Chrome data import, editor discovery,
ZCode-format MCP config IO, remote host discovery, crash reports, selftest
modes and a long-lived stdio NDJSON channel are documented with evidence and
reasons in `docs/ncui-runtime-gaps.md`. This runtime is Windows-first; full
Tauri 2 parity is not claimed.
