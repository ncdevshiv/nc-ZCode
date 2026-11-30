#!/usr/bin/env node
// People-Ops staffing forecast (predictive + demand). Writes a queued proposal.
// Usage: node scripts/corp/forecast.mjs [--window-days 7]
import { parseArgs } from './lib/args.mjs';
import { appendEvent, newId, nowIso } from './lib/org.mjs';
import { computePlan } from './lib/forecast.mjs';

const { flags } = parseArgs(process.argv.slice(2));
const plan = await computePlan(process.cwd(), { windowDays: Number(flags['window-days'] ?? 7) });
for (const p of plan.plan) {
  if (p.hireCount > 0) {
    await appendEvent(process.cwd(), 'improvements.jsonl', {
      type: 'proposal', id: newId('imp'), area: 'staffing',
      finding: `${p.department}: demand ${p.demandWorkers} workers vs ${p.activeWorkers} active (${p.claims7d} claims/${p.windowDays}d, avg handle ${p.avgHandleDays}d)`,
      action: p.recommendation, risk: 'queued', signature: `staff:${p.department}:${new Date().toISOString().slice(0, 10)}`, status: 'queued', at: nowIso(),
    });
  }
}
console.log(JSON.stringify({ ok: true, ...plan }, null, 2));
