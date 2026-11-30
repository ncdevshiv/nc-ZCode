#!/usr/bin/env node
// Print (or rewrite) the client-facing report for a task.
// Usage: node scripts/corp/report.mjs --task-id <id>
import { parseArgs } from './lib/args.mjs';
import { ensureOrg, orgDir } from './lib/org.mjs';
import { buildReport } from './lib/report.mjs';
import { writeFile } from 'node:fs/promises';
import path from 'node:path';

const { flags } = parseArgs(process.argv.slice(2));
await ensureOrg();
if (!flags['task-id']) {
  console.error(JSON.stringify({ ok: false, error: 'required: --task-id' }));
  process.exit(1);
}
const report = await buildReport(process.cwd(), flags['task-id']);
const p = path.join(orgDir(process.cwd()), 'reports', `${flags['task-id']}.md`);
await writeFile(p, report);
console.log(report);
