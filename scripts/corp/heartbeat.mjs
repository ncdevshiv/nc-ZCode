#!/usr/bin/env node
// Heartbeat: proves liveness and renews the task lease. At least every 60s (fast profile).
// Usage: node scripts/corp/heartbeat.mjs --task-id <id> [--note "..."] [--progress 40]
import { parseArgs } from './lib/args.mjs';
import { appendEvent, ensureOrg, loadSettings, nowIso } from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));
await ensureOrg();
const settings = await loadSettings();
const taskId = flags['task-id'];
if (!taskId) {
  console.error(JSON.stringify({ ok: false, error: 'required: --task-id' }));
  process.exit(1);
}
const now = Date.now();
const hb = {
  type: 'heartbeat',
  taskId,
  at: nowIso(),
  leaseUntil: new Date(now + settings.timing.leaseTtlSec * 1000).toISOString(),
  note: flags.note ?? null,
};
await appendEvent(process.cwd(), 'board.jsonl', hb);
if (flags.progress !== undefined) {
  await appendEvent(process.cwd(), 'board.jsonl', { type: 'progress', taskId, progress: Number(flags.progress), note: flags.note ?? null });
}
console.log(JSON.stringify({ ok: true, taskId, leaseUntil: hb.leaseUntil }));
