// NAS & Daten: WebDAV (von überall, HTTPS) und Netzlaufwerke (SMB, im eigenen Netz oder über VPN).
const fs = require('fs');
const path = require('path');
const http = require('http');
const https = require('https');
const { execFile } = require('child_process');

/** Eine WebDAV-Anfrage. Body: Buffer oder Dateipfad (Upload als Stream). */
function dav(conn, method, rel, { headers = {}, body = null, bodyFile = null, toFile = null, onProgress = null, signal = null } = {}) {
  return new Promise((resolve, reject) => {
    if (signal?.aborted) return reject(new Error('Abgebrochen'));
    let base;
    try { base = new URL(conn.url.endsWith('/') ? conn.url : conn.url + '/'); } catch { return reject(new Error('Ungültige Adresse')); }
    if (!/^https?:$/.test(base.protocol)) return reject(new Error('Adresse muss mit https:// (oder http://) beginnen'));
    const target = new URL(String(rel || '').replace(/^\/+/, '').split('/').map(encodeURIComponent).join('/'), base);
    const lib = target.protocol === 'https:' ? https : http;
    const h = { ...headers };
    if (conn.user) h.Authorization = 'Basic ' + Buffer.from(`${conn.user}:${conn.pass || ''}`).toString('base64');
    let size = 0;
    if (bodyFile) { size = fs.statSync(bodyFile).size; h['Content-Length'] = size; }
    else if (body) { h['Content-Length'] = Buffer.byteLength(body); }
    const req = lib.request(target, { method, headers: h, rejectUnauthorized: !conn.insecure, timeout: 30000 }, (res) => {
      if (toFile && res.statusCode >= 200 && res.statusCode < 300) {
        const total = Number(res.headers['content-length'] || 0); let got = 0;
        const out = fs.createWriteStream(toFile);
        res.on('data', (c) => { got += c.length; onProgress?.(total ? got / total : -1); });
        res.pipe(out);
        res.on('error', reject);
        res.on('close', () => { if (!res.complete) { out.destroy(); reject(new Error(signal?.aborted ? 'Abgebrochen' : 'Verbindung unterbrochen')); } });
        out.on('finish', () => resolve({ status: res.statusCode, file: toFile, length: total }));
        out.on('error', reject);
        return;
      }
      const chunks = [];
      res.on('data', (c) => chunks.push(c));
      res.on('end', () => resolve({ status: res.statusCode, headers: res.headers, text: Buffer.concat(chunks).toString('utf8') }));
    });
    req.on('timeout', () => req.destroy(new Error('Zeitüberschreitung: NAS nicht erreichbar')));
    const onAbort = () => req.destroy(new Error('Abgebrochen'));
    signal?.addEventListener('abort', onAbort, { once: true });
    req.on('close', () => signal?.removeEventListener('abort', onAbort));
    req.on('error', (e) => reject(new Error(/CERT|SELF_SIGNED|UNABLE_TO_VERIFY/i.test(e.code || e.message) ? 'Zertifikat nicht vertrauenswürdig (selbst signiert?). Bei deinem eigenen NAS: „Zertifikat nicht prüfen“ einschalten.' : /ENOTFOUND|EAI_AGAIN/.test(e.code) ? 'Adresse nicht gefunden' : /ECONNREFUSED/.test(e.code) ? 'Verbindung abgelehnt (Port oder WebDAV nicht aktiv?)' : e.message)));
    if (bodyFile) {
      let sent = 0; const rs = fs.createReadStream(bodyFile);
      rs.on('data', (c) => { sent += c.length; onProgress?.(size ? sent / size : -1); });
      rs.on('error', (e) => req.destroy(e));
      rs.pipe(req);
    } else { if (body) req.write(body); req.end(); }
  });
}
const ok = (r, what) => { if (r.status === 401) throw new Error('Benutzername oder Passwort falsch'); if (r.status === 403) throw new Error('Keine Berechtigung'); if (r.status >= 400) throw new Error(`${what}: Fehler ${r.status}`); return r; };

const PROPFIND = '<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:displayname/><d:getcontentlength/><d:getlastmodified/><d:resourcetype/></d:prop></d:propfind>';

function netUse(args) {
  return new Promise((resolve, reject) => execFile('net', ['use', ...args], { windowsHide: true }, (err, out, errOut) => {
    if (err) reject(new Error(String(errOut || out || err.message).replace(/\s+/g, ' ').trim().slice(0, 300))); else resolve(String(out));
  }));
}

module.exports = function register(ipcMain, { BrowserWindow, dialog, shell }) {
  ipcMain.handle('dav-list', async (_e, conn, rel) => ok(await dav(conn, 'PROPFIND', rel, { headers: { Depth: '1', 'Content-Type': 'application/xml' }, body: PROPFIND }), 'Ordner lesen').text);
  ipcMain.handle('dav-mkdir', async (_e, conn, rel) => { ok(await dav(conn, 'MKCOL', rel), 'Ordner anlegen'); return true; });
  ipcMain.handle('dav-delete', async (_e, conn, rel) => { ok(await dav(conn, 'DELETE', rel), 'Löschen'); return true; });
  ipcMain.handle('dav-move', async (_e, conn, rel, dest) => {
    const base = new URL(conn.url.endsWith('/') ? conn.url : conn.url + '/');
    const to = new URL(String(dest).replace(/^\/+/, '').split('/').map(encodeURIComponent).join('/'), base).toString();
    ok(await dav(conn, 'MOVE', rel, { headers: { Destination: to, Overwrite: 'F' } }), 'Umbenennen'); return true;
  });
  ipcMain.handle('dav-download', async (e, conn, items, dir) => {
    if (!dir) {
      const w = BrowserWindow.fromWebContents(e.sender);
      const r = await dialog.showOpenDialog(w, { title: 'Herunterladen nach …', properties: ['openDirectory', 'createDirectory'] });
      if (r.canceled) return null; dir = r.filePaths[0];
    }
    const saved = [];
    for (const [i, it] of items.entries()) {
      let target = path.join(dir, path.basename(it.name).replace(/[<>:"/\\|?*]/g, '_')), k = 2;
      const ext = path.extname(target), stem = target.slice(0, target.length - ext.length);
      while (fs.existsSync(target)) target = `${stem} (${k++})${ext}`;
      ok(await dav(conn, 'GET', it.path, { toFile: target, onProgress: (p) => !e.sender.isDestroyed() && e.sender.send('dav-progress', { i, n: items.length, name: it.name, p }) }), 'Herunterladen');
      saved.push(target);
    }
    if (!process.argv.includes('--selftest')) shell.showItemInFolder(saved[saved.length - 1]);
    return saved;
  });
  ipcMain.handle('dav-upload', async (e, conn, dirRel, files) => {
    for (const [i, f] of files.entries()) {
      const rel = (dirRel.replace(/\/+$/, '') + '/' + path.basename(f.name)).replace(/^\/+/, '');
      if (f.path && fs.existsSync(f.path)) ok(await dav(conn, 'PUT', rel, { bodyFile: f.path, onProgress: (p) => !e.sender.isDestroyed() && e.sender.send('dav-progress', { i, n: files.length, name: f.name, p }) }), 'Hochladen');
      else ok(await dav(conn, 'PUT', rel, { body: Buffer.from(f.data) }), 'Hochladen');
    }
    return true;
  });
  // Netzlaufwerk (SMB): freien Laufwerksbuchstaben verbinden, nicht dauerhaft
  ipcMain.handle('smb-connect', async (_e, share, user, pass) => {
    if (!/^\\\\[^\\]+\\[^\\]+/.test(share)) throw new Error('Freigabe im Format \\\\NAS\\Ordner angeben');
    const args = ['*', share];
    if (user) { args.push(pass || '', `/user:${user}`); }
    args.push('/persistent:no');
    const out = await netUse(args);
    const m = out.match(/\b([A-Z]):/);
    return m ? m[1] + ':' : null;
  });
  ipcMain.handle('smb-list', async () => {
    const out = await netUse([]).catch(() => '');
    return out.split(/\r?\n/).map((l) => l.match(/^\s*(\S+)?\s+([A-Z]:)\s+(\\\\\S+)/)).filter(Boolean).map((m) => ({ status: m[1] || '', drive: m[2], share: m[3] }));
  });
  ipcMain.handle('smb-disconnect', async (_e, drive) => { await netUse([drive, '/delete', '/y']); return true; });
  ipcMain.handle('open-folder', (_e, p) => shell.openPath(p));
};
module.exports.dav = dav;
module.exports.davOk = ok;
module.exports.PROPFIND = PROPFIND;
