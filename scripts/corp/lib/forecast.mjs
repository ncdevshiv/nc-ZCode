// People-Ops forecasting (Phase 3): predictive + demand-triggered staffing plan.
// Pure computation over the org board; hiring itself stays with People-Ops/leads.
import { readEmployees, readEvents } from './org.mjs';

export function computePlan(root, { windowDays = 7, now = Date.now() } = {}) {
  return readEvents(root, 'board.jsonl').then((events) =>
    readEmployees(root).then((employees) => {
      const since = now - windowDays * 86400_000;
      const byDept = new Map();
      const touch = (dept) => { if (!byDept.has(dept)) byDept.set(dept, { claims7d: 0, live: 0, closed7d: 0, avgHandleMs: null }); return byDept.get(dept); };
      const openAt = new Map();
      for (const e of events) {
        // Initial claims carry department+status; partition patches don't, so no double-count.
        if (e.type === 'claim' && e.department && e.at && Date.parse(e.at) >= since) {
          const d = touch(e.department); d.claims7d++;
        }
        if (e.type === 'claim' && e.department && e.at && Date.parse(e.at) >= since) {
          openAt.set(e.taskId, Date.parse(e.at));
        }
        if (e.type === 'close') {
          const opened = openAt.get(e.taskId);
          const claim = events.findLast?.((x) => x.type === 'claim' && x.taskId === e.taskId && x.department);
          const dept = claim?.department;
          if (dept) {
            const d = touch(dept);
            if (opened) { d.closed7d++; const dur = Date.parse(e.at) - opened; d.avgHandleMs = d.avgHandleMs == null ? dur : (d.avgHandleMs + dur) / 2; }
          }
        }
      }
      for (const [dept, s] of byDept) s.live = Math.max(0, s.claims7d - s.closed7d);
      const plan = [];
      for (const [dept, s] of byDept) {
        const workers = employees.filter((e) => e.department === dept && e.status === 'active' && e.employmentType !== 'permanent').length;
        const leads = employees.filter((e) => e.department === dept && e.status === 'active' && e.employmentType === 'permanent').length;
        const arrivalPerDay = s.claims7d / windowDays;
        const handleDays = s.avgHandleMs ? s.avgHandleMs / 86400_000 : 0.5; // sane default: half a day per task
        const demand = arrivalPerDay * handleDays; // workers needed to keep up (Little's law)
        const capacity = Math.max(workers, 0.001);
        const gap = demand - capacity;
        const hire = gap > 0.5 ? Math.ceil(gap) : 0; // ignore sub-half-worker noise
        plan.push({
          department: dept,
          claims7d: s.claims7d,
          live: s.live ?? s.claims7d,
          closed7d: s.closed7d,
          avgHandleDays: Number(handleDays.toFixed(2)),
          activeWorkers: workers,
          permanentLeads: leads,
          demandWorkers: Number(demand.toFixed(2)),
          recommendation: hire > 0 ? `hire ${hire} rental worker(s) for ${dept}` : 'no hire needed',
          hireCount: hire,
        });
      }
      return { windowDays, plan, generatedAt: new Date(now).toISOString() };
    })
  );
}
