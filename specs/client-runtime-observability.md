# Client runtime observability (crash / fail / delay / correlate)

## Problem

In production the renderer logger is a full no-op (`packages/ui/src/logger.ts`
`isLoggerLevelEnabled` returns false when `PROD`). Existing probes (ack, interaction
desync/gap, ui-interaction) already write bounded `window` ring buffers to survive that,
but three classes of evidence are still lost:

1. **Crash:** there is no global `window` `error` / `unhandledrejection` handler, and React
   error-boundary errors are only forwarded to the external ARMS SDK
   (`reactErrorArmsTelemetry.ts`) — nothing keeps a **local** copy. A render crash such as
   `e.map is not a function` surfaces in a section fallback and then vanishes.
2. **Delay:** command round-trips are summarized per-call-site (`commandAckObservability`)
   but there is no transport-level latency record that flags slow or stuck commands.
3. **Correlation:** the probes live under unrelated `window` keys with no single query, so
   reconstructing "what was the app doing right before it crashed" is manual.

Goal: an always-on, prod-safe layer such that any crash, failure, or delay leaves behind
**what / where / when / why** in a `window` buffer that survives the no-op logger and is
readable from one console API.

## Owners

- **Shared ring core:** `packages/ui/src/diagnostics/ringBuffer.ts` — the single
  implementation of the bounded, `??=`-lazy, splice-oldest ring that every probe uses.
- **Crash evidence:** `packages/ui/src/diagnostics/runtimeCapture.ts` — global `error` /
  `unhandledrejection` listeners + a `captureReactError` entry the error boundary calls.
  Sole writer of the `errors` ring.
- **Delay evidence:** `packages/ui/src/diagnostics/commandLatencyDiagnostics.ts` — records
  command round-trips. The transport wrapper in `replaceableConversationTransport.ts` is
  the only call site (single choke point all `sendCommand` traffic already flows through).
- **React boundary:** `ErrorBoundary.tsx` reports to `captureReactError` alongside the
  existing ARMS forward; it does not change fallback rendering.
- **Correlation / query:** `window.__zcodeDiag.dump()` aggregates every probe ring.

## Contract

1. Always-on and prod-safe: ring writes are constant-time, bounded, carry **no message
   payload / user content**; stacks are redacted via the shared `redactTelemetryText`
   (same path the ARMS forward uses) before storage.
2. Rings are bounded and lazy (`??=`); overflow drops the oldest. No unbounded growth, no
   hot-path allocation beyond one object push.
3. Every entry carries a wall clock (`at = Date.now()`) **and** a monotonic
   (`t = performance.now()`) timestamp so entries are both human-locatable and
   delta-comparable with the existing interaction/ack probes.
4. Existing probe public surfaces are preserved: each `record*` function keeps its name and
   its existing `window.__zcode*E2E` key keeps working. Unification is internal (they now
   allocate through the shared ring core) plus an additive `__zcodeDiag` aggregator — it is
   not a key rename, so no existing consumer or muscle memory breaks.
5. Crash-time correlation is best-effort and read-only: on capture, `runtimeCapture`
   snapshots counts + last entries of the other probe rings. It never mutates them.
6. Install is idempotent and must happen before `createRoot` (import-side-effect, matching
   `uiInteractionTrace`), because a first-frame Root crash runs no effect.

## Failure model

- Listener/callback exceptions are swallowed inside `try/catch` — diagnostics must never be
  the thing that crashes the app.
- If `performance` / `window` are absent (Node/test), capture degrades to a no-op.
- Redaction failure falls back to a truncated raw string rather than throwing.
- The transport latency wrapper re-throws the original command error after recording it; it
  never swallows a command failure.

## Acceptance

- `bun run typecheck`, `bun run lint`, `bun run architecture:check --changed`,
  `bun run verify:pre-push` pass.
- A simulated uncaught error and a simulated rejected promise each land in the `errors`
  ring with `what` (message), `where` (stack), `when` (`at`/`t`), and `why` (kind/source).
- `window.__zcodeDiag.dump()` returns every probe ring + errors + commands in one call.
- Slow commands (round-trip over threshold) are flagged in the `commands` ring.
