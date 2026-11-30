---
name: visual-test
description: Open the REAL Tauri desktop app, drive every UI control, screenshot any state or UX, visually analyze it, fix what's broken, and re-verify with before/after screenshot evidence. Use when asked to "visually test the app", "open the tauri app and test", "screenshot and fix the UI", "visually confirm a fix", "find UI/UX bugs in the desktop app", or any task needing visual confirmation of desktop-app behavior.
allowed-tools: Bash(node scripts/shell-cdp.mjs:*), Bash(node scripts/prod-web.mjs:*), Bash(npm:*), Bash(bun:*), Bash(cargo:*)
---

# Visual Test (Tauri desktop app)

Drive the **real desktop app**, screenshot every state, analyze visually, fix, and
re-verify with before/after evidence. Every conclusion must be backed by a screenshot you
actually looked at -- never by reading source code alone.

## Why this exists

The Tauri shell's webview is not reachable by automation by default. This feature exposes
it over CDP (via the WebView2 `--remote-debugging-port` browser arg) and points the shell at
the **live** frontend dist, so the loop is:

```
launch (CDP) -> attach browser -> drive + screenshot -> analyze -> fix -> vite build -> reload -> re-screenshot
```

No cargo rebuild is needed for frontend fixes (the shell serves the live dist through
`ZCODE_WEB_DIST`). A cargo rebuild is only needed for Rust changes.

## Prerequisites

- Windows (WebView2). `cargo` on PATH. The release shell at
  `native/target/release/zcode-shell.exe` (the launcher builds it if missing/stale).
- Run everything from the repository root.

## Workflow

### 1. Launch the shell with CDP

```bash
node scripts/shell-cdp.mjs
```

Run this as a **long-lived background process** (it stays alive for the shell's lifetime).
It prints, once the WebView2 CDP endpoint is up:

- `CDP endpoint: http://127.0.0.1:9222`
- `browser webSocketDebuggerUrl: ws://...`
- `attach with cdpUrl: ws://...`  <-- use this value in step 2
- `app origin: http://127.0.0.1:43117/`

Useful flags: `--cdp-port <port>`, `--shell-port <port>`, `--web-dist <path>`,
`--no-build` (skip cargo/vite), `--rebuild` is implied by staleness.

If port 9222 is taken, pass `--cdp-port 9223`.

### 2. Attach the browser

Open a browser session attached to the desktop webview (not a fresh browser):

```
browser_open with cdpUrl = <the ws:// URL from step 1>
```

Then confirm you are looking at the desktop app: the page URL should be
`http://127.0.0.1:43117/` and the NC-Code UI should render. Take an initial screenshot as
proof the attach worked.

### 3. Orient

```
browser_snapshot            # accessibility tree + element refs
browser_screenshot <path>   # initial full view
```

Dismiss any first-run onboarding dialog (Escape, or a "Skip for now" button) so the main
surface is visible.

### 4. Drive every control, screenshot each state

Work through the app systematically: sidebar, composer, settings, each panel. For each
control:

```
browser_click <selector>
browser_screenshot <path>   # capture the resulting state
browser_console             # check for JS errors after the action
```

**Critical -- Radix popovers open on `pointerdown`, not `click`.** If a button appears dead
under `browser_click`, it may still be fine; verify with a full pointer sequence via
`browser_eval` before calling it a bug:

```js
// dispatch pointerdown -> mousedown -> pointerup -> mouseup -> click
const b=[...document.querySelectorAll('button')].find(x=>/Label/i.test(x.textContent));
const r=b.getBoundingClientRect(),o={bubbles:true,clientX:r.x+1,clientY:r.y+1,view:window};
b.dispatchEvent(new PointerEvent('pointerdown',{...o,pointerType:'mouse'}));
b.dispatchEvent(new MouseEvent('mousedown',o));
b.dispatchEvent(new PointerEvent('pointerup',{...o,pointerType:'mouse'}));
b.dispatchEvent(new MouseEvent('mouseup',o));
b.dispatchEvent(new MouseEvent('click',o));
```

Classify each finding as one of:
- **handler throws** -- a JS error appears in the console on action.
- **never bound** -- no DOM mutation and no error (handler missing).
- **backend-gated** -- the control is a no-op because no task/session/backend is live.
- **visual** -- renders wrong (focus ring, spacing, contrast, clipping).

### 5. Analyze visually

Look at every screenshot you captured. Read the image; do not assume. Correlate what you
see with console errors. A finding is only real if a screenshot shows it.

### 6. Fix, rebuild, reload, re-verify

For a frontend fix:

```bash
# edit the source, then rebuild ONLY the frontend:
npx vite build packages/web   # or: bunx vite build packages/web
```

Then reload the desktop webview so it picks up the new dist (the shell serves the live dist
via `ZCODE_WEB_DIST`):

```
browser_eval  location.reload()
```

Re-screenshot the same state and compare **before vs after**. The fix is confirmed only when
the after-screenshot shows the corrected behavior.

For a Rust fix: stop the shell, re-run step 1 (the launcher rebuilds on staleness), re-attach.

### 7. Report

Append each finding to `visual-test-output/report.md` as you find it (never batch): severity,
category, screenshot path(s), repro steps, and for fixes a before/after screenshot pair.
Create `visual-test-output/screenshots/` for the images.

## Rules

- **Visual confirmation only.** Never claim a fix works without an after-screenshot you
  viewed. Never claim a bug exists without a screenshot showing it.
- **Before/after pairs** for every fix. Keep the before screenshot; do not overwrite it.
- **Full pointer sequences** for Radix/dropdown controls (see step 4) to avoid false "dead
  button" findings.
- **Check the console** after each action -- many bugs are invisible in the pixels.
- **Do not read the app's source to decide a bug exists.** Source is for fixing, not for
  discovering; the screenshot is the discovery evidence.
- **Isolated data.** Never point the shell at the user's real `~/.zcode` data during
  automated testing; use a scratch profile if the launcher supports it.
- **Never delete** screenshots or the report mid-session.
