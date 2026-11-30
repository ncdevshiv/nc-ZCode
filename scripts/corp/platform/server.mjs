#!/usr/bin/env node
// ZCorp platform MCP server (Phase 3): stdio, newline-delimited JSON-RPC 2.0.
// Tools:
//   corp_board_wait  {timeoutSec}  - resolve when board.jsonl changes (evented wait)
//   corp_liveness    {pid}         - OS-level liveness probe (signal 0)
//   corp_discover    {reason?, taskId?} - workspace-scoped roster; global index ONLY for knock
//   corp_board       {}            - compact live board
//   corp_staffing_plan {windowDays?} - People-Ops predictive staffing plan
import { promises as fs, existsSync, watch as fsWatch } from 'node:fs';
import path from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { liveClaims, projectBoard, readEvents } from '../lib/org.mjs';
import { computePlan } from '../lib/forecast.mjs';

const SCRIPT_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
// The repo may be a nested checkout inside the workspace that owns .nc-tools/org
// (e.g. G:/ZCode-main inside the G:/zcode workspace). Resolve org state from the
// nearest ancestor that actually has it, falling back to the repo root.
function resolveOrgRoot() {
  let dir = SCRIPT_ROOT;
  while (true) {
    if (existsSync(path.join(dir, '.nc-tools', 'org'))) return dir;
    const parent = path.dirname(dir);
    if (parent === dir) return SCRIPT_ROOT;
    dir = parent;
  }
}
const ROOT = resolveOrgRoot();
const BOARD = path.join(ROOT, '.nc-tools', 'org', 'board.jsonl');
const AGENTS = path.join(ROOT, '.nc-tools', 'agents.jsonl');
const HOME_AGENTS = path.join(process.env.HOME ?? process.env.USERPROFILE ?? '', '.nc-tools', 'agents.jsonl');

const TOOLS = [
  {
    name: 'corp_board_wait', description: 'Wait until the ZCorp board changes (new claim/knock/agreement/escalation/close) or timeout.',
    inputSchema: { type: 'object', properties: { timeoutSec: { type: 'number', default: 30 } } },
    handler: async (a) => {
      const timeoutSec = Math.min(300, Math.max(1, Number(a?.timeoutSec ?? 30)));
      let before = '';
      try { before = await fs.readFile(BOARD, 'utf8'); } catch {}
      const changed = await new Promise((resolve) => {
        let settled = false;
        const done = (v) => { if (!settled) { settled = true; resolve(v); } };
        const t = setTimeout(() => { try { w.close(); } catch {} done(false); }, timeoutSec * 1000);
        let w;
        try {
          w = fsWatch(BOARD, { persistent: false }, async () => {
            const after = await fs.readFile(BOARD, 'utf8').catch(() => '');
            if (after !== before) { clearTimeout(t); try { w.close(); } catch {} done(true); }
          });
        } catch { clearTimeout(t); done(false); }
      });
      return { changed, timeoutSec };
    },
  },
  {
    name: 'corp_liveness', description: 'OS-level liveness probe for a PID (process.kill(pid, 0)).',
    inputSchema: { type: 'object', required: ['pid'], properties: { pid: { type: 'number' } } },
    handler: async (a) => {
      const pid = Number(a?.pid);
      if (!Number.isInteger(pid) || pid <= 0) throw new Error('pid must be a positive integer');
      try { process.kill(pid, 0); return { pid, alive: true }; } catch { return { pid, alive: false }; }
    },
  },
  {
    name: 'corp_discover', description: 'Discover agents. Default: THIS workspace roster only. reason="knock" additionally returns the global agent index (id+workspace+lastSeen) so a colliding agent can be identified for a knock — nothing else. Cross-repo discovery is otherwise disabled.',
    inputSchema: { type: 'object', properties: { reason: { type: 'string', enum: ['coordination', 'knock'] }, taskId: { type: 'string' } } },
    handler: async (a) => {
      const out = { scope: 'workspace', agents: [] };
      for (const p of [AGENTS, path.join(ROOT, '.nc-tools', 'org', 'employees.jsonl')]) {
        try {
          const raw = await fs.readFile(p, 'utf8');
          for (const l of raw.split('\n').filter(Boolean)) { try { out.agents.push(JSON.parse(l)); } catch {} }
        } catch {}
      }
      if (a?.reason === 'knock') {
        out.scope = 'knock-exception:global-index';
        out.globalIndex = [];
        try {
          const raw = await fs.readFile(HOME_AGENTS, 'utf8');
          for (const l of raw.split('\n').filter(Boolean)) {
            try {
              const r = JSON.parse(l);
              out.globalIndex.push({ agentId: r.agentId, workspace: r.workspace ?? r.root ?? null, status: r.status, lastSeen: r.lastSeen });
            } catch {}
          }
        } catch {}
      }
      return out;
    },
  },
  {
    name: 'corp_board', description: 'Compact live ZCorp board: live claims, open escalations, knocks, last watch.',
    inputSchema: { type: 'object', properties: {} },
    handler: async () => {
      const board = await projectBoard(ROOT);
      return { claims: liveClaims(board), agreements: board.agreements.slice(-10), escalations: board.escalations.slice(-10), knocks: board.knocks.slice(-10), lastWatch: board.watches.at(-1) ?? null };
    },
  },
  {
    name: 'corp_staffing_plan', description: 'People-Ops predictive staffing plan per department.',
    inputSchema: { type: 'object', properties: { windowDays: { type: 'number', default: 7 } } },
    handler: async (a) => computePlan(ROOT, { windowDays: Number(a?.windowDays ?? 7) }),
  },
];

function send(msg) { process.stdout.write(JSON.stringify(msg) + '\n'); }

const rl = createInterface({ input: process.stdin });
rl.on('line', (line) => {
  if (!line.trim()) return;
  let req;
  try { req = JSON.parse(line); } catch { send({ jsonrpc: '2.0', id: null, error: { code: -32700, message: 'parse error' } }); return; }
  const { id, method, params } = req;
  if (method === 'initialize') {
    send({ jsonrpc: '2.0', id, result: { protocolVersion: params?.protocolVersion ?? '2024-11-05', capabilities: { tools: {} }, serverInfo: { name: 'zcorp-platform', version: '0.1.0' } } });
    return;
  }
  if (method === 'ping') { send({ jsonrpc: '2.0', id, result: {} }); return; }
  if (String(method).startsWith('notifications/')) return;
  if (method === 'tools/list') { send({ jsonrpc: '2.0', id, result: { tools: TOOLS.map(({ name, description, inputSchema }) => ({ name, description, inputSchema })) } }); return; }
  if (method === 'tools/call') {
    const tool = TOOLS.find((t) => t.name === params?.name);
    if (!tool) { send({ jsonrpc: '2.0', id, result: { content: [{ type: 'text', text: `unknown tool ${params?.name}` }], isError: true } }); return; }
    Promise.resolve()
      .then(() => tool.handler(params?.arguments ?? {}))
      .then((result) => send({ jsonrpc: '2.0', id, result: { content: [{ type: 'text', text: JSON.stringify(result) }] } }))
      .catch((e) => send({ jsonrpc: '2.0', id, result: { content: [{ type: 'text', text: String(e?.stack ?? e) }], isError: true } }));
    return;
  }
  send({ jsonrpc: '2.0', id: id ?? null, error: { code: -32601, message: `method not found: ${method}` } });
});
rl.on('close', () => process.exit(0));
