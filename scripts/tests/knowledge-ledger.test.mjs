import { test } from 'node:test';
import assert from 'node:assert/strict';
import { promises as fs } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { KnowledgeLedger, sha256Hex } from '../knowledge-ledger.mjs';

async function tmpWorkspace() {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'ledger-test-'));
  return root;
}

const FIXED_NOW = () => '2026-11-16T00:00:00.000Z';

async function newLedger(root) {
  return new KnowledgeLedger({ root, now: FIXED_NOW });
}

test('remember then recall returns fresh with matching hash', async () => {
  const root = await tmpWorkspace();
  const ledger = await newLedger(root);
  const file = path.join(root, 'a.txt');
  await fs.writeFile(file, 'hello world');
  await ledger.remember({ path: file, summary: 'greeting constant', symbols: ['hello'] });
  const r = await ledger.recall(file);
  assert.equal(r.status, 'fresh');
  assert.equal(r.hash, sha256Hex(Buffer.from('hello world')));
  assert.equal(r.entry.summary, 'greeting constant');
  assert.equal(r.entry.path, 'a.txt');
  assert.equal(r.entry.analyzedAt, '2026-11-16T00:00:00.000Z');
});

test('modifying the file makes recall stale, re-remember makes it fresh again', async () => {
  const root = await tmpWorkspace();
  const ledger = await newLedger(root);
  const file = path.join(root, 'b.txt');
  await fs.writeFile(file, 'v1');
  await ledger.remember({ path: file, summary: 'version one' });
  await fs.writeFile(file, 'v2');
  const stale = await ledger.recall(file);
  assert.equal(stale.status, 'stale');
  assert.equal(stale.entry.summary, 'version one');
  assert.notEqual(stale.hash, stale.oldHash);
  await ledger.remember({ path: file, summary: 'version two' });
  const fresh = await ledger.recall(file);
  assert.equal(fresh.status, 'fresh');
  assert.equal(fresh.entry.summary, 'version two');
});

test('unknown and missing statuses', async () => {
  const root = await tmpWorkspace();
  const ledger = await newLedger(root);
  await fs.writeFile(path.join(root, 'known.txt'), 'x');
  await fs.writeFile(path.join(root, 'never.txt'), 'y');
  await ledger.remember({ path: 'known.txt', summary: 'known file' });
  assert.equal((await ledger.recall('never.txt')).status, 'unknown');
  assert.equal((await ledger.recall('gone.txt')).status, 'missing');
  // remembered file deleted afterwards
  await fs.rm(path.join(root, 'known.txt'));
  assert.equal((await ledger.recall('known.txt')).status, 'missing');
});

test('invalidate removes entry; verify reports consistent ledger', async () => {
  const root = await tmpWorkspace();
  const ledger = await newLedger(root);
  await fs.writeFile(path.join(root, 'c.txt'), 'data');
  await ledger.remember({ path: 'c.txt', summary: 'c file', dependsOn: ['d.txt'] });
  const before = await ledger.verify();
  assert.equal(before.consistent, true);
  const inv = await ledger.invalidate('c.txt', { reason: 'superseded' });
  assert.equal(inv.deleted, true);
  assert.equal((await ledger.recall('c.txt')).status, 'unknown');
  const after = await ledger.verify();
  assert.equal(after.consistent, true);
  assert.equal(after.ops.invalidate, 1);
});

test('invalidate on unknown path is a no-op', async () => {
  const root = await tmpWorkspace();
  const ledger = await newLedger(root);
  const inv = await ledger.invalidate('nope.txt');
  assert.equal(inv.deleted, false);
});

test('query ranks by symbol > path > summary matches', async () => {
  const root = await tmpWorkspace();
  const ledger = await newLedger(root);
  await fs.writeFile(path.join(root, 'auth.js'), 'login()');
  await fs.writeFile(path.join(root, 'other.js'), 'zzz');
  await ledger.remember({ path: 'auth.js', summary: 'handles user login flow', symbols: ['login'] });
  await ledger.remember({ path: 'other.js', summary: 'unrelated helpers' });
  const { results } = await ledger.query('login');
  assert.equal(results.length, 1);
  assert.equal(results[0].entry.path, 'auth.js');
  assert.ok(results[0].score >= 3);
  const none = await ledger.query('quantum-physics');
  assert.equal(none.results.length, 0);
});

test('validation: summary required, symbols/dependsOn must be string arrays', async () => {
  const root = await tmpWorkspace();
  const ledger = await newLedger(root);
  await fs.writeFile(path.join(root, 'd.txt'), 'x');
  await assert.rejects(() => ledger.remember({ path: 'd.txt', summary: '   ' }), TypeError);
  await assert.rejects(() => ledger.remember({ path: 'd.txt', summary: 'ok', symbols: [1] }), TypeError);
  await assert.rejects(() => ledger.remember({ path: 'd.txt', summary: 'ok', dependsOn: [{}] }), TypeError);
  await assert.rejects(() => ledger.remember({ path: 'missing.txt', summary: 'ok' }), /not a readable file/);
});

test('dependsOn and paths outside root are normalized to keys', async () => {
  const root = await tmpWorkspace();
  const ledger = await newLedger(root);
  await fs.writeFile(path.join(root, 'e.txt'), 'x');
  const dep = path.join(os.tmpdir(), 'outside-dep.txt');
  await fs.writeFile(dep, 'y');
  const { entry } = await ledger.remember({ path: path.join(root, 'e.txt'), summary: 'e', dependsOn: [dep] });
  assert.equal(entry.path, 'e.txt');
  assert.equal(entry.dependsOn.length, 1);
  assert.ok(path.isAbsolute(entry.dependsOn[0].replace(/\//g, path.sep)) || !entry.dependsOn[0].startsWith('..'));
  const r = await ledger.recall(path.join(root, 'e.txt'));
  assert.equal(r.status, 'fresh');
});

test('recallMany batches statuses', async () => {
  const root = await tmpWorkspace();
  const ledger = await newLedger(root);
  await fs.writeFile(path.join(root, 'f.txt'), '1');
  await fs.writeFile(path.join(root, 'g.txt'), '2');
  await ledger.remember({ path: 'f.txt', summary: 'f' });
  const res = await ledger.recallMany(['f.txt', 'g.txt', 'h.txt']);
  assert.equal(res['f.txt'].status, 'fresh');
  assert.equal(res['g.txt'].status, 'unknown');
  assert.equal(res['h.txt'].status, 'missing');
});
