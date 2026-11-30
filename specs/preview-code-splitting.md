# Preview renderer code-splitting (2026-11-19)

## Problem

`WorkflowArtifactBody.tsx` lazy-loads `previewPanePdfContent` /
`previewPanePptxContent` / `previewPaneOfficeContent` (pdf.js, docx-preview,
xlsx wasm — several hundred KB each), but `previewPaneContent.tsx` (the chat
`PreviewPane` router) statically imports the same three modules. The static
edge keeps them in the main chunk, so Rolldown reports
`INEFFECTIVE_DYNAMIC_IMPORT` and the lazy-loading intent is defeated: every
session pays for the heavy renderers at startup even when it never opens a
PDF/PPTX/Office file.

## Rule (single source of truth for laziness)

The three `previewPane*Content` modules are the ONLY lazy boundaries for the
heavy renderers. Consumers must not statically import them. Both consumers
(`PreviewPane` chat router and `WorkflowArtifactBody`) use `React.lazy` via
dynamic `import()`.

- `previewPaneContent.tsx` itself is a static part of the main chunk (it is
  the always-needed text/image/media router); only its three heavy branches
  are lazy.
- Each lazy branch keeps its own Suspense fallback (loading text) so behavior
  is unchanged when a renderer loads.
- No new shared loader module: each consumer declares its own `lazy()` wrappers
  (3 lines each) pointing at the same modules — adding an indirection module
  would create a second import-graph edge without reducing bytes.

## Acceptance

1. Prod build emits no `INEFFECTIVE_DYNAMIC_IMPORT` warnings for these three
   modules.
2. The heavy renderers land in separate async chunks (verifiable in build
   output), shrinking the main chunk.
3. `bun run typecheck` + `bun run lint` stay clean; UI tests unaffected.
