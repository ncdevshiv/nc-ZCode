#!/usr/bin/env node
// List alumni (offboarded workers and what they left behind).
// Usage: node scripts/corp/alumni.mjs
import { readEvents, ensureOrg } from './lib/org.mjs';

await ensureOrg();
const rows = await readEvents(process.cwd(), 'alumni.jsonl');
console.log(JSON.stringify({ ok: true, count: rows.length, alumni: rows }, null, 2));
