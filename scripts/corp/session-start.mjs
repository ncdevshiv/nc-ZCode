#!/usr/bin/env node
// SessionStart hook: prints the ZCorp org briefing (injected into session context).
import { ensureOrg, liveClaims, loadSettings, projectBoard, readEmployees, readEvents } from './lib/org.mjs';

await ensureOrg();
const settings = await loadSettings();
const board = await projectBoard();
const employees = await readEmployees();
const live = liveClaims(board);
const messages = await readEvents(process.cwd(), 'messages.jsonl').catch(() => []);

const lines = [];
lines.push('ZCorp org briefing (this workspace runs as an agent corporation — protocol in AGENTS.md):');
const active = employees.filter((e) => e.status === 'active');
lines.push(`- Employees: ${active.length} active / ${employees.filter((e) => e.status === 'dormant').length} dormant (${[...new Set(employees.map((e) => e.department))].join(', ')})`);
if (live.length) {
  lines.push('- Live tasks on the board:');
  for (const c of live) {
    lines.push(`  · ${c.taskId} [${c.status}] ${c.owner} (${c.department}) — ${c.objective} — paths: ${(c.claimedPaths ?? []).join(', ')} — ${c.progress ?? 0}%`);
  }
} else {
  lines.push('- No live tasks on the board.');
}
const openEsc = board.escalations.filter((e) => !e.resolvedBy);
for (const e of openEsc) lines.push(`- OPEN ESCALATION: ${e.reason} on ${e.about} → ${e.to}${e.note ? ` (${e.note})` : ''}`);
const unread = messages.filter((m) => !m.read).length;
if (unread) lines.push(`- ${unread} unread org message(s) — check with: node scripts/corp/inbox.mjs --agent <your-id>`);
lines.push(`- Timing: heartbeat ≤${settings.timing.heartbeatSec}s · knock window ${settings.timing.knockWindowSec}s · lease ${settings.timing.leaseTtlSec}s · watcher every ${settings.timing.watcherSec}s`);
lines.push('- Corp settings page: http://127.0.0.1:4173');
console.log(lines.join('\n'));
