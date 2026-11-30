// ZCorp shared library: org state under <root>/.nc-tools/org.
// All state is append-only JSONL plus projected views. No external deps.
import { promises as fs, existsSync } from 'node:fs';
import path from 'node:path';

export const DEPARTMENTS = ['front-desk', 'eng-core', 'eng-ui', 'qa', 'ops', 'security', 'research', 'meta'];
export const EMPLOYMENT_TYPES = ['permanent', 'contract', 'temp', 'rental'];
export const PRIORITIES = ['low', 'med', 'high', 'urgent'];

export const DEFAULT_SETTINGS = {
  general: { defaultModel: '', autonomy: 'full', discoveryScope: 'workspace' },
  timing: { heartbeatSec: 60, watcherSec: 60, knockWindowSec: 120, leadWindowSec: 180, leaseTtlSec: 300 },
  employment: { defaultType: 'rental', warnQuotaPct: 80 },
  guardrails: { maxActiveAgents: 0, dailyBudget: 0, reportOnly: false }, // 0 = unlimited (client decision: no caps)
  memory: { pruningEnabled: true, retentionDays: 90 },
};

const SEED_DEPARTMENTS = [
  { name: 'front-desk', routingHint: 'client intake, clarification, decomposition, routing, fast answers' },
  { name: 'eng-core', routingHint: 'backend logic, APIs, data' },
  { name: 'eng-ui', routingHint: 'frontend, UI, styling' },
  { name: 'qa', routingHint: 'tests, review, verification' },
  { name: 'ops', routingHint: 'build, deploy, infra, scripts' },
  { name: 'security', routingHint: 'audits, secrets, permissions' },
  { name: 'research', routingHint: 'exploration, POCs, docs' },
  { name: 'meta', routingHint: 'self-improvement (Kaizen) + people-ops (hiring)' },
];

// The repo may be a nested checkout inside the workspace that owns .nc-tools/org
// (e.g. G:/ZCode-main inside the G:/zcode workspace). Resolve the nearest ancestor
// that actually has org state so CLI runs from the repo still hit the live org.
export function resolveOrgWorkspace() {
  if (process.env.ZCORP_TEST_ROOT) return process.env.ZCORP_TEST_ROOT;
  let dir = process.cwd();
  while (true) {
    if (existsSync(path.join(dir, '.nc-tools', 'org'))) return dir;
    const parent = path.dirname(dir);
    if (parent === dir) return process.cwd();
    dir = parent;
  }
}

export function orgDir(root = resolveOrgWorkspace()) {
  return path.join(root, '.nc-tools', 'org');
}

export async function ensureOrg(root = process.cwd()) {
  const dir = orgDir(root);
  await fs.mkdir(path.join(dir, 'reports'), { recursive: true });
  for (const f of ['board.jsonl', 'employees.jsonl', 'messages.jsonl', 'alumni.jsonl', 'improvements.jsonl', 'requests.jsonl']) {
    await fs.appendFile(path.join(dir, f), '').catch(() => {});
  }
  const depsPath = path.join(dir, 'departments.json');
  try {
    await fs.access(depsPath);
  } catch {
    await fs.writeFile(depsPath, JSON.stringify(SEED_DEPARTMENTS.map((d) => ({ ...d, lead: null, team: [], status: 'active' })), null, 2));
  }
  const settingsPath = path.join(dir, 'org-settings.json');
  try {
    await fs.access(settingsPath);
  } catch {
    await fs.writeFile(settingsPath, JSON.stringify(DEFAULT_SETTINGS, null, 2));
  }
  return dir;
}

export async function loadSettings(root = process.cwd()) {
  await ensureOrg(root);
  const raw = await fs.readFile(path.join(orgDir(root), 'org-settings.json'), 'utf8');
  const parsed = JSON.parse(raw || '{}');
  return deepMerge(structuredClone(DEFAULT_SETTINGS), parsed);
}

export async function saveSettings(root, settings) {
  await ensureOrg(root);
  const p = path.join(orgDir(root), 'org-settings.json');
  try {
    const prev = await fs.readFile(p, 'utf8');
    await fs.writeFile(p + '.bak', prev);
  } catch {}
  await fs.writeFile(p, JSON.stringify(settings, null, 2));
  return settings;
}

function deepMerge(base, over) {
  for (const k of Object.keys(over ?? {})) {
    if (over[k] && typeof over[k] === 'object' && !Array.isArray(over[k]) && base[k] && typeof base[k] === 'object') deepMerge(base[k], over[k]);
    else base[k] = over[k];
  }
  return base;
}

export function nowIso() {
  return new Date().toISOString();
}

export function newId(prefix) {
  return `${prefix}-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 7)}`;
}

export async function appendEvent(root, file, event) {
  await ensureOrg(root);
  const line = JSON.stringify({ at: event.at ?? nowIso(), ...event });
  await fs.appendFile(path.join(orgDir(root), file), line + '\n');
  return event;
}

export async function readEvents(root, file) {
  await ensureOrg(root);
  const raw = await fs.readFile(path.join(orgDir(root), file), 'utf8');
  return raw.split('\n').filter(Boolean).map((l) => {
    try { return JSON.parse(l); } catch { return { type: 'corrupt', raw: l }; }
  });
}

// ---- Board projection -------------------------------------------------------
// Reduces the append-only board into the current organizational truth.
export async function projectBoard(root) {
  const events = await readEvents(root, 'board.jsonl');
  const out = { claims: new Map(), agreements: [], escalations: [], knocks: [], watches: [] };
  for (const e of events) {
    switch (e.type) {
      case 'claim': {
        const c = out.claims.get(e.taskId) ?? {};
        out.claims.set(e.taskId, { ...c, ...e, status: e.status ?? c.status ?? 'claimed' });
        break;
      }
      case 'progress': {
        const c = out.claims.get(e.taskId);
        if (c) { c.progress = e.progress; if (e.note) c.note = e.note; }
        break;
      }
      case 'heartbeat': {
        const c = out.claims.get(e.taskId);
        if (c) { c.lastHeartbeat = e.at; c.leaseUntil = e.leaseUntil ?? c.leaseUntil; }
        break;
      }
      case 'agreement': out.agreements.push(e); break;
      case 'escalation': out.escalations.push(e); break;
      case 'knock': out.knocks.push(e); break;
      case 'watch': out.watches.push(e); break;
      case 'close': {
        const c = out.claims.get(e.taskId);
        if (c) { c.status = 'closed'; c.outcome = e.outcome; c.closedAt = e.at; }
        break;
      }
      default: break;
    }
  }
  return out;
}

export function liveClaims(board) {
  return [...board.claims.values()].filter((c) => c.status !== 'closed');
}

// ---- Glob matching (conservative) -------------------------------------------
// Supports: ** (cross-segment), * (within segment), ? (one char), exact paths.
export function globToRegExp(glob) {
  let re = '';
  for (let i = 0; i < glob.length; i++) {
    const ch = glob[i];
    if (ch === '*') {
      if (glob[i + 1] === '*') { re += '.*'; i++; if (glob[i + 1] === '/') i++; }
      else re += '[^/]*';
    } else if (ch === '?') re += '[^/]';
    else re += ch.replace(/[.+^${}()|[\]\\]/g, '\\$&');
  }
  return new RegExp(`^${re}$`);
}

export function globMatches(glob, p) {
  return globToRegExp(glob).test(p);
}

// Conservative may-overlap: true unless we can prove disjointness.
// Walks segment by segment: differing literal segments prove disjoint; any
// wildcard (* or ?) at a level makes the outcome conservative (true).
export function globsMayOverlap(a, b) {
  if (a === b) return true;
  const A = a.split('/');
  const B = b.split('/');
  const n = Math.min(A.length, B.length);
  for (let i = 0; i < n; i++) {
    const sa = A[i];
    const sb = B[i];
    const wild = /[*?]/;
    if (!wild.test(sa) && !wild.test(sb)) {
      if (sa !== sb) return false; // provably disjoint at this segment
      continue;
    }
    return true; // wildcard at this level: cannot prove disjoint
  }
  return true; // one glob is a literal prefix of the other (e.g. 'src/auth' vs 'src/auth/**')
}

export function findOverlaps(claim, claims) {
  return claims.filter((c) => c.taskId !== claim.taskId && c.owner !== claim.owner && (c.claimedPaths ?? []).some((p1) => (claim.claimedPaths ?? []).some((p2) => globsMayOverlap(p1, p2))));
}

// ---- Messaging --------------------------------------------------------------
export async function postMessage(root, msg) {
  return appendEvent(root, 'messages.jsonl', { read: false, ...msg });
}

export async function readInbox(root, agentId, { markRead = true } = {}) {
  const msgs = await readEvents(root, 'messages.jsonl');
  const mine = msgs.filter((m) => m.to === agentId && !m.read);
  if (markRead && mine.length) {
    const dir = orgDir(root);
    const raw = await fs.readFile(path.join(dir, 'messages.jsonl'), 'utf8');
    const lines = raw.split('\n').filter(Boolean).map((l) => {
      try { const m = JSON.parse(l); return m.to === agentId ? JSON.stringify({ ...m, read: true }) : l; } catch { return l; }
    });
    await fs.writeFile(path.join(dir, 'messages.jsonl'), lines.join('\n') + '\n');
  }
  return mine;
}

// ---- Employees --------------------------------------------------------------
export async function readEmployees(root) {
  const rows = await readEvents(root, 'employees.jsonl');
  const byId = new Map();
  for (const r of rows) byId.set(r.agentId, { ...byId.get(r.agentId), ...r }); // later rows patch earlier (status changes)
  return [...byId.values()];
}

export async function findEmployee(root, agentId) {
  return (await readEmployees(root)).find((e) => e.agentId === agentId) ?? null;
}
