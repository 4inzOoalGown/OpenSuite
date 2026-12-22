// Open-Apps: alle in einer exe, Start mit OpenApps.exe <id>
const fs = require('fs');
const path = require('path');
const { spawn, execFile } = require('child_process');
const { dialog } = require('electron');

const LIST = require('../apps/apps.json');
const EXE = process.platform === 'win32' ? 'OpenApps.exe' : 'OpenApps';

module.exports = function openApps({ app, onChange }) {
  const exe = [
    process.env.OPENAPPS_EXE,
    path.join(process.resourcesPath || '', 'openapps', EXE),
    !app.isPackaged && path.join(__dirname, '..', 'apps', 'target', 'release', EXE),
  ].find((p) => p && fs.existsSync(p));
  const running = new Map();

  // Daten der früher einzeln installierten App einmalig kopieren
  function dataDir(id) {
    const dir = path.join(app.getPath('userData'), 'Apps', id);
    if (fs.existsSync(dir)) return dir;
    const old = [process.env.LOCALAPPDATA, process.env.APPDATA].filter(Boolean).map((b) => path.join(b, `org.openecosystem.${id}`)).filter((d) => fs.existsSync(d));
    const tmp = `${dir}.neu`;
    fs.rmSync(tmp, { recursive: true, force: true });
    fs.mkdirSync(tmp, { recursive: true });
    for (const d of old.reverse()) fs.cpSync(d, tmp, { recursive: true });
    fs.renameSync(tmp, dir);
    return dir;
  }

  function launch(id, theme) {
    const p = running.get(id);
    if (p) {
      if (process.platform === 'win32') execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', `(New-Object -ComObject WScript.Shell).AppActivate(${p.pid})`], { windowsHide: true }, () => {});
      return { id, already: true };
    }
    let dir;
    try { dir = dataDir(id); } catch (e) {
      dialog.showErrorBox('OpenSuite', `Die Daten der bisherigen App konnten nicht übernommen werden. Bitte die alte App schliessen und nochmals starten.\n\n${e.message}`);
      return { id, already: false };
    }
    const env = { ...process.env, [`${id.toUpperCase()}_DATA`]: dir, WEBVIEW2_USER_DATA_FOLDER: dir, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--no-first-run' };
    const mode = { system: 'system', hell: 'light', dunkel: 'dark' }[theme];
    if (mode) env.OPENSUITE_THEME = mode;
    if (id === 'openvault') env.OPENVAULT_VAULT = path.join(dir, 'vault.ovault');
    const child = spawn(exe, [id], { env, cwd: dir, detached: true, stdio: 'ignore' });
    const done = () => { if (running.get(id) === child) { running.delete(id); onChange(); } };
    child.on('error', done);
    child.on('exit', done);
    child.unref();
    running.set(id, child);
    onChange();
    return { id, already: false };
  }

  return {
    has: (id) => !!exe && LIST.some((a) => a.id === id),
    list: () => (exe ? LIST.map((a) => ({ id: a.id, title: a.title, version: null, running: running.has(a.id) })) : []),
    launch,
    running,
  };
};
