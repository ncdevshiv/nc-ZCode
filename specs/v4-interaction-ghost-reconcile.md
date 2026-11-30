# V4 interaction ghost-dialog reconcile

## Problem

Clicking **Confirm** on a pending interaction (permission / userInput) runs the press
animation, the host resolves the interaction and returns `accepted`, the tool side-effect
commits (e.g. the file write lands) — yet the approval dialog never closes.

The host is correct: `resolve_interaction_command`
(`native/crates/nc-code-host/src/host_interactions.rs`) removes the interaction from the
registry and returns the authoritative cleared `pendingInteractions` as a `state.updated`
post-frame; the dispatcher enqueues that frame onto the same session FIFO right after the
`accepted` ack (`native/crates/nc-code-host/src/lib.rs`, the `RequestOutcome.post_frames`
path). The clear frame **is** emitted.

The failure is client-side projection: `pendingInteractions` only changes through a
whole-key `Object.assign` on a `state.updated` delta
(`packages/shared/src/zcode-protocol-v4/apply.ts`), and that delta is applied only when the
frame is sequence-aligned (`packages/ui/src/v4/conversationProjectionStore.ts`,
`applyFrame`, rules at the `fromSeq !== snapshot.seq` guard). When the clear frame is
sequence-gapped or late, it is dropped and a same-sub recovery is requested instead. The
observed live trace showed the clear never landing (`projHasRemoval:false`, repeated
`projection-still-present`), so the ghost persists.

## Owners

- **Authoritative pendingInteractions:** the host registry. The client never invents it.
  `snapshot.pendingInteractions` (as projected into `ConversationProjectionStore`) is
  the **sole authoritative store** and the **sole trigger for dialog visibility**.
- **Client projection of pendingInteractions:** `ConversationProjectionStore` (sole writer
  of conversation facts; UI is read-only).
- **Resolve ack tap:** `V4InteractionDialogs` (`resolveInteraction` send → ack).
- **Awaiting view state (new, renderer-local, NON-authoritative):** a per-card
  `{ pending: boolean, startedAt: number }` view flag plus an elapsed-time counter.
  It can **never create, delete or clear an interaction** and never changes dialog
  visibility. It exists only to (a) show the click→clear elapsed time and (b) feed a
  latency record; it is derived from the ack tap and cleared when the authoritative
  clear lands. It is renderer-local view state, not a conversation fact.

## Contract

1. A `resolveInteraction` ack with status `accepted`/`duplicate`/`noop` is a **durable
   host fact** that the interaction is no longer pending.
2. The projection must converge to that fact without inventing conversation state: the
   accepted path is the host's own authoritative projection (snapshot / aligned delta).
3. If the authoritative clear does not reach the aligned projection within a bounded window
   after the ack, the store escalates reconciliation via its **existing** same-sub recovery
   path — escalating to a **forced snapshot** when resume would not replay the cleared
   interaction. This reuses the established `expectAcceptedInputProjection` watchdog idiom;
   it does not add a second writer to `pendingInteractions`.
4. **User decision (2026-11-22, authoritative):** the dialog stays **visible**
   from click until the authoritative `pendingInteractions` clear lands. There is
   **no optimistic dismiss**. The person must visibly see how long the background
   effect is taking, so the card remains present and shows elapsed time while
   awaiting the authoritative clear.
5. A `resolveInteraction` ack (`accepted`/`duplicate`/`noop`) is a **durable host
   fact used only for watchdog/latency bookkeeping**. It must **not** be treated as
   a dismiss trigger, must not remove the interaction locally, and must not end the
   flight guard. Only the authoritative clear ends those.
6. The renderer-local awaiting flag is **non-authoritative**: it may render an
   elapsed counter and stamp latency timestamps, but it can never create or delete
   an interaction, never override `snapshot.pendingInteractions`, and must be reset
   on settle (authoritative clear, switch, or teardown).

## Required fixes from the 2026-11-22 deep audit (HIGH)

The following four root causes were confirmed by source audit and are **required**,
not optional hardening. They are the reason the visible delay exists; keeping the
dialog visible without fixing them would only make the slowness honest, not fast.

**(A) Flight guard lifetime — clear only on authoritative clear.**
The resolve flight guard is currently released on the ack, so a second Confirm
before the authoritative clear can double-submit. Fix: hold the guard until the
authoritative `pendingInteractions` clear lands (snapshot or aligned delta), and
apply the **same** guard to `elicitation` and `userInput` interactions, not only
`permission`. The guard stays renderer-local and non-authoritative; it gates
input, it never deletes an interaction.

**(B) Host clear-frame force-flush in the same FIFO.**
`native/crates/nc-code-host/src/host_interactions.rs:211-218`
(`project_interactions_update`) calls the projector with `force = false`, so the
authoritative clear frame is buffered (30/150 ms) even though the code comment
says it "always projects". `native/crates/nc-code-host/src/session.rs:2654-2658`
shows the FIFO enqueue point. Fix: `project_interactions_update` must force-flush
the clear frame in the **same session FIFO immediately after the ACK**, with no
30/150 ms buffering, so the authoritative clear is in order and not delayed.

**(C) Watchdog escalation must not be silently dropped.**
`packages/ui/src/v4/conversationProjectionStore.ts:1384-1391,1441-1454`: when a
recovery is already in flight, escalation sets `ackMode` to `null`/`snapshot` and
the escalation is dropped without re-arming, so a swallowed clear never gets a
forced snapshot. Fix: when escalation finds a recovery in flight, set an explicit
**upgrade intent** on that in-flight recovery (upgrade resume → forced snapshot)
and **re-arm** the watchdog so the escalation cannot be silently discarded. The
watchdog remains idempotent per `interactionId`.

**(D) Online `interactions_update` frames must survive the decoder/assembler gates.**
`packages/ui/src/v4/topicWireDecoder.ts:82-90` (fail-closed gate) and
`packages/ui/src/v4/wire-assembler.ts:200-209` (ordinal tombstone) can silently
drop a live `interactions_update` frame, including the authoritative clear.
Fix: online `interactions_update` frames must not be swallowed by the fail-closed
gate or the ordinal tombstone; a clear frame must be routed to the authoritative
projection path instead of being discarded. (This is the general form of the
sequence-gapped clear drop described in the Problem section.)

## Diagnostics (prod-safe, always-on)

Mirror the existing `window` ring-buffer pattern (`commandAckObservability.ts`,
`interactionDesyncDiagnostics.ts`):

- **Gap probe:** in the `applyFrame` drop branches, record
  `{ fromSeq, snapshotSeq, hasPendingInteractions, phase }` to
  `window.__zcodeInteractionGapE2E` so a live reproduction captures the exact
  sequence mismatch and whether the dropped frame carried a `pendingInteractions` change.
- **Recovery-outcome probe:** record recovery request/ack/settle for
  interaction-affecting gaps so we can see whether recovery ran and what mode
  (resume vs snapshot) it settled in.

These are bounded, lazy (`??=`), and carry no message payload.

## Idempotency / failure model

- The watchdog is idempotent per `interactionId` (re-registering is a no-op while armed).
- Escalation calls `requestRecovery` / forced-snapshot recovery — the existing bounded,
  retry-limited path; it cannot loop hotter than the current recovery machinery allows.
- If the interaction is already absent from the projection when the watchdog fires, it
  settles immediately (no-op).
- No timeout is used to mask a sync bug: the watchdog only *escalates the authoritative
  reconciliation*; it never fabricates or locally deletes the interaction as the final word.

## Acceptance

- Live-drive a gated file-write interaction, click Confirm, and observe the ghost close.
- The gap probe captures `{fromSeq, snapshotSeq}` for the dropped clear frame, and the
  recovery probe shows the escalation settling the ghost.
- `bun run typecheck`, `bun run lint`, `bun run architecture:check --changed`,
  `bun run verify:pre-push` pass.

### Deep-audit follow-up acceptance (2026-11-22)

1. **Root cause A — Given** a pending permission interaction whose authoritative
   clear has not landed, **When** the person clicks Confirm again,
   **Then** the flight guard (still held from the first click) blocks the second
   submit; the guard is cleared **only** by the authoritative clear, never by the
   ack. The same single-submit guard applies to `elicitation` and `userInput`
   interactions, not only `permission`.
2. **Root cause B — Given** a resolve whose authoritative clear is emitted by the
   host, **When** `project_interactions_update` projects it,
   **Then** the clear frame is force-flushed in the same session FIFO directly
   after the ACK with no 30/150 ms buffering, so it is sequence-aligned and
   arrives without the artificial delay
   (`host_interactions.rs:211-218`, `session.rs:2654-2658`).
3. **Root cause C — Given** the watchdog fires while a recovery is already in
   flight, **When** escalation is required,
   **Then** an explicit upgrade intent is set on the in-flight recovery and the
   watchdog re-arms; the escalation is never silently dropped and settles via a
   forced snapshot
   (`conversationProjectionStore.ts:1384-1391,1441-1454`).
4. **Root cause D — Given** an online `interactions_update` clear frame that would
   match the fail-closed gate or the ordinal tombstone,
   **When** the frame arrives,
   **Then** it is not silently discarded and reaches the authoritative projection
   path instead (`topicWireDecoder.ts:82-90`, `wire-assembler.ts:200-209`).
5. **User-visible elapsed time — Given** a pending permission card, **When** the
   person clicks Confirm and the authoritative clear has not yet landed,
   **Then** the card stays visible (no optimistic dismiss) and shows a visible
   elapsed-time counter that starts at the click and increments until the
   authoritative clear removes the card. This counter is the renderer-local
   awaiting flag; it never creates, deletes or clears an interaction.
6. **Latency record — Given** the click→ACK→authoritative-clear flow,
   **When** the authoritative clear lands,
   **Then** a bounded record `{interactionId, clickAt, ackAt, clearAt, totalMs}`
   is written to the existing diagnostics ring (`interactionGapDiagnostics.ts` /
   `commandAckObservability.ts`) and is dumpable via the app's existing debug
   capability. The recording is allocation-light: no per-frame allocations, no
   timers beyond one interval per pending interaction, and all awaiting state is
   cleared on settle so frame performance is unaffected.

## Implementation (landed)

Fix (3) + diagnose (4), both always-on and prod-safe. All gates pass:
`bun run typecheck`, `bun run lint` (0 errors; no warnings in changed files),
`bun run architecture:check --changed` (0 violations, TS boundary OK),
`bun run verify:pre-push` (lint + 23/23 language-boundary tests + architecture OK).

### File map

- `packages/ui/src/v4/interactionGapDiagnostics.ts` (new) — the gap-probe ring buffer
  (`window.__zcodeInteractionGapE2E`, MAX 60, lazy `??=`). Phases: `late-drop`,
  `gap-drop`, `recovery-requested`, `recovery-ack`, `recovery-settled`,
  `reconcile-escalate`. Carries `{frameFromSeq, frameToSeq, snapshotSeq,
  carriesPendingInteractions, recoveryMode}` — no message payload.
- `packages/ui/src/v4/conversationProjectionStore.ts` —
  - `deltasCarryPendingInteractions(frame)` helper: whether a dropped frame carried a
    `state.updated` patch with a `pendingInteractions` key (the smoking-gun signal).
  - Probe emits in the `applyFrame` late-drop and gap-drop branches, and in the recovery
    lifecycle (`requestRecovery` → `recovery-requested`; `issueRecovery` ack →
    `recovery-ack` with the settled mode).
  - `expectInteractionResolution(interactionId)` (public) + `reconcileResolvedInteraction`
    + `reconcileResolvedInteractions(snapshot)` + `requestForcedSnapshotRecovery()`:
    the idempotent watchdog. On ack, arm a `INTERACTION_RESOLUTION_GRACE_MS` (2.5s) timer;
    if the id is still in the authoritative projection when it fires, escalate via the
    existing same-sub recovery **forced to snapshot** (resume would not replay the
    swallowed clear). `reconcileResolvedInteractions` early-settles the timer once any
    authoritative projection (snapshot or aligned delta) no longer lists the id.
    `close()` clears the timers.
- `packages/ui/src/v4/V4InteractionDialogs.tsx` — resolve ack tap: on
  `accepted`/`duplicate`/`noop`, call the new `onResolveAckAccepted?(interactionId)` prop.
  The dialog still never writes `pendingInteractions`.
- `packages/ui/src/v4/SessionPane.tsx` — render `<V4InteractionDialogs
  onResolveAckAccepted={(id) => lease.store.expectInteractionResolution(id)}>`; wires the
  dialog's ack tap to the store watchdog (same `lease.store` handle the
  `expectAcceptedInputProjection` idiom uses).

### Why forced snapshot, not plain resume

The recovery `resync` defaults to **resume**, which replays only deltas *after*
`snapshot.seq`. A clear frame swallowed by a sequence gap is *before* the resumed base, so
resume never replays it — only a **forced snapshot** returns the host's authoritative
cleared `pendingInteractions`. `requestForcedSnapshotRecovery()` therefore issues the
recovery with `forceSnapshot: true` (upgrading an in-flight resume recovery when present).

### Tests — honest status

`packages/ui` has **no unit-test harness**: zero `*.test.ts/tsx` files and only
`lint`/`lint:fix` scripts. This projection layer is verified by app-level E2E, consistent
with the existing `expectAcceptedInputProjection` watchdog (also unit-test-free). No unit
test was added because there is no harness to extend and standing one up (mock
`ConversationTransport` + fake timers + frame sequences) would be an unprecedented
addition for this package. The diagnostic probe provides runtime evidence in a live
session, and the acceptance criteria above remain the verification path.

The same honest status applies to the 2026-11-22 deep-audit follow-up: the renderer
parts (flight guard, watchdog re-arm, decoder/assembler pass-through, elapsed
counter, latency record) have no unit harness and are verified by live E2E plus the
diagnostics ring/debug dump. Only the host-side force-flush (root cause B) has a
native test path; `packages/ui` does not. `bun run typecheck`, `bun run lint`,
`bun run architecture:check --changed` and `bun run verify:pre-push` remain the
static gates.
