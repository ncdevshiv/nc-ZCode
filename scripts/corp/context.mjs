#!/usr/bin/env node
// CONTEXT: the runner's answer to a knock (doing / avoid / safe / eta / canHelp).
// Usage: node scripts/corp/context.mjs --from <me> --to <asker> --task-id <id> --doing "..." --avoid "src/auth/jwt/**" --safe "src/auth/session/**" --eta 25m [--can-help "..."] [--handoff]
import { parseArgs, splitList } from './lib/args.mjs';
import { appendEvent, ensureOrg, nowIso, postMessage } from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));
await ensureOrg();
const ctx = {
  type: 'context',
  from: flags.from,
  to: flags.to,
  taskId: flags['task-id'],
  doing: flags.doing ?? '',
  avoid: splitList(flags.avoid),
  safe: splitList(flags.safe),
  eta: flags.eta ?? null,
  canHelp: flags['can-help'] ?? null,
  handoffOffer: Boolean(flags.handoff),
  at: nowIso(),
};
if (!ctx.from || !ctx.to || !ctx.taskId) {
  console.error(JSON.stringify({ ok: false, error: 'required: --from, --to, --task-id' }));
  process.exit(1);
}
await appendEvent(process.cwd(), 'board.jsonl', ctx);
await postMessage(process.cwd(), { kind: 'note', ...ctx });
console.log(JSON.stringify({ ok: true, context: ctx }, null, 2));
