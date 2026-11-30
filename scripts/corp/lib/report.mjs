// Build the client-facing report for a task from board events.
import { readEvents, readEvents as readB } from './org.mjs';

export async function buildReport(root, taskId) {
  const events = await readB(root, 'board.jsonl');
  const mine = events.filter((e) => e.taskId === taskId || e.taskIdA === taskId || e.taskIdB === taskId || e.about === taskId);
  const claim = [...mine].reverse().find((e) => e.type === 'claim' && e.objective) ?? {};
  const close = [...mine].reverse().find((e) => e.type === 'close') ?? null;
  const agreements = mine.filter((e) => e.type === 'agreement');
  const escalations = mine.filter((e) => e.type === 'escalation');
  const lastProgress = [...mine].reverse().find((e) => e.type === 'progress');
  const lines = [];
  lines.push(`# Task report — ${taskId}`);
  lines.push('');
  lines.push(`- **Objective**: ${claim.objective ?? '(unspecified)'}`);
  lines.push(`- **Owner**: ${claim.owner ?? '?'} (${claim.department ?? '?'}), priority ${claim.priority ?? 'med'}`);
  lines.push(`- **Claimed paths**: ${(claim.claimedPaths ?? []).join(', ') || '(none)'}`);
  if (claim.branch) lines.push(`- **Branch**: ${claim.branch}`);
  lines.push(`- **Outcome**: ${close?.outcome ?? 'in progress'}${lastProgress ? ` (progress ${lastProgress.progress}%)` : ''}`);
  lines.push('');
  if (agreements.length) {
    lines.push('## Coordination agreements');
    for (const a of agreements) lines.push(`- ${a.taskIdA} ↔ ${a.taskIdB} (${a.mode}): ${Object.entries(a.partition).map(([t, g]) => `${t}=[${g.join(', ')}]`).join(' | ')}`);
    lines.push('');
  }
  if (escalations.length) {
    lines.push('## Escalations');
    for (const e of escalations) lines.push(`- ${e.at} ${e.reason} → ${e.to}${e.note ? ` — ${e.note}` : ''}`);
    lines.push('');
  }
  if (close?.filesTouched?.length) {
    lines.push('## Files touched');
    for (const f of close.filesTouched) lines.push(`- ${f}`);
    lines.push('');
  }
  if (close?.lessons) { lines.push('## Lessons'); lines.push(close.lessons); lines.push(''); }
  if (close?.warnings?.length) { lines.push('## Warnings'); for (const w of close.warnings) lines.push(`- ${w}`); lines.push(''); }
  if (close?.followUps?.length) { lines.push('## Follow-ups'); for (const f of close.followUps) lines.push(`- ${f}`); lines.push(''); }
  lines.push(`_Generated ${new Date().toISOString()} from ${mine.length} board events._`);
  return lines.join('\n');
}
