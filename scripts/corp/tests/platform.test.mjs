// Platform MCP server tests: stdio JSON-RPC handshake + tool calls.
import test from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import path from 'node:path';
import { once } from 'node:events';

const SERVER = path.resolve(import.meta.dirname, '..', 'platform', 'server.mjs');

function startServer() {
  const child = spawn('node', [SERVER], { stdio: ['pipe', 'pipe', 'pipe'] });
  const rl = createInterface({ input: child.stdout });
  const pending = new Map();
  rl.on('line', (l) => {
    try {
      const m = JSON.parse(l);
      if (m.id !== undefined && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); }
    } catch {}
  });
  let nextId = 1;
  const call = (method, params) => new Promise((resolve, reject) => {
    const id = nextId++;
    const t = setTimeout(() => reject(new Error(`timeout waiting for ${method}`)), 20000);
    pending.set(id, (m) => { clearTimeout(t); resolve(m); });
    child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n');
  });
  return { child, call };
}

function text(m) { return JSON.parse(m.result.content[0].text); }

test('MCP handshake + tools/list', async () => {
  const s = startServer();
  try {
    const init = await s.call('initialize', { protocolVersion: '2024-11-05' });
    assert.equal(init.result.serverInfo.name, 'zcorp-platform');
    const list = await s.call('tools/list', {});
    const names = list.result.tools.map((t) => t.name);
    assert.deepEqual(names, ['corp_board_wait', 'corp_liveness', 'corp_discover', 'corp_board', 'corp_staffing_plan']);
  } finally { s.child.kill(); }
});

test('corp_liveness: live pid true, dead pid false', async () => {
  const s = startServer();
  try {
    await s.call('initialize', {});
    const live = text(await s.call('tools/call', { name: 'corp_liveness', arguments: { pid: process.pid } }));
    assert.equal(live.alive, true);
    const dying = spawn('node', ['-e', 'process.exit(0)']);
    await once(dying, 'exit');
    await new Promise((r) => setTimeout(r, 150)); // let the OS reclaim the pid
    const dead = text(await s.call('tools/call', { name: 'corp_liveness', arguments: { pid: dying.pid } }));
    assert.equal(dead.alive, false);
    const bad = await s.call('tools/call', { name: 'corp_liveness', arguments: { pid: -1 } });
    assert.equal(bad.result.isError, true);
  } finally { s.child.kill(); }
});

test('corp_discover: workspace by default, global index only for knock', async () => {
  // Resolve the org root exactly like the server does so the roster lands where corp_discover reads.
  const { existsSync, mkdirSync, appendFileSync } = await import('node:fs');
  let orgRoot = path.resolve(import.meta.dirname, '..', '..');
  while (!existsSync(path.join(orgRoot, '.nc-tools', 'org')) && path.dirname(orgRoot) !== orgRoot) orgRoot = path.dirname(orgRoot);
  const employeesPath = path.join(orgRoot, '.nc-tools', 'org', 'employees.jsonl');
  mkdirSync(path.dirname(employeesPath), { recursive: true });
  const seedLine = JSON.stringify({ agentId: 'agent-seed-platform-test', name: 'agent-seed-platform-test', department: 'qa', type: 'temp', at: new Date().toISOString() });
  appendFileSync(employeesPath, seedLine + '\n');

  const s = startServer();
  try {
    await s.call('initialize', {});
    const plain = text(await s.call('tools/call', { name: 'corp_discover', arguments: {} }));
    assert.equal(plain.scope, 'workspace');
    assert.ok(plain.agents.length >= 1, 'workspace roster present');
    assert.equal(plain.globalIndex, undefined, 'no global index without knock reason');
    const knock = text(await s.call('tools/call', { name: 'corp_discover', arguments: { reason: 'knock', taskId: 'task-x' } }));
    assert.equal(knock.scope, 'knock-exception:global-index');
    assert.ok(Array.isArray(knock.globalIndex), 'knock exception exposes the global index');
  } finally { s.child.kill(); }
});

test('corp_board_wait: timeout path and change path', async () => {
  const s = startServer();
  try {
    await s.call('initialize', {});
    const t0 = text(await s.call('tools/call', { name: 'corp_board_wait', arguments: { timeoutSec: 1 } }));
    assert.equal(t0.changed, false);
    const { appendFile } = await import('node:fs/promises');
    setTimeout(() => {
      appendFile(path.resolve(import.meta.dirname, '..', '..', '..', '.nc-tools', 'org', 'board.jsonl'), JSON.stringify({ type: 'watch', note: 'platform-test-probe', at: new Date().toISOString() }) + '\n').catch(() => {});
    }, 300);
    const t1 = text(await s.call('tools/call', { name: 'corp_board_wait', arguments: { timeoutSec: 10 } }));
    assert.equal(t1.changed, true);
  } finally { s.child.kill(); }
});

test('corp_board + corp_staffing_plan respond', async () => {
  const s = startServer();
  try {
    await s.call('initialize', {});
    const board = text(await s.call('tools/call', { name: 'corp_board', arguments: {} }));
    assert.ok(Array.isArray(board.claims));
    const plan = text(await s.call('tools/call', { name: 'corp_staffing_plan', arguments: { windowDays: 7 } }));
    assert.ok(Array.isArray(plan.plan));
  } finally { s.child.kill(); }
});
