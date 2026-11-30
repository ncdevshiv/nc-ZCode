// OS-level liveness wired through claims + watcher.
import test from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';

const run = promisify(execFile);
const SCRIPTS = path.resolve(import.meta.dirname, '..');
const cli = (dir, script, args) => run('node', [path.join(SCRIPTS, script), ...args], { cwd: dir, env: { ...process.env, ZCORP_TEST_ROOT: dir } });

test('watcher escalates agent-dead when a claimed pid dies, not while alive', async () => {
  const dir = await mkdtemp(path.join(tmpdir(), 'zcorp-live-'));
  await cli(dir, 'register.mjs', ['--name', 'agent-5', '--department', 'eng-core', '--type', 'rental']);
  const worker = spawn('node', ['-e', 'setInterval(()=>{},1000)']);
  await once(worker, 'spawn');
  await cli(dir, 'claim.mjs', ['--task-id', 'task-L', '--owner', 'agent-5', '--department', 'eng-core', '--objective', 'x', '--paths', 'src/x/**', '--pid', String(worker.pid)]);

  await cli(dir, 'watch.mjs', []);
  let board = JSON.parse((await cli(dir, 'board.mjs', [])).stdout);
  assert.equal(board.escalations.filter((e) => e.reason === 'agent-dead').length, 0, 'alive pid -> no escalation');

  worker.kill();
  await once(worker, 'exit');
  await new Promise((r) => setTimeout(r, 150));
  await cli(dir, 'watch.mjs', []);
  board = JSON.parse((await cli(dir, 'board.mjs', [])).stdout);
  const dead = board.escalations.filter((e) => e.reason === 'agent-dead');
  assert.equal(dead.length, 1, 'dead pid -> agent-dead escalation');
  assert.equal(dead[0].to, 'lead:eng-core');
});
