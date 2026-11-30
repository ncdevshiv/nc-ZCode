#!/usr/bin/env node
// Read an agent's unread messages (marks them read).
// Usage: node scripts/corp/inbox.mjs --agent <agentId>
import { parseArgs } from './lib/args.mjs';
import { ensureOrg, readInbox } from './lib/org.mjs';

const { flags } = parseArgs(process.argv.slice(2));
await ensureOrg();
if (!flags.agent) {
  console.error(JSON.stringify({ ok: false, error: 'required: --agent' }));
  process.exit(1);
}
const msgs = await readInbox(process.cwd(), flags.agent);
console.log(JSON.stringify({ ok: true, agent: flags.agent, unread: msgs.length, messages: msgs }, null, 2));
