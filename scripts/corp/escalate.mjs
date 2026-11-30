#!/usr/bin/env node
// ESCALATE: raise an unresolved coordination problem to a lead, meta, or the client.
// Usage: node scripts/corp/escalate.mjs --from <me|watch> --about <taskId> --reason knock-unanswered|stale-heartbeat|lease-violation|deadlock|guardrail --to lead:<dept>|meta|client [--note "..."]
import { parseArgs } from './lib/args.mjs';
import { appendEvent, ensureOrg, nowIso } from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));
await ensureOrg();
const esc = {
  type: 'escalation',
  from: flags.from,
  about: flags.about ?? null,
  reason: flags.reason,
  to: flags.to ?? 'meta',
  note: flags.note ?? null,
  resolvedBy: null,
  at: nowIso(),
};
if (!esc.reason) {
  console.error(JSON.stringify({ ok: false, error: 'required: --reason' }));
  process.exit(1);
}
await appendEvent(process.cwd(), 'board.jsonl', esc);
console.log(JSON.stringify({ ok: true, escalation: esc }, null, 2));
