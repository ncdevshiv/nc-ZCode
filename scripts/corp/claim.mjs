#!/usr/bin/env node
// Post a task claim on the board; auto-detects overlaps and intro-messages those agents.
// Usage: node scripts/corp/claim.mjs --task-id <id> --owner <agentId> --department <dept> --objective "..." --paths "src/auth/**,package.json" [--branch b] [--priority med] [--depends-on t1,t2] [--type rental]
import { parseArgs, splitList } from './lib/args.mjs';
import { appendEvent, ensureOrg, findOverlaps, loadSettings, liveClaims, nowIso, postMessage, projectBoard } from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));
await ensureOrg();
const settings = await loadSettings();
const taskId = flags['task-id'];
const owner = flags.owner;
const paths = splitList(flags.paths);
if (!taskId || !owner || !paths.length) {
  console.error(JSON.stringify({ ok: false, error: 'required: --task-id, --owner, --paths' }));
  process.exit(1);
}
const claim = {
  type: 'claim',
  taskId,
  owner,
  pid: flags.pid ? Number(flags.pid) : null,
  department: flags.department ?? null,
  employmentType: flags.type ?? settings.employment.defaultType,
  objective: flags.objective ?? '',
  claimedPaths: paths,
  branch: flags.branch ?? null,
  dependsOn: splitList(flags['depends-on']),
  priority: flags.priority ?? 'med',
  progress: 0,
  status: 'running',
  at: nowIso(),
};
await appendEvent(process.cwd(), 'board.jsonl', claim);
const board = await projectBoard();
const overlaps = findOverlaps(claim, liveClaims(board));
for (const other of overlaps) {
  await postMessage(process.cwd(), {
    kind: 'note', type: 'intro', from: owner, to: other.owner,
    taskId, theirTaskId: other.taskId,
    overlapPaths: other.claimedPaths.filter((p) => paths.some((q) => q === p)),
    text: `New task '${taskId}' (${objective(flags)}) claims paths overlapping your live task '${other.taskId}'. Expect a knock or coordinate now.`,
  });
}
console.log(JSON.stringify({ ok: true, claim, overlaps: overlaps.map((o) => ({ taskId: o.taskId, owner: o.owner, claimedPaths: o.claimedPaths })) }, null, 2));

function objective(f) { return f.objective ?? ''; }
