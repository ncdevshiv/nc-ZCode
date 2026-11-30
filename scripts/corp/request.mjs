#!/usr/bin/env node
// INTAKE: file a client request into the ZCorp org (front-desk queue).
// This is the "client talks, corporation listens" entry point. It appends an
// append-only request event and returns a routing suggestion. It does NOT
// claim paths or hire anyone — front-desk/lead does that next.
//
// Usage:
//   node scripts/corp/request.mjs --text "fix the login bug" [--from client] [--kind task|question|memory|feedback] [--id <reqId>]
//   node scripts/corp/request.mjs --list [--limit 20]
//   node scripts/corp/request.mjs --fulfilled <requestId>   (mark handled)
import { parseArgs } from './lib/args.mjs';
import { appendEvent, ensureOrg, newId, nowIso, readEvents } from './lib/org.mjs';

const { flags, positional } = parseArgs(process.argv.slice(2));
await ensureOrg();

if (flags.list) {
  const rows = await readEvents(process.cwd(), 'requests.jsonl');
  const limit = Number(flags.limit ?? 20);
  console.log(JSON.stringify({ ok: true, count: rows.length, requests: rows.slice(-limit) }, null, 2));
  process.exit(0);
}

if (flags.fulfilled) {
  const rows = await readEvents(process.cwd(), 'requests.jsonl');
  const target = rows.find((r) => r.id === flags.fulfilled);
  if (!target) {
    console.error(JSON.stringify({ ok: false, error: `unknown request id: ${flags.fulfilled}` }));
    process.exit(1);
  }
  await appendEvent(process.cwd(), 'requests.jsonl', { ...target, fulfilled: true, fulfilledAt: nowIso() });
  console.log(JSON.stringify({ ok: true, fulfilled: flags.fulfilled }));
  process.exit(0);
}

const text = flags.text ?? positional.join(' ');
if (!text || !String(text).trim()) {
  console.error(JSON.stringify({ ok: false, error: 'required: --text "..." (or --list / --fulfilled <id>)' }));
  process.exit(1);
}
const kind = flags.kind ?? 'task';
if (!['task', 'question', 'memory', 'feedback'].includes(kind)) {
  console.error(JSON.stringify({ ok: false, error: `unknown kind '${kind}'. Valid: task, question, memory, feedback` }));
  process.exit(1);
}
const request = {
  type: 'request',
  id: flags.id ?? newId('req'),
  kind,
  from: flags.from ?? 'client',
  text: String(text).trim(),
  fulfilled: false,
  at: nowIso(),
};
await appendEvent(process.cwd(), 'requests.jsonl', request);
console.log(JSON.stringify({ ok: true, request, next: 'front-desk: clarify/decompose if needed, then claim via scripts/corp/claim.mjs' }, null, 2));
