#!/usr/bin/env node
// Build the corp-knowledge upsert batch: records + EXPLICIT vectors.
//
// Why explicit vectors: the Zvec tool embeds `text` with the configured
// embedding model, but this ZCode bundle ships without the local embedding
// runtime (node-llama-cpp), so text upserts fail with EMBEDDING_RUNTIME_MISSING.
// Zvec accepts caller-provided `vector` to bypass embeddings entirely. We use
// deterministic feature hashing (bag of hashed word bigrams + unigrams,
// L2-normalized, 768 dims) so identical knowledge always yields the same
// vector, and similar knowledge yields nearby vectors — good enough for
// "who worked on X / what should I avoid" retrieval without any model.
//
// Usage:
//   node scripts/corp/knowledge.mjs                 # print batch (records+vectors)
//   node scripts/corp/knowledge.mjs --upsert        # also create-if-missing + upsert via zvec CLI? (no) — see --write
//   node scripts/corp/knowledge.mjs --write         # write batch JSON to .nc-tools/org/corp-knowledge-batch.json
import { createHash } from 'node:crypto';
import { readEvents, ensureOrg } from './lib/org.mjs';

const DIM = 768;

// Deterministic 768-dim feature-hashed embedding.
export function hashEmbed(text) {
  const vec = new Float64Array(DIM);
  const words = String(text ?? '')
    .toLowerCase()
    .replace(/[^a-z0-9\s]/g, ' ')
    .split(/\s+/)
    .filter((w) => w.length > 1);
  const add = (feature, weight) => {
    const h = createHash('sha1').update(feature).digest();
    const idx = ((h[0] << 8) | h[1]) % DIM;
    const sign = h[2] & 1 ? 1 : -1;
    vec[idx] += sign * weight;
  };
  for (let i = 0; i < words.length; i++) {
    add(words[i], 1.0);
    if (i + 1 < words.length) add(`${words[i]}_${words[i + 1]}`, 0.6);
  }
  let norm = 0;
  for (const v of vec) norm += v * v;
  norm = Math.sqrt(norm) || 1;
  return Array.from(vec, (v) => v / norm);
}

export async function buildRecords(root = process.cwd()) {
  await ensureOrg(root);
  const alumni = (await readEvents(root, 'alumni.jsonl')).filter((a) => !a.tombstoned);
  const board = await readEvents(root, 'board.jsonl');
  const improvements = await readEvents(root, 'improvements.jsonl');
  const claims = new Map(board.filter((e) => e.type === 'claim' && e.objective).map((e) => [e.taskId, e]));
  const records = [];

  for (const a of alumni) {
    const text = `Agent ${a.agentId} (${a.department ?? 'unknown dept'}) finished task ${a.taskId ?? 'n/a'}. Files touched: ${(a.filesTouched ?? []).join(', ') || 'none'}. Lessons: ${a.lessons ?? 'none recorded'}.`;
    records.push({
      id: `alumni:${a.agentId}:${a.taskId ?? 'general'}`,
      text,
      vector: hashEmbed(text),
      fields: { kind: 'alumni', department: a.department ?? '', task_id: a.taskId ?? '', at: a.at ?? '' },
    });
  }
  for (const c of board.filter((e) => e.type === 'close')) {
    const claim = claims.get(c.taskId);
    const text = `Task ${c.taskId} (${claim?.objective ?? 'unknown objective'}) closed as ${c.outcome}. Lessons: ${c.lessons ?? 'none'}. Warnings: ${(c.warnings ?? []).join('; ') || 'none'}. Follow-ups: ${(c.followUps ?? []).join('; ') || 'none'}.`;
    records.push({
      id: `close:${c.taskId}`,
      text,
      vector: hashEmbed(text),
      fields: { kind: 'close', department: claim?.department ?? '', task_id: c.taskId, at: c.at ?? '' },
    });
  }
  for (const p of improvements.filter((e) => e.type === 'proposal')) {
    const text = `Improvement proposal (${p.area}, ${p.status}): ${p.finding}. Action: ${p.action}.`;
    records.push({
      id: `imp:${p.id}`,
      text,
      vector: hashEmbed(text),
      fields: { kind: 'improvement', department: p.area ?? '', task_id: '', at: p.at ?? '' },
    });
  }
  return records;
}

// CLI entry
if (process.argv[1] && process.argv[1].endsWith('knowledge.mjs')) {
  const write = process.argv.includes('--write');
  const records = await buildRecords(process.cwd());
  if (write) {
    const { writeFile } = await import('node:fs/promises');
    const out = new URL('../../.nc-tools/org/corp-knowledge-batch.json', import.meta.url);
    await writeFile(out, JSON.stringify({ collection: 'corp-knowledge', dimension: DIM, records }, null, 2));
    console.log(JSON.stringify({ ok: true, written: out.pathname, count: records.length }));
  } else {
    console.log(JSON.stringify({ ok: true, count: records.length, collection: 'corp-knowledge', dimension: DIM, records }, null, 2));
  }
}
