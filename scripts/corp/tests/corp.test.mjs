// ZCorp corp layer tests. Run: node --test scripts/corp/tests/
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { promises as fs } from 'node:fs';
import { mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { globMatches, globsMayOverlap, appendEvent, loadSettings, saveSettings, projectBoard } from '../lib/org.mjs';

const run = promisify(execFile);
const SCRIPTS = path.resolve(import.meta.dirname, '..');

function cli(dir, script, args) {
  return run('node', [path.join(SCRIPTS, script), ...args], { cwd: dir, env: { ...process.env, ZCORP_TEST_ROOT: dir } });
}

// Mirror of the native `zcorp_state::read_state` producer contract (specs/zcorp-org-settings-ipc.md §4).
// It reads the real on-disk org fixture through lib/org.mjs; the Rust commands must
// produce this same shape, with board.claims as an array (Object.values of the Map).
async function readZcorpStateResultFromRealOrg(root) {
  const settingsPath = path.join(root, '.nc-tools', 'org', 'org-settings.json');
  try {
    await fs.access(settingsPath);
  } catch {
    return { available: false, error: `workspace has no ZCorp org state at ${settingsPath}` };
  }
  const settings = await loadSettings(root);
  const board = await projectBoard(root);
  return {
    available: true,
    workspacePath: root,
    settings,
    board: {
      claims: [...board.claims.values()],
      agreements: board.agreements,
      escalations: board.escalations,
      knocks: board.knocks,
    },
  };
}

test('glob matching: ** crosses segments, * stays within one', () => {
  assert.equal(globMatches('src/auth/**', 'src/auth/login.ts'), true);
  assert.equal(globMatches('src/auth/**', 'src/auth/deep/nest/x.ts'), true);
  assert.equal(globMatches('src/auth/**', 'src/ui/x.ts'), false);
  assert.equal(globMatches('src/*/x.ts', 'src/a/x.ts'), true);
  assert.equal(globMatches('src/*/x.ts', 'src/a/b/x.ts'), false);
  assert.equal(globMatches('package.json', 'package.json'), true);
});

test('overlap heuristic: real overlaps true, disjoint dirs false', () => {
  assert.equal(globsMayOverlap('src/auth/**', 'src/auth/session.ts'), true);
  assert.equal(globsMayOverlap('src/auth/**', 'src/ui/**'), false);
  assert.equal(globsMayOverlap('src/**', 'src/auth/**'), true);
  assert.equal(globsMayOverlap('package.json', 'package.json'), true);
  assert.equal(globsMayOverlap('src/auth/**', 'docs/auth-note.md'), false);
});

test('E2E: register → claim → overlap intro → knock → context → agree → heartbeat → watch → release', async () => {
  const dir = await mkdtemp(path.join(tmpdir(), 'zcorp-e2e-'));
  await cli(dir, 'register.mjs', ['--name', 'agent-2', '--department', 'eng-core', '--type', 'rental']);
  await cli(dir, 'register.mjs', ['--name', 'agent-3', '--department', 'eng-ui', '--type', 'rental']);

  await cli(dir, 'claim.mjs', ['--task-id', 'task-1', '--owner', 'agent-2', '--department', 'eng-core', '--objective', 'JWT refresh', '--paths', 'src/auth/**', '--branch', 'feat/jwt']);
  const claim2 = JSON.parse((await cli(dir, 'claim.mjs', ['--task-id', 'task-2', '--owner', 'agent-3', '--department', 'eng-ui', '--objective', 'SSO sessions', '--paths', 'src/auth/session.ts'])).stdout);
  assert.equal(claim2.overlaps.length, 1, 'task-2 must detect overlap with task-1');
  assert.equal(claim2.overlaps[0].taskId, 'task-1');

  const inbox = JSON.parse((await cli(dir, 'inbox.mjs', ['--agent', 'agent-2'])).stdout);
  assert.ok(inbox.messages.some((m) => m.type === 'intro' && m.from === 'agent-3'), 'owner of task-1 gets an intro');

  await cli(dir, 'knock.mjs', ['--from', 'agent-3', '--to', 'agent-2', '--task-id', 'task-2', '--paths', 'src/auth/session.ts', '--intent', 'modify session store', '--why', 'SSO']);
  await cli(dir, 'context.mjs', ['--from', 'agent-2', '--to', 'agent-3', '--task-id', 'task-1', '--doing', 'refactor jwt issuance', '--avoid', 'src/auth/jwt/**', '--safe', 'src/auth/session.ts', '--eta', '25m']);
  await cli(dir, 'agree.mjs', ['--task-a', 'task-1', '--task-b', 'task-2', '--partition-a', 'src/auth/jwt/**', '--partition-b', 'src/auth/session.ts', '--mode', 'parallel', '--agreed-by', 'agent-2,agent-3']);

  await cli(dir, 'heartbeat.mjs', ['--task-id', 'task-1', '--progress', '40']);
  const watch1 = JSON.parse((await cli(dir, 'watch.mjs', [])).stdout);
  assert.equal(watch1.unresolvedEscalations, 0, 'fresh heartbeats + answered knock => no escalations');

  const board = JSON.parse((await cli(dir, 'board.mjs', [])).stdout);
  const t1 = board.claims.find((c) => c.taskId === 'task-1');
  assert.deepEqual(t1.claimedPaths, ['src/auth/jwt/**'], 'agreement partitions task-1 paths');
  assert.equal(t1.progress, 40);
  assert.ok(board.agreements.length === 1);

  const rel = JSON.parse((await cli(dir, 'release.mjs', ['--task-id', 'task-2', '--outcome', 'done', '--files-touched', 'src/auth/session.ts', '--lessons', 'session schema is shared'])).stdout);
  assert.equal(rel.alumni.agentId, 'agent-3', 'rental worker is offboarded into alumni');
  assert.ok((await fs.readFile(rel.reportPath, 'utf8')).includes('SSO sessions'), 'client report contains objective');

  const board2 = JSON.parse((await cli(dir, 'board.mjs', [])).stdout);
  assert.equal(board2.claims.find((c) => c.taskId === 'task-2').status, 'closed');
});

test('watcher escalates an unanswered knock past its window (once)', async () => {
  const dir = await mkdtemp(path.join(tmpdir(), 'zcorp-knock-'));
  await cli(dir, 'register.mjs', ['--name', 'agent-2', '--department', 'eng-core', '--type', 'permanent']);
  await cli(dir, 'register.mjs', ['--name', 'agent-3', '--department', 'eng-ui', '--type', 'rental']);
  await cli(dir, 'claim.mjs', ['--task-id', 'task-1', '--owner', 'agent-2', '--department', 'eng-core', '--objective', 'x', '--paths', 'src/a/**']);
  const old = new Date(Date.now() - 10 * 60 * 1000).toISOString();
  await appendEvent(dir, 'board.jsonl', { type: 'knock', from: 'agent-3', to: 'agent-2', taskId: 'task-2', paths: ['src/a/**'], intent: 'i', why: 'w', respondBy: old, at: old });

  const w1 = JSON.parse((await cli(dir, 'watch.mjs', [])).stdout);
  assert.ok(w1.actions.some((a) => a.startsWith('knock-deadline')), 'watcher escalates the expired knock');
  const w2 = JSON.parse((await cli(dir, 'watch.mjs', [])).stdout);
  assert.equal(w2.unresolvedEscalations, 1, 're-running does not duplicate the escalation');

  const board = JSON.parse((await cli(dir, 'board.mjs', [])).stdout);
  const esc = board.escalations.at(-1);
  assert.equal(esc.reason, 'knock-unanswered');
  assert.equal(esc.to, 'lead:eng-core', 'escalation goes to the runner department lead');
});

test('watcher flags stale heartbeats as dead agents', async () => {
  const dir = await mkdtemp(path.join(tmpdir(), 'zcorp-stale-'));
  await cli(dir, 'register.mjs', ['--name', 'agent-4', '--department', 'ops', '--type', 'rental']);
  const old = new Date(Date.now() - 10 * 60 * 1000).toISOString();
  await appendEvent(dir, 'board.jsonl', { type: 'claim', taskId: 'task-9', owner: 'agent-4', department: 'ops', objective: 'x', claimedPaths: ['ops/**'], status: 'running', at: old });
  const w = JSON.parse((await cli(dir, 'watch.mjs', [])).stdout);
  assert.ok(w.actions.some((a) => a.startsWith('stale:')), 'stale claim is escalated');
  const board = JSON.parse((await cli(dir, 'board.mjs', [])).stdout);
  assert.equal(board.escalations.at(-1).to, 'lead:ops');
});

test('settings round-trip with backup', async () => {
  const dir = await mkdtemp(path.join(tmpdir(), 'zcorp-settings-'));
  const s = await loadSettings(dir);
  assert.equal(s.timing.heartbeatSec, 60, 'fast profile is the default');
  s.timing.knockWindowSec = 77;
  await saveSettings(dir, s);
  const s2 = await loadSettings(dir);
  assert.equal(s2.timing.knockWindowSec, 77);
  await fs.access(path.join(dir, '.nc-tools', 'org', 'org-settings.json.bak'));
});

test('ZcorpStateResult shape from a real org fixture (settings + array claims + available)', async () => {
  const dir = await mkdtemp(path.join(tmpdir(), 'zcorp-ipc-shape-'));
  const settings = await loadSettings(dir);
  settings.general.defaultModel = 'fixture-model';
  settings.timing.knockWindowSec = 91;
  await saveSettings(dir, settings);
  const at = new Date().toISOString();
  await appendEvent(dir, 'board.jsonl', { type: 'claim', taskId: 'task-ipc-1', owner: 'agent-a', department: 'eng-core', status: 'running', claimedPaths: ['src/a/**'], progress: 0, at });
  await appendEvent(dir, 'board.jsonl', { type: 'progress', taskId: 'task-ipc-1', progress: 35, at });
  await appendEvent(dir, 'board.jsonl', { type: 'agreement', taskId: 'task-ipc-1', mode: 'parallel', at });
  await appendEvent(dir, 'board.jsonl', { type: 'knock', from: 'agent-b', to: 'agent-a', taskId: 'task-ipc-1', at });

  const result = await readZcorpStateResultFromRealOrg(dir);
  assert.equal(result.available, true);
  assert.equal(result.workspacePath, dir);
  assert.equal(typeof result.settings, 'object');
  assert.equal(result.settings.general.defaultModel, 'fixture-model');
  assert.equal(result.settings.timing.knockWindowSec, 91);
  assert.equal(result.settings.timing.heartbeatSec, 60, 'unset fields come from DEFAULT_SETTINGS');
  assert.ok(Array.isArray(result.board.claims), 'board.claims must be an array, never a keyed object');
  assert.equal(result.board.claims.length, 1);
  assert.equal(result.board.claims[0].taskId, 'task-ipc-1');
  assert.equal(result.board.claims[0].progress, 35);
  for (const key of ['agreements', 'escalations', 'knocks']) {
    assert.ok(Array.isArray(result.board[key]), `board.${key} must be an array`);
  }
  assert.equal(result.board.agreements.length, 1);
  assert.equal(result.board.knocks.length, 1);

  // Honest failure: a workspace without .nc-tools/org must not invent settings.
  const missingRoot = await mkdtemp(path.join(tmpdir(), 'zcorp-ipc-missing-'));
  const missing = await readZcorpStateResultFromRealOrg(missingRoot);
  assert.equal(missing.available, false);
  assert.equal(typeof missing.error, 'string');
  assert.equal(missing.settings, undefined);
  assert.equal(missing.board, undefined);
});

test('board projection merges claim patches and closes', async () => {
  const dir = await mkdtemp(path.join(tmpdir(), 'zcorp-proj-'));
  await appendEvent(dir, 'board.jsonl', { type: 'claim', taskId: 't1', owner: 'a', claimedPaths: ['x/**'], status: 'running' });
  await appendEvent(dir, 'board.jsonl', { type: 'claim', taskId: 't1', claimedPaths: ['x/y.ts'] });
  await appendEvent(dir, 'board.jsonl', { type: 'progress', taskId: 't1', progress: 55 });
  await appendEvent(dir, 'board.jsonl', { type: 'close', taskId: 't1', outcome: 'done' });
  const board = await projectBoard(dir);
  const c = board.claims.get('t1');
  assert.deepEqual(c.claimedPaths, ['x/y.ts']);
  assert.equal(c.progress, 55);
  assert.equal(c.status, 'closed');
  assert.equal(c.outcome, 'done');
});
