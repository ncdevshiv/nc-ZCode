// Kaizen — meta department's friction analyzer (Phase 2).
// Watches the harness signals we already have (nc-tools journal, org board,
// front-desk requests) and files improvement proposals. Per client decision 16:
// org-level safe changes auto-apply; code/credential/knowledge-deletion is queued.
import { promises as fs } from 'node:fs';
import path from 'node:path';
import { appendEvent, ensureOrg, loadSettings, newId, nowIso, orgDir, readEvents } from './org.mjs';

const MEMORY_RE = /\b(remember|don'?t forget|keep in mind|memorize|note that)\b/i;

async function readJournalTail(root, maxLines = 5000) {
  const p = path.join(root, '.nc-tools', 'journal.jsonl');
  try {
    const raw = await fs.readFile(p, 'utf8');
    const lines = raw.split('\n').filter(Boolean);
    return lines.slice(-maxLines).map((l) => { try { return JSON.parse(l); } catch { return null; } }).filter(Boolean);
  } catch { return []; }
}

export async function analyze(root = process.cwd(), { now = Date.now() } = {}) {
  await ensureOrg(root);
  const settings = await loadSettings(root);
  const board = await readEvents(root, 'board.jsonl');
  // requests.jsonl is append-only; fold rows by id (latest wins) so repeated
  // requests are counted once per logical request, not once per row.
  const requestRows = await readEvents(root, 'requests.jsonl');
  const reqById = new Map();
  for (const row of requestRows) {
    if (row.type !== 'request' || !row.id) continue;
    reqById.set(row.id, { ...reqById.get(row.id), ...row });
  }
  const requests = [...reqById.values()];
  const journal = await readJournalTail(root);
  const existing = await readEvents(root, 'improvements.jsonl');
  const proposals = [];

  const alreadyFiled = (sig) => existing.some((e) => e.type === 'proposal' && e.signature === sig && e.status !== 'superseded');

  async function file(area, finding, action, risk, signature, evidence) {
    if (alreadyFiled(signature)) return;
    const proposal = { type: 'proposal', id: newId('imp'), area, finding, action, risk, signature, evidence, status: risk === 'safe-auto' ? 'auto-applied' : 'queued', at: nowIso() };
    await appendEvent(root, 'improvements.jsonl', proposal);
    proposals.push(proposal);
  }

  // 1. Repeated escalations on the same task/reason => process problem.
  const escCounts = new Map();
  for (const e of board.filter((x) => x.type === 'escalation')) {
    const k = `${e.reason}|${e.about ?? '-'}`;
    escCounts.set(k, (escCounts.get(k) ?? 0) + 1);
  }
  for (const [k, n] of escCounts) {
    if (n >= 3) {
      const [reason, about] = k.split('|');
      await file('process', `task ${about} escalated ${n}× for '${reason}'`, 'review routing/lead coverage for this task pattern; consider a runbook or dedicated owner', 'queued', `esc:${k}`, { count: n });
    }
  }

  // 2. Repeated failing tool calls in the harness journal => tooling problem.
  const failCounts = new Map();
  for (const e of journal) {
    if (e.kind === 'tool.result' && e.ok === false) {
      const k = e.tool;
      failCounts.set(k, (failCounts.get(k) ?? 0) + 1);
    }
  }
  for (const [tool, n] of failCounts) {
    if (n >= 3) await file('tooling', `tool '${tool}' failed ${n}× in the recent journal`, 'investigate the failing tool path; add a guard, retry policy, or workaround note to AGENTS.md', 'queued', `fail:${tool}`, { count: n });
  }

  // 3. Repeated client requests => should become a runbook/task template.
  const norm = (s) => String(s ?? '').toLowerCase().replace(/[^a-z0-9 ]/g, ' ').replace(/\s+/g, ' ').trim();
  const reqCounts = new Map();
  for (const r of requests) {
    const k = norm(r.text ?? r.objective ?? r.raw);
    if (!k) continue;
    reqCounts.set(k, (reqCounts.get(k) ?? 0) + 1);
  }
  for (const [k, n] of reqCounts) {
    if (n >= 2) await file('intake', `the same request was made ${n}×: "${k.slice(0, 80)}"`, 'front-desk: create a task template / runbook so repeats are routed instantly', 'queued', `req:${k.slice(0, 60)}`, { count: n });
  }

  // 4. Unmet memory requests => persist to corp-knowledge (org-level, safe).
  for (const r of requests) {
    const text = String(r.text ?? r.raw ?? '');
    if (MEMORY_RE.test(text) && !r.fulfilled) {
      await file('memory', `client asked to remember something (${text.slice(0, 60)}...)`, 'persist this into corp-knowledge and acknowledge back to the client', 'safe-auto', `mem:${norm(text).slice(0, 60)}`, { requestId: r.id ?? null });
    }
  }

  // 5. Pruning (safe auto-apply): tombstone alumni older than retentionDays.
  const cutoff = now - settings.memory.retentionDays * 86400_000;
  const alumni = await readEvents(root, 'alumni.jsonl');
  const tombstoned = new Set(alumni.filter((a) => a.tombstoned).map((a) => a.agentId));
  const stale = alumni.filter((a) => !a.tombstoned && !tombstoned.has(a.agentId) && Date.parse(a.at ?? a.offboardedAt ?? 0) < cutoff);
  if (stale.length && settings.memory.pruningEnabled) {
    const archive = path.join(orgDir(root), 'alumni-archive.jsonl');
    await fs.appendFile(archive, stale.map((s) => JSON.stringify({ ...s, archivedAt: nowIso() })).join('\n') + '\n');
    for (const s of stale) await appendEvent(root, 'alumni.jsonl', { agentId: s.agentId, tombstoned: true, at: nowIso() });
    await file('pruning', `${stale.length} alumni record(s) older than ${settings.memory.retentionDays}d`, 'archived to alumni-archive.jsonl (append-only tombstones, nothing destroyed)', 'safe-auto', `prune:${stale.map((s) => s.agentId).sort().join(',')}`, { count: stale.length });
  }

  return { proposals, scanned: { journalLines: journal.length, boardEvents: board.length, requests: requests.length, alumni: alumni.length } };
}
