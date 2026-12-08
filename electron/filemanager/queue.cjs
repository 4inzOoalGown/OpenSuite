// OpenFile: Warteschlange für Dateioperationen
const fs = require('fs');
const fsp = fs.promises;
const path = require('path');
const crypto = require('crypto');
const { Transform } = require('stream');
const { pipeline } = require('stream/promises');
const { WIN, FmError, absPath, isInside, errText, uniqueName, safeRelJoin, childOf } = require('./safe.cjs');
const zip = require('./zip.cjs');
const archive = require('./archive.cjs');

const POLICIES = ['ask', 'skip', 'rename', 'overwrite', 'newer'];

class Queue {
  constructor({ emit, history, shell, concurrency = 1 }) {
    this.emit = emit; this.history = history; this.shell = shell; this.concurrency = concurrency;
    this.ops = new Map(); this.order = []; this.running = 0; this.seq = 0;
  }

  snapshot(op) {
    const { id, kind, title, status, bytes, bytesDone, files, filesDone, current, errors, conflict, result, started, ended, dest, canRetry, speed } = op;
    return { id, kind, title, status, bytes, bytesDone, files, filesDone, current, errors: errors.slice(-50), errorCount: errors.length, conflict, result, started, ended, dest, canRetry, speed };
  }
  list() { return this.order.map((id) => this.snapshot(this.ops.get(id))); }
  push(op, force) {
    const now = Date.now();
    if (!force && now - (op.lastEmit || 0) < 120) { if (!op.pending) { op.pending = setTimeout(() => { op.pending = null; this.push(op, true); }, 130); } return; }
    op.lastEmit = now;
    if (op.bytesDone && op.started) op.speed = op.bytesDone / Math.max(0.001, (now - op.started) / 1000);
    this.emit({ type: 'op', op: this.snapshot(op) });
  }

  add(kind, title, runner, extra = {}) {
    const id = `op${++this.seq}-${Date.now().toString(36)}`;
    const op = { id, kind, title, status: 'wartet', bytes: 0, bytesDone: 0, files: 0, filesDone: 0, current: '', errors: [], conflict: null, result: null, started: 0, ended: 0, ac: new AbortController(), runner, decide: null, sticky: null, ...extra };
    this.ops.set(id, op); this.order.push(id);
    if (this.order.length > 200) { const old = this.order.find((x) => ['fertig', 'fehler', 'abgebrochen'].includes(this.ops.get(x).status)); if (old) { this.ops.delete(old); this.order.splice(this.order.indexOf(old), 1); } }
    this.push(op, true);
    this.pump();
    return id;
  }

  pump() {
    while (this.running < this.concurrency) {
      const op = this.order.map((id) => this.ops.get(id)).find((o) => o.status === 'wartet');
      if (!op) return;
      this.running++;
      op.status = 'läuft'; op.started = Date.now(); this.push(op, true);
      const ctx = this.ctx(op);
      Promise.resolve().then(() => op.runner(ctx)).then((result) => {
        op.result = result ?? op.result;
        op.status = op.ac.signal.aborted ? 'abgebrochen' : op.errors.length ? 'fehler' : 'fertig';
      }, (e) => {
        if (op.ac.signal.aborted || e?.code === 'ECANCEL') op.status = 'abgebrochen';
        else { op.status = 'fehler'; op.errors.push({ path: '', msg: e instanceof FmError ? e.message : errText(e) }); }
      }).finally(() => {
        op.ended = Date.now(); op.current = ''; op.conflict = null; this.running--;
        op.canRetry = op.errors.some((x) => x.src) && !!op.retry;
        this.push(op, true);
        this.emit({ type: 'op-done', id: op.id, kind: op.kind, status: op.status, dest: op.dest || null });
        this.pump();
      });
    }
  }

  ctx(op) {
    const q = this;
    return {
      op, signal: op.ac.signal,
      check() { if (op.ac.signal.aborted) throw new FmError('Abgebrochen', 'ECANCEL'); },
      setTotal(bytes, files) { op.bytes = bytes; op.files = files; q.push(op); },
      add(bytes, file) { op.bytesDone += bytes; if (file) op.filesDone++; q.push(op); },
      cur(p) { op.current = p; q.push(op); },
      error(p, e, src, to) { op.errors.push({ path: p, msg: e instanceof FmError ? e.message : errText(e, p), src, to }); q.push(op); },
      async conflict(info) {
        if (op.sticky) return op.sticky;
        op.conflict = info; op.status = 'wartet auf Entscheidung'; q.push(op, true);
        let onAbort;
        const d = await new Promise((res) => { op.decide = res; onAbort = () => res({ action: 'cancel' }); op.ac.signal.addEventListener('abort', onAbort, { once: true }); });
        op.ac.signal.removeEventListener('abort', onAbort);
        op.conflict = null; op.decide = null; op.status = 'läuft'; q.push(op, true);
        if (d.action === 'cancel') { op.ac.abort(); throw new FmError('Abgebrochen', 'ECANCEL'); }
        if (d.all) op.sticky = d.action;
        return d.action;
      },
    };
  }

  cancel(id) { const op = this.ops.get(id); if (!op) return false; op.ac.abort(); if (op.status === 'wartet') { op.status = 'abgebrochen'; this.push(op, true); } return true; }
  decide(id, action, all) {
    const op = this.ops.get(id);
    if (!op?.decide) return false;
    if (!['skip', 'overwrite', 'rename', 'newer', 'cancel'].includes(action)) throw new FmError('Ungültige Entscheidung');
    op.decide({ action, all: !!all }); return true;
  }
  clear() { for (const id of [...this.order]) { const o = this.ops.get(id); if (['fertig', 'fehler', 'abgebrochen'].includes(o.status)) { this.ops.delete(id); this.order.splice(this.order.indexOf(id), 1); } } this.emit({ type: 'ops', ops: this.list() }); }
  retry(id) { const op = this.ops.get(id); if (!op?.retry) throw new FmError('Nicht wiederholbar'); const groups = new Map();
    for (const e of op.errors) if (e.src) { const k = e.to || ''; if (!groups.has(k)) groups.set(k, new Set()); groups.get(k).add(e.src); }
    let last = null;
    for (const [to, srcs] of groups) last = op.retry([...srcs], to || undefined);
    return last; }
}

async function lst(p) { try { return await fsp.lstat(p); } catch { return null; } }

async function measure(sources, ctx, base = { bytes: 0, files: 0 }) {
  let bytes = base.bytes, files = base.files;
  const stack = [...sources];
  while (stack.length) {
    ctx.check();
    const p = stack.pop();
    const st = await lst(p);
    if (!st) continue;
    if (st.isSymbolicLink()) { files++; continue; }
    if (st.isDirectory()) {
      files++;
      try { for (const n of await fsp.readdir(p)) stack.push(path.join(p, n)); } catch { /* beim Kopieren gemeldet */ }
    } else { files++; bytes += st.size; }
    if (files % 2000 === 0) ctx.setTotal(bytes, files);
  }
  ctx.setTotal(bytes, files);
  return { bytes, files };
}

function hasher(algo) {
  const h = algo ? crypto.createHash(algo) : null;
  const t = new Transform({ transform(c, _e, cb) { h?.update(c); cb(null, c); } });
  t.digest = () => (h ? h.digest('hex') : null);
  return t;
}

async function hashFile(p, algo = 'sha256', signal) {
  const h = crypto.createHash(algo);
  await pipeline(fs.createReadStream(p, { highWaterMark: 1 << 20, signal }), new Transform({ transform(c, _e, cb) { h.update(c); cb(); } }));
  return h.digest('hex');
}

async function copyFileStream(src, dst, st, ctx, { verify }) {
  const tmp = path.join(path.dirname(dst), `.openfile-part-${process.pid}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`);
  const hs = hasher(verify ? 'sha256' : null);
  const counter = new Transform({ transform(c, _e, cb) { ctx.add(c.length); cb(null, c); } });
  try {
    await pipeline(fs.createReadStream(src, { highWaterMark: 1 << 20, signal: ctx.signal }), hs, counter, fs.createWriteStream(tmp, { flags: 'wx', mode: st.mode & 0o777 }));
    if (verify) {
      const want = hs.digest(), got = await hashFile(tmp, 'sha256', ctx.signal);
      if (want !== got) throw new FmError(`Prüfung fehlgeschlagen, Kopie ist nicht identisch: ${src}`, 'EVERIFY');
    }
    await fsp.utimes(tmp, st.atime, st.mtime).catch(() => {});
    await fsp.rename(tmp, dst);
  } catch (e) {
    await fsp.rm(tmp, { force: true }).catch(() => {});
    throw e;
  }
}

async function copyLink(src, dst) {
  const target = await fsp.readlink(src);
  let type = 'file';
  try { if ((await fsp.stat(src)).isDirectory()) type = WIN ? 'junction' : 'dir'; } catch { /* defekt */ }
  await fsp.symlink(target, dst, type);
}

async function resolveConflict(src, dst, sst, ctx, policy) {
  const dstat = await lst(dst);
  if (!dstat) return { dst, action: 'new' };
  if (dstat.ino && dstat.ino === sst.ino && dstat.dev === sst.dev) return { dst, action: 'same' };
  if (sst.isDirectory() && dstat.isDirectory() && !dstat.isSymbolicLink()) return { dst, action: 'merge' };
  let action = policy;
  if (action === 'ask') action = await ctx.conflict({ src, dst, srcSize: sst.size, srcTime: sst.mtimeMs, dstSize: dstat.size, dstTime: dstat.mtimeMs, srcDir: sst.isDirectory(), dstDir: dstat.isDirectory() });
  if (action === 'newer') action = sst.mtimeMs > dstat.mtimeMs + 2000 ? 'overwrite' : 'skip';
  if (action === 'skip') return { dst, action: 'skip' };
  if (action === 'rename') {
    const dir = path.dirname(dst);
    const names = new Set((await fsp.readdir(dir)).map((n) => (WIN ? n.toLowerCase() : n)));
    return { dst: path.join(dir, uniqueName(path.basename(dst), (n) => names.has(WIN ? n.toLowerCase() : n))), action: 'new' };
  }
  if (action === 'overwrite') {
    if (sst.isDirectory() !== dstat.isDirectory()) throw new FmError(`Ordner und Datei mit gleichem Namen: ${dst}`, 'EEXIST');
    return { dst, action: 'overwrite' };
  }
  throw new FmError('Unbekannte Konfliktregel');
}

async function copyTree(src, dst, ctx, opts, created) {
  ctx.check();
  const sst = await fsp.lstat(src);
  const r = await resolveConflict(src, dst, sst, ctx, opts.policy);
  if (r.action === 'same') throw new FmError(`Quelle und Ziel sind dieselbe Datei: ${src}`, 'ESELF');
  if (r.action === 'skip') { ctx.add(sst.isDirectory() ? 0 : sst.size, true); return; }
  ctx.cur(src);
  if (sst.isSymbolicLink()) {
    try { if (r.action === 'overwrite') await removeTree(r.dst); await copyLink(src, r.dst); created?.push(r.dst); }
    catch (e) { ctx.error(src, new FmError(`Verknüpfung nicht kopiert (${errText(e)}): ${src}`), src, path.dirname(r.dst)); }
    ctx.add(0, true); return;
  }
  if (sst.isDirectory()) {
    if (r.action === 'new') { await fsp.mkdir(r.dst); created?.push(r.dst); }
    ctx.add(0, true);
    let names;
    try { names = await fsp.readdir(src); } catch (e) { ctx.error(src, e); return; }
    for (const n of names) {
      try { await copyTree(path.join(src, n), path.join(r.dst, n), ctx, opts, null); }
      catch (e) { if (e.code === 'ECANCEL' || ctx.signal.aborted) throw e; ctx.error(path.join(src, n), e, path.join(src, n), r.dst); }
    }
    await fsp.utimes(r.dst, sst.atime, sst.mtime).catch(() => {});
    return;
  }
  await copyFileStream(src, r.dst, sst, ctx, opts);
  if (r.action === 'new') created?.push(r.dst);
  ctx.add(0, true);
}

async function removeTree(p, ctx) {
  ctx?.check();
  const st = await fsp.lstat(p);
  if (st.isSymbolicLink()) {
    try { await fsp.unlink(p); } catch (e) { if (['EPERM', 'EISDIR'].includes(e.code)) await fsp.rmdir(p); else throw e; }
  } else if (st.isDirectory()) {
    for (const n of await fsp.readdir(p)) await removeTree(path.join(p, n), ctx);
    await fsp.rmdir(p);
  } else {
    try { await fsp.unlink(p); } catch (e) { if (e.code === 'EPERM' && WIN) { await fsp.chmod(p, 0o666); await fsp.unlink(p); } else throw e; }
  }
  ctx?.add(st.isDirectory() ? 0 : st.size, true);
}

async function moveTree(src, dst, ctx, opts, pairs, sameDev) {
  ctx.check();
  const sst = await fsp.lstat(src);
  const r = await resolveConflict(src, dst, sst, ctx, opts.policy);
  if (r.action === 'skip' || r.action === 'same') { ctx.add(sst.isDirectory() ? 0 : sst.size, true); return r.action === 'same'; }
  ctx.cur(src);
  if (r.action !== 'merge' && sameDev) {
    try { await fsp.rename(src, r.dst); pairs.push({ from: src, to: r.dst }); ctx.add(sst.isDirectory() ? 0 : sst.size, true); return true; }
    catch (e) { if (e.code !== 'EXDEV') throw e; }
  }
  if (sst.isDirectory()) {
    if (r.action === 'new') await fsp.mkdir(r.dst);
    ctx.add(0, true);
    const mine = [];
    let complete = true;
    for (const n of await fsp.readdir(src)) {
      try { if (!(await moveTree(path.join(src, n), path.join(r.dst, n), ctx, opts, mine, sameDev))) complete = false; }
      catch (e) { if (e.code === 'ECANCEL' || ctx.signal.aborted) { pairs.push(...mine); throw e; } complete = false; ctx.error(path.join(src, n), e, path.join(src, n), r.dst); }
    }
    if (complete) { try { await fsp.rmdir(src); } catch (e) { complete = false; ctx.error(src, new FmError(`Verschoben, aber Ordner nicht gelöscht: ${errText(e, src)}`)); } }
    await fsp.utimes(r.dst, sst.atime, sst.mtime).catch(() => {});
    if (complete && r.action === 'new') pairs.push({ from: src, to: r.dst }); else pairs.push(...mine);
    return complete;
  }
  if (r.action === 'overwrite' && sst.isSymbolicLink()) await removeTree(r.dst);
  if (sst.isSymbolicLink()) await copyLink(src, r.dst);
  else await copyFileStream(src, r.dst, sst, ctx, opts);
  try { await fsp.unlink(src); } catch (e) { ctx.error(src, new FmError(`Kopiert, aber Quelle nicht gelöscht: ${errText(e, src)}`)); ctx.add(0, true); return false; }
  pairs.push({ from: src, to: r.dst });
  ctx.add(0, true);
  return true;
}

async function sameFolder(a, b) {
  const fold = (p) => (WIN || process.platform === 'darwin' ? p.toLowerCase() : p);
  if (fold(a) === fold(b)) return true;
  try { const [x, y] = await Promise.all([fsp.stat(a), fsp.stat(b)]); return !!x.ino && x.ino === y.ino && x.dev === y.dev; } catch { return false; }
}

function isDriveRoot(p) {
  const strip = (x) => x.replace(/[\\/]+$/, '');
  if (strip(path.parse(p).root) === strip(p) || p === path.parse(p).root) return true;
  return WIN && /^\\\\(\?\\UNC\\)?[^\\]+\\[^\\]+\\?$/i.test(p);
}

async function isMount(p) {
  try {
    const st = await fsp.lstat(p);
    if (st.isSymbolicLink() || !st.isDirectory()) return false;
    return st.dev !== (await fsp.stat(path.dirname(p))).dev;
  } catch { return false; }
}

async function sameDevice(a, b) { try { return (await fsp.stat(a)).dev === (await fsp.stat(b)).dev; } catch { return false; } }

function checkTargets(sources, dest) {
  for (const s of sources) {
    if (isInside(s, dest)) throw new FmError(`„${path.basename(s)}“ kann nicht in sich selbst kopiert oder verschoben werden`, 'ESELF');
  }
}

async function freeSpace(dir) { try { const s = await fsp.statfs(dir); return Number(s.bavail) * Number(s.bsize); } catch { return Infinity; } }

function makeOps(queue, { shell }) {
  const H = queue.history;
  const norm = (list) => { if (!Array.isArray(list) || !list.length) throw new FmError('Nichts ausgewählt'); return [...new Set(list.map((p) => absPath(p)))]; };
  const pol = (p) => (POLICIES.includes(p) ? p : 'ask');

  function copy(sources, dest, o = {}) {
    const src = norm(sources), d = absPath(dest, 'Ziel');
    checkTargets(src, d);
    const opts = { policy: pol(o.policy), verify: !!o.verify };
    const title = `${src.length === 1 ? `„${path.basename(src[0])}“` : `${src.length} Elemente`} kopieren nach ${path.basename(d) || d}`;
    return queue.add('kopieren', title, async (ctx) => {
      const st = await lst(d);
      if (!st || !st.isDirectory()) throw new FmError(`Zielordner gibt es nicht: ${d}`, 'ENOENT');
      const { bytes } = await measure(src, ctx);
      if (bytes > (await freeSpace(d))) throw new FmError(`Zu wenig Platz auf dem Ziel (${(bytes / 1e9).toFixed(2)} GB nötig)`, 'ENOSPC');
      const created = [];
      try {
      for (const s of src) {
        try {
          const same = await sameFolder(path.dirname(s), d);
          let t = path.join(d, path.basename(s));
          if (same) { const names = new Set(await fsp.readdir(d)); t = path.join(d, uniqueName(path.basename(s).replace(/(\.[^.]+)?$/, ' - Kopie$1'), (n) => names.has(n))); }
          await copyTree(s, t, ctx, opts, created);
        } catch (e) { if (e.code === 'ECANCEL' || ctx.signal.aborted) throw e; ctx.error(s, e, s); }
      }
      } catch (e) { if (created.length) H.add({ kind: 'kopieren', title: title + ' (abgebrochen)', undo: { type: 'trash', paths: created }, count: created.length }); throw e; }
      H.add({ kind: 'kopieren', title, undo: created.length ? { type: 'trash', paths: created } : null, count: created.length });
      return { created };
    }, { dest: d, retry: (failed, to) => copy(failed, to || d, o) });
  }

  function move(sources, dest, o = {}) {
    const src = norm(sources), d = absPath(dest, 'Ziel');
    checkTargets(src, d);
    const opts = { policy: pol(o.policy), verify: o.verify !== false };
    const title = `${src.length === 1 ? `„${path.basename(src[0])}“` : `${src.length} Elemente`} verschieben nach ${path.basename(d) || d}`;
    const saveMove = (pairs) => H.add({ kind: 'verschieben', title, undo: pairs.length ? { type: 'move-back', pairs } : null, count: pairs.length });
    return queue.add('verschieben', title, async (ctx) => {
      const st = await lst(d);
      if (!st || !st.isDirectory()) throw new FmError(`Zielordner gibt es nicht: ${d}`, 'ENOENT');
      const pairs = [];
      const later = [];
      ctx.setTotal(0, src.length);
      for (const s of src) {
        ctx.check();
        if (await sameFolder(path.dirname(s), d)) { ctx.add(0, true); continue; }
        if (!(await lst(s))) { ctx.error(s, new FmError(`Nicht gefunden: ${s}`), s); continue; }
        if (!(await sameDevice(s, d))) { later.push(s); continue; }
        try { await moveTree(s, path.join(d, path.basename(s)), ctx, opts, pairs, true); }
        catch (e) { if (e.code === 'ECANCEL' || ctx.signal.aborted) { saveMove(pairs); throw e; } ctx.error(s, e, s); }
      }
      if (later.length) {
        const { bytes } = await measure(later, ctx, { bytes: ctx.op.bytesDone, files: ctx.op.filesDone });
        if (bytes - ctx.op.bytesDone > (await freeSpace(d))) { saveMove(pairs); throw new FmError('Zu wenig Platz auf dem Ziel', 'ENOSPC'); }
        for (const s of later) {
          try { await moveTree(s, path.join(d, path.basename(s)), ctx, opts, pairs, false); }
          catch (e) { if (e.code === 'ECANCEL' || ctx.signal.aborted) { saveMove(pairs); throw e; } ctx.error(s, e, s); }
        }
      }
      saveMove(pairs);
      return { pairs };
    }, { dest: d, retry: (failed, to) => move(failed, to || d, o) });
  }

  function trash(paths) {
    const src = norm(paths);
    const title = `${src.length === 1 ? `„${path.basename(src[0])}“` : `${src.length} Elemente`} in den Papierkorb`;
    return queue.add('papierkorb', title, async (ctx) => {
      ctx.setTotal(0, src.length);
      const ok = [];
      for (const p of src) {
        ctx.check(); ctx.cur(p);
        try { await shell.trashItem(p); ok.push(p); }
        catch (e) { ctx.error(p, new FmError(`Papierkorb nicht möglich (${errText(e)}). Auf Netzlaufwerken und USB-Sticks gibt es oft keinen Papierkorb: endgültig löschen verwenden.`, 'ENOTRASH'), p); }
        ctx.add(0, true);
      }
      H.add({ kind: 'papierkorb', title, undo: null, note: 'Wiederherstellen über den Windows-Papierkorb', count: ok.length });
      return { trashed: ok };
    }, { retry: (failed) => trash(failed) });
  }

  function remove(paths, confirmed) {
    if (confirmed !== true) throw new FmError('Endgültiges Löschen muss bestätigt werden', 'ECONFIRM');
    const src = norm(paths);
    for (const p of src) if (isDriveRoot(p)) throw new FmError('Ein ganzes Laufwerk kann nicht gelöscht werden', 'EROOT');
    const title = `${src.length === 1 ? `„${path.basename(src[0])}“` : `${src.length} Elemente`} endgültig löschen`;
    return queue.add('löschen', title, async (ctx) => {
      for (const p of src) if (await isMount(p)) throw new FmError(`„${p}“ ist ein eingebundenes Laufwerk und wird nicht gelöscht`, 'EROOT');
      await measure(src, ctx);
      for (const p of src) {
        ctx.cur(p);
        try { await removeTree(p, ctx); } catch (e) { if (e.code === 'ECANCEL' || ctx.signal.aborted) throw e; ctx.error(p, e, p); }
      }
      H.add({ kind: 'löschen', title, undo: null, note: 'Endgültig gelöscht, nicht rückgängig zu machen', count: src.length });
    }, { retry: (failed) => remove(failed, true) });
  }

  function extract(file, dest, o = {}) {
    const f = absPath(file, 'Archiv'), d = absPath(dest, 'Ziel');
    const names = Array.isArray(o.entries) && o.entries.length ? o.entries.map(String) : null;
    const policy = pol(o.policy);
    const title = `„${path.basename(f)}“ entpacken nach ${path.basename(d) || d}`;
    return queue.add('entpacken', title, async (ctx) => {
      await fsp.mkdir(d, { recursive: true });
      const kind = archive.KIND(f);
      const created = [];
      if (kind === 'zip') {
        const { entries } = await zip.list(f);
        const pick = names ? entries.filter((e) => names.some((n) => e.name === n || e.name.startsWith(n + '/'))) : entries;
        const strip = o.stripPrefix ? String(o.stripPrefix).replace(/\/+$/, '') + '/' : '';
        const need = pick.reduce((a, e) => a + (e.dir ? 0 : e.size), 0);
        if (need > (await freeSpace(d))) throw new FmError(`Zu wenig Platz zum Entpacken (${(need / 1e9).toFixed(2)} GB nötig)`, 'ENOSPC');
        ctx.setTotal(need, pick.length);
        try {
        for (const e of pick) {
          ctx.check();
          const rel = strip && e.name.startsWith(strip) ? e.name.slice(strip.length) : e.name;
          if (!rel) continue;
          let t;
          try { t = safeRelJoin(d, rel); } catch (err) { ctx.error(e.name, err); continue; }
          ctx.cur(e.name);
          try {
            if (e.dir) { await fsp.mkdir(t, { recursive: true }); ctx.add(0, true); continue; }
            if (e.link) { ctx.error(e.name, new FmError(`Verknüpfung im Archiv nicht entpackt: ${e.name}`)); continue; }
            await fsp.mkdir(path.dirname(t), { recursive: true });
            const fake = { isDirectory: () => false, size: e.size, mtimeMs: e.mtime };
            const r = await resolveConflict(e.name, t, fake, ctx, policy);
            if (r.action === 'skip') { ctx.add(e.size, true); continue; }
            const tmp = path.join(path.dirname(r.dst), `.openfile-part-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`);
            const parts = await zip.entryStream(f, e);
            const counter = new Transform({ transform(c, _e, cb) { if (ctx.signal.aborted) return cb(new FmError('Abgebrochen', 'ECANCEL')); ctx.add(c.length); cb(null, c); } });
            try { await pipeline(...parts, counter, fs.createWriteStream(tmp, { flags: 'wx' })); await fsp.rename(tmp, r.dst); }
            catch (err) { await fsp.rm(tmp, { force: true }).catch(() => {}); throw err; }
            if (e.mtime) await fsp.utimes(r.dst, new Date(), new Date(e.mtime)).catch(() => {});
            if (r.action === 'new') created.push(r.dst);
            ctx.add(0, true);
          } catch (err) { if (err.code === 'ECANCEL' || ctx.signal.aborted) throw err; ctx.error(e.name, err); }
        }
        } finally { if (ctx.signal.aborted && created.length) H.add({ kind: 'entpacken', title: title + ' (abgebrochen)', undo: { type: 'trash', paths: created }, count: created.length }); }
      } else {
        const stage = await fsp.mkdtemp(path.join(d, '.openfile-entpacken-'));
        try {
          ctx.cur(path.basename(f)); ctx.setTotal(0, 1);
          await archive.extractExternal(f, stage, names, ctx.signal);
          const top = await fsp.readdir(stage);
          for (const n of top) {
            const r = await resolveConflict(path.join(stage, n), path.join(d, n), await fsp.lstat(path.join(stage, n)), ctx, policy);
            if (r.action === 'skip') continue;
            if (r.action === 'merge') { await copyTree(path.join(stage, n), r.dst, ctx, { policy, verify: false }, created); continue; }
            if (r.action === 'overwrite') await removeTree(r.dst);
            await fsp.rename(path.join(stage, n), r.dst); created.push(r.dst);
          }
          ctx.add(0, true);
        } finally { await fsp.rm(stage, { recursive: true, force: true }).catch(() => {}); }
      }
      H.add({ kind: 'entpacken', title, undo: created.length ? { type: 'trash', paths: created } : null, count: created.length });
      return { created };
    }, { dest: d });
  }

  function compress(sources, out, o = {}) {
    const src = norm(sources);
    const target = absPath(out, 'Archiv');
    const format = ['zip', '7z', 'tar'].includes(o.format) ? o.format : 'zip';
    childOf(path.dirname(target), path.basename(target));
    const title = `${src.length === 1 ? `„${path.basename(src[0])}“` : `${src.length} Elemente`} packen als ${path.basename(target)}`;
    return queue.add('packen', title, async (ctx) => {
      if (await lst(target)) throw new FmError(`„${path.basename(target)}“ gibt es schon`, 'EEXIST');
      if (format !== 'zip') {
        try { await archive.create(target, src, { format, signal: ctx.signal }); } catch (e) { await fsp.rm(target, { force: true }).catch(() => {}); throw e; }
        H.add({ kind: 'packen', title, undo: { type: 'trash', paths: [target] }, count: 1 }); return { file: target }; }
      await measure(src, ctx);
      const w = await zip.ZipWriter.create(target);
      try {
        const stack = src.map((s) => ({ p: s, rel: path.basename(s) }));
        for (let qi = 0; qi < stack.length; qi++) {
          ctx.check();
          const { p, rel } = stack[qi];
          const st = await lst(p);
          if (!st) continue;
          ctx.cur(p);
          if (st.isSymbolicLink()) { ctx.error(p, new FmError(`Verknüpfung übersprungen: ${p}`)); ctx.add(0, true); continue; }
          if (p === target) { ctx.add(0, true); continue; }
          if (st.isDirectory()) {
            await w.addDir(rel.replace(/\\/g, '/'), st.mtimeMs);
            ctx.add(0, true);
            try { for (const n of (await fsp.readdir(p)).sort()) stack.push({ p: path.join(p, n), rel: rel + '/' + n }); } catch (e) { ctx.error(p, e, p); }
            continue;
          }
          try { await w.addFile(rel.replace(/\\/g, '/'), p, { size: st.size, mtime: st.mtimeMs, level: o.level ?? 6, signal: ctx.signal, onBytes: (n) => ctx.add(n) }); ctx.add(0, true); }
          catch (e) { if (e.code === 'ECANCEL' || ctx.signal.aborted) throw e; ctx.error(p, e); throw e; }
        }
        await w.close();
      } catch (e) { await w.abort(); await fsp.rm(target, { force: true }).catch(() => {}); throw e; }
      H.add({ kind: 'packen', title, undo: { type: 'trash', paths: [target] }, count: 1 });
      return { file: target };
    }, { dest: path.dirname(target) });
  }

  return { copy, move, trash, remove, extract, compress };
}

module.exports = { Queue, makeOps, hashFile, removeTree, copyTree, measure, POLICIES };
