#!/usr/bin/env node
// FOREMAN: convert a filed client request into a claimed, owned task on the
// board. This is the missing bridge between "client asked for X" (requests.jsonl)
// and "an employee is working on X" (board.jsonl claims). Without it the org
// shows 0 tasks forever, because nothing ever turns requests into claims.
//
// Usage:
//   node scripts/corp/intake.mjs --request <reqId> --department <dept> --owner <agentId> --paths "a,b" [--objective "..."] [--task-id <id>] [--priority med] [--type rental] [--branch b]
//   node scripts/corp/intake.mjs --list-open            (requests not yet claimed)
import { parseArgs, splitList } from './lib/args.mjs';
import { appendEvent, newId, nowIso, readEvents } from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));
const requestRows = await readEvents(process.cwd(), 'requests.jsonl');
const board = await readEvents(process.cwd(), 'board.jsonl');
const claimedRequestIds = new Set(
  board.filter((e) => e.type === 'claim' && e.requestId).map((e) => e.requestId),
);

// requests.jsonl is append-only: claim/fulfil updates are written as NEW rows
// with the same id. Fold rows by id (latest wins) so projections see one
// logical request each — mirrors readEmployees in lib/org.mjs.
const byId = new Map();
for (const row of requestRows) {
  if (row.type !== 'request' || !row.id) continue;
  byId.set(row.id, { ...byId.get(row.id), ...row });
}
const requests = [...byId.values()];

if (flags['list-open']) {
  const open = requests.filter((r) => !r.fulfilled && !claimedRequestIds.has(r.id));
  console.log(JSON.stringify({ ok: true, openRequests: open, claimedCount: claimedRequestIds.size }, null, 2));
  process.exit(0);
}

const request = requests.find((r) => r.id === flags.request);
if (!request) {
  console.error(JSON.stringify({ ok: false, error: `unknown request id: ${flags.request}. Use --list-open to see filed requests.` }));
  process.exit(1);
}
if (claimedRequestIds.has(request.id)) {
  console.error(JSON.stringify({ ok: false, error: `request ${request.id} is already claimed on the board` }));
  process.exit(1);
}
const paths = splitList(flags.paths);
const department = flags.department ?? request.department ?? 'eng-core';
const owner = flags.owner;
if (!paths.length) {
  console.error(JSON.stringify({ ok: false, error: 'required: --paths "glob1,glob2" (claim scope)' }));
  process.exit(1);
}
if (!owner) {
  console.error(JSON.stringify({ ok: false, error: 'required: --owner <agentId> (who will work it)' }));
  process.exit(1);
}
const taskId = flags['task-id'] ?? newId('task');
const claim = {
  type: 'claim',
  taskId,
  requestId: request.id,
  owner,
  department,
  employmentType: flags.type ?? 'rental',
  objective: flags.objective ?? request.text,
  claimedPaths: paths,
  branch: flags.branch ?? null,
  dependsOn: [],
  priority: flags.priority ?? 'med',
  progress: 0,
  status: 'running',
  at: nowIso(),
};
await appendEvent(process.cwd(), 'board.jsonl', claim);
await appendEvent(process.cwd(), 'requests.jsonl', { ...request, claimedTaskId: taskId, claimedAt: nowIso() });
console.log(JSON.stringify({ ok: true, taskId, requestId: request.id, claim }, null, 2));
