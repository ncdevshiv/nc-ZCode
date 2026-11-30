#!/usr/bin/env node
// Watcher: one org pass (or --loop). Detects overlaps needing intros, stale heartbeats,
// unanswered knocks past their window; appends a watch event. Designed for a 60s cycle.
// Usage: node scripts/corp/watch.mjs [--loop]
import { parseArgs } from './lib/args.mjs';
import {
  appendEvent, ensureOrg, findOverlaps, loadSettings, liveClaims, nowIso,
  postMessage, projectBoard, readEmployees, readEvents,
} from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));

async function pass() {
  await ensureOrg();
  const settings = await loadSettings();
  const now = Date.now();
  const board = await projectBoard();
  const claims = liveClaims(board);
  const messages = await readEvents(process.cwd(), 'messages.jsonl');
  const employees = await readEmployees(process.cwd());
  const actions = [];

  const hasOpenEscalation = (reason, about, from) => board.escalations.some((e) => e.reason === reason && (about === undefined || e.about === about) && (from === undefined || e.from === from) && !e.resolvedBy);

  // 1. Overlap intros (idempotent per task pair).
  for (let i = 0; i < claims.length; i++) {
    for (let j = i + 1; j < claims.length; j++) {
      const a = claims[i], b = claims[j];
      if (!findOverlaps(a, [b]).length) continue;
      const introed = messages.some((m) => m.type === 'intro' && ((m.from === a.owner && m.to === b.owner && m.taskId === a.taskId && m.theirTaskId === b.taskId) || (m.from === b.owner && m.to === a.owner && m.taskId === b.taskId && m.theirTaskId === a.taskId)));
      if (!introed) {
        for (const [x, y] of [[a, b], [b, a]]) {
          await postMessage(process.cwd(), { kind: 'note', type: 'intro', from: 'watch', to: x.owner, taskId: x.taskId, theirTaskId: y.taskId, text: `Your task '${x.taskId}' overlaps '${y.taskId}' (${y.owner}). Coordinate via knock/context/agree.` });
        }
        actions.push(`intro:${a.taskId}<->${b.taskId}`);
      }
    }
  }

  // 2. OS-level liveness: a claim whose pid no longer exists is dead immediately.
  for (const c of claims) {
    if (c.status !== 'running' || !c.pid) continue;
    let alive = true;
    try { process.kill(c.pid, 0); } catch { alive = false; }
    if (alive) continue;
    if (hasOpenEscalation('agent-dead', c.taskId)) continue;
    await appendEvent(process.cwd(), 'board.jsonl', { type: 'escalation', from: 'watch', about: c.taskId, reason: 'agent-dead', to: `lead:${c.department ?? 'meta'}`, note: `pid ${c.pid} no longer exists; reassign or re-hire`, resolvedBy: null });
    actions.push(`dead:${c.taskId}`);
  }

  // 3. Stale heartbeats -> escalate to lead (grace: fresh claims excluded).
  const staleMs = 3 * settings.timing.heartbeatSec * 1000;
  for (const c of claims) {
    if (c.status !== 'running') continue;
    const last = c.lastHeartbeat ?? c.at;
    if (now - Date.parse(last) < staleMs) continue;
    if (hasOpenEscalation('stale-heartbeat', c.taskId)) continue;
    await appendEvent(process.cwd(), 'board.jsonl', { type: 'escalation', from: 'watch', about: c.taskId, reason: 'stale-heartbeat', to: `lead:${c.department ?? 'meta'}`, note: `no heartbeat from ${c.owner} since ${last}; lease lapsed, reassign or re-hire`, resolvedBy: null });
    actions.push(`stale:${c.taskId}`);
  }

  // 4. Unanswered knocks past their window -> escalate to the runner's lead.
  for (const k of board.knocks) {
    if (now - Date.parse(k.respondBy) < 0) continue;
    const answered = messages.some((m) => m.type === 'context' && m.from === k.to && m.to === k.from && Date.parse(m.at) >= Date.parse(k.at));
    if (answered) continue;
    if (hasOpenEscalation('knock-unanswered', k.taskId, k.from)) continue;
    const runner = employees.find((e) => e.agentId === k.to);
    await appendEvent(process.cwd(), 'board.jsonl', { type: 'escalation', from: k.from, about: k.taskId, reason: 'knock-unanswered', to: `lead:${runner?.department ?? 'meta'}`, note: `knock to ${k.to} unanswered since ${k.at}; newcomer stays blocked from claimed paths`, resolvedBy: null });
    actions.push(`knock-deadline:${k.taskId}`);
  }

  // 5. Headcount / spend visibility (reporting, not capping — client decision #9).
  const active = employees.filter((e) => e.status === 'active').length;
  const watchEvent = { type: 'watch', activeEmployees: active, liveTasks: claims.length, openKnocks: board.knocks.length, unresolvedEscalations: board.escalations.filter((e) => !e.resolvedBy).length, actions, at: nowIso() };
  await appendEvent(process.cwd(), 'board.jsonl', watchEvent);
  return watchEvent;
}

const result = await pass();
console.log(JSON.stringify({ ok: true, ...result }, null, 2));
if (flags.loop) {
  const settings = await loadSettings();
  setInterval(() => pass().catch((e) => console.error(String(e))), Math.max(10, settings.timing.watcherSec) * 1000);
}
