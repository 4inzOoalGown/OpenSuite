// Daten sichern und wiederherstellen: Einstellungen (localStorage), Leuchtenbibliothek, optional 3D-Scans.
// ZIP über das Windows-eigene tar (bsdtar), ohne Zusatzprogramme.
const fs = require('fs');
const path = require('path');
const os = require('os');
const { execFile } = require('child_process');

const TAR = path.join(process.env.SystemRoot || 'C:/Windows', 'System32', 'tar.exe');
const tar = (args, cwd) => new Promise((res, rej) => execFile(TAR, args, { cwd, windowsHide: true, maxBuffer: 1 << 26 }, (e) => (e ? rej(e) : res())));
const FOLDERS = ['Lichtplaner', '3D-Scans'];
const dirSize = (d) => { try { return fs.readdirSync(d, { withFileTypes: true }).reduce((a, e) => a + (e.isDirectory() ? dirSize(path.join(d, e.name)) : fs.statSync(path.join(d, e.name)).size), 0); } catch { return 0; } };

module.exports = function register(ipcMain, { app }) {
  const data = () => app.getPath('userData');
  ipcMain.handle('backup-info', () => ({ scansMB: Math.round(dirSize(path.join(data(), '3D-Scans')) / 1048576), libKB: Math.round(dirSize(path.join(data(), 'Lichtplaner')) / 1024) }));
  ipcMain.handle('backup-create', async (_e, ls, opts = {}) => {
    const stage = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-sicherung-'));
    try {
      const root = path.join(stage, 'OpenSuite-Sicherung'); fs.mkdirSync(root);
      fs.writeFileSync(path.join(root, 'einstellungen.json'), ls);
      fs.writeFileSync(path.join(root, 'info.json'), JSON.stringify({ app: 'OpenSuite', version: app.getVersion(), date: new Date().toISOString(), pc: os.hostname() }, null, 1));
      for (const f of FOLDERS) { if (f === '3D-Scans' && !opts.scans) continue; const src = path.join(data(), f); if (fs.existsSync(src)) fs.cpSync(src, path.join(root, f), { recursive: true }); }
      const name = `OpenSuite-Sicherung ${new Date().toISOString().slice(0, 16).replace('T', ' ').replace(':', '-')}.zip`;
      const outDir = opts.dir || fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-zip-'));
      const zip = path.join(outDir, name);
      await tar(['-a', '-cf', zip, 'OpenSuite-Sicherung'], stage);
      return zip;
    } finally { fs.rmSync(stage, { recursive: true, force: true }); }
  });
  ipcMain.handle('backup-restore', async (_e, zip) => {
    if (!zip || !fs.existsSync(zip)) throw new Error('Sicherung nicht gefunden');
    const stage = fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-zurueck-'));
    try {
      await tar(['-xf', zip, '-C', stage]);
      const root = path.join(stage, 'OpenSuite-Sicherung');
      if (!fs.existsSync(path.join(root, 'einstellungen.json'))) throw new Error('Das ist keine OpenSuite-Sicherung.');
      for (const f of FOLDERS) { const src = path.join(root, f); if (fs.existsSync(src)) { fs.rmSync(path.join(data(), f), { recursive: true, force: true }); fs.cpSync(src, path.join(data(), f), { recursive: true }); } }
      return fs.readFileSync(path.join(root, 'einstellungen.json'), 'utf8');
    } finally { fs.rmSync(stage, { recursive: true, force: true }); }
  });
  ipcMain.handle('backup-tempdir', () => fs.mkdtempSync(path.join(os.tmpdir(), 'opensuite-dl-')));
  ipcMain.handle('choose-file', async (e, filters) => {
    const { BrowserWindow, dialog } = require('electron');
    const w = BrowserWindow.fromWebContents(e.sender);
    const r = await dialog.showOpenDialog(w, { properties: ['openFile'], filters: filters || [] });
    return r.canceled ? null : r.filePaths[0];
  });
  ipcMain.handle('app-relaunch', () => { app.relaunch({ args: process.argv.slice(1).filter((a) => !a.startsWith('--open=')) }); app.exit(0); });
};
