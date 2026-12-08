// OpenFile: IPC-Schnittstelle (nur für das OpenFile-Fenster)
const fs = require('fs');
const fsp = fs.promises;
const path = require('path');
const crypto = require('crypto');
const { Worker } = require('worker_threads');
const { spawn } = require('child_process');
const fsops = require('./fsops.cjs');
const archive = require('./archive.cjs');
const zip = require('./zip.cjs');
const remote = require('./remote.cjs');
const { Queue, makeOps, POLICIES } = require('./queue.cjs');
const { History } = require('./history.cjs');
const media = require('./media.cjs');
const { WIN, FmError, absPath, str, errText, nameError } = require('./safe.cjs');

const DEV = process.argv.includes('--dev');
const ALLOWED = (url) => {
  try {
    const u = new URL(url);
    const okOrigin = (u.protocol === 'app:' && u.host === 'local') || (DEV && u.protocol === 'http:' && u.hostname === 'localhost' && u.port === '5173');
    return okOrigin && /^#\/app\/filemanager(\/|$|\?)/.test(u.hash);
  } catch { return false; }
};

module.exports = function register(ipcMain, { app, BrowserWindow, shell, nativeImage, dialog }) {
  const dataDir = () => path.join(app.getPath('userData'), 'OpenFile');
  const subscribers = new Set();
  const emit = (m) => { for (const wc of subscribers) if (!wc.isDestroyed()) wc.send('fm-event', m); };
  const history = new History(path.join(dataDir(), 'verlauf.jsonl'), emit);
  const queue = new Queue({ emit, history, shell });
  const ops = makeOps(queue, { shell });
  const rops = remote.makeRemoteOps(queue);
  const jobs = new Map();
  const lists = new Map();

  function startJob(sender, job, args) {
    if ([...jobs.values()].filter((j) => j.sender === sender).length >= 6) throw new FmError('Zu viele Aufträge gleichzeitig, bitte warten');
    const id = `j${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
    const w = new Worker(path.join(__dirname, 'worker.cjs'), { workerData: { job, args }, resourceLimits: { maxOldGenerationSizeMb: 2048 } });
    const t0 = Date.now();
    w.sender = sender;
    jobs.set(id, w);
    const stop = () => w.terminate();
    sender.once('destroyed', stop);
    const send = (m) => { if (!sender.isDestroyed()) sender.send('fm-event', { ...m, kind: m.type, type: 'job', id }); };
    w.on('message', (m) => { if (m.type === 'done') send({ ...m, ms: Date.now() - t0 }); else send(m); });
    w.on('error', (e) => send({ type: 'error', message: errText(e) }));
    w.on('exit', (code) => { if (!sender.isDestroyed()) sender.removeListener('destroyed', stop); if (jobs.get(id) === w) { jobs.delete(id); if (code && code !== 0) send({ type: 'cancelled' }); } });
    return id;
  }

  const roots = (list) => { if (!Array.isArray(list) || !list.length) throw new FmError('Kein Ordner gewählt'); return list.map((p) => absPath(p, 'Ordner')); };
  const indexFile = (root) => path.join(dataDir(), 'Index', crypto.createHash('sha1').update(WIN ? root.toLowerCase() : root).digest('hex').slice(0, 16) + '.idx.gz');
  const settingsFile = () => path.join(dataDir(), 'index.json');
  const readIndexList = () => { try { return JSON.parse(fs.readFileSync(settingsFile(), 'utf8')); } catch { return []; } };

  const API = {
    async init(e) { subscribers.add(e.sender); e.sender.once('destroyed', () => subscribers.delete(e.sender)); return { ...(await fsops.places(app)), archive: archive.capabilities(), sftp: !!remote.sshTool(), ops: queue.list(), policies: POLICIES, dataDir: dataDir() }; },
    drives: () => fsops.drives(true),
    listStart(e, dir, opts = {}) {
      const id = `l${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
      const ac = new AbortController();
      lists.set(id, ac);
      const t0 = Date.now();
      const sender = e.sender;
      const send = (m) => { if (!sender.isDestroyed()) sender.send('fm-event', { type: 'list', id, ...m }); };
      fsops.listDir(String(dir), { chunk: Math.min(Math.max(+opts.chunk || 2000, 100), 20000), signal: ac.signal, onChunk: (items) => send({ items }) })
        .then((r) => send({ done: true, total: r.total, dir: r.dir, ms: Date.now() - t0 }), (err) => send({ done: true, error: err instanceof FmError ? err.message : errText(err, dir), code: err.code }))
        .finally(() => lists.delete(id));
      return id;
    },
    listCancel(_e, id) { lists.get(String(id))?.abort(); return true; },
    props: (_e, p) => fsops.props(p),
    mkdir: async (_e, dir, name) => { const t = await fsops.mkdir(dir, name); history.add({ kind: 'neuer Ordner', title: `Ordner „${name}“ angelegt`, undo: { type: 'remove-created', paths: [t] }, count: 1 }); return t; },
    newFile: async (_e, dir, name) => { const t = await fsops.newFile(dir, name); history.add({ kind: 'neue Datei', title: `Datei „${name}“ angelegt`, undo: { type: 'remove-created', paths: [t] }, count: 1 }); return t; },
    rename: async (_e, p, name) => { const t = await fsops.rename(p, name); history.add({ kind: 'umbenennen', title: `„${path.basename(absPath(p))}“ → „${name}“`, undo: { type: 'rename-back', pairs: [{ from: absPath(p), to: t }] }, count: 1 }); return t; },
    renameMany: async (_e, pairs) => {
      if (!Array.isArray(pairs) || !pairs.length) throw new FmError('Nichts umzubenennen');
      const done = await fsops.renameMany(pairs);
      if (done.length) history.add({ kind: 'umbenennen', title: `${done.length} Einträge umbenannt`, undo: { type: 'rename-back', pairs: done }, count: done.length });
      return done.length;
    },
    nameCheck: (_e, n) => nameError(n),
    read: (_e, p, o = {}) => fsops.readBytes(p, { max: Math.min(+o.max || 32 * 1048576, 512 * 1048576), offset: Math.max(0, +o.offset || 0) }),
    writeText: (_e, p, text) => fsops.writeText(p, str(text, 'Text', 64 * 1048576)),
    async thumb(_e, p, size = 160) {
      const f = absPath(p);
      if (!nativeImage.createThumbnailFromPath || (!WIN && process.platform !== 'darwin')) return null;
      try { const img = await nativeImage.createThumbnailFromPath(f, { width: Math.min(+size || 160, 512), height: Math.min(+size || 160, 512) }); return img.isEmpty() ? null : img.toDataURL(); } catch { return null; }
    },
    copy: (_e, src, dest, o) => ops.copy(src, dest, o),
    move: (_e, src, dest, o) => ops.move(src, dest, o),
    trash: (_e, paths) => ops.trash(paths),
    remove: (_e, paths, confirmed) => ops.remove(paths, confirmed),
    extract: (_e, file, dest, o) => ops.extract(file, dest, o),
    compress: (_e, src, out, o) => ops.compress(src, out, o),
    opCancel: (_e, id) => queue.cancel(String(id)),
    opDecide: (_e, id, action, all) => queue.decide(String(id), String(action), all),
    opRetry: (_e, id) => queue.retry(String(id)),
    opClear: () => { queue.clear(); return true; },
    ops: () => queue.list(),
    history: () => history.list(),
    historyClear: () => { history.clear(); return true; },
    undo: (_e, n) => history.undo(n ? +n : null, shell),
    archiveList: async (_e, f) => { const r = await archive.list(absPath(f)); return { kind: r.kind, comment: r.comment, entries: r.entries.map(({ lho, ...x }) => x) }; },
    async archiveRead(_e, f, name, max = 32 * 1048576) {
      const file = absPath(f);
      if (archive.KIND(file) !== 'zip') throw new FmError('Vorschau aus diesem Archivtyp nicht möglich, zuerst entpacken');
      const { entries } = await zip.list(file);
      const en = entries.find((x) => x.name === String(name));
      if (!en || en.dir) throw new FmError('Eintrag nicht gefunden');
      const r = await zip.readEntry(file, en, Math.min(+max, 128 * 1048576));
      return { data: new Uint8Array(r.data.buffer, r.data.byteOffset, r.data.length), truncated: r.truncated, size: en.size };
    },
    jobStart(e, job, args = {}) {
      const a = { ...args };
      switch (job) {
        case 'analyze': a.root = absPath(args.root, 'Ordner'); break;
        case 'search': a.roots = roots(args.roots); break;
        case 'dupes': a.roots = roots(args.roots); break;
        case 'compareDirs': a.left = absPath(args.left, 'Links'); a.right = absPath(args.right, 'Rechts'); break;
        case 'checksums': a.files = roots(args.files); a.algos = (args.algos || ['sha256']).filter((x) => ['md5', 'sha1', 'sha256', 'sha512', 'crc32'].includes(x)); if (!a.algos.length) throw new FmError('Kein Verfahren gewählt'); break;
        case 'compareFiles': a.a = absPath(args.a); a.b = absPath(args.b); break;
        case 'buildIndex': {
          a.root = absPath(args.root, 'Ordner'); a.file = indexFile(a.root);
          const list = readIndexList().filter((x) => x.root !== a.root); list.push({ root: a.root, file: a.file }); fs.mkdirSync(dataDir(), { recursive: true }); fs.writeFileSync(settingsFile(), JSON.stringify(list));
          break;
        }
        case 'queryIndex': a.files = readIndexList().map((x) => x.file).filter((f) => fs.existsSync(f)); a.q = args.q || {}; break;
        default: throw new FmError('Unbekannter Auftrag');
      }
      return startJob(e.sender, job, a);
    },
    jobCancel: (_e, id) => { const w = jobs.get(String(id)); if (w) { jobs.delete(String(id)); w.terminate(); } return true; },
    indexList: () => readIndexList().map((x) => { let built = 0, size = 0; try { const s = fs.statSync(x.file); built = s.mtimeMs; size = s.size; } catch { /* fehlt */ } return { root: x.root, built, size }; }),
    indexRemove: (_e, root) => { const r = absPath(root); const list = readIndexList(); const it = list.find((x) => x.root === r); if (it) fs.rmSync(it.file, { force: true }); fs.writeFileSync(settingsFile(), JSON.stringify(list.filter((x) => x.root !== r))); return true; },
    openDefault: async (_e, p) => { const f = absPath(p); const err = await shell.openPath(f); if (err) throw new FmError(err); return true; },
    showInSystem: (_e, p) => { shell.showItemInFolder(absPath(p)); return true; },
    openWith: (_e, p) => { if (!WIN) throw new FmError('„Öffnen mit“ gibt es nur unter Windows'); spawn('rundll32.exe', ['shell32.dll,OpenAs_RunDLL', absPath(p)], { detached: true, stdio: 'ignore', windowsHide: false }).unref(); return true; },
    terminalHere: (_e, dir) => {
      const d = absPath(dir, 'Ordner');
      if (WIN) spawn('cmd.exe', ['/c', 'start', '""', 'cmd.exe', '/k'], { cwd: d, detached: true, stdio: 'ignore', windowsHide: true }).unref();
      else spawn(process.env.TERMINAL || 'x-terminal-emulator', [], { cwd: d, detached: true, stdio: 'ignore' }).on('error', () => {}).unref();
      return true;
    },
    winProperties: (_e, p) => {
      if (!WIN) throw new FmError('Nur unter Windows');
      const f = absPath(p);
      const ps = `$s=New-Object -ComObject Shell.Application; $i=$s.Namespace([IO.Path]::GetDirectoryName($env:OF_PATH)).ParseName([IO.Path]::GetFileName($env:OF_PATH)); $i.InvokeVerb('properties'); Start-Sleep -Seconds 120`;
      spawn('powershell.exe', ['-NoProfile', '-STA', '-WindowStyle', 'Hidden', '-Command', ps], { env: { ...process.env, OF_PATH: f }, detached: true, stdio: 'ignore', windowsHide: true }).unref();
      return true;
    },
    chooseFolder: async (e, title) => { const w = BrowserWindow.fromWebContents(e.sender); const r = await dialog.showOpenDialog(w, { title: String(title || 'Ordner wählen'), properties: ['openDirectory', 'createDirectory'] }); return r.canceled ? null : r.filePaths[0]; },
    chooseFile: async (e, title) => { const w = BrowserWindow.fromWebContents(e.sender); const r = await dialog.showOpenDialog(w, { title: String(title || 'Datei wählen'), properties: ['openFile', 'showHiddenFiles'] }); return r.canceled ? null : r.filePaths[0]; },
    davDownload: (_e, conn, items, dir, o) => rops.davDownload(conn, (items || []).map((x) => ({ path: str(x.path, 'Pfad'), name: str(x.name, 'Name', 255), size: +x.size || 0 })), absPath(dir), o),
    davUpload: (_e, conn, dirRel, paths, o) => rops.davUpload(conn, String(dirRel || ''), paths, o),
    sftpList: (_e, c, dir) => remote.sftpList(c, dir),
    sftpMkdir: (_e, c, p) => remote.sftpMkdir(c, p),
    sftpRemove: (_e, c, p, d) => remote.sftpRemove(c, p, !!d),
    sftpRename: (_e, c, a, b) => remote.sftpRename(c, a, b),
    sftpDownload: (_e, c, items, dir, o) => rops.sftpDownload(c, (items || []).map((x) => ({ path: str(x.path), name: str(x.name, 'Name', 255), size: +x.size || 0 })), absPath(dir), o),
    sftpUpload: (_e, c, dirRel, paths, o) => rops.sftpUpload(c, String(dirRel || '/'), paths, o),
    diagnose: (_e, c) => remote.diagnose(c || {}),
    mediaUrl: (_e, p) => media.url(p),
    mediaDrop: (_e, u) => media.drop(u),
  };

  ipcMain.handle('fm', async (e, method, ...args) => {
    if (!ALLOWED(e.senderFrame?.url || '') || e.senderFrame?.parent) throw new Error('OpenFile: nicht erlaubt');
    if (typeof method !== 'string' || !Object.prototype.hasOwnProperty.call(API, method)) throw new Error('OpenFile: unbekannte Funktion');
    try { return await API[method](e, ...args); }
    catch (err) { throw new Error(err instanceof FmError ? err.message : errText(err)); }
  });

  return { API, queue, history, ALLOWED };
};
module.exports.ALLOWED = ALLOWED;
