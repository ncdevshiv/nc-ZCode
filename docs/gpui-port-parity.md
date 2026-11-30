# GPUI front-end port — parity matrix

Tracks the port of the React front end (`packages/ui`, `packages/web`) into the
native GPUI shell (`native/crates/nc-code-gpui-shell`). The Tauri and NC-UI
runtimes stay the defaults and are untouched (see
`specs/gpui-desktop-runtime.md`).

Status legend: **done** (works in the GPUI shell), **partial** (subset works,
rest listed), **next** (actively queued), **todo** (not started). Nothing is
marked done without compiling and running in the GPUI shell.

## Foundations

| Area | React source | Status | Notes |
| --- | --- | --- | --- |
| Design tokens (Zai Light/Dark) | `packages/ui/src/theme/builtInThemeTokens.ts` | done | Ported as `src/theme.rs`; unit-tested against the TS values |
| Theme engine (custom palettes, import/export) | `packages/ui/src/theme/themeEngine.ts` | partial | `src/theme_engine.rs`: OKLab `color-mix` palette expansion (faithful to `expandPalette`), `ThemeDefinition` validation (id/name/version/light+dark), built-in Zai palettes, runtime activation + JSON export/import in the settings dock; disk persistence of the active theme is next |
| Type scale (`text-ui-*`) | `DESIGN.md` | partial | px values applied in the shell components |
| Icons | `lucide-react` (357 files import it) | partial | 27-icon starter set in `src/icons.rs`; grow per component ported |
| Animations | various | partial | pulsing status dots, busy loader, caret blink via GPUI `Animation` |
| Channel RPC client | `packages/rpc` | done | Reuses `nc-code-rpc` (byte-for-byte port); WS `client_mode=desktop-continuous` |
| Embedded backend | `native/crates/nc-code-shell/src/backend.rs` | done | Same composition as Tauri/NC-UI shells |

## Shell

| Area | React source | Status | Notes |
| --- | --- | --- | --- |
| App layout (sidebar + main) | `packages/ui/src/App.tsx`, `Root.tsx` | partial | Static structure matches the React shell (sidebar + main + composer); the comparison pass added the sidebar quick-action rows, project-grouped task sections with relative timestamps, the composer context row, and the profile footer — remaining deltas are responsive collapse and the profile dropdown menu |
| Task sidebar list | `WorkspaceSidebar*`, `TaskList*` | partial | Real `agent.listTasks` rows grouped by project with relative timestamps (1m/1h/1d buckets), running-spinner/error-dot indicators, `taskList.untitled` labels and the New task/Search/Automations/Plugin Marketplace action rows; grouping/pinning/drag-reorder todo |
| New task | `NewTaskButtonGroup` | done | `agent.createTask` + `agent.sendPrompt` |
| Composer (prompt input) | `LexicalChatInput.tsx`, `prompt-editor/` | partial | Real placeholder strings (`chat.placeholder.*`), the context row (workspace chip) above a centered max-w-2xl input, brand send button at 50% opacity when empty, Enter/⇧Enter/send; attachments, slash commands, mentions, @-files todo |
| Connection status pill | store/telemetry | done | Connecting/Connected/Offline with pulse |
| Error banner | `ChatErrorBanner.tsx` | done | Shows real RPC failures with a **Retry** button that re-issues the exact failed call (channel/method/args kept per request id); dismiss still clears it |
| Theme toggle (light/dark) | `useTheme.ts` | done | Zai Light/Dark switch |
| Task detail (metadata) | `WorkspaceHeader*` | partial | Real `getTaskMeta` scalar fields; header actions todo |
| Trajectory timeline | `ModelTrajectory*`, `v4/Conversation*` | partial | User/assistant turns with thought blocks, tool-call chips and UTC timestamps from the real `zcode-task.getTaskSnapshot`; **live growth** via `onDynamicTaskEvent` subscriptions with debounced snapshot refetches; assistant text renders through a dependency-free markdown subset (`src/markdown.rs`: headings, paragraphs, fenced code with language label, ordered/unordered lists, blockquotes, inline bold/italic/code/links) — full Streamdown parity (tables, math, syntax-highlighted code) is next |
| Tool call cards | `ToolCallBlocks/` | partial | Expandable cards in the trajectory (status dot, name, status, pretty `input` JSON with length cap, `error` line); per-tool custom renderers and result previews are next |
| Diff/code viewer | `PreviewPane*`, `components/ui/code-viewer` | partial | Files-changed section over the snapshot's `fileChanges[]` with a dependency-free LCS unified diff (line-number gutter, diff-added/removed tints, per-file expand, size caps); syntax highlighting and word-level diff are next |
| Terminal pane | `Terminal.tsx`, `terminal/` | partial | Real PTY dock over the `terminal` channel (`create`/`write`/`resize`/`dispose` + `onDynamicData`/`onDynamicExit`), keystroke forwarding (Enter/Backspace/Ctrl+C/Ctrl+D/arrows), ANSI-stripped output buffer with cap; full xterm-256color emulation, resize-on-layout and shell profile selection are next |
| Git pane | `GitPane*`, `GitActionMenu`, `git-graph/` | partial | Branch/status dock over the `git` channel with refresh, ahead/behind badges and dirty indicator, plus **real write actions**: per-file stage/unstage/discard buttons and a commit bar (message field + Commit over staged files + Push) through `stagePaths`/`unstagePaths`/`discardPaths`/`commit`/`push`; the commit graph is next |
| Settings pages | `SettingsPage.tsx`, `settings/` | partial | Settings dock over the `setting` channel: real `get`/`update` round-trip, boolean toggles, collapsible JSON for complex values; the full page catalogue (providers, MCP, plugins, shortcuts, usage stats) is next |
| Onboarding/login | `onboarding/`, `login/` | partial | First-run onboarding screen over the `onboarding-record` channel (`shouldOnboard` → occupation/interface/preference questionnaire → `appendRecord` + `syncSettingsFromRecord`), with the device id persisted through the `credential` channel; OAuth login and the full multi-step flow are next |
| Dialogs (permission, elicitation, confirm) | `PermissionDialog.tsx`, `ElicitationDialog.tsx`, `ConfirmDialog.tsx` | done | Modal dialog renders the snapshot's pending permission/elicitation interactions and **submits real resolutions** through the v4 command transport: `resolveInteraction` envelopes (`commandId`/`clientId`/`sessionId`/`payload{interactionId, answer}`) sent via `zcode-agent.sendConversationCommandV4` with the `helloConversationV4` handshake — the same face as `V4InteractionDialogs.tsx`; permission options answer `{optionId}` (host maps allowOnce/allowAlways/fullAccess → allow, else deny) and elicitations answer `{action: accept|decline}`; ack refetches the snapshot so the dialog reconciles away |
| Command center / quick pick | `command-center/`, `quickpick/` | todo | |
| Browser pane (embedded webview) | `browser-use/`, `PreviewPane.tsx` | todo | Needs child-surface strategy in GPUI |
| Whiteboard / treemapping / presentation panes | `WhiteboardPane.tsx`, `TreemappingPane.tsx`, `presentation/` | todo | |
| Workflow graph/timeline | `components/workflow-*` | todo | |
| i18n | `i18n/` | partial | `src/i18n.rs`: `Locale`/`LocalePreference` (shared protocol), `format_message` with `{key}` substitution + DEFAULT_LOCALE fallback, Windows system-UI-language detection, persistence via `setting.update {locale, localePreference}` (same shape as `IntlProvider.tsx`), sidebar language pill (Sys/EN/中文); catalogs carry the shell's rendered strings verbatim from `en-US.ts`/`zh-CN.ts`; the full 8000-key catalog and cross-window locale broadcast are next |
| Window controls / caption | `DesktopWindowControls.tsx`, `DesktopWindowFrame.tsx` | partial | Transparent native titlebar with a custom themed caption bar: drag region + native minimize/maximize/close window-control areas (close hover uses the destructive token); full Windows caption theming (dark titlebar attribute) is next |
| Updates / telemetry / feedback | `UpdateStatus*`, `telemetry/`, `feedback/` | todo | |

## Rules

- Every "done" row must name the Rust module that implements it.
- A row may only move to "done" when the feature runs against the real
  embedded backend (no mocks) and `cargo check -p nc-code-gpui-shell` passes.
- Tauri/NC-UI behavior must not change; regressions there fail this port.
