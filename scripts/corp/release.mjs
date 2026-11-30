#!/usr/bin/env node
// CLOSE a task: close event + alumni note for rental/temp workers + client report.
// Usage: node scripts/corp/release.mjs --task-id <id> --outcome done|failed|cancelled --files-touched a,b [--lessons "..."] [--warnings "w1,w2"] [--follow-ups "f1,f2"]
import { parseArgs, splitList } from './lib/args.mjs';
import { appendEvent, ensureOrg, findEmployee, nowIso, projectBoard } from './lib/org.mjs';
import { buildReport } from './lib/report.mjs';
import { writeFile } from 'node:fs/promises';
import path from 'node:path';
import { orgDir } from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));
await ensureOrg();
const taskId = flags['task-id'];
const outcome = flags.outcome ?? 'done';
if (!taskId) {
  console.error(JSON.stringify({ ok: false, error: 'required: --task-id' }));
  process.exit(1);
}
const board = await projectBoard();
const claim = board.claims.get(taskId) ?? {};
const close = {
  type: 'close',
  taskId,
  outcome,
  filesTouched: splitList(flags['files-touched']),
  lessons: flags.lessons ?? null,
  warnings: splitList(flags.warnings),
  followUps: splitList(flags['follow-ups']),
  at: nowIso(),
};
await appendEvent(process.cwd(), 'board.jsonl', close);
const employee = claim.owner ? await findEmployee(process.cwd(), claim.owner) : null;
let alumni = null;
if (employee && (employee.employmentType === 'rental' || employee.employmentType === 'temp')) {
  await appendEvent(process.cwd(), 'employees.jsonl', { agentId: employee.agentId, status: 'offboarded', offboardedAt: nowIso() });
  alumni = { agentId: employee.agentId, department: employee.department, taskId, filesTouched: close.filesTouched, lessons: close.lessons, at: nowIso() };
  await appendEvent(process.cwd(), 'alumni.jsonl', alumni);
}
const report = await buildReport(process.cwd(), taskId);
const reportPath = path.join(orgDir(process.cwd()), 'reports', `${taskId}.md`);
await writeFile(reportPath, report);
console.log(JSON.stringify({ ok: true, closed: taskId, outcome, reportPath, alumni }, null, 2));
