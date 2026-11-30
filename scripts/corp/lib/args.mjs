// Shared tiny arg parser (ledger.mjs style).
export function parseArgs(argv) {
  const cmd = argv[0];
  const positional = [];
  const flags = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a.startsWith('--')) {
      const key = a.slice(2);
      const next = argv[i + 1];
      if (next === undefined || next.startsWith('--')) { flags[key] = true; continue; }
      flags[key] = next;
      i++;
    } else positional.push(a);
  }
  return { cmd, positional, flags };
}

export const splitList = (v) => String(v ?? '').split(',').map((s) => s.trim()).filter(Boolean);
