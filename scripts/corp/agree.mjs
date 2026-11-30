#!/usr/bin/env node
// AGREE: record the negotiated partition between two tasks and update both claims.
// Usage: node scripts/corp/agree.mjs --task-a t1 --task-b t2 --partition-a "src/auth/jwt/**" --partition-b "src/auth/session/**" --mode parallel [--rationale "..."] --agreed-by agent-2,agent-3
import { parseArgs, splitList } from './lib/args.mjs';
import { appendEvent, ensureOrg, nowIso } from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));
await ensureOrg();
const taskA = flags['task-a'];
const taskB = flags['task-b'];
const partA = splitList(flags['partition-a']);
const partB = splitList(flags['partition-b']);
if (!taskA || !taskB || !partA.length || !partB.length) {
  console.error(JSON.stringify({ ok: false, error: 'required: --task-a, --task-b, --partition-a, --partition-b' }));
  process.exit(1);
}
const agreement = {
  type: 'agreement',
  taskIdA: taskA,
  taskIdB: taskB,
  partition: { [taskA]: partA, [taskB]: partB },
  mode: flags.mode ?? 'parallel',
  rationale: flags.rationale ?? null,
  agreedBy: splitList(flags['agreed-by']),
  at: nowIso(),
};
await appendEvent(process.cwd(), 'board.jsonl', agreement);
// Patch both claims so their claimedPaths shrink to the agreed partition.
await appendEvent(process.cwd(), 'board.jsonl', { type: 'claim', taskId: taskA, claimedPaths: partA });
await appendEvent(process.cwd(), 'board.jsonl', { type: 'claim', taskId: taskB, claimedPaths: partB });
console.log(JSON.stringify({ ok: true, agreement }, null, 2));
