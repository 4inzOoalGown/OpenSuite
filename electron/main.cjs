// OpenSuite – Launcher und Hauptprozess.
// Ein Electron für alle Programme: der Launcher ist ein Fenster, jedes gestartete Programm ein eigenes.
// Portabel: in der fertigen App liegen alle Daten im Ordner "Daten" neben OpenSuite.exe (USB-Stick).
const { app, BrowserWindow, ipcMain, dialog, protocol, net, Menu, shell } = require('electron');
const path = require('path');
const fs = require('fs');
const os = require('os');
const { spawn } = require('child_process');
const { pathToFileURL } = require('url');

const ROOT = path.join(__dirname, '..');
const DIST = path.join(ROOT, 'dist');
const PROGRAMS_DIR = path.join(ROOT, 'programs');
const DEV = process.argv.includes('--dev');
const SELFTEST = process.argv.includes('--selftest');
const REPORT = process.argv.includes('--report');

// ---------- Portabel: Daten neben der exe ----------
let portableDir = null;
function setupDataDir() {
  if (SELFTEST) { app.setPath('userData', path.join(app.getPath('temp'), 'opensuite-selftest')); return; }
  const arg = process.argv.find((a) => a.startsWith('--data-dir='));
  const want = arg ? arg.slice('--data-dir='.length) : app.isPackaged && !process.argv.includes('--no-portable') ? path.join(path.dirname(process.execPath), 'Daten') : null;
  if (!want) return;
  try {
    fs.mkdirSync(want, { recursive: true });
    fs.accessSync(want, fs.constants.W_OK);
    app.setPath('userData', want);
    app.setPath('sessionData', want);
    app.setPath('crashDumps', path.join(want, 'Crashpad'));
    portableDir = want;
  } catch { /* schreibgeschützter Datenträger: normaler Programmdaten-Ordner */ }
}
setupDataDir();

protocol.registerSchemesAsPrivileged([
  { scheme: 'app', privileges: { standard: true, secure: true, supportFetchAPI: true, corsEnabled: true } },
]);

// ---------- Programme ----------
// Eingebaute Programme laufen aus dist/, mitgelieferte (z. B. Lichtplaner) aus programs/<id>/app.
const readInfo = (id) => { try { return JSON.parse(fs.readFileSync(path.join(PROGRAMS_DIR, id, 'info.json'), 'utf8')); } catch { return null; } };
// Eingebaute Programme (React-Module der Suite), je ein Fenster mit #/app/<id>
const BUILTIN = {
  convert: ['Dateikonverter', 1320, 880], folders: ['Ordner-Vorlagen', 1280, 840], qr: ['QR-Codes', 1240, 880],
  print: ['3D-Druck', 1440, 900], scan: ['3D-Scanning', 1440, 900], bim: ['IFC-Modelle', 1480, 920], system: ['PC-Analyse', 1180, 820], calc: ['Berechnungen', 1280, 860], pdf: ['Dokumente', 1400, 920], storage: ['NAS & Daten', 1300, 860], cad: ['Zeichnen', 1500, 940], circuit: ['Schaltungen', 1500, 940],
};
const PROGRAMS = {};
for (const [id, [title, w, h]] of Object.entries(BUILTIN)) {
  PROGRAMS[id] = { title, url: () => (DEV ? `http://localhost:5173/#/app/${id}` : `app://local/index.html#/app/${id}`), preload: path.join(__dirname, 'preload.cjs'), w, h };
}
// Einzelne Rechen- und Planungsseiten (public/tools, siehe scripts/sync-tools.mjs)
const TOOLS_DIR = DEV ? path.join(ROOT, 'public', 'tools') : path.join(DIST, 'tools');
try {
  for (const t of JSON.parse(fs.readFileSync(path.join(TOOLS_DIR, 'tools.json'), 'utf8'))) {
    PROGRAMS[t.id] = { title: t.title, url: () => (DEV ? `http://localhost:5173/${t.file}` : `app://local/${t.file}`), w: 1320, h: 900 };
  }
} catch { /* keine Seiten dabei */ }
const luxInfo = readInfo('lux');
if (luxInfo && fs.existsSync(path.join(PROGRAMS_DIR, 'lux', 'app', 'index.html'))) {
  PROGRAMS.lux = {
    title: 'Lichtplaner', version: luxInfo.version, url: () => 'app://lux/index.html', preload: path.join(PROGRAMS_DIR, 'lux', 'electron', 'preload.cjs'),
    icon: path.join(PROGRAMS_DIR, 'lux', 'icon.png'), w: 1500, h: 920, minW: 1100, minH: 700,
  };
  // Desktop-Funktionen des Lichtplaners; die Leuchtenbibliothek liegt bei den OpenSuite-Daten (portabel auf dem Stick)
  require(path.join(PROGRAMS_DIR, 'lux', 'electron', 'ipc.cjs'))({ test: SELFTEST, libPath: path.join(app.getPath('userData'), 'Lichtplaner', 'leuchtenbibliothek.json') });
}

let launcher = null;
const running = new Map(); // id → BrowserWindow

function harden(w) {
  Menu.setApplicationMenu(null);
  w.webContents.setWindowOpenHandler(({ url }) => { if (/^https?:/.test(url)) shell.openExternal(url); return { action: 'deny' }; });
  w.webContents.on('will-navigate', (e, url) => { if (!url.startsWith('app://') && !url.startsWith('http://localhost')) e.preventDefault(); });
  w.webContents.on('before-input-event', (_e, input) => {
    if (input.type !== 'keyDown') return;
    if (input.key === 'F12') w.webContents.toggleDevTools();
    if (input.key === 'F5') w.webContents.reload();
  });
}

const programList = () => Object.entries(PROGRAMS).map(([id, p]) => ({ id, title: p.title, version: p.version || null, running: running.has(id) }));
const notify = () => { for (const w of BrowserWindow.getAllWindows()) if (!w.isDestroyed()) w.webContents.send('programs-changed', programList()); };

function launch(id) {
  const p = PROGRAMS[id];
  if (!p) throw new Error(`Unbekanntes Programm: ${id}`);
  const open = running.get(id);
  if (open && !open.isDestroyed()) { if (open.isMinimized()) open.restore(); open.show(); open.focus(); return { id, already: true }; }
  const w = new BrowserWindow({
    width: p.w, height: p.h, minWidth: p.minW || 800, minHeight: p.minH || 560, title: p.title,
    backgroundColor: '#f3f3f0', icon: p.icon || path.join(ROOT, 'build', 'icon.png'),
    ...(SELFTEST ? { show: false, skipTaskbar: true } : {}),
    webPreferences: { preload: p.preload, contextIsolation: true, nodeIntegration: false, sandbox: true },
  });
  harden(w);
  w.loadURL(p.url());
  running.set(id, w);
  w.on('closed', () => { running.delete(id); notify(); });
  notify();
  return { id, already: false, window: w };
}

function createLauncher() {
  launcher = new BrowserWindow({
    width: 1280, height: 820, minWidth: 900, minHeight: 600, title: 'OpenSuite',
    backgroundColor: '#17191c', icon: path.join(ROOT, 'build', 'icon.png'),
    ...(SELFTEST ? { show: false, skipTaskbar: true } : {}),
    webPreferences: { preload: path.join(__dirname, 'preload.cjs'), contextIsolation: true, nodeIntegration: false, sandbox: true },
  });
  harden(launcher);
  launcher.loadURL(DEV ? 'http://localhost:5173' : SELFTEST ? 'app://local/index.html?selftest#/convert' : 'app://local/index.html');
  launcher.on('closed', () => { launcher = null; });
  if (SELFTEST) require('./selftest.cjs')(launcher, { launch, running });
}

if (!DEV && !SELFTEST && !REPORT && !app.requestSingleInstanceLock()) app.quit();
app.on('second-instance', () => {
  if (!launcher) return createLauncher();
  if (launcher.isMinimized()) launcher.restore();
  launcher.focus();
});

app.whenReady().then(() => {
  if (REPORT) {
    // Prüfung der portablen Version: wohin schreibt sie, welche Programme sind dabei
    process.stdout.write(JSON.stringify({ exe: process.execPath, userData: app.getPath('userData'), portable: portableDir, programs: programList() }) + '\n');
    return app.exit(0);
  }
  protocol.handle('app', (req) => {
    const u = new URL(req.url);
    let rel = decodeURIComponent(u.pathname);
    if (!rel || rel === '/') rel = '/index.html';
    const base = u.host === 'local' ? DIST : PROGRAMS[u.host] ? path.join(PROGRAMS_DIR, u.host, 'app') : null;
    if (!base) return new Response('not found', { status: 404 });
    const file = path.normalize(path.join(base, rel));
    if (!file.startsWith(base)) return new Response('forbidden', { status: 403 });
    return net.fetch(pathToFileURL(file).toString());
  });
  createLauncher();
  app.on('activate', () => { if (!launcher) createLauncher(); });
});
app.on('window-all-closed', () => { if (process.platform !== 'darwin') app.quit(); });

// ---------- PC-Analyse ----------
require('./system.cjs')(ipcMain);
require('./storage.cjs')(ipcMain, { BrowserWindow, dialog, shell });

// ---------- Launcher ----------
ipcMain.handle('programs', () => programList());
ipcMain.handle('launch', (_e, id) => { const r = launch(String(id)); return { id: r.id, already: r.already }; });
ipcMain.handle('show-launcher', () => { if (!launcher) createLauncher(); else { if (launcher.isMinimized()) launcher.restore(); launcher.focus(); } });
// Ordner neben dem OpenSuite-Ordner (auf dem Stick meist das Laufwerk selbst)
const stickDir = () => (app.isPackaged ? path.dirname(path.dirname(process.execPath)) : null);
ipcMain.handle('suite-info', () => ({ portable: portableDir, dataDir: app.getPath('userData'), electron: process.versions.electron, stickDir: stickDir() }));

// ---------- ffmpeg ----------
function ffmpegPath() {
  const p = require('ffmpeg-static');
  return p ? p.replace('app.asar', 'app.asar.unpacked') : 'ffmpeg';
}
const jobs = new Map();
const secs = (t) => { const m = t.match(/(\d+):(\d+):(\d+(?:\.\d+)?)/); return m ? +m[1] * 3600 + +m[2] * 60 + +m[3] : 0; };
const safeExt = (e) => String(e || 'bin').replace(/[^a-z0-9]/gi, '').slice(0, 8) || 'bin';

ipcMain.handle('ffmpeg', async (e, job) => {
  const id = String(job.jobId).replace(/[^\w-]/g, '');
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-'));
  let input = job.inputPath;
  if (!input || !fs.existsSync(input)) {
    input = path.join(tmp, `in.${safeExt(job.inputExt)}`);
    fs.writeFileSync(input, Buffer.from(job.inputData));
  }
  const out = path.join(tmp, `out.${safeExt(job.outExt)}`);
  const args = ['-hide_banner', '-nostdin', '-y', '-i', input, ...job.args.map(String), out];
  try {
    await new Promise((resolve, reject) => {
      const p = spawn(ffmpegPath(), args, { windowsHide: true });
      jobs.set(id, p);
      let dur = 0, log = '';
      p.stderr.on('data', (b) => {
        const s = b.toString();
        log = (log + s).slice(-4000);
        if (!dur) { const m = s.match(/Duration: (\d+:\d+:\d+(?:\.\d+)?)/); if (m) dur = secs(m[1]); }
        const t = s.match(/time=(\d+:\d+:\d+(?:\.\d+)?)/g);
        if (t && dur && !e.sender.isDestroyed()) e.sender.send('ffmpeg-progress', job.jobId, Math.min(1, secs(t[t.length - 1]) / dur));
      });
      p.on('error', reject);
      p.on('close', (code, sig) => {
        jobs.delete(id);
        if (sig) return reject(new Error('Abgebrochen.'));
        if (code !== 0) return reject(new Error('ffmpeg: ' + (log.split('\n').filter((l) => /error|invalid|not/i.test(l)).slice(-2).join(' ') || `Fehlercode ${code}`)));
        resolve();
      });
    });
    return new Uint8Array(fs.readFileSync(out));
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
ipcMain.handle('ffmpeg-cancel', (_e, id) => { const p = jobs.get(String(id).replace(/[^\w-]/g, '')); if (p) p.kill(); });

// ---------- Dateien ----------
const winOf = (e) => BrowserWindow.fromWebContents(e.sender) || undefined;
ipcMain.handle('choose-folder', async (e) => {
  const o = { title: 'Zielordner wählen', properties: ['openDirectory', 'createDirectory'] };
  const w = winOf(e);
  const r = await (w ? dialog.showOpenDialog(w, o) : dialog.showOpenDialog(o));
  return r.canceled ? null : r.filePaths[0];
});

ipcMain.handle('save-files', async (_e, dir, files) => {
  if (!dir || !fs.existsSync(dir)) throw new Error('Zielordner existiert nicht.');
  const saved = [];
  for (const f of files) {
    const name = path.basename(String(f.name)).replace(/[<>:"/\\|?*\u0000-\u001f]/g, '_') || 'datei';
    const ext = path.extname(name), stem = name.slice(0, name.length - ext.length);
    let target = path.join(dir, name), i = 2;
    while (fs.existsSync(target)) target = path.join(dir, `${stem} (${i++})${ext}`);
    fs.writeFileSync(target, Buffer.from(f.data));
    saved.push(target);
  }
  return saved;
});

// Ordnerstruktur anlegen (Ordner-Vorlagen). Namen werden hier nochmals geprüft.
const BAD = /[<>:"\\|?*\u0000-\u001f]/;
const okName = (n) => n && n !== '.' && n !== '..' && !BAD.test(n) && !/[. ]$/.test(n) && !/^(con|prn|aux|nul|com\d|lpt\d)$/i.test(n);
ipcMain.handle('make-folders', (_e, base, root, paths) => {
  if (!base || !fs.existsSync(base) || !fs.statSync(base).isDirectory()) throw new Error('Zielort existiert nicht: ' + base);
  if (!okName(root)) throw new Error('Ungültiger Ordnername: ' + root);
  const top = path.join(base, root);
  let created = 0, existed = 0;
  for (const rel of ['', ...paths]) {
    const parts = rel ? String(rel).split('/') : [];
    if (!parts.every(okName)) throw new Error('Ungültiger Ordnername: ' + rel);
    const p = path.join(top, ...parts);
    if (!p.startsWith(top)) throw new Error('Ungültiger Pfad: ' + rel);
    if (fs.existsSync(p)) existed++; else { fs.mkdirSync(p, { recursive: true }); created++; }
  }
  return { root: top, created, existed };
});
// ---------- 3D-Scan aus Fotos (COLMAP, ohne CUDA) ----------
// COLMAP liegt in der fertigen App unter resources/colmap, in der Entwicklung unter vendor/colmap-x.
// Windows lädt die DLLs nicht aus sehr langen Pfaden: dann eine Kopie im Temp-Ordner verwenden.
function colmapDir() {
  const src = app.isPackaged ? path.join(process.resourcesPath, 'colmap') : path.join(ROOT, 'vendor', 'colmap-x');
  if (!fs.existsSync(path.join(src, 'bin', 'colmap.exe'))) return null;
  if (src.length < 120) return src;
  const tmp = path.join(os.tmpdir(), 'opensuite-colmap');
  if (!fs.existsSync(path.join(tmp, 'bin', 'colmap.exe'))) fs.cpSync(src, tmp, { recursive: true });
  return tmp;
}
let scanProc = null, scanCancel = false;
function runColmap(dir, args, onLine) {
  return new Promise((resolve, reject) => {
    const env = { ...process.env, PATH: path.join(dir, 'bin') + ';' + process.env.PATH, QT_PLUGIN_PATH: path.join(dir, 'plugins'), QT_QPA_PLATFORM: 'offscreen' };
    const p = spawn(path.join(dir, 'bin', 'colmap.exe'), args, { env, windowsHide: true });
    scanProc = p;
    let tail = '';
    const on = (b) => { const t = b.toString(); tail = (tail + t).slice(-3000); t.split(/\r?\n/).forEach((l) => l.trim() && onLine(l)); };
    p.stdout.on('data', on); p.stderr.on('data', on);
    p.on('error', reject);
    p.on('close', (code) => { scanProc = null; if (scanCancel) reject(new Error('Abgebrochen.')); else if (code !== 0) reject(new Error(tail.split(/\r?\n/).filter((l) => /error|fail|exception/i.test(l)).slice(-2).join(' ') || `COLMAP Fehlercode ${code}`)); else resolve(tail); });
  });
}
ipcMain.handle('scan-available', () => !!colmapDir());
ipcMain.handle('scan-cancel', () => { scanCancel = true; if (scanProc) scanProc.kill(); });
ipcMain.handle('scan-run', async (e, job) => {
  const dir = colmapDir();
  if (!dir) throw new Error('COLMAP fehlt in dieser Version.');
  scanCancel = false;
  const send = (stage, pct, line) => { if (!e.sender.isDestroyed()) e.sender.send('scan-progress', { stage, pct, line }); };
  const ws = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-scan-'));
  const img = path.join(ws, 'images'); fs.mkdirSync(img);
  try {
    // 1. Fotos
    job.files.forEach((f, i) => {
      const name = String(i).padStart(4, '0') + '_' + path.basename(String(f.name)).replace(/[^\w.-]/g, '_');
      if (f.path && fs.existsSync(f.path)) fs.copyFileSync(f.path, path.join(img, name)); else fs.writeFileSync(path.join(img, name), Buffer.from(f.data));
      send('Fotos vorbereiten', (i + 1) / job.files.length, '');
    });
    const n = job.files.length, db = path.join(ws, 'database.db');
    const size = { schnell: 1600, normal: 2400, genau: 3200 }[job.quality] || 2400;
    // 2. Merkmale
    await runColmap(dir, ['feature_extractor', '--database_path', db, '--image_path', img, '--ImageReader.single_camera', '1', '--FeatureExtraction.use_gpu', '0', '--FeatureExtraction.max_image_size', String(size)], (l) => {
      const m = l.match(/\[(\d+)\/(\d+)\]/); send('Merkmale finden', m ? +m[1] / +m[2] : -1, l);
    });
    // 3. Abgleichen
    const seq = job.order === 'reihenfolge' || n > 80;
    await runColmap(dir, [seq ? 'sequential_matcher' : 'exhaustive_matcher', '--database_path', db, '--FeatureMatching.use_gpu', '0', ...(seq ? ['--SequentialMatching.overlap', '15'] : [])], (l) => {
      const m = l.match(/\[(\d+)\/(\d+)/); send('Fotos abgleichen', m ? +m[1] / +m[2] : -1, l);
    });
    // 4. Rekonstruieren
    const sparse = path.join(ws, 'sparse'); fs.mkdirSync(sparse);
    const seen = new Set();
    await runColmap(dir, ['mapper', '--database_path', db, '--image_path', img, '--output_path', sparse], (l) => {
      const m = l.match(/Registering image #(\d+)/); if (m) seen.add(m[1]);
      send('3D rekonstruieren', seen.size ? Math.min(1, seen.size / n) : -1, l);
    });
    const models = fs.readdirSync(sparse).filter((d) => fs.existsSync(path.join(sparse, d, 'points3D.bin')));
    if (!models.length) throw new Error('Aus diesen Fotos liess sich kein 3D-Modell bilden. Mehr Überlappung (jedes Motiv auf 3+ Fotos), mehr Struktur, weniger spiegelnde Flächen.');
    // grösstes Teilmodell nehmen
    const best = models.map((d) => ({ d, size: fs.statSync(path.join(sparse, d, 'points3D.bin')).size })).sort((a, b) => b.size - a.size)[0].d;
    // Anzahl verwendeter Fotos steht am Anfang von images.bin (uint64)
    let reg = 0;
    try { reg = Number(fs.readFileSync(path.join(sparse, best, 'images.bin')).readBigUInt64LE(0)); } catch { reg = seen.size; }
    const ply = path.join(ws, 'modell.ply');
    await runColmap(dir, ['model_converter', '--input_path', path.join(sparse, best), '--output_path', ply, '--output_type', 'PLY'], () => send('Speichern', -1, ''));
    const outDir = path.join(app.getPath('userData'), '3D-Scans'); fs.mkdirSync(outDir, { recursive: true });
    const safe = String(job.name || 'Scan').replace(/[<>:"/\\|?*]/g, '_');
    const out = path.join(outDir, `${safe} ${new Date().toISOString().slice(0, 16).replace(/[:T]/g, '-')}.ply`);
    fs.copyFileSync(ply, out);
    return { path: out, data: new Uint8Array(fs.readFileSync(ply)), registered: reg, total: n, models: models.length };
  } finally {
    try { fs.rmSync(ws, { recursive: true, force: true }); } catch { /* bleibt im Temp */ }
  }
});

// 3D-Druck: installierte Slicer finden und ein Modell darin öffnen
function findSlicers() {
  const PF = [process.env.ProgramFiles, process.env['ProgramFiles(x86)'], process.env.LOCALAPPDATA && path.join(process.env.LOCALAPPDATA, 'Programs')].filter(Boolean);
  const want = [
    ['Bambu Studio', ['Bambu Studio/bambu-studio.exe']],
    ['OrcaSlicer', ['OrcaSlicer/orca-slicer.exe']],
    ['PrusaSlicer', ['Prusa3D/PrusaSlicer/prusa-slicer.exe', 'PrusaSlicer/prusa-slicer.exe']],
    ['Creality Print', ['Creality/Creality Print/CrealityPrint.exe']],
    ['UltiMaker Cura', null],
  ];
  const out = [];
  for (const [name, rels] of want) {
    for (const base of PF) {
      let hit = null;
      if (rels) hit = rels.map((r) => path.join(base, r)).find((f) => fs.existsSync(f));
      else { // Cura: Ordner mit Versionsnummer
        try { const d = fs.readdirSync(base).filter((n) => /^(UltiMaker|Ultimaker) Cura/i.test(n)).sort().pop(); if (d) hit = ['UltiMaker-Cura.exe', 'Ultimaker-Cura.exe'].map((e) => path.join(base, d, e)).find((f) => fs.existsSync(f)); } catch { /* kein Zugriff */ }
      }
      if (hit) { out.push({ name, exe: hit }); break; }
    }
  }
  return out;
}
ipcMain.handle('slicers', () => findSlicers().map((s) => s.name));
ipcMain.handle('open-in-slicer', (_e, slicer, fileName, data) => {
  const dir = path.join(app.getPath('userData'), '3D-Druck');
  fs.mkdirSync(dir, { recursive: true });
  const file = path.join(dir, path.basename(String(fileName)).replace(/[<>:"/\\|?*]/g, '_'));
  fs.writeFileSync(file, Buffer.from(data));
  const s = findSlicers().find((x) => x.name === slicer);
  if (s) spawn(s.exe, [file], { detached: true, stdio: 'ignore' }).unref();
  else shell.openPath(file); // Standardprogramm für .3mf
  return file;
});

ipcMain.handle('open-path', (_e, p) => { if (p && fs.existsSync(p)) shell.openPath(p); });

// HTML → PDF über den Chromium-Druck
ipcMain.handle('html-to-pdf', async (_e, html) => {
  const w = new BrowserWindow({ show: false, webPreferences: { sandbox: true, javascript: false, contextIsolation: true } });
  try {
    await w.loadURL('data:text/html;charset=utf-8;base64,' + Buffer.from(String(html), 'utf8').toString('base64'));
    const pdf = await w.webContents.printToPDF({ printBackground: true, pageSize: 'A4', margins: { marginType: 'default' } });
    return new Uint8Array(pdf);
  } finally { w.destroy(); }
});
