// Knowledge ledger: content-addressed memory of derived codebase knowledge.
// Entry validity = sha256(file bytes) compared at USE time, never trusted blindly.
import { createHash } from 'node:crypto';
import { promises as fs } from 'node:fs';
import path from 'node:path';

const INDEX_VERSION = 1;

export function sha256Hex(buf) {
  return createHash('sha256').update(buf).digest('hex');
}

export class KnowledgeLedger {
  constructor({ root, dir = 'knowledge', now = () => new Date().toISOString() } = {}) {
    if (!root) throw new TypeError('root is required');
    this.root = path.resolve(root);
    this.dir = path.resolve(this.root, dir);
    this.indexPath = path.join(this.dir, 'index.json');
    this.logPath = path.join(this.dir, 'ledger.jsonl');
    this.now = now;
    this._index = null;
  }

  // Canonical key: path relative to root, posix separators; outside-root -> absolute posix.
  keyFor(p) {
    const abs = path.resolve(this.root, p);
    const rel = path.relative(this.root, abs);
    const outside = rel.startsWith('..') || path.isAbsolute(rel);
    return (outside ? abs : rel).split(path.sep).join('/');
  }

  async _loadIndex() {
    if (this._index) return this._index;
    try {
      const parsed = JSON.parse(await fs.readFile(this.indexPath, 'utf8'));
      if (parsed?.version !== INDEX_VERSION || typeof parsed?.entries !== 'object') {
        throw new Error('bad index shape');
      }
      this._index = parsed;
    } catch {
      this._index = { version: INDEX_VERSION, entries: {} };
    }
    return this._index;
  }

  async _saveIndex() {
    await fs.mkdir(this.dir, { recursive: true });
    const tmp = this.indexPath + '.tmp';
    await fs.writeFile(tmp, JSON.stringify(this._index, null, 2) + '\n', 'utf8');
    await fs.rename(tmp, this.indexPath);
  }

  async _appendEvent(event) {
    await fs.mkdir(this.dir, { recursive: true });
    await fs.appendFile(this.logPath, JSON.stringify(event) + '\n', 'utf8');
  }

  async statHash(p) {
    const abs = path.resolve(this.root, p);
    const st = await fs.stat(abs).catch(() => null);
    if (!st || !st.isFile()) return null;
    const hash = sha256Hex(await fs.readFile(abs));
    return { abs, size: st.size, mtimeMs: st.mtimeMs, hash };
  }

  async remember({ path: p, summary, symbols = [], kind = 'file', dependsOn = [] } = {}) {
    if (typeof summary !== 'string' || !summary.trim()) throw new TypeError('summary (non-empty) is required');
    if (!Array.isArray(symbols) || symbols.some((s) => typeof s !== 'string')) throw new TypeError('symbols must be string[]');
    if (!Array.isArray(dependsOn) || dependsOn.some((s) => typeof s !== 'string')) throw new TypeError('dependsOn must be string[]');
    const info = await this.statHash(p);
    if (!info) throw new Error(`not a readable file: ${p}`);
    const key = this.keyFor(p);
    const entry = {
      path: key,
      hash: info.hash,
      kind,
      summary: summary.trim(),
      symbols: [...new Set(symbols)],
      dependsOn: [...new Set(dependsOn.map((d) => this.keyFor(d)))],
      analyzedAt: this.now(),
      size: info.size,
    };
    const index = await this._loadIndex();
    const previous = index.entries[key] ?? null;
    index.entries[key] = entry;
    await this._saveIndex();
    await this._appendEvent({ ts: this.now(), op: 'remember', entry });
    return { key, entry, previous };
  }

  async recall(p) {
    const key = this.keyFor(p);
    const index = await this._loadIndex();
    const entry = index.entries[key] ?? null;
    const info = await this.statHash(p);
    if (!info) return { key, status: 'missing', entry };
    if (!entry) return { key, status: 'unknown', hash: info.hash, entry: null };
    if (entry.hash === info.hash) return { key, status: 'fresh', hash: info.hash, entry };
    return { key, status: 'stale', hash: info.hash, oldHash: entry.hash, entry };
  }

  async recallMany(paths) {
    const results = {};
    for (const p of paths) results[this.keyFor(p)] = await this.recall(p);
    return results;
  }

  async invalidate(p, { reason = '' } = {}) {
    const key = this.keyFor(p);
    const index = await this._loadIndex();
    const entry = index.entries[key] ?? null;
    if (!entry) return { key, deleted: false, entry: null };
    delete index.entries[key];
    await this._saveIndex();
    await this._appendEvent({ ts: this.now(), op: 'invalidate', path: key, reason });
    return { key, deleted: true, entry };
  }

  // Keyword recall over summaries/symbols/paths. (Semantic recall lives in zvec; see docs.)
  async query(text, { limit = 5 } = {}) {
    const index = await this._loadIndex();
    const terms = String(text).toLowerCase().split(/[^a-z0-9_.\-]+/).filter((t) => t.length > 1);
    const scored = [];
    for (const entry of Object.values(index.entries)) {
      let score = 0;
      for (const t of terms) {
        if (entry.symbols.some((s) => s.toLowerCase().includes(t))) score += 3;
        if (entry.path.toLowerCase().includes(t)) score += 2;
        if (entry.summary.toLowerCase().includes(t)) score += 1;
      }
      if (score > 0) {
        scored.push({ score, entry: { path: entry.path, kind: entry.kind, hash: entry.hash, analyzedAt: entry.analyzedAt, summary: entry.summary, symbols: entry.symbols } });
      }
    }
    scored.sort((a, b) => b.score - a.score);
    return { query: text, terms, results: scored.slice(0, limit) };
  }

  async stats() {
    const index = await this._loadIndex();
    const entries = Object.values(index.entries);
    const byKind = {};
    for (const e of entries) byKind[e.kind] = (byKind[e.kind] ?? 0) + 1;
    return { root: this.root, entries: entries.length, byKind, indexPath: this.indexPath, logPath: this.logPath };
  }

  // Replay the append-only log and compare with the materialized index.
  async verify() {
    const index = await this._loadIndex();
    const raw = (await fs.readFile(this.logPath, 'utf8').catch(() => ''));
    const lines = raw.split('\n').filter((l) => l.trim());
    const ops = { remember: 0, invalidate: 0, malformed: 0 };
    const lastOp = {};
    for (const line of lines) {
      try {
        const e = JSON.parse(line);
        if (e.op === 'remember' && e.entry?.path) { ops.remember++; lastOp[e.entry.path] = 'remember'; }
        else if (e.op === 'invalidate' && e.path) { ops.invalidate++; lastOp[e.path] = 'invalidate'; }
        else ops.malformed++;
      } catch { ops.malformed++; }
    }
    const liveInLog = Object.keys(lastOp).filter((k) => lastOp[k] === 'remember');
    const indexPaths = Object.keys(index.entries);
    const missingFromIndex = liveInLog.filter((k) => !index.entries[k]);
    const extraInIndex = indexPaths.filter((k) => lastOp[k] !== 'remember');
    return {
      logLines: lines.length, ops, indexEntries: indexPaths.length,
      missingFromIndex, extraInIndex,
      consistent: missingFromIndex.length === 0 && extraInIndex.length === 0 && ops.malformed === 0,
    };
  }
}
