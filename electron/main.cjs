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
const BUILTIN = { convert: ['Dateikonverter', 1320, 880], folders: ['Ordner-Vorlagen', 1280, 840], qr: ['QR-Codes', 1240, 880] };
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
