# Spec: Zvec local vector store (zvec-rust + self-hosted EmbeddingGemma)

Status: accepted 2026-11-14
Owner: native backend (`nc-code-services-zvec`, host tool) + `packages/ui` (Settings → Zvec)
Governing specs: `specs/rust-native-crates.md` (workspace/notice rules), `specs/typescript-frontend-only.md`
(new logic lives in Rust; the frontend renders), `DESIGN.md` (reuse existing settings components/tokens).

## 1. Product rules

1. **Local-first knowledge store.** ZCode embeds the [zvec-rust](https://github.com/zvec-ai/zvec-rust)
   vector database (Apache-2.0) as the local vector store. Data lives under `~/.zcode/zvec/`
   (`AppPaths::nc_code_data_root()/zvec`), one zvec collection per named collection.
2. **Self-hosted embeddings.** Text is embedded locally by **Google EmbeddingGemma-300M**
   (open weights, ONNX, CPU) — no external API call. Model files (`tokenizer.json`, int8 ONNX)
   are downloaded once from the pinned HuggingFace revision, sha256-verified, cached under
   `~/.zcode/models/embeddinggemma-300m/`, and shared by all collections (768-dim, L2-normalized).
3. **Desktop-only.** The embedding model and auto-indexers run only in the desktop host process
   (same capability rule as `skills.rs`: injectable `is_desktop_runtime`, typed `desktop_only`
   reason). Non-desktop runtimes get an honest unavailable status, never a fake result.
4. **Failure is a product fact.** Missing API-less embedder, model download failure, and collection
   errors each return a per-request error with reason; nothing is silently skipped and no fake
   vectors are returned.
5. **Collections are explicit; auto-index is opt-out.** Named collections are created explicitly
   (agent tool or Settings UI). In addition, the desktop host auto-indexes (a) workspace text files
   into `workspace-files` (gitignore-aware, content-hash skip, chunked) and (b) closed turns into
   `session-history`, each gated by its own settings flag (`zvecAutoIndexWorkspaceFiles`,
   `zvecAutoIndexSessions`) and the master `zvecEnabled`.
6. **No credentials in logs.** Embedding is local; nothing to leak. Model download URLs and hashes
   are pinned constants, not user input.

## 2. Interface (channel RPC, `zvec`)

New service channel `zvec` (`ServiceChannels.Zvec`), positional-arg convention like all channels:

- `getStatus() -> { enabled, runtime: "desktop"|"desktop_only", embedding: { model, status:
"ready"|"downloading"|"failed"|"unavailable", dimension?, reason? }, collections: [{name,
docs, dimension, metric}] }`
- `createCollection({ name, dimension? }) -> { name, dimension, metric }` (dimension defaults to
  the embedder's; metric = Cosine/HNSW)
- `listCollections() -> [{ name, docs, dimension, metric }]`
- `describeCollection({ name }) -> { name, docs, dimension, metric }`
- `dropCollection({ name }) -> { dropped: true }`
- `upsert({ collection, documents: [{ id, text, metadata? }] }) -> { upserted: n }` — embeds `text`
  (batched) and writes vector + scalar fields (`text`, `kind`, plus flattened metadata scalars)
- `search({ collection, query, topK? }) -> { results: [{ id, score, text, metadata }] }` — vector search
- `fts({ collection, query, topK? }) -> { results: [...] }` — keyword (jieba FTS) search
- `hybrid({ collection, query, topK? }) -> { results: [...] }` — vector + FTS RRF (`multi_query`)
- `fetch({ collection, ids }) -> { documents: [{ id, text, metadata }] }`
- `deleteDocs({ collection, ids }) -> { deleted: n }`
- `stats({ collection }) -> { docs, dimension, metric, indexStats? }`

Errors use the standard `ServiceError` shape; unknown collection / bad name (`[a-z0-9][a-z0-9-_]{0,63}`)
are `invalid_params`-class failures with explicit messages.

## 3. Agent tool (`Zvec`)

First-party `Tool` in `nc-code-host/src/tools/zvec.rs`, registered via `.with_tool(...)`; calls the
`zvec` service (injected `Arc`, fail-closed when absent — WebSearch pattern).

- Input: `{ action, collection?, query?, documents?, ids?, topK? }` with
  `action ∈ search|fts|hybrid|upsert|fetch|delete|listCollections|createCollection|dropCollection|stats|getStatus`.
- `read_only: true` at the contract level; `is_read_only_invocation` returns `false` for
  `upsert|delete|dropCollection|createCollection` so authorization treats them as mutating.
- `side_effect_scope: SCOPE_WORKSPACE`; output is JSON text capped by `max_output_bytes`.

## 4. Auto-indexing

- **Workspace files** → collection `workspace-files`: background walk of the workspace root
  (gitignore-aware; skips `node_modules`, `target`, `dist`, `.git`, hidden/build dirs, binaries,
  files > 1 MiB), chunk long files, doc id `{path}::{chunk}`, metadata `{path, kind: "file", chunk,
contentHash, updatedAt}`; unchanged files are skipped by content hash. Debounced re-index on
  file-watcher events.
- **First-message trigger.** The workspace index must also start on the session's **first user
  message** (`run_turn_request` with `TurnInput::User` while `session.turn_count() == 0`), not only
  at host composition time — a user who opens a project and immediately asks something gets an
  up-to-date index without waiting for the turn to close. Same gating
  (`zvecEnabled` + `zvecAutoIndexWorkspaceFiles` + desktop runtime), fire-and-forget, failures
  logged and never surfaced as turn failures.
- **Session history** → collection `session-history`: on turn close (after the terminal assistant
  row is projected), the user prompt and final assistant text are indexed fire-and-forget with
  `{sessionId, turnId, role, createdAt}`; failures are logged, never fail the turn.
- Both are gated by `zvecEnabled` + their own flags and run only on the desktop runtime.
- **Realtime status.** Settings → Zvec shows a live badge and polls `getStatus` every 5s while the
  page is open (paused when the tab is hidden) so collection/embedding state is always current.

## 5. Settings keys (app settings document)

`zvecEnabled` (default `true`), `zvecEmbeddingModel` (default `"embeddinggemma-300m"`),
`zvecAutoIndexWorkspaceFiles` (default `true`), `zvecAutoIndexSessions` (default `true`).
Added to `packages/shared/src/validationAppSettings.ts` (full + patch schemas); native fixtures
regenerated via `native/tools/generate-shared-contracts.mjs` so `SettingService` validates them.

## 6. Settings UI (Settings → Zvec)

New settings section `zvec` (group `agentCapabilities`): enable switch, embedding status card
(model, status, dimension, desktop-only reason when unavailable), collections list (docs/dimension/
metric, drop action), create-collection form, and a "Reindex workspace" action. All copy via i18n
(`settings.zvec.*`, both locales); reuses existing Button/Switch/Badge/Dialog primitives and
`StatusDot` for states.

## 7. Third-party compliance

`zvec-rust`/`zvec` crates enter `Cargo.lock` → `node scripts/third-party-cargo.mjs --write` +
`node scripts/licenses.mjs notices` in the same change. The build-time-downloaded `zvec_c_api.dll`
and the EmbeddingGemma model assets are recorded (source, version/revision, sha256, license) under
`third-party/` following the `native-search/sources.json` pattern.

## 8. Acceptance scenarios

1. Settings → Zvec shows the embedding status `ready` (dimension 768) on desktop after first load;
   on non-desktop it shows the `desktop_only` reason.
2. Create collection `notes`; `upsert` three documents; `search` with a related phrase returns the
   right document first (real EmbeddingGemma); `fts` finds an exact keyword; `hybrid` merges both.
3. Agent tool: the model can `upsert` then `search` the same collection through the `Zvec` tool;
   mutating actions require approval per the standard authorization rules.
4. Auto-index: after enabling, a known workspace file is findable via `search` on
   `workspace-files`; editing the file and waiting for the debounce updates its chunk.
5. Failure: with the model cache emptied and network blocked, `upsert` returns an explicit
   embedding-unavailable error and `fts` (no embedding needed) still works.
