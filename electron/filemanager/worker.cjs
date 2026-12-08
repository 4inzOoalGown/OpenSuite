// OpenFile: Hintergrund-Thread für Suchen, Analysieren, Duplikate, Vergleich, Prüfsummen
const { parentPort, workerData } = require('worker_threads');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const zlib = require('zlib');

const post = (m) => parentPort.postMessage(m);
let lastProg = 0;
const progress = (p, force) => { const t = Date.now(); if (force || t - lastProg > 200) { lastProg = t; post({ type: 'progress', ...p }); } };
const SKIP_DEFAULT = new Set(['$RECYCLE.BIN', 'System Volume Information']);

function* walk(root, { maxDepth = 512, skip = SKIP_DEFAULT, errors, hidden = true } = {}) {
  const stack = [{ p: root, depth: 0 }];
  const seen = new Set();
  while (stack.length) {
    const { p, depth } = stack.pop();
    let ents;
    try { ents = fs.readdirSync(p, { withFileTypes: true }); }
    catch (e) { errors?.push({ path: p, code: e.code || 'ERR' }); continue; }
    try { const st = fs.statSync(p, { bigint: true }); const k = `${st.dev}:${st.ino}`; if (seen.has(k)) continue; seen.add(k); } catch { /* weiter */ }
    for (const de of ents) {
      if (!hidden && de.name.startsWith('.')) continue;
      const full = path.join(p, de.name);
      if (de.isSymbolicLink()) { yield { path: full, name: de.name, parent: p, depth: depth + 1, link: true, dir: false, size: 0, mtime: 0 }; continue; }
      if (de.isDirectory()) {
        if (skip.has(de.name)) continue;
        let mtime = 0; try { mtime = fs.lstatSync(full).mtimeMs; } catch { /* egal */ }
        yield { path: full, name: de.name, parent: p, depth: depth + 1, dir: true, link: false, size: 0, mtime };
        if (depth + 1 < maxDepth) stack.push({ p: full, depth: depth + 1 });
        continue;
      }
      let st;
      try { st = fs.lstatSync(full, { bigint: false }); } catch (e) { errors?.push({ path: full, code: e.code || 'ERR' }); continue; }
      yield { path: full, name: de.name, parent: p, depth: depth + 1, dir: false, link: false, size: st.size, mtime: st.mtimeMs, ino: st.ino, dev: st.dev, nlink: st.nlink };
    }
  }
}

class TopN {
  constructor(n) { this.n = n; this.a = []; this.min = -1; }
  push(size, item) {
    if (this.a.length >= this.n && size <= this.min) return;
    this.a.push({ size, item });
    if (this.a.length > this.n * 2) { this.a.sort((x, y) => y.size - x.size); this.a.length = this.n; this.min = this.a[this.a.length - 1].size; }
  }
  result() { this.a.sort((x, y) => y.size - x.size); return this.a.slice(0, this.n).map((x) => x.item); }
}

function analyze({ root, depth = 6, perDir = 120, top = 500 }) {
  const errors = [];
  const nodes = new Map();
  const mk = (p, name, d) => ({ name, path: p, size: 0, files: 0, dirs: 0, d, kids: [], fileKids: new TopN(perDir), mtime: 0 });
  const rootNode = mk(root, path.basename(root) || root, 0);
  nodes.set(root, rootNode);
  const big = new TopN(top), exts = new Map();
  let count = 0, bytes = 0, links = 0;
  const parentOf = (p) => nodes.get(p);
  const all = [];
  for (const e of walk(root, { errors })) {
    count++;
    const par = parentOf(e.parent);
    if (e.link) { links++; if (par) par.files++; continue; }
    if (e.dir) {
      const n = mk(e.path, e.name, e.depth);
      n.mtime = e.mtime; n.parentNode = par;
      nodes.set(e.path, n); all.push(n);
      if (par) { par.dirs++; if (e.depth <= depth) par.kids.push(n); }
      continue;
    }
    bytes += e.size;
    if (par) { par.files++; par.ownSize = (par.ownSize || 0) + e.size; if (par.d < depth) par.fileKids.push(e.size, { name: e.name, path: e.path, size: e.size, file: true }); }
    big.push(e.size, { path: e.path, size: e.size, mtime: e.mtime });
    const x = (path.extname(e.name).slice(1) || '(ohne)').toLowerCase();
    const s = exts.get(x) || { ext: x, size: 0, count: 0 }; s.size += e.size; s.count++; exts.set(x, s);
    if (count % 5000 === 0) progress({ count, bytes, current: e.parent });
  }
  all.sort((a, b) => b.d - a.d);
  for (const n of [rootNode, ...all].sort((a, b) => b.d - a.d)) {
    n.size += n.ownSize || 0; n.totalFiles = (n.totalFiles || 0) + n.files;
    if (n.parentNode) { n.parentNode.size += n.size; n.parentNode.totalFiles = (n.parentNode.totalFiles || 0) + n.totalFiles; }
  }
  const empty = [];
  for (const n of all) if (!n.totalFiles && !(n.parentNode && !n.parentNode.totalFiles && n.parentNode !== rootNode) && empty.length < 5000) empty.push({ path: n.path, mtime: n.mtime, sub: n.dirs });
  const out = (n) => {
    const files = n.fileKids.result();
    const kids = n.kids.map(out).concat(files).sort((a, b) => b.size - a.size);
    const shown = kids.slice(0, perDir);
    const rest = kids.slice(perDir).reduce((a, k) => a + k.size, 0) + Math.max(0, (n.ownSize || 0) - files.reduce((a, f) => a + f.size, 0));
    if (rest > 0 && n.d < depth) shown.push({ name: 'Weitere Dateien', path: n.path, size: rest, file: true, rest: true });
    return { name: n.name, path: n.path, size: n.size, files: n.totalFiles || 0, dirs: n.dirs, mtime: n.mtime, children: n.d < depth ? shown : [], deep: n.d >= depth && (n.dirs > 0 || n.files > 0) };
  };
  return { tree: out(rootNode), large: big.result(), empty, exts: [...exts.values()].sort((a, b) => b.size - a.size).slice(0, 40), count, bytes, links, errors: errors.slice(0, 300), errorCount: errors.length };
}

function globToRe(g) {
  const s = g.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.');
  return new RegExp(`^${s}$`, 'i');
}

function matcher(q) {
  const t = String(q.name || '').trim();
  if (!t) return () => true;
  if (q.regex) { const re = new RegExp(t, q.caseSensitive ? '' : 'i'); return (n) => re.test(n); }
  if (/[*?]/.test(t)) { const res = t.split(/\s*;\s*/).filter(Boolean).map(globToRe); return (n) => res.some((r) => r.test(n)); }
  const words = (q.caseSensitive ? t : t.toLowerCase()).split(/\s+/);
  return (n) => { const x = q.caseSensitive ? n : n.toLowerCase(); return words.every((w) => x.includes(w)); };
}

function fileContains(file, needle, caseSensitive, maxBytes) {
  let fd;
  try {
    fd = fs.openSync(file, 'r');
    const buf = Buffer.alloc(1 << 20);
    const nd = caseSensitive ? needle : needle.toLowerCase();
    let pos = 0, carry = '', first = true;
    while (pos < maxBytes) {
      const n = fs.readSync(fd, buf, 0, buf.length, pos);
      if (!n) break;
      if (first) { first = false; if (buf.subarray(0, Math.min(n, 8000)).includes(0)) return false; }
      let s = carry + buf.toString('utf8', 0, n);
      if (!caseSensitive) s = s.toLowerCase();
      const i = s.indexOf(nd);
      if (i >= 0) return true;
      carry = s.slice(-nd.length);
      pos += n;
    }
    return false;
  } catch { return false; } finally { if (fd !== undefined) fs.closeSync(fd); }
}

function search(q) {
  const errors = [];
  const match = matcher(q);
  const exts = (q.exts || []).map((x) => String(x).toLowerCase().replace(/^\./, '')).filter(Boolean);
  const skip = new Set([...SKIP_DEFAULT, ...(q.skipDirs || [])]);
  const max = Math.min(q.max || 5000, 100000);
  let found = 0, count = 0, batch = [];
  const flush = () => { if (batch.length) { post({ type: 'partial', items: batch }); batch = []; } };
  let last = Date.now();
  for (const root of q.roots) {
    for (const e of walk(root, { errors, skip, hidden: q.hidden !== false, maxDepth: q.maxDepth || 512 })) {
      count++;
      if (count % 2000 === 0) progress({ count, found, current: e.parent });
      if (q.type === 'file' && (e.dir || e.link)) continue;
      if (q.type === 'dir' && !e.dir) continue;
      if (!match(e.name)) continue;
      if (exts.length && (e.dir || !exts.includes(path.extname(e.name).slice(1).toLowerCase()))) continue;
      if (!e.dir && q.minSize != null && e.size < q.minSize) continue;
      if (!e.dir && q.maxSize != null && e.size > q.maxSize) continue;
      if (q.after && e.mtime < q.after) continue;
      if (q.before && e.mtime > q.before) continue;
      if (q.text) { if (e.dir || e.link || e.size > (q.maxTextSize || 20 * 1048576)) continue; if (!fileContains(e.path, q.text, q.caseSensitive, q.maxTextSize || 20 * 1048576)) continue; }
      found++;
      batch.push({ path: e.path, name: e.name, dir: e.dir, link: e.link, size: e.size, mtime: e.mtime });
      if (batch.length >= 200 || Date.now() - last > 250) { flush(); last = Date.now(); }
      if (found >= max) { flush(); return { count, found, limited: true, errors: errors.slice(0, 200), errorCount: errors.length }; }
    }
  }
  flush();
  return { count, found, limited: false, errors: errors.slice(0, 200), errorCount: errors.length };
}

function hashRange(file, algo, start, len) {
  const h = algo === 'crc32' ? null : crypto.createHash(algo);
  let crc = 0;
  const fd = fs.openSync(file, 'r');
  try {
    const buf = Buffer.alloc(1 << 20);
    let pos = start, left = len;
    while (left > 0) {
      const n = fs.readSync(fd, buf, 0, Math.min(buf.length, left), pos);
      if (!n) break;
      const c = buf.subarray(0, n);
      if (h) h.update(c); else crc = zlib.crc32(c, crc);
      pos += n; left -= n;
    }
  } finally { fs.closeSync(fd); }
  return h ? h.digest('hex') : (crc >>> 0).toString(16).padStart(8, '0');
}

function dupes({ roots, minSize = 1, hidden = true }) {
  const errors = [];
  const bySize = new Map();
  let count = 0, files = 0;
  const seenIno = new Set();
  for (const root of roots) for (const e of walk(root, { errors, hidden })) {
    count++;
    if (count % 5000 === 0) progress({ stage: 'Dateien sammeln', count });
    if (e.dir || e.link || e.size < minSize) continue;
    if (e.nlink > 1) { const k = `${e.dev}:${e.ino}`; if (seenIno.has(k)) continue; seenIno.add(k); }
    files++;
    const a = bySize.get(e.size); if (a) a.push(e); else bySize.set(e.size, [e]);
  }
  const cands = [...bySize.values()].filter((a) => a.length > 1);
  const total = cands.reduce((s, a) => s + a.length * a[0].size, 0);
  let done = 0;
  const groups = [];
  for (const a of cands) {
    const size = a[0].size;
    const byHead = new Map();
    for (const e of a) {
      try { const k = hashRange(e.path, 'sha256', 0, Math.min(size, 65536)); (byHead.get(k) || byHead.set(k, []).get(k)).push(e); } catch (err) { errors.push({ path: e.path, code: err.code || 'ERR' }); }
    }
    for (const b of byHead.values()) {
      if (b.length < 2) { done += size * b.length; continue; }
      const byFull = new Map();
      for (const e of b) {
        try { const k = size <= 65536 ? 'kopf' : hashRange(e.path, 'sha256', 0, size); (byFull.get(k) || byFull.set(k, []).get(k)).push(e); } catch (err) { errors.push({ path: e.path, code: err.code || 'ERR' }); }
        done += size;
        progress({ stage: 'Inhalt vergleichen', done, total });
      }
      for (const [hash, g] of byFull) if (g.length > 1) groups.push({ size, hash: hash === 'kopf' ? hashRange(g[0].path, 'sha256', 0, size) : hash, files: g.map((x) => ({ path: x.path, mtime: x.mtime })) });
    }
  }
  groups.sort((x, y) => y.size * (y.files.length - 1) - x.size * (x.files.length - 1));
  return { groups: groups.slice(0, 20000), wasted: groups.reduce((s, g) => s + g.size * (g.files.length - 1), 0), count, files, errors: errors.slice(0, 200), errorCount: errors.length };
}

function snapshot(root, errors) {
  const m = new Map();
  for (const e of walk(root, { errors })) m.set(path.relative(root, e.path).split(path.sep).join('/'), e);
  return m;
}

function compareDirs({ left, right, mode = 'datum' }) {
  const errors = [];
  progress({ stage: 'Links lesen' }, true);
  const L = snapshot(left, errors);
  progress({ stage: 'Rechts lesen' }, true);
  const R = snapshot(right, errors);
  const keys = [...new Set([...L.keys(), ...R.keys()])].sort((a, b) => a.localeCompare(b));
  const rows = [];
  let i = 0;
  for (const k of keys) {
    i++;
    const a = L.get(k), b = R.get(k);
    const info = (e) => (e ? { dir: e.dir, link: e.link, size: e.size, mtime: e.mtime } : null);
    let status;
    if (a && !b) status = 'nur-links';
    else if (!a && b) status = 'nur-rechts';
    else if (a.dir !== b.dir) status = 'typ';
    else if (a.dir) status = 'gleich';
    else if (a.size !== b.size) status = a.mtime >= b.mtime ? 'neuer-links' : 'neuer-rechts';
    else if (mode === 'inhalt') {
      progress({ stage: 'Inhalt vergleichen', done: i, total: keys.length });
      try { status = hashRange(a.path, 'sha256', 0, a.size) === hashRange(b.path, 'sha256', 0, b.size) ? 'gleich' : (a.mtime >= b.mtime ? 'neuer-links' : 'neuer-rechts'); }
      catch (e) { errors.push({ path: a.path, code: e.code || 'ERR' }); status = 'fehler'; }
    } else status = Math.abs(a.mtime - b.mtime) <= 2000 ? 'gleich' : a.mtime > b.mtime ? 'neuer-links' : 'neuer-rechts';
    rows.push({ rel: k, status, left: info(a), right: info(b) });
  }
  return { rows, errors: errors.slice(0, 200), errorCount: errors.length };
}

function checksums({ files, algos }) {
  const out = [];
  const total = files.reduce((s, f) => { try { return s + fs.statSync(f).size; } catch { return s; } }, 0);
  let done = 0;
  for (const f of files) {
    const row = { path: f, size: 0, sums: {}, error: '' };
    try {
      const size = fs.statSync(f).size; row.size = size;
      const hs = algos.filter((a) => a !== 'crc32').map((a) => [a, crypto.createHash(a)]);
      let crc = 0;
      const fd = fs.openSync(f, 'r');
      try {
        const buf = Buffer.alloc(1 << 20);
        let pos = 0;
        for (;;) {
          const n = fs.readSync(fd, buf, 0, buf.length, pos);
          if (!n) break;
          const c = buf.subarray(0, n);
          for (const [, h] of hs) h.update(c);
          if (algos.includes('crc32')) crc = zlib.crc32(c, crc);
          pos += n; done += n;
          progress({ done, total, current: f });
        }
      } finally { fs.closeSync(fd); }
      for (const [a, h] of hs) row.sums[a] = h.digest('hex');
      if (algos.includes('crc32')) row.sums.crc32 = (crc >>> 0).toString(16).padStart(8, '0');
    } catch (e) { row.error = e.code || String(e.message || e); }
    out.push(row);
  }
  return { rows: out };
}

function compareFiles({ a, b }) {
  const sa = fs.statSync(a).size, sb = fs.statSync(b).size;
  const fa = fs.openSync(a, 'r'), fb = fs.openSync(b, 'r');
  try {
    const ba = Buffer.alloc(1 << 20), bb = Buffer.alloc(1 << 20);
    let pos = 0, diffs = 0, first = -1;
    const ranges = [];
    for (;;) {
      const na = fs.readSync(fa, ba, 0, ba.length, pos), nb = fs.readSync(fb, bb, 0, bb.length, pos);
      const n = Math.min(na, nb);
      if (!n) break;
      if (!ba.subarray(0, n).equals(bb.subarray(0, n))) {
        for (let i = 0; i < n; i++) if (ba[i] !== bb[i]) {
          diffs++; if (first < 0) first = pos + i;
          const last = ranges[ranges.length - 1];
          if (last && last.end === pos + i) last.end++; else if (ranges.length < 200) ranges.push({ start: pos + i, end: pos + i + 1 });
        }
      }
      pos += n;
      progress({ done: pos, total: Math.max(sa, sb) });
      if (na !== nb) break;
    }
    return { sizeA: sa, sizeB: sb, equal: sa === sb && diffs === 0, diffBytes: diffs + Math.abs(sa - sb), first: first >= 0 ? first : sa !== sb ? Math.min(sa, sb) : -1, ranges };
  } finally { fs.closeSync(fa); fs.closeSync(fb); }
}

function buildIndex({ root, file }) {
  const errors = [];
  const lines = [];
  let n = 0;
  for (const e of walk(root, { errors })) {
    lines.push(`${path.relative(root, e.path)}\t${e.size}\t${Math.round(e.mtime)}\t${e.dir ? 1 : 0}`);
    n++;
    if (n % 5000 === 0) progress({ count: n, current: e.parent });
  }
  fs.mkdirSync(path.dirname(file), { recursive: true });
  const tmp = file + '.tmp';
  fs.writeFileSync(tmp, zlib.gzipSync(Buffer.from(JSON.stringify({ root, built: Date.now(), count: n }) + '\n' + lines.join('\n'), 'utf8'), { level: 4 }));
  fs.renameSync(tmp, file);
  return { root, count: n, built: Date.now(), errors: errors.slice(0, 100), errorCount: errors.length };
}

function queryIndex({ files, q }) {
  const match = matcher(q);
  const exts = (q.exts || []).map((x) => String(x).toLowerCase().replace(/^\./, ''));
  const max = Math.min(q.max || 5000, 100000);
  let found = 0, batch = [];
  const meta = [];
  for (const f of files) {
    let text;
    try { text = zlib.gunzipSync(fs.readFileSync(f)).toString('utf8'); } catch { continue; }
    const nl = text.indexOf('\n');
    const head = JSON.parse(text.slice(0, nl));
    meta.push(head);
    const lines = text.slice(nl + 1).split('\n');
    for (const l of lines) {
      const [rel, size, mtime, d] = l.split('\t');
      if (!rel) continue;
      const name = rel.slice(Math.max(rel.lastIndexOf('/'), rel.lastIndexOf('\\')) + 1);
      const dir = d === '1';
      if (q.type === 'file' && dir) continue;
      if (q.type === 'dir' && !dir) continue;
      if (!match(name)) continue;
      if (exts.length && (dir || !exts.includes(path.extname(name).slice(1).toLowerCase()))) continue;
      const sz = +size, mt = +mtime;
      if (!dir && q.minSize != null && sz < q.minSize) continue;
      if (!dir && q.maxSize != null && sz > q.maxSize) continue;
      if (q.after && mt < q.after) continue;
      if (q.before && mt > q.before) continue;
      batch.push({ path: path.join(head.root, rel), name, dir, link: false, size: sz, mtime: mt });
      found++;
      if (batch.length >= 500) { post({ type: 'partial', items: batch }); batch = []; }
      if (found >= max) break;
    }
    if (found >= max) break;
  }
  if (batch.length) post({ type: 'partial', items: batch });
  return { found, limited: found >= max, meta };
}

function list({ dir, chunk = 2000, hidden }) {
  const hid = hidden ? new Set(hidden) : null;
  let names;
  try { names = fs.readdirSync(dir); } catch (e) { const err = new Error(e.code || e.message); err.code = e.code; throw err; }
  let batch = [], total = 0;
  for (const name of names) {
    const p = path.join(dir, name);
    const e = { n: name, d: 0, s: 0, m: 0, c: 0, l: 0, h: hid ? (hid.has(name) ? 1 : 0) : name.startsWith('.') ? 1 : 0, x: 0 };
    try {
      const st = fs.lstatSync(p);
      e.m = st.mtimeMs; e.c = st.birthtimeMs || st.ctimeMs;
      if (st.isSymbolicLink()) { e.l = 1; try { const t = fs.statSync(p); e.d = t.isDirectory() ? 1 : 0; e.s = e.d ? 0 : t.size; } catch { e.x = 1; } }
      else { e.d = st.isDirectory() ? 1 : 0; e.s = e.d ? 0 : st.size; }
    } catch (err) { e.x = 1; e.err = err.code || 'ERR'; }
    batch.push(e); total++;
    if (batch.length >= chunk) { post({ type: 'partial', items: batch }); batch = []; }
  }
  if (batch.length || !total) post({ type: 'partial', items: batch });
  return { total };
}

const JOBS = { list, analyze, search, dupes, compareDirs, checksums, compareFiles, buildIndex, queryIndex };
try {
  const fn = JOBS[workerData.job];
  if (!fn) throw new Error('Unbekannter Auftrag');
  post({ type: 'done', result: fn(workerData.args) });
} catch (e) { post({ type: 'error', message: String(e && e.message || e), code: e && e.code }); }
