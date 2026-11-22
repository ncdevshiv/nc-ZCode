# NC-UI improvement backlog

Companion to `docs/ncui-runtime-gaps.md`. That document lists what NC-UI lacks
**for ZCode's desktop runtime**; this one lists everything NC-UI itself
documents as missing, partial, limited, or needing work, with the reason.

Method: evidence-first. Every row cites a file/line or a feature-registry id in
`G:/nc-ui`. A quoted reason is NC-UI's own wording; "No reason documented"
means the upstream text states the limit but not why, and the adjacent
constraint is code evidence, not an invented rationale. Items NC-UI marks as
fixed are not kept in the open tables: they move to §0 with the evidence that
closed them, so the tables hold only what is still open.

Priority: **P0** blocks the ZCode NC-UI runtime or a normal user workflow;
**P1** is a material capability/performance gap; **P2** is process, docs, or
nice-to-have work.

## 0. Closed upstream on 2026-11-21

Closed by the batch staged in `G:/nc-ui` that day (86 files) plus the committed
seams work. Nothing here is claimed by ZCode; each row names the upstream
evidence.

| Was | Closed by | Evidence |
| --- | --- | --- |
| Host→page application events | `Runtime::emit(window, …)`/`emit_all(…)` are the one delivery path; a failed delivery is an error naming the window; broadcast returns the count reached. The JSON-RPC method `ncui.app.emit` wraps them. Still open *for ZCode*: `Application` exposes no emit passthrough to an embedder and the shell has no event producer yet. | `G:/nc-ui/crates/ncui-runtime/src/lib.rs` (emit/emit_all/event_script), `changelog/unreleased/2026-11-21-seams-completed-drag-events-cdp-macos.md` |
| OS file drag & drop, custom drag regions | Drops reach the page as a bridge `drop` event with `{paths}`; `[data-ncui-drag-region]` mousedown reaches `tao::drag_window`, refusals reported as refusals. | `G:/nc-ui/crates/ncui-webview-wry/src/host_scripts.rs:20-33`, same seams fragment; commits `fc12f27`, `2381f3d` |
| Stable loopback origin option | `Application::launch_with_port` and a `port` argument to `launch_with`. | `G:/nc-ui/crates/ncui-runtime/src/application.rs:100-112`, commit `be930f5` |
| Binary page-bridge payloads | Asset server answers `POST` (bounded by `MAX_REQUEST_BODY_BYTES`, 413 before a byte is read, 405 on a file path); measured ~176 MiB/s at 64 KiB. The small-round-trip latency row below remains open. | `changelog/unreleased/2026-11-14-binary-post-channel.md` |
| State-preserving reload sharp edge | `window.__ncui_state` snapshot/restore via `/__ncui/reload.js`, opt-in by one script tag; the scaffold seeds from the restored global; a name-only check would have preserved nothing and was caught by a test. | `changelog/unreleased/2026-11-14-state-preserving-reload.md`, `G:/nc-ui/crates/ncui-runtime/src/reload.rs` |
| Native command registration from JS (page half) | Manifest `page_commands` + `window.ncui.registerCommand`, gated by `requires`, answered under the original correlation id. The JS-owned *native module* half stays open (§1). | `changelog/unreleased/2026-11-14-js-command-registration.md` |
| Any-language command registration (sidecar half) | Manifest `sidecars`, one-line JSON each way, run inside the `process` runner's containment. The persistent NDJSON transport stays open (§1). | `changelog/unreleased/2026-11-14-sidecar-command-registration.md` |
| Consent token instead of page `consent: true` | Production path for `ncui.consent.mint`. | commit `7693070` |
| Native file/save dialogs | `dialog.pick_file`/`dialog.save_file` behind the `dialogs` feature; `dialog_unavailable` named on a build without it. No folder-picker command is registered. | `changelog/unreleased/2026-11-14-file-dialogs-capability.md`, `G:/nc-ui/crates/ncui-runtime/src/native.rs:92-112` |
| Interface locale & text direction | `describe` answers the platform `locale` and a derived `text_direction`; the manifest validates `default_locale` (BCP 47). | `changelog/unreleased/2026-11-14-locale-and-text-direction.md`, `G:/nc-ui/crates/ncui-runtime/src/describe.rs` |
| GPU text shaping (bidi runs) | Bidi run shaping landed in the GPU renderer. | `changelog/unreleased/2026-11-14-bidi-run-shaping.md` |
| Island row cost | Row elision landed. | `changelog/unreleased/2026-11-14-island-row-elision.md` |
| Worker pool start cost | Lazy worker pool. | `changelog/unreleased/2026-11-14-lazy-worker-pool.md` |
| Stale changelog fragment (sidecar JS half) | Superseded by the js-command-registration fragment, which closed the JS half. | `changelog/unreleased/2026-11-14-js-command-registration.md` |
| macOS host threading design | ADR-018 implemented (`run_on_main_thread`). Not verified: no macOS machine ran the gate, and the first cut broke Windows (ungated `Quit` arm) — fixed by the gating patch recorded in `changelog/unreleased/2026-11-21-quit-arm-gated-to-macos.md`. The registry still says `not_implemented`. | `G:/nc-ui/docs/adr/ADR-018-macos-host.md`, same fragment |

## 1. Add — missing capabilities

| Item | Why / constraint (evidence) | Priority |
| --- | --- | --- |
| Child webviews + CDP | ADR-017 Phase 1 is *logical* child windows (a second top-level window with its own grant, not an embedded view). Phase 2 is **implemented, committed, and live-verified upstream (2026-11-22)**: the engine is created with `--remote-debugging-port=0`, the port is read from `DevToolsActivePort`, `ncui.cdp.send` delivers the command over a loopback WebSocket to the page's own DevTools endpoint, and a real WebView2 answers `Browser.getVersion` through it (automated in the wry host suite). **Phase 3 complete (2026-11-22, upstream commits `cf3b86c` → `d7cfb09`)**: the `ncui-webview-child` policy crate (validated requests, registry, handles, headless refusals), the wry engine binding (`build_as_child` + `set_bounds` geometry sync), the agent-facing `ncui.window.child.create/bounds/close/list` dispatch methods, and the live-window test — a real parent embeds a child, moves it, and stays alive. | P0 → closed (transport live-verified; embedded children shipped with the live-window test) |
| macOS window host | tao panics: "On macOS, 'EventLoop' must be created on the main thread!" and `PlatformSpecificEventLoopAttributes` is empty, so there is no any-thread switch; this host uses a worker thread by design (`known-gaps.md:153-176`; registry `cross_platform.verification.macos`). ADR-018 is implemented but unverified (§0). | P0 |
| Long-lived stdio NDJSON sidecar | One JSON document in / one out per process (`ncui-runtime/src/native.rs:292-329`); "The contract is one JSON document on the program's standard output" (`native.rs:310`). The new `sidecars` manifest field answers the page-calls-a-program case, not the persistent-transport case. | P1 |
| Windows native menu bar | `muda`'s Windows entry point is `pub unsafe fn init_for_hwnd(hwnd: isize)` and `unsafe_code="forbid"` is a workspace-wide ban; needs a safe seam or a written ADR-012 exception (`known-gaps.md:828`). | P1 |
| Colour dialog | "`rfd` does not provide one, and adding it is a separate decision" (`known-gaps.md:826`). | P2 |
| Devtools / web inspector | `ncui.cdp.send` is now backed by the real transport (§1), and `ncui.window.devtools.open/close/state` were added upstream (2026-11-22): open and close work; the state answers `open`/`closed`/`unknown`, and on Windows it answers `unknown` because wry's Windows backend cannot report the inspector's state. The honest-answer rule is kept rather than papered over. | P1 → P2 (open/close work; Windows state honestly unknown) |
| Engine choice / second host backend | The shipped host is the only engine; no reason documented (`known-gaps.md:495-497`). A second engine would need the same seam-based policy. | P2 |
| Mobile host | "No mobile story at all" (`docs/goal-prompt.md:40,219-225`). Suggested shape: `ncui-webview-mobile` adapter behind a feature, with its own ADR. No reason documented. | P2 |
| WASI / threads / SIMD / component-model binary | A component is a core WASM module speaking the project contract; a component-model runtime is a "Larger dependency tree, and the binary format is still moving" (`docs/adr/ADR-016-component-host.md:82`). | P2 |
| WASM component hot reload | Host loads components but has no reload-on-change (`goal-prompt.md:346-347`). No reason documented. | P2 |
| Page preferences migrations | A page that changes the shape of stored data reads its own older shapes (`known-gaps.md:825`; ADR-014 `:21`). No reason documented. | P2 |
| Automatic updates, signed application bundles, per-machine/MSI install | "nothing checks on a schedule"; the pipeline signs the `ncui` binary, "not applications built with it, so a bundle carries no signature of its own"; registrations are user-run scripts because a build that rewrote the registry would depend on the machine that ran it (`known-gaps.md:761-783,822`). | P1 |
| Bundler / transform layer | A built-in Rust transform layer vs a dev-server proxy trades against "the no-Node, auditable surface this project treats as its moat"; recorded rather than decided unilaterally (`known-gaps.md:680-697,722-725`). | P2 |
| JS-owned native module | Page commands and sidecars cover the JS and any-language halves of C3; a command answered by a native module owned from JS still needs a JS engine in the host — an ADR-012 dependency decision (`known-gaps.md:801-805`). | P1 |
| System integration: default scheme registration, file associations, `open_with`, badge/progress | `goal-prompt.md:208-209`. No reason documented. | P2 |

## 2. Enhance — partial implementations and performance

| Item | Why / constraint (evidence) | Priority |
| --- | --- | --- |
| IPC round-trip latency | 0.375 ms vs Electron 0.188 ms; in-process half is p99 900 ns, so 99.8% is the boundary. "wry's public API exposes no `PostWebMessageAsJson` seam, and `unsafe_code = "forbid"` rules out calling the COM interface directly" (`known-gaps.md:519-541`; `completion-audit.md:59-67`). The POST channel (§0) improves throughput, not the small round trip. | P1 |
| GPU island pixels crossing the CPU | "~1 MB/frame at 640×480"; "wry's public API has no shared-texture or child-surface seam, so a zero-copy path is not expressible through the port this runtime draws through" (`known-gaps.md:384-401`). | P2 |
| CPU glyph rasterisation | GPU needs a stencil or analytic coverage pass; "a project of its own", and pixels cross to CPU for readback regardless. Caching cuts a 12-character line from 183 µs to 77 µs (`known-gaps.md:410-434`). | P2 |
| Full UAX #9 bidirectional text | Bidi run shaping and locale/direction metadata landed (§0); the full algorithm — bidi marks, paired brackets, number shaping — is still "a scoped, audited addition under ADR-012 if it is wanted" (`known-gaps.md:450-476`). | P2 |
| Deep links on macOS; shell association cache | "macOS needs the bundle's `Info.plist`"; "a scheme registered during a session may not be live in it: Windows resolves associations through a cache the shell refreshes on its own schedule" (`known-gaps.md:821,823`). | P2 |
| Notification identity & attribution | Every platform honours do-not-disturb and a host cannot know the user's choice; Windows AppUserModelID "is packaging work" (`ADR-015-native-capabilities.md:42-48`). | P2 |
| Clipboard latency | Platform tool launch: "a few hundred [ms] on PowerShell, where a direct binding would cost microseconds"; `arboard`-style bindings need FFI the workspace forbids — a dependency decision under ADR-012 (`known-gaps.md:865-871`). | P2 |
| Process-tree containment for detached children | `start`/`setsid`/re-parenting escapes `taskkill /T`; closing it needs a Windows job object or Linux cgroup, "which `std` does not expose and this workspace cannot reach without FFI or a new dependency" (`known-gaps.md:873-887`). | P1 |
| Release reproducibility across directories | Two clean Windows builds differ by 403,978 bytes: "a dependency's build script writes into its `OUT_DIR`, and that path is compiled into the binary"; `/Brepro` fixes timestamp but not the embedded path, and patching the dependency is ruled out (`known-gaps.md:638-663`). | P2 |
| Virtualisation cost bound | An early-returning O(n) walk can skip the counter; "Every bound here is a ratio, and a ratio is blind to a constant"; the fix is instrumentation and "it is real work and it is not done" (`known-gaps.md:82-99`). | P2 |
| Benchmark regression gate | Median comparison fired on 2/7 runs of identical code; a 2.0× outlier set the tolerance "because a gate set exactly at the noise ceiling has no margin on a busier day"; `--enforce` needs dedicated quiet runners (`known-gaps.md:6-80`). | P2 |
| Component calls concurrently | "Calls into one component are serialised behind a mutex" because a store is single-threaded; concurrency needs one instance per caller (`ADR-016-component-host.md` Consequences). | P2 |
| Application icon format coverage | A PNG inside an `.ico` "needs a decompressor this runtime does not carry"; RLE and unusual bit depths are refused, with the error reported to the person who named the file (`known-gaps.md:792-799`). | P2 |
| Binary size after `--profile minimal` | 4.902 MiB vs Tauri 3.2 MiB; "a window host without the renderer cannot go below ~4.9 MiB on this toolchain" — architectural residual (`known-gaps.md:565-573`). | P2 |

## 3. Improve — verification, process and documentation

| Item | Why / constraint (evidence) | Priority |
| --- | --- | --- |
| Feature-registry validator should prove claims, not file existence | "`verified: true` is … a claim made by the party being audited"; 13 false citations were found; generating the registry from evidence "is the right long-term design and it has not been built" (`known-gaps.md:101-151,242-271`). | P1 |
| Generate measurements into docs; stop hand-transcribing figures | "a number transcribed by hand into a document eventually stops describing the artifact it came from" (`known-gaps.md:23-43`; `completion-audit.md:195-196`). | P1 |
| CI job guarding the `windows` crate pin | `wgpu` 29 and `tao` 0.33 disagree and `gpu-allocator` sits between them; "a routine `cargo update` will undo it" and the resulting error says nothing about versions; "there is not one yet" (`known-gaps.md:624-636`). | P1 |
| Update stale ADR "Implementation status" sections | ADR-001 `:29`, ADR-002 `:32`, ADR-003 `:33`, ADR-004 `:28`, ADR-010 `:29` still say shipped features are missing; the registry marks them complete. Dated 2026-10-01 and never updated. | P2 |
| Run libFuzzer on Windows or record it as permanently Linux-only | "the x64 AddressSanitizer runtime is absent from the MSVC toolchain (only the `i386` libraries are present)", and MinGW's g++ rejects libFuzzer's shim; the Windows binary "has not been executed on Windows" (`known-gaps.md:273-309`). | P2 |
| Make `make gate` available on the host | "`make` is not installed", so each step had to be run directly with `PIPESTATUS` (`changelog/unreleased/2026-11-14-full-gate-windows-defects.md:3`). | P2 |
| Placeholder scanner should distinguish marker words in prose | The scanner "cannot tell a marker of unwritten work from the English word in a sentence" and flagged `placeholder`, `temporary`, `stub` in comments (same fragment `:16-26`); exemptions are already reported in CI output (`scan.rs:24-37,239-262`). | P2 |
| Run comparison on Linux/macOS and verify the fourth side | Those legs "wait on those hosts"; one side "has no verified upstream in this repo, so its figures remain a claim" (`goal-prompt.md:379-408`). | P2 |
| Keep the disclaimer accurate about AI-written, experimental status | "`It is not` [correct/secure/production-ready]. Treat NC-UI as an experimental runtime"; known discrepancies are tracked in `docs/known-gaps.md` (`DISCLAIMER.md:1-50`). Keep this current as gaps close. | P2 |
| Triage external readiness critique | `docs/app-readiness-goal-prompt.md:41-69,126-147,195-234` claims the host runtime is absent and lists drift; current tree has `webview.engine`/`webview.host` complete. Third-party prompt, not NC-UI's own state — triage before acting. | P2 |

## 4. Deliberate limits — change only with an ADR

| Limit | Stated reason (evidence) |
| --- | --- |
| Theme is reported, not chosen | "the theme is the user's setting for the whole machine — a window that picked its own would disagree with every other one on the screen" (`known-gaps.md:841-846`). |
| `wry-engine` off by default | "a machine with no display and no `webkit2gtk` must still build the workspace. That is deliberate"; release/CI enable it (`known-gaps.md:478-488`). |
| `SafePath` containment is lexical, not symlink-following | `canonicalize` would follow symlinks (TOCTOU race) and error on paths that do not exist yet, turning "create a new file" into a denial (`known-gaps.md:234-240`). |
| Scheduler ageing will not promote background above interactive | "Ageing that could promote background work above interactive work would break the no-starvation invariant" (`known-gaps.md:187-191`; ADR-005 rejected alternatives). |
| GPU surface set up once per process, first window only | Repeating it "would bring up a device per window on the engine's single thread", making queued requests wait (`known-gaps.md:369-378`). |
| Notifications cannot guarantee delivery or attribution | Do-not-disturb is the user's choice and cannot be known by the host (`ADR-015:42-48`). |
| Every new native capability needs an ADR-012 exception | "Adding them without that bar is how a runtime ends up with an unaudited native surface" (`known-gaps.md:832-839`). |
| No claim of "better in every respect" | "The objective asked for a proof of superiority in every respect; the measurement does not support that claim and it is not made" (`completion-audit.md:24`). |

## 5. Integration findings from the ZCode runtime work

These are recorded in `docs/ncui-runtime-gaps.md` and are included here for
completeness:

- NC-UI action names must start lowercase and contain only lowercase letters,
  digits, `.`, `_`, `-` (`ncui-webview/src/seam.rs:339-347`). Our first live
  launch failed on `zcode.backendOrigin`; the handshake is now
  `zcode.backend_origin`. This is a constraint to design around, not a defect.
- The page is served by NC-UI's asset server while the embedded backend uses a
  pinned port; the page origin is now pinned too (`launch_with` port argument,
  §0), so both origins are stable and the per-application workaround is gone.
- Built-in events (`resized`/`moved`/`theme`/`tray`/`shortcut`) and
  application-defined events (`Runtime::emit`) now share one delivery path;
  the remaining ZCode-side work is a producer (deep link, notification click)
  and an `Application` emit passthrough, not the mechanism.
- `ncui build` produces a portable directory and self-installing executable,
  not a signed MSI/NSIS package — relevant to ZCode distribution parity.

## 6. Suggested order

1. Child webviews that are views, not windows, or an explicit decision not to
   pursue them (ZCode's Browser tool depends on it; ADR-017 Phase 1 is logical
   windows only, Phase 2 transport is done).
2. `Application`-level emit passthrough so an embedder can produce events
   without owning the `Runtime`.
4. macOS host verification on a real Mac; the registry stays
   `not_implemented` until a gate runs there.
5. IPC small-round-trip latency (the POST channel did not touch it).
6. Process-tree containment; consent-driven page commands in ZCode's shell.
7. Menu bar, colour dialog, devtools — each behind an ADR-012 decision.
8. Registry generated from evidence; measurements generated into docs.

Nothing in `G:/nc-ui` was modified by this backlog. The one exception in the
upstream tree is the Windows compile fix recorded in §0's last row, which the
staged batch itself had broken.
