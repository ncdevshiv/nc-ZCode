// People-Ops forecast tests.
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { computePlan } from '../lib/forecast.mjs';
import { appendEvent, ensureOrg } from '../lib/org.mjs';

const DAY = 86400_000;

test('forecast recommends hires only when demand exceeds capacity by >0.5 worker', async () => {
  const root = await mkdtemp(path.join(tmpdir(), 'zcorp-fc-'));
  await ensureOrg(root);
  const recent = new Date(Date.now() - DAY).toISOString();
  for (let i = 0; i < 28; i++) await appendEvent(root, 'board.jsonl', { type: 'claim', taskId: `t${i}`, owner: 'a', department: 'eng-core', objective: 'x', claimedPaths: ['src/**'], status: 'running', at: recent });
  await appendEvent(root, 'board.jsonl', { type: 'claim', taskId: 'u1', owner: 'b', department: 'eng-ui', objective: 'y', claimedPaths: ['ui/**'], status: 'running', at: recent });
  await appendEvent(root, 'employees.jsonl', { agentId: 'w1', department: 'eng-core', employmentType: 'rental', status: 'active', at: recent });

  const { plan } = await computePlan(root, { windowDays: 7 });
  const core = plan.find((p) => p.department === 'eng-core');
  const ui = plan.find((p) => p.department === 'eng-ui');
  assert.equal(core.claims7d, 28);
  assert.equal(core.activeWorkers, 1);
  assert.equal(core.hireCount, 1, '4 tasks/day x 0.5d = 2 demand vs 1 worker -> hire 1');
  assert.equal(ui.hireCount, 0, 'single weekly claim is sub-half-worker noise');
});
