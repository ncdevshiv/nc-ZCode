# NC-UI runtime vs Tauri 2 — tracked gap ledger

This is the authoritative list of what NC-UI lacks for ZCode's desktop shell,
and why. It is kept in ZCode because this is where the parity decision matters;
`G:/nc-ui` is not modified by this work. Upstream evidence lives in
`G:/nc-ui/docs/known-gaps.md`, `G:/nc-ui/docs/adr/`, `G:/nc-ui/README.md` and
`G:/nc-ui/protocols/feature-registry.json` (the machine-readable feature
registry). ZCode evidence is relative to this repository root.

Status values: **Open** (no implementation), **Partial** (works with a
caveat), **Won't fix here** (a deliberate scope decision, with reason),
**Out of scope** (belongs to the application, not the runtime). Evidence was
collected on 2026-11-20 from the checked-out trees.

Severity: **Blocker** (a normal ZCode desktop workflow breaks), **High**
(parity gap with a workaround), **Low** (nice-to-have or NC-UI is ahead).

## 1. Hard blockers

| Capability | Tauri 2 in ZCode | NC-UI status | Why | Impact | Status |
| --- | --- | --- | --- | --- | --- |
| Child webviews + CDP | `native/crates/nc-code-shell/src/browser_view.rs:477-615` (`add_child_webview`, `WebviewBuilder`), `:816-869` (WebView2 `CallDevToolsProtocolMethod`); port injected at `backend.rs:58-66` | Absent — no child-webview or CDP API in `G:/nc-ui/crates/ncui-webview-wry/src/host.rs`; no `cdp` in any `ncui-*` crate | No reason documented. Constraint: `G:/nc-ui/docs/adr/ADR-001-webview-strategy.md:15-16` ("does not patch, fork, or inject into the browser engine") and `known-gaps.md:538-541` (wry exposes no safe message seam; `unsafe_code="forbid"`) | Blocker — the Browser tool's native port disappears | Open, upstream |
| Host→page application events | `app.emit` for `zcode:desktop-command`, `zcode:deep-link`, `zcode:task-notification-click`, `zcode:desktop-zoom-changed`, `zcode:browser-view:event`, updater events (`native/crates/nc-code-shell/src/main.rs:260-262,279-281,449-458,609-625,1212-1240`; `updater.rs:160-234`) | Partial — built-in bridge events exist (`G:/nc-ui/packages/ncui-client/src/bridge.js:123-141`; `resized`/`moved`/`theme`/`tray`/`shortcut` in `ncui-webview-wry/src/host_scripts.rs:15,27`), no public app-defined emit API found in `ncui-runtime` | No reason documented. The seam is JSON-only (`G:/nc-ui/docs/adr/ADR-013-page-bridge.md:59-60`) | Blocker for deep-link delivery, notification click-through, browser-view events | Open, upstream |
| OS file drag & drop | `packages/web/src/main.tsx:410-419,1024-1057` (`onDragDropEvent`) | Partial/absent — only GPU-island internal routing (`G:/nc-ui/crates/ncui-gpu/src/input.rs:150-169,694-712,1790-1816`), no native drop path | No reason documented | Blocker — normal file attachment workflow | Open, upstream |
| Custom drag regions / titlebar | CSS `[app-region:drag]` / `[app-region:no-drag]` across `packages/ui` (e.g. `WelcomeScreen.tsx:40`, `OccupationOnboarding.tsx:277`); zoom/theme sync `main.rs:638-649` | Partial — manifest has `decorations`/`transparent` (`G:/nc-ui/docs/known-gaps.md:784-790`), no drag-region API | No explicit reason for drag regions; the documented gap is "a menu and a per-application display mode" (`known-gaps.md:828`) | Blocker — with undecorated windows and no drag region the window cannot be moved | Open, upstream |
| macOS window host | Signed/notarized release validation `scripts/doctor-macos-release-app.sh:5-23,91-101` | Explicitly `not_implemented` — `G:/nc-ui/protocols/feature-registry.json:1913-1915`, `README.md:91,100-104` | "no macOS host is reachable"; deeper: "tao's macOS backend panics — `On macOS, 'EventLoop' must be created on the main thread!` … This host creates the loop on a worker thread by design" (`known-gaps.md:167-176`) | Blocker if macOS ships; this runtime is Windows-first | Open, upstream |
| Long-lived stdio NDJSON child | ZCode's CLI/MCP transport is multi-message persistent (`packages/shared/src/zcode-protocol-v4/transport.ts:375,420`; `native/crates/nc-code-services-agent/src/runtime.rs:149`) | Partial — one-shot sidecar: `G:/nc-ui/crates/ncui-runtime/src/native.rs:292-329` writes one JSON document to stdin and reads one from stdout | "The contract is one JSON document on the program's standard output" (`native.rs:310`) | Blocker for that transport; not used by this shell because the backend is embedded in-process | Open, upstream |

## 2. High-impact parity gaps

| Capability | Tauri 2 in ZCode | NC-UI status | Why | Impact | Status |
| --- | --- | --- | --- | --- | --- |
| Print to PDF | `native/crates/nc-code-shell/src/main.rs:961-985`, `print_pdf.rs:1-83` (WebView2 `PrintToPdf`, WKWebView `createPDFWithConfiguration`, WebKitGTK `WebKitPrintOperation`) | Absent — no print API in NC-UI | No reason documented. Constraint: no safe platform-webview seam (`known-gaps.md:538-541`) | User-facing PDF export lost | Open, upstream |
| Window screenshots | `window_screenshot.rs:1-224` (`CapturePreview`, WKWebView snapshot, WebKitGTK snapshot); command at `main.rs:1166` | Absent — no capture API | No reason documented; same platform-seam constraint | Bug-report screenshots lost | Open, upstream |
| Notification click handling | Task id registry `main.rs:414-433`, click → `zcode:task-notification-click` `main.rs:1220-1240` | Partial — `native.notifications` raises only (`feature-registry.json:2533`) | No click-specific reason; ADR-015 `G:/nc-ui/docs/adr/ADR-015-native-capabilities.md:27-47` explains one-shot platform tools | Click-to-task flow lost | Open, upstream |
| Devtools | `main.rs:592-598`; release enables wry `devtools` (`nc-code-shell/Cargo.toml:17-20`) | Absent — `known-gaps.md:829` | "Its **Windows** backend opens the inspector … reports `is_devtools_open() == false` unconditionally and makes `close_devtools()` a no-op … The three methods are also `#[cfg(any(debug_assertions, feature = \"devtools\"))]`" | Debugging workflow lost | Open, upstream |
| Stable asset origin / localStorage | Port pinned to 43117 (`backend.rs:156-165`) | Partial — asset server defaults to port `0` (`G:/nc-ui/crates/ncui-app/src/assets.rs:70-74`); page state via `state.save/load` (`application.rs:1001-1044`) | "Zero means 'any free port', which is what a development server wants" (`assets.rs:70-74`); no documented reason for localStorage persistence | Handled here: backend origin comes from `zcode.backendOrigin`; UI preferences use NC-UI page state | Partial, mitigated |
| SPA fallback / asset transforms | `native/crates/nc-code-server/src/static_files.rs:43,113-116`, enabled at `backend.rs:117`; bundling in Vite | Partial — loopback server with ETag/304 (`G:/nc-ui/crates/ncui-app/src/assets.rs:99-103,490-550`), pure file serving | "There is no bundler… The asset server serves the files that are on disk… does not transform a file it is asked for" (`known-gaps.md:695-698`) | Handled here: web assets are prebuilt by Vite before launch | Partial, mitigated |
| Auto updater / signed installers | `Cargo.toml:27`, `main.rs:1093`, `updater.rs`; **caveat:** empty `pubkey`/`endpoints` in `tauri.conf.json:31-34` | Partial — `ncui build --installer`, digest-checked `update --from`; no automatic check, signs only the runtime binary (`known-gaps.md:739-782`) | "What is still absent is anything *automatic*: nothing checks on a schedule…" (`known-gaps.md:773-775`); "An installed application is not a signed artefact" (`known-gaps.md:777-779`) | No auto updates; ZCode's feed is unconfigured too | Out of scope, tracked |
| MSI / per-machine install | `tauri.conf.json:36-40`; macOS release doctor | Partial — per-user self-installing executable and registry identity (`known-gaps.md:739-782`) | "No MSI, no per-machine install, and nothing automatic" (`known-gaps.md:822`) | Enterprise distribution gap | Open, upstream |
| Native menus | macOS menu/accelerators `app_menu.rs:338-501`; Windows strip intentionally absent | Absent — `known-gaps.md:828` | "on **Windows** its entry point is `pub unsafe fn init_for_hwnd(hwnd: isize)`, and `unsafe_code = \"forbid\"` is a workspace-wide ban this project has refused to lift for any reason" | Low on Windows (ZCode removed the strip), High on macOS | Won't fix here |
| Telemetry → OTLP | `main.rs:1014-1062`, `telemetry.rs:1-13,198` | Partial — `JsonLinesExporter` writes to any `Write` (`G:/nc-ui/crates/ncui-observability/src/exporter.rs:14-24,59-63`), no OTLP/renderer bridge | "sink is the caller's decision" (`G:/nc-ui/crates/ncui-observability/src/lib.rs:32`) | Renderer telemetry lost | Open |
| Device id | `device_id.rs:36,96-97`, `main.rs:1173` | Absent — no module in `G:/nc-ui/crates/ncui-native/src/lib.rs:53-64` | No reason documented | Falls back to the web fingerprint | Open |
| Chrome data import | `chrome_import.rs:1-22,1009-1010` | Absent | No reason documented — application feature, not runtime capability | First-run import lost | Out of scope |
| Editor discovery / `openInEditor` | `editors.rs:1-9,94,396,410`, `main.rs:1167-1168` | Absent | No reason documented | Convenience lost | Out of scope |
| MCP config-file IO | `mcp_config.rs:1-9,359-375,634-635` (scopes, atomic save, legacy migration) | Partial — `runtime.mcp_adapter` (`feature-registry.json:1347`) is an MCP adapter over the JSON-RPC surface, not config-file IO | No reason documented | ZCode-format config IO lost | Out of scope |
| Remote host discovery (WSL/Docker/SSH) | `remote_discovery.rs:1-7,80-191`, `main.rs:989-1012,1155-1158` | Absent | No reason documented | Remote-workspace discovery lost | Out of scope |
| Crash capture | `crash_capture.rs:1-10,108`, hook at `main.rs:1065-1069` | Partial — ADR-001 `G:/nc-ui/docs/adr/ADR-001-webview-strategy.md:23-24` requires crash detection, but no on-disk report module | No reason documented | Crash diagnostics lost | Open, upstream |
| Selftest modes / CDP visual harness | `--window-selftest`, `--browser-recording-selftest`, `--computer-selftest`, `--browser-selftest` (`main.rs:1070-1081`); `G:/ZCode-main/.agents/skills/visual-test/SKILL.md:15-23,37,121` | Absent — real-window page tests instead (`G:/nc-ui/crates/ncui-webview-wry/tests/page_bridge.rs`, cited in ADR-013:69-71) | No reason documented; no CDP exists to drive | Scripted visual verification unavailable | Open, upstream |
| Zoom | `main.rs:444-481,549-553`, emits `zcode:desktop-zoom-changed` | Absent — no `zoom` symbol in `ncui-*` crates | No reason documented | Zoom shortcuts lost | Open, upstream |
| JS-only native commands | Rust `generate_handler!` surface (`main.rs:1122-1200`) | Partial — app commands must be Rust (`known-gaps.md:801-805`), page commands are JS-only and cannot own native modules | "There is no way for an application written only in JavaScript to register a native command… This is the largest remaining difference from a framework whose native side is a packaged library rather than a compiled host" | Porting cost, not a runtime break | Open, upstream |
| Security capability model shape | ACL per webview (`capabilities/default.json:1-10`, `permissions/shell.toml:15-93`) | Different but present (`core.capability_model` `feature-registry.json:57`, `security.authorization` `:572`); page consent is still a bool (`known-gaps.md:193-220`) | "A bare `consent: true` authorizes nothing there [agent path]… [page path] still the bool" (`known-gaps.md:198-204`) | Different review story, not a functional gap | Partial, tracked |

## 3. Low / reverse gaps

| Capability | Observation | Status |
| --- | --- | --- |
| Global shortcuts | NC-UI implements manifest-declared shortcuts (`feature-registry.json:3478-3494`, `ncui-native/src/hotkey.rs`); the current ZCode shell has none | NC-UI ahead — usable here |
| Window state / named places | NC-UI `webview.window_state` `:2850`, `window_places` `:2954`, `window_presentation` `:3006`, `window_shape` `:3060`; ZCode relies on config/renderer state | NC-UI ahead — usable here |
| Portable bundle / digest update | NC-UI `process.bundling` `:2587`, `installer_file` `:3376`, `bundle_verification` `:3587`, `update_path` `:3428` | NC-UI ahead in mechanism, behind in signing |
| Clipboard / notifications implementation | NC-UI implements both via platform tools (`known-gaps.md:865-871`, ADR-015:29-32) | Partial — slower: "a few hundred [ms] on PowerShell, where a direct binding would cost microseconds" |
| Deep links | Windows/Linux implemented; `app.link` command (`application.rs:231-253`) | Partial — "macOS needs the bundle's `Info.plist`" (`known-gaps.md:821`) |
| Single instance / tray | Implemented (`feature-registry.json:2640`, `:3533`) | Parity; tray has no menu (`known-gaps.md:827,856-863`) |
| GPU island text cost | No Tauri equivalent | NC-UI-specific tax: "a twelve-character line costs a median 183 µs … 77 µs with them cached" (`known-gaps.md:415-418`) |

## 4. Honesty notes

- ZCode's Tauri updater is compiled and wired but configured with empty
  `pubkey`/`endpoints` (`tauri.conf.json:31-34`); this tree also has no script
  invoking `tauri build`, so installer production is not evidenced here.
- NC-UI's registry marks 69/70 features complete, but `known-gaps.md:101-151,242-267`
  documents that the validator proves file existence, not truth, and that 13
  false citations were corrected. Registry status alone is not evidence of
  behaviour.
- Every "No reason documented" entry is deliberate: NC-UI's own docs do not
  state a rationale. The constraint quoted beside it is code evidence, not an
  inferred or invented decision.

- NC-UI action names are lowercase-only: an application-registered command must start with a lowercase letter and contain only lowercase letters, digits, `.`, `_` or `-` (`G:/nc-ui/crates/ncui-webview/src/seam.rs:339-347`). The first live launch failed when the handshake was named `zcode.backendOrigin`; it is now `zcode.backend_origin`. This is a naming constraint, not a missing capability, and is recorded so a future port does not repeat it.

## 5. Updating this ledger

When a gap is closed, change its Status to `Partial`/`Out of scope` as
appropriate, add the commit and the test/command that proves it, and keep the
old evidence row — this file is an append-oriented record, not a snapshot. When
a new Tauri capability is added to ZCode, add a row in the same change.
