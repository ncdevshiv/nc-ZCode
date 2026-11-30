# ZCorp org settings IPC contract

Status: proposed. This spec defines the data source, single write path, result
shape and failure model for the ZCorp settings section
(`packages/ui/src/settings/ZCorpSection.tsx`). It is the product rule behind the
two NC-UI command names registered in `specs/ncui-desktop-runtime.md` §5.

## 1. Purpose and product rule

The ZCorp settings tab must read and write the **real** workspace organization
state, never a fabricated local copy. Product rule, quoted verbatim from
`packages/ui/src/settings/ZCorpSection.tsx:19-23`:

> ZCorp 设置分区：公司化 Agent 组织（部门 / 雇佣 / 任务认领 / KNOCK 协作协议）。
> 数据源是工作区内的 ZCorp org 状态（.nc-tools/org），优先通过 main 进程 IPC
> （platform.zcorpGetState —— 随 workspace 存活，不依赖外部进程）读取；
> IPC 不可用（web 端或旧 main）时回退到本地 org server (127.0.0.1:4173)。
> 视觉上完全复用设置页的 SettingsGroupCard / SettingsRow / 主题 token。

In plain language: the workspace's own `.nc-tools/org` is the source of truth;
the main-process IPC is the preferred path because it lives with the workspace
and needs no external process; the HTTP server on `127.0.0.1:4173` is a
**fallback only**, and must never present itself as healthy when it is not
running.

## 2. Ownership and authoritative store

| Concern | Owner |
| --- | --- |
| Authoritative settings | `<workspace>/.nc-tools/org/org-settings.json` |
| Authoritative board / claims / collaboration JSONL | `<workspace>/.nc-tools/org/*.jsonl` (`board.jsonl`, `employees.jsonl`, `messages.jsonl`, `alumni.jsonl`, `improvements.jsonl`, `requests.jsonl`) |
| Org read/reduce/append logic | `scripts/corp/lib/org.mjs` (`resolveOrgWorkspace`, `orgDir`, `ensureOrg`, `readSettings`, `writeSettings`, `readEvents`, board reduction) |
| Single write path (desktop) | main-process IPC: `platform.zcorpGetState` / `platform.zcorpSaveState`, carried on `zcode:zcorp-get-state` / `zcode:zcorp-save-state` (`packages/shared/src/channels.ts:292-295`, methods at `packages/shared/src/platform.ts:1055-1061`) |
| NC-UI command surface | `zcode.zcorp_get_state` / `zcode.zcorp_save_state` (lowercase-only NC-UI names, `docs/ncui-runtime-gaps.md:97`; see `specs/ncui-desktop-runtime.md` §5) |
| Page adapter / UI | `ZCorpSection.tsx` (read-only view of the result; no second authority) |

There is exactly **one** write path per environment. When the main-process IPC
is present it is the only writer. The HTTP org server is used only when IPC is
absent (web client or an older main process), and both paths write the same
`org-settings.json`. The UI never writes org state directly; it calls the IPC
method and renders the returned result.

## 3. Boundaries

- `packages/shared/src/platform.ts` owns the result type (`ZcorpStateResult`),
  the IPC channel names live in `packages/shared/src/channels.ts`, and the
  renderer reaches them only through `usePlatform()` (`packages/ui/src/hooks/`).
  No UI component imports a main-process or Node implementation.
- The HTTP path is `fetch` to `http://127.0.0.1:4173` with a 2500 ms abort
  timeout (`ZCorpSection.tsx:49-67`). A non-2xx, timeout or connection refusal is
  a failure, never a `200` with empty data.
- The NC-UI command names are lowercase-only application commands; the camelCase
  renderer channel names are not valid NC-UI action names.

## 4. Contract shape

`ZcorpStateResult` is the single result type for both IPC methods, quoted from
`packages/shared/src/platform.ts:241-264`:

```ts
export interface ZcorpBoardClaim {
  taskId: string;
  owner: string;
  department: string;
  status: string;
  progress: number;
  claimedPaths: string[];
  [key: string]: unknown;
}

export interface ZcorpStateResult {
  available: boolean;
  error?: string;
  workspacePath?: string;
  settings?: unknown;
  board?: {
    claims: ZcorpBoardClaim[];
    agreements: Array<Record<string, unknown>>;
    escalations: Array<Record<string, unknown>>;
    knocks: Array<Record<string, unknown>>;
  };
  departments?: Array<Record<string, unknown>>;
  employees?: Array<Record<string, unknown>>;
}
```

`board.claims` **must be an array** in `ZcorpStateResult`. The org board is stored
as append-only JSONL and may be reduced into a keyed `Record`; before it reaches
the UI it must be converted with `Object.values(...)`. The HTTP path already does
this (`ZCorpSection.tsx:153-160`, `Object.values(board.claims ?? {})`); the IPC
path must match, so both channels deliver the same array shape and the UI never
has to guess. A non-array `board.claims` is a fault: fail closed to `[]` and log
through `packages/ui/src/logger.ts`, never cast with `as` into an array.

## 5. Failure model

- `{available: false}` is an **honest answer**, not an error to hide. It means the
  workspace has no `.nc-tools/org` state (or the store could not be read). The UI
  must show the genuine fallback guidance and must not invent settings, zero out
  a form, or show a healthy state.
- The copy-command guidance already in the UI is retained for a **genuine**
  fallback: when the org server is actually down, show the `serverDown` alert
  with `node scripts/corp/settings-server.mjs` and the copy button
  (`ZCorpSection.tsx:239-274`). A claimed success must never accompany that
  guidance.
- An IPC rejection is a real failure: catch it and fall through to the HTTP
  path; do not convert it into `available: true`, and do not fabricate a result
  of either shape.
- Save failures set the existing `saveFailed` state; they never silently clear
  it or flip `savedTick`.

## 6. Acceptance scenarios

1. **Given** a desktop window and a workspace with real `.nc-tools/org` state,
   **When** `ZCorpSection` loads via `platform.zcorpGetState` /
   `zcode.zcorp_get_state`,
   **Then** it renders the real settings and board from
   `<workspace>/.nc-tools/org/org-settings.json` and the JSONL board, clears the
   unreachable state, and starts no `127.0.0.1:4173` server.
2. **Given** edited settings in the tab, **When** the person saves via
   `platform.zcorpSaveState` / `zcode.zcorp_save_state`,
   **Then** the single main-process write path updates `org-settings.json`
   (with the existing `.bak` backup), the returned `settings` are reflected in
   the form, `savedTick` advances and no `saveFailed` is set; both the IPC and
   NC-UI command names reach the same owner logic in `scripts/corp/lib/org.mjs`.
3. **Given** a workspace with no `.nc-tools/org`, **When** the state is read,
   **Then** the result is `{available: false}`, the "server down" / fallback
   guidance with the copy command is shown, and no settings are invented or
   rendered as healthy.
4. **Given** a board reduced to a keyed `Record`, **When** the IPC path builds
   `ZcorpStateResult`,
   **Then** `board.claims` is converted with `Object.values` into an array before
   reaching `ZCorpSection`, matching the HTTP path, so the claims list renders as
   an array and cannot crash or mis-shape the UI.
5. **Given** an environment without the IPC (web client or an old main process),
   **When** `platform.zcorpGetState` / `zcorpSaveState` are absent or reject,
   **Then** the UI falls back to the `127.0.0.1:4173` HTTP path and **never**
   reports a fake `available: true`; if HTTP is also down, the honest fallback
   guidance is shown.

## 7. Verification

- `node --test scripts/corp/tests/` — the org read/reduce/write tests are the
  authority for the JSONL/settings behaviour; extend them when adding the IPC
  implementation so the result shape (`board.claims` as array) is asserted.
- `bun run typecheck`, `bun run lint`, `bun run fmt:check`,
  `bun run architecture:check --changed`, `bun run architecture:check`,
  `bun run verify:pre-push` — all required gates. No test runner exists for the
  `packages/ui` layer itself; correctness there is covered by live E2E of the
  settings tab and the acceptance scenarios above, consistent with
  `specs/v4-interaction-ghost-reconcile.md`'s honest Tests note.
