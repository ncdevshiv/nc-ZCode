// Kaizen friction analyzer tests.
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { promises as fs } from 'node:fs';
import { analyze } from '../lib/kaizen.mjs';
import { appendEvent, ensureOrg } from '../lib/org.mjs';

async function plant(root) {
  await ensureOrg(root);
  const jdir = path.join(root, '.nc-tools');
  await fs.mkdir(jdir, { recursive: true });
  const journal = [
    { kind: 'tool.result', tool: 'flaky_tool', ok: false },
    { kind: 'tool.result', tool: 'flaky_tool', ok: false },
    { kind: 'tool.result', tool: 'flaky_tool', ok: false },
    { kind: 'tool.result', tool: 'good_tool', ok: true },
  ].map((e) => JSON.stringify(e)).join('\n') + '\n';
  await fs.writeFile(path.join(jdir, 'journal.jsonl'), journal);
  for (let i = 0; i < 3; i++) await appendEvent(root, 'board.jsonl', { type: 'escalation', from: 'watch', about: 'task-1', reason: 'deadlock', to: 'lead:eng-core', resolvedBy: null });
  await appendEvent(root, 'requests.jsonl', { type: 'request', id: 'req-dark-1', text: 'add dark mode to the settings page' });
  await appendEvent(root, 'requests.jsonl', { type: 'request', id: 'req-dark-2', text: 'Add Dark Mode to the Settings Page!' });
  await appendEvent(root, 'requests.jsonl', { type: 'request', id: 'req-mem-1', text: 'please remember my timezone is JST' });
  await appendEvent(root, 'alumni.jsonl', { agentId: 'old-1', department: 'qa', at: '2020-01-01T00:00:00.000Z' });
}

test('kaizen files proposals for every signal class and auto-applies safe ones', async () => {
  const root = await mkdtemp(path.join(tmpdir(), 'zcorp-kaizen-'));
  await plant(root);
  const { proposals } = await analyze(root);
  const areas = Object.fromEntries(proposals.map((p) => [p.area, p]));
  assert.ok(areas.tooling, 'repeated tool failures detected');
  assert.match(areas.tooling.finding, /flaky_tool/);
  assert.ok(areas.process, 'repeated escalations detected');
  assert.ok(areas.intake, 'repeated requests detected');
  assert.ok(areas.memory, 'memory request detected');
  assert.equal(areas.memory.status, 'auto-applied');
  assert.ok(areas.pruning, 'old alumni pruned');
  assert.equal(areas.pruning.status, 'auto-applied');
  for (const p of proposals) if (['tooling', 'process', 'intake'].includes(p.area)) assert.equal(p.status, 'queued');

  // Pruning tombstones append-only, archive keeps the original.
  const alumni = (await fs.readFile(path.join(root, '.nc-tools', 'org', 'alumni.jsonl'), 'utf8')).trim().split('\n').map((l) => JSON.parse(l));
  assert.ok(alumni.some((a) => a.agentId === 'old-1' && a.tombstoned), 'tombstone appended');
  const archive = await fs.readFile(path.join(root, '.nc-tools', 'org', 'alumni-archive.jsonl'), 'utf8');
  assert.match(archive, /old-1/);

  // Idempotent: second pass files nothing new.
  const second = await analyze(root);
  assert.equal(second.proposals.length, 0);
});
