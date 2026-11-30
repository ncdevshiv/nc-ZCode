#!/usr/bin/env node
// CLI for the knowledge ledger. All output is JSON (machine-consumable).
// Usage:
//   node scripts/ledger.mjs remember <path> --summary "..." [--symbols a,b] [--kind file] [--depends p1,p2] [--summary-file f]
//   node scripts/ledger.mjs recall <path> [<path>...]
//   node scripts/ledger.mjs query <text> [--limit 5]
//   node scripts/ledger.mjs stats | verify | invalidate <path> [--reason "..."]
import { promises as fs } from 'node:fs';
import { KnowledgeLedger } from './knowledge-ledger.mjs';

function parseArgs(argv) {
  const cmd = argv[0];
  const positional = [];
  const flags = {};
  for (let i = 1; i < argv.length; i++) {
    const a = argv[i];
    if (a.startsWith('--')) {
      const key = a.slice(2);
      const next = argv[i + 1];
      if (next === undefined || next.startsWith('--')) { flags[key] = true; continue; }
      flags[key] = next;
      i++;
    } else positional.push(a);
  }
  return { cmd, positional, flags };
}

const splitList = (v) => String(v ?? '').split(',').map((s) => s.trim()).filter(Boolean);

async function main() {
  const { cmd, positional, flags } = parseArgs(process.argv.slice(2));
  const ledger = new KnowledgeLedger({ root: process.cwd(), dir: flags.dir ?? 'knowledge' });
  let result;
  switch (cmd) {
    case 'remember': {
      let summary = flags.summary ?? '';
      if (flags['summary-file']) summary = await fs.readFile(flags['summary-file'], 'utf8');
      result = await ledger.remember({
        path: positional[0],
        summary,
        symbols: splitList(flags.symbols),
        kind: flags.kind ?? 'file',
        dependsOn: splitList(flags.depends),
      });
      break;
    }
    case 'recall':
      result = positional.length === 1
        ? await ledger.recall(positional[0])
        : await ledger.recallMany(positional);
      break;
    case 'query':
      result = await ledger.query(positional[0] ?? '', { limit: Number(flags.limit ?? 5) });
      break;
    case 'invalidate':
      result = await ledger.invalidate(positional[0], { reason: flags.reason ?? '' });
      break;
    case 'stats':
      result = await ledger.stats();
      break;
    case 'verify':
      result = await ledger.verify();
      break;
    default:
      console.error('unknown or missing command; see file header for usage');
      process.exitCode = 1;
      return;
  }
  console.log(JSON.stringify(result, null, 2));
}

main().catch((err) => {
  console.error(JSON.stringify({ error: String(err?.message ?? err) }, null, 2));
  process.exitCode = 1;
});
