// OpenFile: Ordner lesen, Eigenschaften, Anlegen, Umbenennen, Laufwerke
const fs = require('fs');
const fsp = fs.promises;
const path = require('path');
const os = require('os');
const { execFile } = require('child_process');
const { Worker } = require('worker_threads');
const { WIN, FmError, absPath, childOf, safeName, errText, isInside } = require('./safe.cjs');

const run = (cmd, args, opts = {}) => new Promise((r) => execFile(cmd, args, { windowsHide: true, timeout: opts.timeout || 8000, maxBuffer: 1 << 24, encoding: opts.encoding || 'utf8', cwd: opts.cwd }, (err, out) => r({ err, out: out || '' })));

async function hiddenNames(dir) {
  if (!WIN) return null;
  const r = await run('cmd.exe', ['/d', '/s', '/c', `chcp 65001>nul & dir /a:h /b "${dir.replace(/"/g, '')}"`], { timeout: 5000 });
  if (r.err && !r.out) return new Set();
  return new Set(String(r.out).split(/\r?\n/).filter(Boolean));
}

function listDir(dir, { chunk = 2000, signal, onChunk } = {}) {
  const d = absPath(dir, 'Ordner');
  return new Promise((resolve, reject) => {
    hiddenNames(d).catch(() => null).then((hidden) => {
      if (signal?.aborted) return reject(new FmError('Abgebrochen', 'ECANCEL'));
      const w = new Worker(path.join(__dirname, 'worker.cjs'), { workerData: { job: 'list', args: { dir: d, chunk, hidden: hidden ? [...hidden] : null } } });
      const stop = () => { w.terminate(); reject(new FmError('Abgebrochen', 'ECANCEL')); };
      signal?.addEventListener('abort', stop, { once: true });
      w.on('message', (m) => {
        if (m.type === 'partial') onChunk?.(m.items);
        else if (m.type === 'done') { signal?.removeEventListener('abort', stop); resolve({ dir: d, total: m.result.total }); }
        else if (m.type === 'error') { signal?.removeEventListener('abort', stop); reject(new FmError(errText({ code: m.code || m.message }, d), m.code || m.message)); }
      });
      w.on('error', (e) => reject(new FmError(errText(e, d), e.code)));
    });
  });
}

async function props(p) {
  const f = absPath(p);
  let st;
  try { st = await fsp.lstat(f); } catch (e) { throw new FmError(errText(e, f), e.code); }
  const out = {
    path: f, name: path.basename(f) || f, dir: st.isDirectory(), link: st.isSymbolicLink(), size: st.size,
    mtime: st.mtimeMs, ctime: st.ctimeMs, atime: st.atimeMs, birth: st.birthtimeMs, mode: st.mode, uid: st.uid, gid: st.gid, dev: st.dev, ino: Number(st.ino), nlink: st.nlink,
    target: null, targetDir: false, broken: false, readonly: false, hidden: path.basename(f).startsWith('.'),
  };
  if (out.link) {
    try { out.target = await fsp.readlink(f); } catch { /* kein Ziel */ }
    try { const t = await fsp.stat(f); out.targetDir = t.isDirectory(); out.size = t.size; } catch { out.broken = true; }
  }
  try { await fsp.access(f, fs.constants.W_OK); } catch { out.readonly = true; }
  if (WIN) {
    const h = await hiddenNames(path.dirname(f)).catch(() => null);
    if (h) out.hidden = h.has(path.basename(f));
  }
  try { const s = await fsp.statfs(out.dir ? f : path.dirname(f)); out.free = Number(s.bavail) * Number(s.bsize); out.total = Number(s.blocks) * Number(s.bsize); } catch { /* unbekannt */ }
  return out;
}

async function mkdir(dir, name) {
  const t = childOf(dir, name);
  try { await fsp.mkdir(t); } catch (e) { throw new FmError(errText(e, t), e.code); }
  return t;
}

async function newFile(dir, name, content = '') {
  const t = childOf(dir, name);
  try { await fsp.writeFile(t, String(content), { flag: 'wx' }); } catch (e) { throw new FmError(errText(e, t), e.code); }
  return t;
}

async function exists(p) { try { await fsp.lstat(p); return true; } catch { return false; } }

async function rename(p, newName) {
  const f = absPath(p);
  const t = childOf(path.dirname(f), newName);
  if (t === f) return f;
  let caseOnly = t.toLowerCase() === f.toLowerCase();
  if (caseOnly) { try { const [x, y] = await Promise.all([fsp.lstat(f), fsp.lstat(t)]); caseOnly = x.ino === y.ino && x.dev === y.dev; } catch { caseOnly = false; } }
  if (!caseOnly && (await exists(t))) throw new FmError(`„${newName}“ gibt es in diesem Ordner schon`, 'EEXIST');
  try {
    if (caseOnly && WIN) { const tmp = f + `.openfile-${process.pid}-${Date.now()}`; await fsp.rename(f, tmp); await fsp.rename(tmp, t); }
    else await fsp.rename(f, t);
  } catch (e) { throw new FmError(errText(e, f), e.code); }
  return t;
}

async function renameMany(pairs) {
  const items = pairs.map((x) => { const f = absPath(x.from); return { from: f, to: childOf(path.dirname(f), x.to) }; }).filter((x) => x.from !== x.to);
  const tos = new Set();
  for (const x of items) {
    const k = WIN ? x.to.toLowerCase() : x.to;
    if (tos.has(k)) throw new FmError(`Mehrere Einträge bekämen denselben Namen: ${path.basename(x.to)}`, 'EEXIST');
    tos.add(k);
  }
  const froms = new Set(items.map((x) => (WIN ? x.from.toLowerCase() : x.from)));
  for (const x of items) if (!froms.has(WIN ? x.to.toLowerCase() : x.to) && (await exists(x.to))) throw new FmError(`„${path.basename(x.to)}“ gibt es schon`, 'EEXIST');
  const stamp = `${process.pid}-${Date.now()}`;
  const done = [];
  try {
    const tmp = [];
    for (const [i, x] of items.entries()) { const t = path.join(path.dirname(x.from), `.openfile-ren-${stamp}-${i}`); await fsp.rename(x.from, t); tmp.push({ ...x, tmp: t }); done.push({ from: x.from, cur: t }); }
    for (const x of tmp) { await fsp.rename(x.tmp, x.to); done.find((d) => d.cur === x.tmp).cur = x.to; }
  } catch (e) {
    for (const d of done.reverse()) { try { await fsp.rename(d.cur, d.from); } catch { /* bleibt */ } }
    throw new FmError(`Umbenennen abgebrochen und zurückgesetzt: ${errText(e)}`, e.code);
  }
  return items.map((x) => ({ from: x.from, to: x.to }));
}

async function readBytes(p, { max = 64 * 1048576, offset = 0 } = {}) {
  const f = absPath(p);
  let fh;
  try {
    fh = await fsp.open(f, 'r');
    const st = await fh.stat();
    if (st.isDirectory()) throw new FmError('Ist ein Ordner', 'EISDIR');
    const n = Math.max(0, Math.min(max, st.size - offset));
    const buf = Buffer.alloc(n);
    let got = 0;
    while (got < n) { const r = await fh.read(buf, got, n - got, offset + got); if (!r.bytesRead) break; got += r.bytesRead; }
    return { data: new Uint8Array(buf.buffer, buf.byteOffset, got), size: st.size, truncated: offset + got < st.size };
  } catch (e) { if (e instanceof FmError) throw e; throw new FmError(errText(e, f), e.code); } finally { await fh?.close(); }
}

async function writeText(p, text) {
  const f = absPath(p);
  const tmp = path.join(path.dirname(f), `.openfile-save-${process.pid}-${Date.now()}`);
  try { await fsp.writeFile(tmp, String(text)); await fsp.rename(tmp, f); }
  catch (e) { await fsp.rm(tmp, { force: true }).catch(() => {}); throw new FmError(errText(e, f), e.code); }
  return f;
}

let drivesCache = null;
async function places(app) {
  const home = os.homedir();
  const known = [['Desktop', 'desktop'], ['Dokumente', 'documents'], ['Downloads', 'downloads'], ['Bilder', 'pictures'], ['Musik', 'music'], ['Videos', 'videos']];
  const special = [{ name: 'Benutzerordner', path: home, icon: 'home' }];
  for (const [label, k] of known) { try { const p = app.getPath(k); if (p && fs.existsSync(p)) special.push({ name: label, path: p, icon: k }); } catch { /* fehlt */ } }
  return { special, drives: await drives(), sep: path.sep, platform: process.platform, home, temp: os.tmpdir() };
}

async function drives(force) {
  if (drivesCache && !force && Date.now() - drivesCache.t < 15000) return drivesCache.list;
  let list = [];
  if (WIN) {
    const ps = "Get-CimInstance Win32_LogicalDisk | ForEach-Object { $_.DeviceID + '|' + $_.VolumeName + '|' + $_.DriveType + '|' + $_.Size + '|' + $_.FreeSpace + '|' + $_.ProviderName }";
    const r = await run('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', `[Console]::OutputEncoding=[Text.Encoding]::UTF8; ${ps}`], { timeout: 10000 });
    const TYPES = { 2: 'usb', 3: 'disk', 4: 'net', 5: 'cd', 6: 'ram' };
    list = String(r.out).split(/\r?\n/).filter((l) => /^[A-Z]:\|/.test(l)).map((l) => { const [id, label, t, size, free, prov] = l.split('|'); return { path: id + '\\', name: label || id, letter: id, kind: TYPES[t] || 'disk', size: +size || 0, free: +free || 0, remote: prov || '' }; });
    if (!list.length) for (const L of 'CDEFGHIJKLMNOPQRSTUVWXYZ') if (fs.existsSync(`${L}:\\`)) list.push({ path: `${L}:\\`, name: `${L}:`, letter: `${L}:`, kind: 'disk', size: 0, free: 0, remote: '' });
  } else {
    const roots = ['/', ...['/media', '/mnt', '/run/media/' + os.userInfo().username, '/Volumes'].flatMap((b) => { try { return fs.readdirSync(b).map((x) => path.join(b, x)); } catch { return []; } })];
    for (const p of roots) {
      try { const s = await fsp.statfs(p); list.push({ path: p, name: p === '/' ? 'System' : path.basename(p), letter: '', kind: p === '/' ? 'disk' : 'usb', size: Number(s.blocks) * Number(s.bsize), free: Number(s.bavail) * Number(s.bsize), remote: '' }); } catch { /* nicht lesbar */ }
    }
  }
  drivesCache = { t: Date.now(), list };
  return list;
}

module.exports = { run, listDir, props, mkdir, newFile, rename, renameMany, readBytes, writeText, places, drives, exists, hiddenNames, isInside, safeName };
