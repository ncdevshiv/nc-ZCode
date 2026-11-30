#!/usr/bin/env node
// Kaizen pass: analyze harness signals and file improvement proposals.
// Usage: node scripts/corp/kaizen.mjs
import { analyze } from './lib/kaizen.mjs';
const result = await analyze(process.cwd());
console.log(JSON.stringify({ ok: true, ...result }, null, 2));
