# Permission mode gate — collaboration modes reach the tool authorization gate

## Problem statement (root cause evidence)

Before this spec, the session collaboration mode was **stored but never consulted**
by the tool-execution authorization gate:

- `authorize_contract` (`native/crates/nc-code-host/src/tools/mod.rs`) bypassed
  approval only for `ctx.full_access`, computed as
  `deps.full_access || session.full_access_granted()` (`turn.rs`).
- `deps.full_access` is hardcoded `false` at the only production construction
  site (`nc-code-services-agent/src/runtime.rs`).
- `full_access_granted` was only set by clicking "Always allow in this session"
  in a permission dialog, and was **not persisted** across host restarts.
- `session.collaboration_mode` (`build/edit/plan/yolo`) was written by
  `switchCollaborationMode` but read only for plan-mode checks, hook metadata
  and UI projection. `yolo` and `edit` therefore had **no effect whatsoever**.
- The mode-aware `PermissionService` in `nc-code-host/src/permission.rs` is dead
  code (no callers in the execution path). It is intentionally left in place for
  its project-ruleset vocabulary but is not the live gate; do not extend it.

## Product rules

Mode semantics per tool call (single owner: the session; evaluated per call,
never folded into one-way flags, because modes are reversible toggles):

| Mode  | Read-only tools | File-edit tools (`Write`/`Edit`/`ApplyPatch`) | Other non-read-only tools |
| ----- | --------------- | --------------------------------------------- | ------------------------- |
| plan  | allow           | deny (existing behavior, unchanged)           | deny                      |
| build | allow           | ask                                           | ask                       |
| edit  | allow           | **allow (no prompt)**                         | ask                       |
| yolo  | allow           | allow                                         | **allow (no prompt)**     |

Additional rules:

1. Effective full access per call =
   `spawn flag (--full-access)` OR `session full-access grant` OR
   `mode == "yolo"` OR (`mode == "edit"` AND tool is a file-edit tool).
2. Plan mode is ordered before every exemption (existing invariant, unchanged).
3. `switchCollaborationMode` validates the value: only `build/edit/plan/yolo`
   are accepted; unknown values are rejected (clamped to `build`, fail-closed)
   rather than silently stored.
4. The session full-access grant ("Always allow in this session") persists in
   session meta and is restored on resume — the grant is session-scoped, and a
   session's lifetime spans host restarts.
5. Headless sessions (no subscribers) remain fail-closed for `ask` outcomes;
   `yolo`/`edit` mode allows apply equally there because they never produce
   `ask` for the covered tool classes.
6. `auto`/`autoEdit` are **not user-switchable** and remain unimplemented in the
   live gate (treated as `build`). Wiring them needs product alignment for
   headless automation runs — out of scope here.

## Explicitly NOT in this pass (design questions needing alignment)

- **Subagent authorization inheritance**: today every non-Explore subagent runs
  with unconditional full access (`subagent.rs` blanket grant), because child
  sessions have no interactive subscriber path of their own. Strictly inheriting
  the parent's effective access would make build-mode subagents fail-closed —
  the correct fix requires routing child permission prompts through the parent
  session, which is a feature of its own. Behavior unchanged here; with yolo
  wired, yolo parents at least get correctly-unrestricted children.
- Deleting or wiring the dead `PermissionService` (project rulesets are its
  only unique vocabulary; a separate cleanup decision).
- Per-tool "always allow" granularity (the full-access grant remains
  session-wide by design; the UI description string already discloses this).

## Interface invariants

- `switchCollaborationMode` payload shape unchanged: `{ mode: string }`.
- Session meta gains one additive optional field `fullAccessGranted: boolean`
  (serde default false; old metas without it load as false).
- No protocol schema changes; no UI changes.

## Acceptance scenarios

1. Session in `yolo` mode: Bash/Write/Edit/ApplyPatch and any non-read-only
   tool execute without a permission interaction.
2. Session in `edit` mode: Write/Edit/ApplyPatch execute without prompting;
   Bash still prompts.
3. Session in `build` mode: unchanged — non-read-only tools prompt.
4. Switching mode mid-session takes effect on the next tool call (per-call
   evaluation; no caching of the bypass).
5. `switchCollaborationMode` with an unknown mode string leaves the session in
   `build` (fail-closed) rather than storing the garbage value.
6. "Always allow in this session" grant survives host restart / cold resume.
7. Plan mode still denies non-read-only tools even when a grant or yolo is
   active (plan ordering invariant).
