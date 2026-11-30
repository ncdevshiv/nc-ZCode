#!/usr/bin/env node
// Register an employee agent in the ZCorp org. Output: JSON.
// Usage: node scripts/corp/register.mjs --name <id> --department <dept> --type <permanent|contract|temp|rental> [--lead <id>] [--skills a,b] [--model <model>]
import { parseArgs } from './lib/args.mjs';
import { appendEvent, DEPARTMENTS, EMPLOYMENT_TYPES, ensureOrg, newId, nowIso } from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));
await ensureOrg();
const name = flags.name ?? flags['agent-id'] ?? newId('agent');
const department = flags.department;
const type = flags.type ?? 'rental';
if (!DEPARTMENTS.includes(department)) {
  console.error(JSON.stringify({ ok: false, error: `unknown department '${department}'. Valid: ${DEPARTMENTS.join(', ')}` }));
  process.exit(1);
}
if (!EMPLOYMENT_TYPES.includes(type)) {
  console.error(JSON.stringify({ ok: false, error: `unknown employment type '${type}'. Valid: ${EMPLOYMENT_TYPES.join(', ')}` }));
  process.exit(1);
}
const employee = {
  agentId: name,
  name,
  department,
  employmentType: type,
  lead: flags.lead ?? null,
  skills: (flags.skills ?? '').split(',').map((s) => s.trim()).filter(Boolean),
  model: flags.model ?? null,
  hiredAt: nowIso(),
  status: 'active',
};
await appendEvent(process.cwd(), 'employees.jsonl', employee);
console.log(JSON.stringify({ ok: true, employee }));
