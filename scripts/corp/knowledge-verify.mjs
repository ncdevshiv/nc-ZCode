// Semantic retrieval quality check for corp-knowledge (real model embeddings).
import { pathToFileURL } from 'node:url';
const { ZvecStore } = await import(pathToFileURL('G:/zcode/ZCode-main/packages/zvec/src/node/store.ts').href);
const llamaModule = await import(pathToFileURL('G:/zcode/ZCode-main/node_modules/node-llama-cpp/dist/index.js').href);

const llama = await llamaModule.getLlama();
const model = await llama.loadModel({ modelPath: 'C:/Users/shiv/.zcode/models/embeddings/embeddinggemma-2-Q8_0.gguf' });
const ctx = await model.createEmbeddingContext();
const store = new ZvecStore({ dataRoot: process.env.USERPROFILE + '/.zcode/zvec' });
const queries = [
  'lessons from building the ZCorp phases and settings tab',
  'why did the settings tab show org server not reachable',
  'what did the launchers get wired to start automatically',
];
for (const q of queries) {
  const e = await ctx.getEmbeddingFor(q);
  const hits = await store.search('corp-knowledge', { vector: [...e.vector], topk: 2 });
  console.log('Q:', q);
  for (const h of hits.hits) console.log('  ', h.id, Number(h.score).toFixed(3));
}
process.exit(0);
