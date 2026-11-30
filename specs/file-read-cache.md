# File Read Cache (dedup repeated Read tool calls)

Status: accepted 2026-11-16
Owner: `nc-code-host` tools (`fs_tools.rs`)

## Problem

Agent turns repeatedly `Read` the same files (read-before-edit re-checks, cross-turn
recap, batch reads). Each call re-reads and re-parses the file from disk — measured
as the single largest waste of turn time in long sessions.

## Product rules

1. `Read` (single + batch), `Edit`, and `Edit.edits` go through one cache:
   key = canonical absolute path, validated by `mtime + size`. A hit skips the disk
   read and UTF-8 parse; any metadata change forces a re-read. Nothing is invented:
   a stale entry can never be returned because both mtime and size must match.
2. `Write`, `Edit`, and `Edit.edits` invalidate the written file's entry after a
   successful disk write (protects against same-tick mtime granularity).
3. The cache is process-scoped (shared across sessions of the same host) with a
   512-entry capacity guard (clear-on-overflow; hot files rebuild cheaply).
4. PDF/byte-range reads bypass the cache (different payload shapes).
5. No tool output changes shape: caching is transparent to the model contract.

## Acceptance scenarios

1. Read a file twice → second call hits (no disk read).
2. Modify the file outside the tools → next read re-reads (size/mtime mismatch).
3. Write/Edit a file → its cache entry is removed immediately.
