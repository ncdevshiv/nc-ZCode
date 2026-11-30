#!/usr/bin/env node
// Corp Settings page + org API. Binds 127.0.0.1 only.
// Usage: node scripts/corp/settings-server.mjs [--port 4173]
// Endpoints: GET / (UI) · GET/POST /api/settings · GET /api/board · GET /api/employees
import { createServer } from 'node:http';
import { parseArgs } from './lib/args.mjs';
import { ensureOrg, loadSettings, orgDir, projectBoard, readEmployees, saveSettings } from './lib/org.mjs';
import { readFile } from 'node:fs/promises';
import path from 'node:path';

const { flags } = parseArgs(process.argv.slice(2));
const PORT = Number(flags.port ?? 4173);
await ensureOrg();

const PAGE = `<!doctype html>
<html><head><meta charset="utf-8"><title>ZCorp Settings</title>
<style>
 :root{color-scheme:dark} body{font:14px/1.5 system-ui;margin:0;background:#111;color:#eee}
 header{padding:14px 20px;background:#1b1b1f;border-bottom:1px solid #333;display:flex;gap:16px;align-items:center}
 h1{font-size:16px;margin:0} nav button{background:#26262c;color:#ddd;border:1px solid #333;border-radius:6px;padding:6px 12px;margin-right:6px;cursor:pointer}
 nav button.on{background:#3b5bdb;border-color:#3b5bdb;color:#fff}
 main{padding:20px;max-width:900px} section{display:none} section.on{display:block}
 .row{display:flex;gap:10px;align-items:center;margin:8px 0} .row label{width:260px;color:#aaa}
 input,select{background:#1b1b1f;color:#eee;border:1px solid #333;border-radius:6px;padding:6px 8px;min-width:220px}
 button.save{background:#2f9e44;border:none;color:#fff;padding:8px 14px;border-radius:6px;cursor:pointer;margin-top:12px}
 table{border-collapse:collapse;width:100%;margin-top:10px} td,th{border:1px solid #333;padding:6px 8px;text-align:left;font-size:13px}
 .ok{color:#69db7c}.err{color:#ff8787} small{color:#777}
</style></head><body>
<header><h1>ZCorp Settings</h1><nav id="tabs"></nav><span id="msg"></span></header>
<main>
 <section id="s-General"><h2>General</h2><div id="f-general"></div><button class="save" onclick="save()">Save</button></section>
 <section id="s-Timing"><h2>Timing (seconds)</h2><div id="f-timing"></div><button class="save" onclick="save()">Save</button></section>
 <section id="s-Employment"><h2>Employment</h2><div id="f-employment"></div><button class="save" onclick="save()">Save</button></section>
 <section id="s-Guardrails"><h2>Guardrails (0 = unlimited; reporting only per client decision)</h2><div id="f-guardrails"></div><button class="save" onclick="save()">Save</button></section>
 <section id="s-Memory"><h2>Memory / pruning</h2><div id="f-memory"></div><button class="save" onclick="save()">Save</button></section>
 <section id="s-Departments"><h2>Departments</h2><div id="deps"></div></section>
 <section id="s-Board"><h2>Live board</h2><div id="board"></div></section>
</main>
<script>
const TABS=['General','Timing','Employment','Guardrails','Memory','Departments','Board'];
const FIELDS={General:['general.defaultModel','general.autonomy','general.discoveryScope'],Timing:['timing.heartbeatSec','timing.watcherSec','timing.knockWindowSec','timing.leadWindowSec','timing.leaseTtlSec'],Employment:['employment.defaultType','employment.warnQuotaPct'],Guardrails:['guardrails.maxActiveAgents','guardrails.dailyBudget','guardrails.reportOnly'],Memory:['memory.pruningEnabled','memory.retentionDays']};
let settings={};
const nav=document.getElementById('tabs');
for(const t of TABS){const b=document.createElement('button');b.textContent=t;b.onclick=()=>show(t);nav.appendChild(b);}
function show(t){for(const s of TABS)document.getElementById('s-'+s).classList.toggle('on',s===t);[...nav.children].forEach((b,i)=>b.classList.toggle('on',TABS[i]===t));if(t==='Departments')loadDeps();if(t==='Board')loadBoard();}
function get(o,p){return p.split('.').reduce((a,k)=>a?.[k],o)}
function set(o,p,v){const ks=p.split('.');let c=o;for(const k of ks.slice(0,-1))c=c[k]??={};c[ks.at(-1)]=v}
function render(){for(const tab in FIELDS){const box=document.getElementById('f-'+tab.toLowerCase());box.innerHTML='';for(const p of FIELDS[tab]){const v=get(settings,p);const row=document.createElement('div');row.className='row';const type=typeof v==='boolean'?'checkbox':typeof v==='number'?'number':'text';row.innerHTML=\`<label>\${p}</label><input data-p="\${p}" type="\${type}" \${type==='checkbox'&&v?'checked':''} value="\${String(v??'')}">\`;box.appendChild(row);}}}
async function load(){settings=await (await fetch('/api/settings')).json();render();}
async function save(){for(const tab in FIELDS)for(const p of FIELDS[tab]){const el=document.querySelector(\`input[data-p="\${p}"]\`);if(!el)continue;let v=el.type==='checkbox'?el.checked:el.type==='number'?Number(el.value):el.value;set(settings,p,v);}const r=await fetch('/api/settings',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(settings)});msg(r.ok?'Saved ✓':'Save failed',r.ok);}
async function loadDeps(){const d=await (await fetch('/api/departments')).json();document.getElementById('deps').innerHTML='<table><tr><th>Department</th><th>Lead</th><th>Routing</th><th>Status</th></tr>'+d.map(x=>\`<tr><td>\${x.name}</td><td>\${x.lead??'—'}</td><td>\${x.routingHint??''}</td><td>\${x.status}</td></tr>\`).join('')+'</table>';}
async function loadBoard(){const b=await (await fetch('/api/board')).json();const claims=Object.values(b.claims);document.getElementById('board').innerHTML='<table><tr><th>Task</th><th>Owner</th><th>Dept</th><th>Status</th><th>Progress</th><th>Paths</th></tr>'+claims.map(c=>\`<tr><td>\${c.taskId}</td><td>\${c.owner??''}</td><td>\${c.department??''}</td><td>\${c.status??''}</td><td>\${c.progress??0}%</td><td>\${(c.claimedPaths??[]).join(', ')}</td></tr>\`).join('')+'</table><p><small>Escalations: '+b.escalations.length+' · Agreements: '+b.agreements.length+' · Knocks: '+b.knocks.length+'</small></p>';}
function msg(t,ok){const m=document.getElementById('msg');m.textContent=t;m.className=ok?'ok':'err';setTimeout(()=>m.textContent='',3000);}
load();setInterval(()=>{const on=[...document.querySelectorAll('section')].findIndex(s=>s.classList.contains('on'));if(TABS[on]==='Board')loadBoard();},5000);
show('General');
</script></body></html>`;

const server = createServer(async (req, res) => {
  const url = new URL(req.url, `http://127.0.0.1:${PORT}`);
  try {
    if (req.method === 'GET' && url.pathname === '/') {
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }).end(PAGE);
    } else if (url.pathname === '/api/settings' && req.method === 'GET') {
      res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(await loadSettings()));
    } else if (url.pathname === '/api/settings' && req.method === 'POST') {
      let body = '';
      for await (const chunk of req) { body += chunk; if (body.length > 1_000_000) throw new Error('body too large'); }
      const saved = await saveSettings(process.cwd(), JSON.parse(body || '{}'));
      res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ ok: true, settings: saved }));
    } else if (url.pathname === '/api/board') {
      const board = await projectBoard();
      res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ claims: Object.fromEntries(board.claims), agreements: board.agreements, escalations: board.escalations, knocks: board.knocks }));
    } else if (url.pathname === '/api/employees' || url.pathname === '/api/departments') {
      const file = url.pathname === '/api/employees' ? 'employees.jsonl' : 'departments.json';
      const p = path.join(orgDir(process.cwd()), file);
      const raw = await readFile(p, 'utf8');
      const rows = file.endsWith('.jsonl') ? raw.split('\n').filter(Boolean).map((l) => JSON.parse(l)) : JSON.parse(raw);
      res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(rows));
    } else {
      res.writeHead(404).end('not found');
    }
  } catch (e) {
    res.writeHead(500, { 'content-type': 'application/json' }).end(JSON.stringify({ ok: false, error: String(e) }));
  }
});

server.listen(PORT, '127.0.0.1', () => console.log(`ZCorp settings page: http://127.0.0.1:${PORT}`));
