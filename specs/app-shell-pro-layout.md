# App Shell — Ant Design Pro Layout Reskin

## Goal

Restructure the workspace shell chrome toward Ant Design Pro layout
conventions — a left sider with brand/nav/footer zones, a slim top header,
and a framed content region — using the antd v6 component set where it fits
cleanly, while preserving every custom behavior the shell owns today
(resize system, window chrome, keep-alive panels, DnD task list, mobile
remote control).

This spec amends the "Workspace layout" section of `DESIGN.md`. Where the
two disagree, this spec wins for shell chrome; `DESIGN.md` remains the
source for tokens, radius, typography, and overlay rules.

## Product rules

### Adopted antd surface

- **Primary nav cluster → antd `Menu`** (inline, `mode="inline"`,
  `selectedKeys` driven by existing `automationsActive` / `pluginStoreActive`
  / command-center state). Covers Command Center, Automations, Plugin Store.
  Item `label` is a ReactNode so the trailing shortcut hint
  (`⌘K`-style label) is preserved. `NewTaskButtonGroup` stays a Button — it
  is an action, not navigation.
- **Shell frame → antd `Layout` + `Layout.Content` semantics only where
  styles can be neutralized.** antd `Layout` root paints `background:
bodyBg` and `Layout.Header` bakes `height: 64px` + own padding/background;
  adopting them requires class overrides on every use. Prefer plain semantic
  elements (`<aside>`, `<header>`, `<main>`) unless a phase proves antd
  `Layout` adds real value. **Do not** adopt `Layout.Sider` built-in
  collapse/trigger/theme behavior — the sidebar width is owned by the
  CSS-variable resize system.
- **antd `Menu` theme**: `theme="light"` mapped through the existing
  `ZCodeXProvider` token bridge; selected/hover colors must resolve to the
  app's `bg-selected` / `bg-menu-hover` equivalents in all theme modes
  (Zai light/dark, custom themes, system).

### Explicitly NOT adopted (documented keeps)

- `react-resizable-panels` body splits (conversation / terminal / side pane)
  and the sidebar CSS-variable drag-resize + ARIA separator — antd has no
  resizable-panel paradigm.
- `AnimatedSidePanePanel` / `AnimatedTerminalPanel` keep-alive PTY panels.
- `DesktopWindowFrame` / `DesktopWindowControls` / `app-region:drag` /
  per-OS radius + clip-path choreography — Tauri window chrome.
- Conversation auto-collapse on narrow width (`CONVERSATION_AUTO_COLLAPSE_*`).
- `WorkspaceSidebar` task/session list, pinned/grouped/timeline/archived
  sections, file-tree overlay, DnD reorder, context menus — no antd
  equivalent; stays custom.
- Mobile remote-control single-column/drawer presentation — unchanged.

### Visual deltas the reskin may introduce

- Sidebar gains a Pro-style zoned structure: top brand/workspace zone →
  primary nav → scrollable session list → footer user card. Zone separators
  use `border-border` hairlines, not shadows.
- Sidebar surface may adopt the existing `--color-sidebar` token (currently
  defined but unused by the shell) **only if** macOS vibrancy/translucency
  behavior is preserved; otherwise document why the surface stays
  `background-alt`-derived.
- Header keeps `h-12` + `border-b` + `app-region:drag` + per-OS control
  padding; only internal section composition may align to Pro metrics
  (title left, actions right — already true).
- antd `Menu` items inside the sidebar must respect DESIGN.md density:
  compact rows, `rounded-md` hover, `bg-selected`-equivalent selected state,
  no brand-fill blocks.

## Status owners

- Shell frame composition: `packages/ui/src/app-shell/WorkspaceShellLayout.tsx`.
- Sider content + nav cluster: `packages/ui/src/WorkspaceSidebar.tsx`.
- Header: `packages/ui/src/WorkspaceHeader.tsx` +
  `packages/ui/src/WorkspaceHeaderSections/`.
- Window chrome (read-only for this work):
  `packages/ui/src/DesktopWindowFrame.tsx`,
  `packages/ui/src/DesktopWindowControls.tsx`,
  `packages/ui/src/app-shell/workspaceShellWindowChrome.ts`.
- antd theme bridge: `packages/ui/src/x/ZCodeXProvider.tsx` +
  `packages/ui/src/x/antdTheme.ts`.
- Surface tokens: `packages/ui/src/styles.css`,
  `packages/ui/src/theme/builtInThemeTokens.ts`,
  `packages/ui/src/theme/themeEngine.ts`.

## Interfaces (must not change)

- `WorkspaceShellLayoutProps` — no prop additions/removals/renames.
- Test ids: `TID_APP_HEADER`, `TID_SIDEBAR`, `TID_AUTOMATIONS_OPEN`,
  `plugin-store-sidebar-open`, `resizable-handle`,
  `data-workspace-shell`, `data-workspace-header-variant`,
  `data-purpose-section-list` and all existing `data-*` hooks.
- ARIA: sidebar resize separator keeps `role="separator"`, `aria-orientation`,
  `aria-valuemin/max/now`, keyboard resize step.
- `WorkspaceHeader` `variant` (`draft`/`task`), `reserveWindowControls`,
  per-OS padding choreography.
- Sidebar persistence keys (`zcode:workspace-shell:sidebar-width-px`,
  legacy `react-resizable-panels:workspace-shell-layout:*` read path).

## Acceptance scenarios

1. **Resize**: drag sidebar to min (264px) and max (50% container); release
   persists width; reload restores it; keyboard arrows step 16px; auto-collapse
   still fires when conversation < 360px (sidebar) / < 480px (side pane).
2. **Window chrome**: macOS traffic lights, Windows/Linux inline caption
   buttons stay clickable and correctly padded in every panel-open
   combination; `app-region:drag` regions unchanged; Linux rounded-corner
   clip-path intact when maximized/restored.
3. **Keep-alive**: side-pane terminal PTY + xterm survive workspace tab
   close/reopen; no orphan processes.
4. **Nav state**: Automations/Plugin Store active states reflect
   `workspaceMainView`; Command Center shortcut hint still renders; all three
   remain keyboard-focusable with visible focus.
5. **Themes**: Zai light, Zai dark, a custom imported theme, and system
   preference all render the new chrome without raw color values; antd Menu
   selected/hover states match app tokens in every mode.
6. **Mobile remote control**: single-column layout, drawer behavior, and
   replayable overlay boundaries unchanged.
7. **Gates**: `bun run typecheck`, `bun run lint`, `bun run fmt:check` (on
   touched files), `bun run architecture:check`, `bun run verify:pre-push`
   all green.

## Phases (multi-session)

1. **Spec + audit** (this spec): record rules, owners, invariants. No code.
   **Done** — spec written; `DESIGN.md` "Workspace layout" points here.
2. **Nav cluster → antd Menu**: migrate the three primary-nav ghost buttons
   in `WorkspaceSidebar` to antd `Menu`; keep New Task as Button. Verify
   selected/hover/shortcut-hint/focus parity + theme modes.
   **Done (code)** — `WorkspaceSidebar` nav cluster is antd `Menu`
   (`mode="inline"`, `selectedKeys` from `automationsActive`/`pluginStoreActive`,
   shortcut hint via built-in `extra` slot, `data-testid`s land on `<li>`
   through rc-menu rest-props). Density overrides live in
   `x/antdTheme.ts` `components.Menu` (`itemHeight:32`, `itemPaddingInline:8px`,
   `itemBg:"transparent"`, `itemBorderRadius:6`) because antd defaults
   (40px items, card-colored root bg, 12px radius) violate DESIGN.md.
   **Pending**: visual pass in running app (light/dark/custom themes) —
   selected/hover colors derive from `colorBgTextActive/Hover` bridge tokens
   and should match `bg-selected`/`bg-hover`, but confirm in browser.
3. **Zoned sider structure**: introduce brand/workspace zone and footer
   separation per Pro convention; evaluate `--color-sidebar` adoption with
   macOS vibrancy check.
   **Done (code + documented evaluations)** — footer user zone separated by
   `border-t border-border/50` hairline via call-site `className` (Settings
   reuses the same footer and keeps its own treatment). Evaluations:
   - `--color-sidebar` **rejected**: token values are opaque
     (neutral-100/950, #f0f0f0/#161616) while the shell relies on
     `--color-background-alt` = `color-mix(… 60%, transparent)` for macOS
     vibrancy; an opaque sidebar would kill see-through and create a hard
     seam against the translucent 4px shell inset. The alt surface already
     provides the Pro-style sider/content separation.
   - Brand/workspace zone **deferred**: the sidebar top strip is window
     chrome (`h-12` drag region + macOS traffic lights), not brand
     real estate; workspace identity is already expressed by the sortable
     project/conversation section headers. Adding a logo/name row is new
     product UI and needs design sign-off.
4. **Header alignment**: Pro-metric pass on `WorkspaceHeader*` internals only
   (no height/border/drag changes).
   **Done** — header already matched Pro metrics (title left / actions right,
   consistent `icon-md` buttons, `useWindowsCaptionSpacing` caption alignment).
   Fixed the one DESIGN.md violation found: dead `compact` prop chain carried
   an arbitrary `text-[0.92rem]` that neither scaled with `--ui-font-size` nor
   used a `text-ui-*` token; prop removed (no caller could reach it) and all
   branches collapsed to the live `simplifyForNarrowRemote` path.
5. **Cleanup**: remove dead styles, update `DESIGN.md` "Workspace layout"
   section to reference this spec, final gates.
   **Done** — `DESIGN.md` references this spec; dead `compact` prop removed;
   gates green. Residual: visual pass across themes in the running app
   (see Phase 2 note).
