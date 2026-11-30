#!/usr/bin/env node
// Show the projected org board. --live filters to unclosed claims.
// Usage: node scripts/corp/board.mjs [--live]
import { parseArgs } from './lib/args.mjs';
import { ensureOrg, liveClaims, projectBoard } from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));
await ensureOrg();
const board = await projectBoard();
const claims = [...board.claims.values()];
const shown = flags.live ? liveClaims(board) : claims;
console.log(JSON.stringify({
  claims: shown,
  agreements: board.agreements,
  escalations: board.escalations,
  knocks: board.knocks,
  lastWatch: board.watches.at(-1) ?? null,
}, null, 2));
