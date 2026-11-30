# Opt-in GPUI desktop runtime (native UI port)

Status: proposed → scaffolding in this change. This spec is the behavioural
contract for `native/crates/nc-code-gpui-shell`; `docs/gpui-port-parity.md`
tracks the component-by-component port status of the React front end.

## 1. Purpose and product rules

ZCode currently ships two desktop runtimes: the default Tauri 2 shell
(`native/crates/nc-code-shell`) and the opt-in NC-UI webview runtime
(`specs/ncui-desktop-runtime.md`). This spec adds a **third, opt-in** runtime
whose UI is **fully native Rust rendered by GPUI** (Zed's GPU UI framework,
`gpui` 0.2.x, Apache-2.0) — no WebView, no React, no DOM.

- The goal is to port the entire front-end experience (`packages/ui`,
  `packages/web`): layout, components, icons, animations, theming, i18n
  behaviour and interactions into GPUI.
- **Isolation is mandatory**: Tauri remains the default and must keep working
  unchanged. `dev:desktop`, `dev:tauri`, `build:desktop`, `build:tauri`,
  `dev:desktop:ncui` and `build:desktop:ncui` keep their current meaning.
- The GPUI runtime is selected explicitly with `dev:desktop:gpui` /
  `build:desktop:gpui`. No automatic switching, no silent fallback between
  runtimes.
- The runtime selection is a build/launch decision, not a persisted user
  preference. The three runtimes share the same backend data directories and
  the same protocol; they are not concurrent.

## 2. Ownership and boundaries

| Concern | Owner |
| --- | --- |
| Window, GPU rendering, widgets, animations | GPUI (`gpui` crate) |
| Native UI components (sidebar, task list, chat, composer, …) | `nc-code-gpui-shell::ui` |
| Theme tokens (Zai Light / Zai Dark) | `nc-code-gpui-shell::theme` (ported from `packages/ui/src/theme/builtInThemeTokens.ts`) |
| Runtime theme engine (JSON palette definitions, expand + import/export) | `nc-code-gpui-shell::theme_engine` (port of `packages/ui/src/theme/themeEngine.ts`) |
| i18n (locales, preference resolution, message formatting) | `nc-code-gpui-shell::i18n` (port of `packages/ui/src/i18n/IntlProvider.tsx` + shared `Locale` protocol) |
| Icon set (lucide path data) | `nc-code-gpui-shell::icons` |
| Channel RPC wire client (13-byte framing + channel messages) | `nc-code-rpc` (reused crate, byte-for-byte port already exists) |
| Backend composition and loopback server | `nc-code-gpui-shell::backend` |
| Protocol contracts | `packages/shared/src/zcode-protocol` (unchanged) |

The shell reuses the same backend crates as the Tauri and NC-UI shells
(`nc-code-app`, `nc-code-server`, `nc-code-services-agent`,
`nc-code-orchestrator`, `nc-code-service-core`) rather than a second backend.
It does **not** spawn the CLI host over stdio: the backend is embedded
in-process, matching `native/crates/nc-code-shell/src/backend.rs:41-137` and
`native/crates/nc-code-ncui-shell/src/backend.rs`.

No file outside the new crate, `specs/`, `docs/`, `.agents/` and the root
`package.json` scripts is modified by this feature.

## 3. Backend and bootstrap contract

- The backend binds `127.0.0.1` on `ZCODE_SHELL_PORT` or `43117` by default
  (same contract as the other shells; the runtimes are not concurrent). A
  second instance that cannot bind fails with a named error.
- The GPUI UI connects to `ws://127.0.0.1:<port>/ws?client_mode=desktop-continuous`
  as a channel-RPC client. It speaks the exact wire protocol the web client
  uses (binary frames: `type(1) id(4) ack(4) length(4)` big-endian, payload =
  one channel message), via `nc_code_rpc::{encode_frame, FrameDecoder,
  ChannelMessage}`.
- Reads used by the first milestone: `agent.listTasks`,
  `agent.listPinnedTasks`, `agent.getTaskMeta`, `agent.createTask` +
  `agent.sendPrompt` for the composer. Everything else is listed as a gap in
  `docs/gpui-port-parity.md` and fails closed (no fake data).
- Connection status is surfaced in the UI footer; failures reconnect with
  backoff and are visible, never silent.

## 4. UI port rules

- Design tokens come from `DESIGN.md` and
  `packages/ui/src/theme/builtInThemeTokens.ts` (Zai Light / Zai Dark are the
  active light/dark experiences). The GPUI theme module is a data port of
  those palettes; no ad-hoc colors in components.
- Typography follows the `text-ui-*` scale from `DESIGN.md` (ui-xl 20, ui-lg
  16, ui-base 14, ui-caption 13, ui-sm 12, ui-xs 11 px at the default root
  size).
- Icons are lucide icons (same set the React app uses via `lucide-react`),
  embedded as SVG path data and rendered with GPUI `svg()` tinted by the
  current text color.
- Animations present in the React app (spinners, pulsing status dots, hover
  transitions, streaming cursors) are reproduced with GPUI's `Animation` API.

## 5. Acceptance scenarios

1. `bun run dev:desktop:gpui` builds and opens a native GPUI window showing
   the ZCode shell (sidebar + task list + composer) themed with Zai Dark/Light.
2. The window connects to the in-process backend with
   `client_mode=desktop-continuous` and renders the real task list returned by
   `agent.listTasks` for the user's home workspace.
3. Typing a prompt in the composer and pressing Enter creates a real task via
   `agent.createTask`/`agent.sendPrompt`; the task appears in the sidebar.
4. Theme toggle switches between Zai Light and Zai Dark tokens at runtime; the
   settings dock's theme section activates an installed definition
   (`src/theme_engine.rs` validates the JSON, expands compact palettes via
   OKLab `color-mix`, resolves tokens-first), exports the active definition as
   pretty JSON, and imports a pasted definition which then drives the whole
   shell. The hand-ported token-exact `Theme::for_mode` remains the default.
5. The sidebar language pill cycles System → EN → 中文 (`src/i18n.rs`),
   persisting `{locale, localePreference}` through `setting.update` exactly
   like `IntlProvider.tsx`; shell strings with catalog ids render in the
   active locale (sidebar/connection/panes/onboarding), and unknown strings
   fall back to their English text like react-intl falls back to the id.
6. A pending permission/elicitation dialog resolves for real: clicking an
   option sends a `resolveInteraction` v4 command envelope through
   `zcode-agent.sendConversationCommandV4` (after the `helloConversationV4`
   handshake), and the ack triggers a snapshot refetch that reconciles the
   dialog away — the same transport and answer shapes as
   `V4InteractionDialogs.tsx`.
7. The git dock's change rows stage/unstage/discard for real and the commit
   bar commits staged files (`git.commit` with `stagedOnly`) or pushes the
   branch (`git.push`), refreshing the status on every ack — the same
   `git` channel members the React `GitActionMenu` calls.
5. `bun run dev:desktop` still opens the unchanged Tauri shell; `cargo check`
   of the whole workspace still passes.
6. The crate's unit tests (theme token port, frame round-trip) pass.

## 6. Non-goals for the first milestone (tracked, not silently dropped)

The full component inventory (trajectory timeline, tool cards, diff viewer,
terminal pane, settings pages, onboarding, browser pane, workflow graph,
permissions dialogs, i18n, …) is intentionally **not** claimed. Each item and
its port status is recorded in `docs/gpui-port-parity.md`. Window controls
(custom caption buttons), native menus, file pickers and OS integrations are
owned by later milestones; this runtime is Windows-first.
