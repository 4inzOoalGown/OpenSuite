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
// 3D auch ohne Grafiktreiber
app.commandLine.appendSwitch('enable-unsafe-swiftshader');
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
  board: ['Platinenhalter', 1500, 940], route: ['Trassenplaner', 1560, 960], site: ['Baustelle', 1400, 900], knx: ['KNX-Studio', 1400, 900], trainer: ['Prüfungstrainer', 1200, 900],
  notes: ['Notizen', 1100, 760], checklist: ['Projekt-Checklisten', 1300, 860], photos: ['Baustellenfotos', 1300, 860], net: ['Netzwerk', 1300, 860], speech: ['Sprache zu Text', 1200, 840],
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

// Open-Apps (alle in OpenApps.exe)
const openApps = require('./apps.cjs')({ app, onChange: () => notify() });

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

const programList = () => [...Object.entries(PROGRAMS).map(([id, p]) => ({ id, title: p.title, version: p.version || null, running: running.has(id) })), ...openApps.list()];
const notify = () => { for (const w of BrowserWindow.getAllWindows()) if (!w.isDestroyed()) w.webContents.send('programs-changed', programList()); };

function launch(id, theme) {
  if (openApps.has(id)) return openApps.launch(id, theme);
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
  // nach dem Neustart als Administrator direkt das Programm öffnen
  const openArg = process.argv.find((a) => a.startsWith('--open='));
  if (openArg && (PROGRAMS[openArg.slice(7)] || openApps.has(openArg.slice(7)))) launcher.webContents.once('did-finish-load', () => launch(openArg.slice(7)));
}

if (!DEV && !SELFTEST && !REPORT && !process.argv.includes('--no-lock') && !app.requestSingleInstanceLock()) app.quit();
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
require('./system.cjs').extra(ipcMain, { app });
require('./usb.cjs')(ipcMain, { app });
require('./photos.cjs')(ipcMain);
require('./net.cjs')(ipcMain);
require('./backup.cjs')(ipcMain, { app });
require('./update.cjs')(ipcMain, { app });
require('./storage.cjs')(ipcMain, { BrowserWindow, dialog, shell });

// ---------- Launcher ----------
ipcMain.handle('programs', () => programList());
ipcMain.handle('launch', (_e, id, theme) => { const r = launch(String(id), theme); return { id: r.id, already: r.already }; });
ipcMain.handle('show-launcher', () => { if (!launcher) createLauncher(); else { if (launcher.isMinimized()) launcher.restore(); launcher.focus(); } });
// Ordner neben dem OpenSuite-Ordner (auf dem Stick meist das Laufwerk selbst)
const stickDir = () => (app.isPackaged ? path.dirname(path.dirname(process.execPath)) : null);
ipcMain.handle('suite-info', () => ({ portable: portableDir, dataDir: app.getPath('userData'), electron: process.versions.electron, stickDir: stickDir() }));

// ---------- ffmpeg ----------
let ffCache = null;
function ffmpegPath() {
  if (ffCache && fs.existsSync(ffCache)) return ffCache;
  const p = require('ffmpeg-static');
  let exe = p ? p.replace('app.asar', 'app.asar.unpacked') : 'ffmpeg';
  // Windows startet keine Programme mit Pfaden über 260 Zeichen: dann eine Kopie im Temp-Ordner
  if (exe.length > 240 && fs.existsSync(exe)) {
    const tmp = path.join(os.tmpdir(), 'opensuite-ffmpeg', 'ffmpeg.exe');
    try { if (!fs.existsSync(tmp) || fs.statSync(tmp).size !== fs.statSync(exe).size) { fs.mkdirSync(path.dirname(tmp), { recursive: true }); fs.copyFileSync(exe, tmp); } exe = tmp; } catch { /* Original versuchen */ }
  }
  return (ffCache = exe);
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
      p.on('error', (err) => { jobs.delete(id); reject(new Error('ffmpeg konnte nicht gestartet werden: ' + err.message)); });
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
// ---------- 3D-Scan aus Fotos ----------
// COLMAP (CPU-Version für jeden PC, CUDA-Version für NVIDIA) und OpenMVS (dichtes Netz ohne NVIDIA).
// Fertige App: resources/colmap, resources/colmap-cuda, resources/openmvs. Entwicklung: vendor/…
// Windows lädt DLLs nicht aus sehr langen Pfaden: dann eine Kopie im Temp-Ordner verwenden.
function toolDir(name, devRel, exe) {
  let src = app.isPackaged ? path.join(process.resourcesPath, name) : path.join(ROOT, 'vendor', ...devRel);
  // nachgeladene Werkzeuge liegen bei den Daten (portabel auf dem Stick)
  if (!fs.existsSync(path.join(src, exe))) src = path.join(app.getPath('userData'), 'Werkzeuge', name);
  if (!fs.existsSync(path.join(src, exe))) return null;
  if (src.length < 120) return src;
  const tmp = path.join(os.tmpdir(), 'opensuite-' + name);
  if (!fs.existsSync(path.join(tmp, exe))) fs.cpSync(src, tmp, { recursive: true });
  return tmp;
}
const colmapDir = (cuda) => toolDir(cuda ? 'colmap-cuda' : 'colmap', [cuda ? 'colmap-cuda' : 'colmap-x'], path.join('bin', 'colmap.exe'));
const mvsDir = (cuda) => (cuda ? toolDir('openmvs-cuda', ['openmvs-cuda'], 'DensifyPointCloud.exe') : toolDir('openmvs', ['openmvs', 'vc17', 'x64', 'Release'], 'DensifyPointCloud.exe'));
let nvidiaCache = null;
const hasNvidia = () => nvidiaCache ?? (nvidiaCache = new Promise((r) => require('child_process').execFile('nvidia-smi', ['-L'], { windowsHide: true, timeout: 5000 }, (err, out) => r(!err && /GPU \d/.test(String(out))))));
let scanProc = null, scanCancel = false;
function runTool(exe, args, { cwd, env = {}, onLine = () => {} } = {}) {
  return new Promise((resolve, reject) => {
    const p = spawn(exe, args, { cwd, env: { ...process.env, ...env }, windowsHide: true });
    scanProc = p;
    let tail = '';
    const on = (b) => { const t = b.toString(); tail = (tail + t).slice(-3000); t.split(/\r?\n/).forEach((l) => l.trim() && onLine(l)); };
    p.stdout.on('data', on); p.stderr.on('data', on);
    p.on('error', reject);
    p.on('close', (code) => {
      scanProc = null;
      if (scanCancel) return reject(new Error('Abgebrochen.'));
      if (code === 0) return resolve(tail);
      // OpenMVS schreibt seine Meldungen in eine Logdatei im Arbeitsordner
      let log = '';
      try {
        if (cwd) {
          const f = fs.readdirSync(cwd).filter((x) => x.startsWith(path.basename(exe, '.exe')) && x.endsWith('.log')).map((x) => path.join(cwd, x)).sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs)[0];
          if (f) log = fs.readFileSync(f, 'utf8');
        }
      } catch { /* ohne Log */ }
      const why = (tail + '\n' + log).split(/\r?\n/).filter((l) => !/Command line|initialized|MapSMtoCores/i.test(l) && /error|fail|exception|unknown option|not supported/i.test(l)).slice(-2).join(' ').replace(/\s+/g, ' ').trim();
      reject(new Error(why || `${path.basename(exe)}: Fehlercode ${code}`));
    });
  });
}
// CUDA übersetzt die Programme beim ersten Lauf für die vorhandene Grafikkarte. Eigener, grosser Zwischenspeicher
// bei den Daten, damit das nur einmal pro Grafikkarte passiert (Standard ist 256 MB und reicht für COLMAP nicht).
const colmapRun = (dir, args, onLine) => runTool(path.join(dir, 'bin', 'colmap.exe'), args, { env: {
  PATH: path.join(dir, 'bin') + ';' + process.env.PATH, QT_PLUGIN_PATH: path.join(dir, 'plugins'), QT_QPA_PLATFORM: 'offscreen',
  CUDA_CACHE_PATH: path.join(app.getPath('userData'), 'Werkzeuge', 'CUDA-Cache'), CUDA_CACHE_MAXSIZE: String(4 * 1024 ** 3),
}, onLine });
ipcMain.handle('scan-available', async () => ({ cpu: !!colmapDir(false), cuda: !!colmapDir(true) || !!mvsDir(true), mvs: !!mvsDir(false), nvidia: await hasNvidia() }));
ipcMain.handle('scan-cancel', () => { scanCancel = true; if (scanProc) scanProc.kill(); });
ipcMain.handle('scan-run', async (e, job) => {
  const cpu = colmapDir(false), cudaDir = !cpu && (await hasNvidia()) ? colmapDir(true) : null; // Kameras: Prozessor (im Test schneller als die Grafikkarte)
  if (!cpu && !cudaDir) throw new Error('COLMAP fehlt in dieser Version.');
  scanCancel = false;
  const notes = [];
  const send = (stage, pct, line) => { if (!e.sender.isDestroyed()) e.sender.send('scan-progress', { stage, pct, line }); };
  const ws = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-scan-'));
  const img = path.join(ws, 'images'); fs.mkdirSync(img);
  try {
    job.files.forEach((f, i) => {
      const name = String(i).padStart(4, '0') + '_' + path.basename(String(f.name)).replace(/[^\w.-]/g, '_');
      if (f.path && fs.existsSync(f.path)) fs.copyFileSync(f.path, path.join(img, name)); else fs.writeFileSync(path.join(img, name), Buffer.from(f.data));
      send('Fotos vorbereiten', (i + 1) / job.files.length, '');
    });
    const n = job.files.length, db = path.join(ws, 'database.db');
    const size = { schnell: 1600, normal: 2400, genau: 3200 }[job.quality] || 2400;
    // Schritt 1–3: Merkmale, Abgleich, Kameras (mit Grafikkarte, falls möglich)
    const sparseRun = async (dir, gpu) => {
      fs.rmSync(db, { force: true });
      await colmapRun(dir, ['feature_extractor', '--database_path', db, '--image_path', img, '--ImageReader.single_camera', '1', '--FeatureExtraction.use_gpu', gpu ? '1' : '0', '--FeatureExtraction.max_image_size', String(size)], (l) => { const m = l.match(/\[(\d+)\/(\d+)\]/); send(`Merkmale finden${gpu ? ' (Grafikkarte)' : ''}`, m ? +m[1] / +m[2] : -1, l); });
      const seq = job.order === 'reihenfolge' || n > 80;
      await colmapRun(dir, [seq ? 'sequential_matcher' : 'exhaustive_matcher', '--database_path', db, '--FeatureMatching.use_gpu', gpu ? '1' : '0', ...(seq ? ['--SequentialMatching.overlap', '15'] : [])], (l) => { const m = l.match(/\[(\d+)\/(\d+)/); send(`Fotos abgleichen${gpu ? ' (Grafikkarte)' : ''}`, m ? +m[1] / +m[2] : -1, l); });
    };
    let gpuOk = !!cudaDir, colmapUsed = cudaDir || cpu;
    try { await sparseRun(colmapUsed, gpuOk); }
    catch (err) {
      if (!gpuOk || scanCancel || !cpu) throw err;
      notes.push('Die Grafikkarte wurde von COLMAP nicht unterstützt, es wurde auf dem Prozessor gerechnet.');
      gpuOk = false; colmapUsed = cpu; await sparseRun(cpu, false);
    }
    const sparse = path.join(ws, 'sparse'); fs.mkdirSync(sparse);
    const seen = new Set();
    await colmapRun(colmapUsed, ['mapper', '--database_path', db, '--image_path', img, '--output_path', sparse], (l) => {
      const m = l.match(/Registering image #(\d+)/); if (m) seen.add(m[1]);
      send('Kameras bestimmen', seen.size ? Math.min(1, seen.size / n) : -1, l);
    });
    const models = fs.readdirSync(sparse).filter((d) => fs.existsSync(path.join(sparse, d, 'points3D.bin')));
    if (!models.length) throw new Error('Aus diesen Fotos liess sich kein 3D-Modell bilden. Mehr Überlappung (jedes Motiv auf 3+ Fotos), mehr Struktur, weniger spiegelnde Flächen.');
    const best = models.map((d) => ({ d, size: fs.statSync(path.join(sparse, d, 'points3D.bin')).size })).sort((a, b) => b.size - a.size)[0].d;
    let reg = 0;
    try { reg = Number(fs.readFileSync(path.join(sparse, best, 'images.bin')).readBigUInt64LE(0)); } catch { reg = seen.size; }

    const outDir = path.join(app.getPath('userData'), '3D-Scans', `${String(job.name || 'Scan').replace(/[<>:"/\\|?*]/g, '_')} ${new Date().toISOString().slice(0, 16).replace(/[:T]/g, '-')}`);
    fs.mkdirSync(outDir, { recursive: true });
    const result = { dir: outDir, registered: reg, total: n, models: models.length, method: '', notes, cloud: null, mesh: null };

    if (job.mode !== 'netz') {
      const ply = path.join(outDir, 'punktwolke.ply');
      await colmapRun(colmapUsed, ['model_converter', '--input_path', path.join(sparse, best), '--output_path', ply, '--output_type', 'PLY'], () => send('Speichern', -1, ''));
      result.cloud = new Uint8Array(fs.readFileSync(ply)); result.method = 'Punktwolke (COLMAP)';
      return result;
    }
    // Dichtes Netz: Bilder entzerren …
    const dense = path.join(ws, 'dense');
    await colmapRun(colmapUsed, ['image_undistorter', '--image_path', img, '--input_path', path.join(sparse, best), '--output_path', dense, '--output_type', 'COLMAP', '--max_image_size', String(size)], (l) => send('Bilder entzerren', -1, l));
    // … dann OpenMVS: dichte Punktwolke, Netz, Textur. Mit NVIDIA die CUDA-Version (schnell), sonst Prozessor.
    const lvl = { schnell: '2', normal: '1', genau: '0' }[job.quality] || '1';
    const runMvs = async (dir, gpu) => {
      const T = (t) => path.join(dir, t + '.exe'), tt = Date.now(), lap = (w) => job.timing && notes.push(`${w} ${Math.round((Date.now() - tt) / 1000)} s`);
      for (const f of fs.readdirSync(dense)) if (/^(scene|modell_textur)/.test(f)) fs.rmSync(path.join(dense, f), { recursive: true, force: true });
      send('Szene vorbereiten (OpenMVS)', -1, '');
      await runTool(T('InterfaceCOLMAP'), ['-i', dense, '-o', 'scene.mvs', '--image-folder', path.join(dense, 'images'), '-w', dense], { cwd: dense });
      send(gpu ? 'Dichte Punktwolke (Grafikkarte)' : 'Dichte Punktwolke (Prozessor)', -1, gpu ? '' : 'kann einige Minuten dauern');
      await runTool(T('DensifyPointCloud'), ['-i', 'scene.mvs', '--resolution-level', lvl, '-w', dense, ...(gpu ? ['--cuda-device', '-1'] : [])], { cwd: dense });
      lap('Dichte Wolke');
      send('Netz erzeugen', -1, '');
      await runTool(T('ReconstructMesh'), ['-i', 'scene_dense.mvs', '-w', dense], { cwd: dense });
      lap('Netz');
      const meshPly = ['scene_dense_mesh.ply', 'scene_mesh.ply'].map((f) => path.join(dense, f)).find((f) => fs.existsSync(f));
      if (!meshPly) throw new Error('OpenMVS hat kein Netz erzeugt.');
      fs.copyFileSync(meshPly, path.join(outDir, 'netz.ply'));
      const cloudPly = path.join(dense, 'scene_dense.ply');
      if (fs.existsSync(cloudPly)) fs.copyFileSync(cloudPly, path.join(outDir, 'punktwolke.ply'));
      try {
        send('Textur', -1, '');
        await runTool(T('TextureMesh'), ['-i', 'scene_dense.mvs', '-m', path.basename(meshPly), '--export-type', 'obj', '-o', 'modell_textur.mvs', '-w', dense], { cwd: dense });
        for (const f of fs.readdirSync(dense)) if (/^modell_textur.*\.(obj|mtl|png|jpg)$/i.test(f)) fs.copyFileSync(path.join(dense, f), path.join(outDir, f));
        lap('Textur');
      } catch (err) { if (scanCancel) throw err; notes.push('Textur konnte nicht berechnet werden.'); }
    };
    const mvsGpu = (await hasNvidia()) && job.gpu !== false ? mvsDir(true) : null, mvsCpu = mvsDir(false);
    if (!mvsGpu && !mvsCpu) throw new Error('Für ein dichtes Netz fehlt OpenMVS in dieser Version.');
    let done = false;
    if (mvsGpu) {
      try { await runMvs(mvsGpu, true); result.method = 'Dichtes Netz (OpenMVS mit Grafikkarte)'; done = true; }
      catch (err) { if (scanCancel || !mvsCpu) throw err; notes.push(/named symbol|no kernel image|compute capability/i.test(String(err.message)) ? 'Diese Grafikkarte ist neuer als die mitgelieferte OpenMVS-Version, deshalb wurde auf dem Prozessor gerechnet.' : 'Auf der Grafikkarte ging es nicht (' + String(err.message || err).slice(0, 100) + '), es wurde auf dem Prozessor gerechnet.'); }
    }
    if (!done) { await runMvs(mvsCpu, false); result.method = 'Dichtes Netz (OpenMVS, Prozessor)'; }
    const np = path.join(outDir, 'netz.ply'), cp = path.join(outDir, 'punktwolke.ply');
    result.mesh = fs.existsSync(np) ? new Uint8Array(fs.readFileSync(np)) : null;
    result.cloud = fs.existsSync(cp) && fs.statSync(cp).size < 400e6 ? new Uint8Array(fs.readFileSync(cp)) : null;
    return result;
  } finally {
    if (process.env.OS_KEEP_SCAN) console.log('Arbeitsordner: ' + ws); else try { fs.rmSync(ws, { recursive: true, force: true }); } catch { /* bleibt im Temp */ }
  }
});

// Sprache zu Text (whisper.cpp)
require('./speech.cjs')(ipcMain, { app, ROOT, toolDir, ffmpegPath: () => ffmpegPath() });
require('./llm.cjs')(ipcMain, { app, ROOT, toolDir });
require('./dwg.cjs')(ipcMain, { toolDir });
require('./knx.cjs')(ipcMain, { BrowserWindow });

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
