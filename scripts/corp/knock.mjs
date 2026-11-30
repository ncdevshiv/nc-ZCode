#!/usr/bin/env node
// KNOCK: mandatory before touching paths inside another agent's live claim.
// Usage: node scripts/corp/knock.mjs --from <me> --to <owner> --task-id <id> --paths "a,b" --intent "..." --why "..."
import { parseArgs, splitList } from './lib/args.mjs';
import { appendEvent, ensureOrg, loadSettings, nowIso, postMessage } from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));
await ensureOrg();
const settings = await loadSettings();
const knock = {
  type: 'knock',
  from: flags.from,
  to: flags.to,
  taskId: flags['task-id'],
  paths: splitList(flags.paths),
  intent: flags.intent ?? '',
  why: flags.why ?? '',
  respondBy: new Date(Date.now() + settings.timing.knockWindowSec * 1000).toISOString(),
  at: nowIso(),
};
if (!knock.from || !knock.to || !knock.taskId) {
  console.error(JSON.stringify({ ok: false, error: 'required: --from, --to, --task-id' }));
  process.exit(1);
}
await appendEvent(process.cwd(), 'board.jsonl', knock);
await postMessage(process.cwd(), { kind: 'request', ...knock });
console.log(JSON.stringify({ ok: true, knock }, null, 2));
