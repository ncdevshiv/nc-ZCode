// CORP-KNOWLEDGE UPDATER v2 — real model embeddings.
//
// The config (C:/Users/shiv/.zcode/v2/embeddings.json) already selects
// mode=local, modelId=embeddinggemma-2, and the GGUF + tokenizer are already
// downloaded under ~/.zcode/models/embeddings. The earlier
// EMBEDDING_RUNTIME_MISSING happened only because node-llama-cpp was resolved
// from a directory without node_modules. This script loads the model via the
// app repo's own node_modules and re-embeds all knowledge records with real
// 768d embeddings, then upserts them into the corp-knowledge collection.
//
// Run from G:/zcode/ZCode-main so node_modules resolves:
//   cd ZCode-main && node --input-type=module -e "import('./​../scripts/corp/knowledge-sync.mjs')"
// or: node_modules/.bin/tsx.exe ../scripts/corp/knowledge-sync.mjs
import path from 'node:path';
import { existsSync } from 'node:fs';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { buildRecords } from './knowledge.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const workspaceRoot = path.resolve(here, '..', '..');
const repoRoot = process.argv.includes('--repo')
  ? path.resolve(process.argv[process.argv.indexOf('--repo') + 1])
  : path.resolve(workspaceRoot, 'ZCode-main');

const { ZvecStore } = await import(pathToFileURL(path.join(repoRoot, 'packages/zvec/src/node/store.ts')).href);
const llamaModule = await import(pathToFileURL(path.join(repoRoot, 'node_modules/node-llama-cpp/dist/index.js')).href);

const dataRoot = process.env.ZVEC_DATA_ROOT || path.join(process.env.USERPROFILE || process.env.HOME, '.zcode', 'zvec');
const modelPath = process.env.ZCORP_EMBEDDING_MODEL || path.join(process.env.USERPROFILE || process.env.HOME, '.zcode', 'models', 'embeddings', 'embeddinggemma-2-Q8_0.gguf');

if (!existsSync(modelPath)) {
  console.error(JSON.stringify({ ok: false, error: `embedding model not found: ${modelPath}` }));
  process.exit(1);
}

const records = await buildRecords(workspaceRoot);
const store = new ZvecStore({ dataRoot });
const collection = 'corp-knowledge';

try {
  await store.createCollection({
    name: collection,
    dimension: 768,
    metric: 'cosine',
    indexType: 'flat',
    scalarFields: [
      { name: 'kind', type: 'string', indexed: true },
      { name: 'department', type: 'string', indexed: true },
      { name: 'task_id', type: 'string', indexed: true },
      { name: 'at', type: 'string' },
    ],
  });
  console.log(JSON.stringify({ ok: true, created: collection }));
} catch (error) {
  const message = String(error?.message ?? error);
  if (/exists|duplicate|already/i.test(message)) {
    console.log(JSON.stringify({ ok: true, existed: collection }));
  } else {
    throw error;
  }
}

console.log('loading embedding model...');
const llama = await llamaModule.getLlama();
const model = await llama.loadModel({ modelPath });
const context = await model.createEmbeddingContext();
console.log('model ready; embedding', records.length, 'records...');

const documents = [];
for (const record of records) {
  const embedding = await context.getEmbeddingFor(record.text);
  documents.push({ id: record.id, vector: [...embedding.vector], fields: record.fields });
  console.log('  embedded', record.id);
}

const result = await store.upsert(collection, documents);
console.log(JSON.stringify({ ok: true, upserted: result.affected }));

// Retrieval check with a natural query.
const probeText = 'who worked on the org server IPC fix and what should I avoid';
const probe = await context.getEmbeddingFor(probeText);
const hits = await store.search(collection, { vector: [...probe.vector], topk: 3 });
console.log(JSON.stringify({ ok: true, query: probeText, topHits: hits.hits.map((h) => ({ id: h.id, score: Number(h.score.toFixed(3)) })) }));
process.exit(0);
