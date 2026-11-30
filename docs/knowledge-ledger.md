# Knowledge Ledger — "know what we know, re-derive only on change"

Answers the waste problem measured in `scripts/analyze_journal.mjs`: over half of agent tool
calls are re-reads/re-analysis of things already figured out. This ledger stores **derived
knowledge content-addressed by the sha256 of the file bytes**, so a stored conclusion can be
trusted again **iff the bytes are still identical** — and must be re-derived otherwise.

## Storage (this workspace: `knowledge/`)

- `knowledge/index.json` — materialized map: `path (posix, root-relative) → entry`.
- `knowledge/ledger.jsonl` — append-only event log (`remember` / `invalidate`); `verify()`
  replays it and checks it against the index. Never edit either by hand; use the CLI.

Entry shape:

```json
{
  "path": "scripts/analyze_journal.mjs",
  "hash": "sha256 of file bytes",
  "kind": "file|script|docs|data|scratch",
  "summary": "what the file is + the conclusions derived from it",
  "symbols": ["names worth grepping for"],
  "dependsOn": ["other paths whose change could invalidate this conclusion"],
  "analyzedAt": "ISO timestamp",
  "size": 3170
}
```

## Protocol (the discipline that makes it work)

1. **Recall before read.** Before reading/analyzing a file, `recall` it.
   - `fresh` → use `entry.summary` for orientation; skip re-reading for understanding.
   - `stale` → the source changed since analysis; re-read, then `remember` again.
   - `unknown` → never analyzed; read it, then `remember`.
   - `missing` → recorded but gone from disk.
2. **Remember after analysis.** Any file you invested real reads/greps into gets a `remember`
   with an honest summary + key symbols + `dependsOn`.
3. **Escalate to bytes for precision work.** Summaries are for orientation. Before editing,
   quoting exact code, or citing line numbers, read the actual file — even when the entry is
   fresh. The ledger never replaces the source of truth; it points at it.
4. **High-churn files** (logs, journals, generated files) will almost always recall `stale`.
   That is correct behavior: record their *stable structure* in the summary, but re-derive any
   counts/content as of `analyzedAt`.
5. **Dependencies.** If a conclusion about file Y depends on file X, list X in `dependsOn`.
   (v2 will auto-invalidate dependents via `code.graph`; today this field is documentation and
   a hook for that future check.)

## CLI

```bash
node scripts/ledger.mjs remember <path> --summary "..." [--symbols a,b] [--kind file] [--depends p1,p2]
node scripts/ledger.mjs recall <path> [<path>...]      # fresh | stale | unknown | missing
node scripts/ledger.mjs query <text> [--limit 5]       # keyword search over summaries
node scripts/ledger.mjs stats | verify
node scripts/ledger.mjs invalidate <path> [--reason "..."]
```

All output is JSON.

## Semantic mirror (zvec)

> Status (2026-11-17): **active**. The blocking harness issue (create dimension arriving as a
> string) is fixed in `packages/zvec` (`coerceDimension`), the native engine is now staged for
> the installed app, and the mirror was populated: collection `codebase_knowledge`, 768-dim
> EmbeddingGemma-2 vectors, one doc per ledger entry (id = path, fields path/hash/kind/analyzed_at).
> Rebuild it any time with `bun run scripts/ledger-mirror.mjs` (idempotent, id = path).

Entries are mirrored into the zvec collection `codebase_knowledge` (fields: `path`, `hash`,
`kind`, `analyzed_at`; text = path + summary + symbols) so knowledge can also be found *by
meaning*, not only by exact path or keyword. Lookup discipline is unchanged: after a zvec hit,
`recall(path)` decides whether the knowledge is still fresh. Verified: meaning-based queries
rank the matching entry first (e.g. "nc-tools MCP server connected at user scope" → CHANGELOG
entry; "script that classifies tool calls…" → analyze_journal entry).

## Honest limitations

- Hash equality proves the bytes didn't change; it does not prove a summary was ever complete.
  Summaries are heuristic aids, never evidence.
- Byte-freshness is per-file; cross-file invalidation is manual today (`dependsOn`).
- `query` is keyword scoring, not semantic; use the zvec mirror for meaning-based recall.
- Single-writer assumption; no file locking (adequate for one agent per workspace).
