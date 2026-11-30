#!/usr/bin/env node
// Drop the corp-knowledge collection (used when its schema changes).
import { pathToFileURL } from 'node:url';
const storeModule = await import(pathToFileURL('G:/zcode/ZCode-main/packages/zvec/src/node/store.ts').href);
const { ZvecStore } = storeModule;

const store = new ZvecStore({ dataRoot: process.env.USERPROFILE + '/.zcode/zvec' });
try {
  const r = await store.dropCollection('corp-knowledge');
  console.log('dropped:', JSON.stringify(r));
} catch (e) {
  console.log('drop error:', e.message);
  process.exit(1);
}
