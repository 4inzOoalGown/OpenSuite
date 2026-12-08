// OpenFile: Netzwerk (WebDAV über OpenStorage, SFTP über OpenSSH, Diagnose)
const fs = require('fs');
const fsp = fs.promises;
const path = require('path');
const net = require('net');
const tls = require('tls');
const dns = require('dns').promises;
const { spawn } = require('child_process');
const storage = require('../storage.cjs');
const { WIN, FmError, absPath, uniqueName, errText } = require('./safe.cjs');

function davConn(c) {
  if (!c || typeof c.url !== 'string' || !/^https?:\/\//i.test(c.url)) throw new FmError('WebDAV-Adresse fehlt', 'EARG');
  return { url: c.url, user: String(c.user || ''), pass: String(c.pass || ''), insecure: !!c.insecure };
}

function sftpConn(c) {
  if (!c || typeof c.host !== 'string' || !/^[\w.-]+$/.test(c.host)) throw new FmError('SFTP-Server ungültig', 'EARG');
  if (c.user && !/^[\w.@-]+$/.test(c.user)) throw new FmError('SFTP-Benutzer ungültig', 'EARG');
  const port = Number(c.port || 22);
  if (!(port > 0 && port < 65536)) throw new FmError('Port ungültig', 'EARG');
  return { host: c.host, user: c.user || '', port, key: c.key ? absPath(c.key, 'Schlüsseldatei') : '' };
}

let sshCache;
function sshTool() {
  if (sshCache !== undefined) return sshCache;
  const c = WIN ? [path.join(process.env.SystemRoot || 'C:/Windows', 'System32', 'OpenSSH', 'sftp.exe')] : ['/usr/bin/sftp', '/usr/local/bin/sftp', '/opt/homebrew/bin/sftp'];
  sshCache = c.find((f) => fs.existsSync(f)) || null;
  return sshCache;
}

const q = (s) => '"' + String(s).replace(/\\/g, '\\\\').replace(/"/g, '\\"') + '"';

function sftpRun(c, commands, { signal, timeout = 60000 } = {}) {
  const exe = sshTool();
  if (!exe) throw new FmError('OpenSSH (sftp) ist auf diesem PC nicht installiert. Windows: Einstellungen → Optionale Features → OpenSSH-Client', 'ENOTOOL');
  const args = ['-b', '-', '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=accept-new', '-o', 'ConnectTimeout=10', '-P', String(c.port)];
  if (c.key) args.push('-i', c.key);
  args.push(c.user ? `${c.user}@${c.host}` : c.host);
  return new Promise((resolve, reject) => {
    const p = spawn(exe, args, { windowsHide: true });
    let out = '', err = '';
    const t = setTimeout(() => p.kill(), timeout);
    const kill = () => p.kill();
    signal?.addEventListener('abort', kill, { once: true });
    p.stdout.on('data', (b) => { out += b.toString('utf8'); });
    p.stderr.on('data', (b) => { err = (err + b.toString('utf8')).slice(-6000); });
    p.on('error', (e) => { clearTimeout(t); reject(new FmError(`sftp: ${e.message}`)); });
    p.on('close', (code) => {
      clearTimeout(t); signal?.removeEventListener('abort', kill);
      if (signal?.aborted) return reject(new FmError('Abgebrochen', 'ECANCEL'));
      if (code !== 0) {
        const msg = err.split(/\r?\n/).filter((l) => l && !/^sftp>/.test(l)).slice(-2).join(' ');
        if (/Permission denied|publickey/i.test(msg)) return reject(new FmError('Anmeldung abgelehnt. SFTP funktioniert hier nur mit SSH-Schlüssel (ssh-agent oder Schlüsseldatei), nicht mit Passwort.', 'EAUTH'));
        if (/Host key verification failed|REMOTE HOST IDENTIFICATION HAS CHANGED/i.test(msg)) return reject(new FmError('Der Serverschlüssel hat sich geändert. Möglicher Angriff oder Server neu installiert: known_hosts prüfen.', 'EHOSTKEY'));
        return reject(new FmError(`SFTP: ${msg || 'Fehlercode ' + code}`, 'ESFTP'));
      }
      resolve(out);
    });
    p.stdin.end(commands.join('\n') + '\n');
  });
}

function parseLs(out) {
  const items = [];
  for (const l of out.split(/\r?\n/)) {
    if (l.startsWith('sftp>')) continue;
    const m = l.match(/^([dl\-bcps])([rwxsStT\-]{9})\S*\s+\d+\s+\S+\s+\S+\s+(\d+)\s+(\w{3}\s+\d{1,2}\s+(?:\d{4}|\d\d:\d\d))\s+(.+)$/);
    if (!m) continue;
    let name = m[5];
    if (m[1] === 'l') name = name.replace(/ -> .*$/, '');
    name = name.split('/').pop();
    if (name === '.' || name === '..') continue;
    let t = Date.parse(m[4] + (/\d\d:\d\d$/.test(m[4]) ? ' ' + new Date().getFullYear() : ''));
    if (t > Date.now() + 86400000) t = Date.parse(m[4] + ' ' + (new Date().getFullYear() - 1));
    items.push({ n: name, d: m[1] === 'd' ? 1 : 0, l: m[1] === 'l' ? 1 : 0, s: +m[3], m: t || 0, c: 0, h: name.startsWith('.') ? 1 : 0, x: 0 });
  }
  return items;
}

const rpath = (p) => { const s = String(p || '/'); if (s.includes('\0')) throw new FmError('Ungültiger Pfad'); return s.startsWith('/') ? s : '/' + s; };

async function sftpList(c, dir) { return parseLs(await sftpRun(sftpConn(c), [`ls -la ${q(rpath(dir))}`])); }
async function sftpMkdir(c, p) { await sftpRun(sftpConn(c), [`mkdir ${q(rpath(p))}`]); return true; }
async function sftpRemove(c, p, isDir) { await sftpRun(sftpConn(c), [`${isDir ? 'rmdir' : 'rm'} ${q(rpath(p))}`]); return true; }
async function sftpRename(c, from, to) { await sftpRun(sftpConn(c), [`rename ${q(rpath(from))} ${q(rpath(to))}`]); return true; }

const nthName = (name, k) => { const ext = path.extname(name), has = ext && ext !== name; return `${has ? name.slice(0, -ext.length) : name} (${k})${has ? ext : ''}`; };

async function localTarget(dir, name, policy, ctx) {
  const d = absPath(dir, 'Ziel');
  let t = path.join(d, name.replace(/[<>:"/\\|?*\u0000-\u001f]/g, '_'));
  const exists = async (p) => { try { await fsp.lstat(p); return true; } catch { return false; } };
  if (!(await exists(t))) return t;
  let a = policy;
  if (a === 'ask') a = await ctx.conflict({ src: name, dst: t });
  if (a === 'skip' || a === 'newer') return null;
  if (a === 'rename') { const names = new Set(await fsp.readdir(d)); return path.join(d, uniqueName(path.basename(t), (n) => names.has(n))); }
  return t;
}

function makeRemoteOps(queue) {
  const H = queue.history;
  function davDownload(conn, items, dir, o = {}) {
    const c = davConn(conn);
    const policy = o.policy || 'ask';
    const title = `${items.length === 1 ? `„${items[0].name}“` : `${items.length} Dateien`} vom NAS herunterladen`;
    return queue.add('herunterladen', title, async (ctx) => {
      ctx.setTotal(items.reduce((a, i) => a + (+i.size || 0), 0), items.length);
      const created = [];
      for (const it of items) {
        ctx.check(); ctx.cur(it.name);
        try {
          const t = await localTarget(dir, it.name, policy, ctx);
          if (!t) { ctx.add(+it.size || 0, true); continue; }
          const tmp = t + `.openfile-part-${Date.now().toString(36)}`;
          let last = 0;
          try {
            const r = await storage.dav(c, 'GET', it.path, { toFile: tmp, signal: ctx.signal, onProgress: (p) => { if (p >= 0 && it.size) { const now = Math.round(p * it.size); ctx.add(now - last); last = now; } } });
            if (r.status < 200 || r.status >= 300) storage.davOk(r, 'Herunterladen');
            const got = (await fsp.stat(tmp)).size;
            if ((r.length && got !== r.length) || (it.size && got !== +it.size)) throw new FmError(`Grösse stimmt nicht (${got} statt ${r.length || it.size} B): Übertragung unvollständig`, 'EVERIFY');
            await fsp.rename(tmp, t);
          } catch (e) { await fsp.rm(tmp, { force: true }).catch(() => {}); throw e; }
          if (it.size) ctx.add(+it.size - last);
          created.push(t); ctx.add(0, true);
        } catch (e) { if (ctx.signal.aborted) throw new FmError('Abgebrochen', 'ECANCEL'); ctx.error(it.name, new FmError(errText(e))); }
      }
      H.add({ kind: 'herunterladen', title, undo: created.length ? { type: 'trash', paths: created } : null, count: created.length });
      return { created };
    }, { dest: dir });
  }

  function davUpload(conn, dirRel, paths, o = {}) {
    const c = davConn(conn);
    const files = paths.map((p) => absPath(p));
    const title = `${files.length === 1 ? `„${path.basename(files[0])}“` : `${files.length} Dateien`} aufs NAS hochladen`;
    return queue.add('hochladen', title, async (ctx) => {
      const sizes = await Promise.all(files.map(async (f) => { try { const s = await fsp.stat(f); return s.isDirectory() ? -1 : s.size; } catch { return -2; } }));
      ctx.setTotal(sizes.reduce((a, s) => a + Math.max(0, s), 0), files.length);
      const base = String(dirRel || '').replace(/\/+$/, '');
      for (const [i, f] of files.entries()) {
        ctx.check(); ctx.cur(f);
        if (sizes[i] < 0) { ctx.error(f, new FmError(sizes[i] === -1 ? `Ordner werden nicht hochgeladen: ${path.basename(f)}` : `Nicht gefunden: ${f}`), f); continue; }
        let rel = (base ? base + '/' : '') + path.basename(f);
        try {
          const there = async (r) => (await storage.dav(c, 'PROPFIND', r, { headers: { Depth: '0', 'Content-Type': 'application/xml' }, body: storage.PROPFIND, signal: ctx.signal })).status === 207;
          if (o.policy !== 'overwrite' && (await there(rel))) {
            const a = o.policy === 'ask' || !o.policy ? await ctx.conflict({ src: f, dst: rel, remote: true }) : o.policy;
            if (a === 'rename') {
              for (let k = 2; ; k++) {
                if (k > 200) throw new FmError('Kein freier Name gefunden');
                const cand = (base ? base + '/' : '') + nthName(path.basename(f), k);
                if (!(await there(cand))) { rel = cand; break; }
              }
            } else if (a !== 'overwrite') { ctx.add(sizes[i], true); continue; }
          }
          let last = 0;
          const r = await storage.dav(c, 'PUT', rel, { bodyFile: f, signal: ctx.signal, onProgress: (p) => { const now = Math.round(p * sizes[i]); ctx.add(now - last); last = now; } });
          storage.davOk(r, 'Hochladen');
          ctx.add(sizes[i] - last);
          const chk = await storage.dav(c, 'PROPFIND', rel, { headers: { Depth: '0', 'Content-Type': 'application/xml' }, body: storage.PROPFIND, signal: ctx.signal });
          const m = chk.text && chk.text.match(/getcontentlength[^>]*>(\d+)</i);
          if (m && +m[1] !== sizes[i]) throw new FmError(`Auf dem NAS angekommen sind ${m[1]} statt ${sizes[i]} Bytes`, 'EVERIFY');
          ctx.add(0, true);
        } catch (e) { if (ctx.signal.aborted) throw new FmError('Abgebrochen', 'ECANCEL'); ctx.error(f, new FmError(errText(e)), f); }
      }
      H.add({ kind: 'hochladen', title, undo: null, note: 'Auf dem NAS löschen, falls nötig', count: files.length });
    }, { retry: (failed) => davUpload(conn, dirRel, failed, o) });
  }

  function sftpDownload(conn, items, dir, o = {}) {
    const c = sftpConn(conn);
    const title = `${items.length === 1 ? `„${items[0].name}“` : `${items.length} Dateien`} per SFTP herunterladen`;
    return queue.add('herunterladen', title, async (ctx) => {
      ctx.setTotal(items.reduce((a, i) => a + (+i.size || 0), 0), items.length);
      const created = [];
      for (const it of items) {
        ctx.check(); ctx.cur(it.name);
        try {
          const t = await localTarget(dir, it.name, o.policy || 'ask', ctx);
          if (!t) { ctx.add(+it.size || 0, true); continue; }
          const tmp = t + `.openfile-part-${Date.now().toString(36)}`;
          let last = 0;
          const timer = setInterval(async () => { try { const s = (await fsp.stat(tmp)).size; ctx.add(s - last); last = s; } catch { /* noch nicht da */ } }, 300);
          try { await sftpRun(c, [`get -p ${q(rpath(it.path))} ${q(tmp)}`], { signal: ctx.signal, timeout: 24 * 3600e3 }); }
          catch (e) { await fsp.rm(tmp, { force: true }).catch(() => {}); throw e; } finally { clearInterval(timer); }
          const got = (await fsp.stat(tmp)).size;
          if (it.size && got !== +it.size) { await fsp.rm(tmp, { force: true }); throw new FmError(`Übertragung unvollständig (${got} von ${it.size} B)`, 'EVERIFY'); }
          await fsp.rename(tmp, t);
          ctx.add(got - last, true); created.push(t);
        } catch (e) { if (ctx.signal.aborted) throw new FmError('Abgebrochen', 'ECANCEL'); ctx.error(it.name, e); }
      }
      H.add({ kind: 'herunterladen', title, undo: created.length ? { type: 'trash', paths: created } : null, count: created.length });
    }, { dest: dir });
  }

  function sftpUpload(conn, dirRel, paths, o = {}) {
    const c = sftpConn(conn);
    const files = paths.map((p) => absPath(p));
    const title = `${files.length === 1 ? `„${path.basename(files[0])}“` : `${files.length} Dateien`} per SFTP hochladen`;
    return queue.add('hochladen', title, async (ctx) => {
      const sizes = await Promise.all(files.map(async (f) => (await fsp.stat(f)).size));
      ctx.setTotal(sizes.reduce((a, s) => a + s, 0), files.length);
      const existing = new Set(parseLs(await sftpRun(c, [`ls -la ${q(rpath(dirRel))}`], { signal: ctx.signal })).map((x) => x.n));
      for (const [i, f] of files.entries()) {
        ctx.check(); ctx.cur(f);
        let name = path.basename(f), rel = rpath(dirRel).replace(/\/+$/, '') + '/' + name;
        try {
          if (existing.has(name)) {
            const a = !o.policy || o.policy === 'ask' ? await ctx.conflict({ src: f, dst: rel, remote: true }) : o.policy;
            if (a === 'rename') { name = uniqueName(name, (x) => existing.has(x)); rel = rpath(dirRel).replace(/\/+$/, '') + '/' + name; existing.add(name); }
            else if (a !== 'overwrite') { ctx.add(sizes[i], true); continue; }
          }
          await sftpRun(c, [`put -p ${q(f)} ${q(rel)}`], { signal: ctx.signal, timeout: 24 * 3600e3 });
          const after = parseLs(await sftpRun(c, [`ls -la ${q(rpath(dirRel))}`], { signal: ctx.signal })).find((x) => x.n === name);
          if (!after || after.s !== sizes[i]) throw new FmError('Grösse auf dem Server stimmt nicht', 'EVERIFY');
          ctx.add(sizes[i], true);
        } catch (e) { if (ctx.signal.aborted) throw new FmError('Abgebrochen', 'ECANCEL'); ctx.error(f, e, f); }
      }
      H.add({ kind: 'hochladen', title, undo: null, count: files.length });
    }, { retry: (failed) => sftpUpload(conn, dirRel, failed, o) });
  }
  return { davDownload, davUpload, sftpDownload, sftpUpload };
}

const timed = async (fn) => { const t = Date.now(); try { const info = await fn(); return { ok: true, ms: Date.now() - t, info }; } catch (e) { return { ok: false, ms: Date.now() - t, info: errText(e) }; } };

function tcp(host, port, ms = 5000, readBanner = false) {
  return new Promise((resolve, reject) => {
    const s = net.connect({ host, port });
    const t = setTimeout(() => { s.destroy(); reject(new Error(`Keine Antwort auf Port ${port} (Firewall oder Dienst aus?)`)); }, ms);
    s.once('connect', () => { if (!readBanner) { clearTimeout(t); s.destroy(); resolve(`Port ${port} offen`); } });
    s.once('data', (b) => { clearTimeout(t); s.destroy(); resolve(b.toString('utf8').split(/\r?\n/)[0].slice(0, 120)); });
    s.once('error', (e) => { clearTimeout(t); reject(new Error(e.code === 'ECONNREFUSED' ? `Port ${port} abgelehnt (Dienst läuft nicht?)` : e.message)); });
  });
}

async function diagnose(c) {
  const steps = [];
  const kind = c.kind;
  let host, port;
  if (kind === 'webdav') { const u = new URL(c.url); host = u.hostname; port = +u.port || (u.protocol === 'https:' ? 443 : 80); }
  else if (kind === 'smb') { const m = String(c.url || '').match(/^\\\\([^\\]+)/); if (!m) throw new FmError('Freigabe im Format \\\\NAS\\Ordner angeben'); host = m[1]; port = 445; }
  else if (kind === 'sftp') { host = c.host; port = +c.port || 22; }
  else throw new FmError('Unbekannte Verbindungsart');
  const d = await timed(async () => (await dns.lookup(host, { all: true })).map((a) => a.address).join(', '));
  steps.push({ step: `Name auflösen (${host})`, ...d });
  if (!d.ok) return steps;
  const t = await timed(() => tcp(host, port, 5000, kind === 'sftp'));
  steps.push({ step: `Verbindung zu Port ${port}`, ...t });
  if (!t.ok) return steps;
  if (kind === 'webdav') {
    const u = new URL(c.url);
    if (u.protocol === 'https:') {
      steps.push({ step: 'Zertifikat (TLS)', ...(await timed(() => new Promise((res, rej) => {
        const s = tls.connect({ host, port, servername: host, rejectUnauthorized: false, timeout: 6000 }, () => {
          const cert = s.getPeerCertificate(); const okc = s.authorized;
          const info = `${cert.subject?.CN || '?'}, gültig bis ${cert.valid_to || '?'}${okc ? '' : `, nicht vertrauenswürdig (${s.authorizationError})`}`;
          s.destroy(); okc || c.insecure ? res(info) : rej(new Error(info));
        });
        s.once('error', rej); s.once('timeout', () => { s.destroy(); rej(new Error('Zeitüberschreitung')); });
      }))) });
    } else steps.push({ step: 'Verschlüsselung', ok: false, ms: 0, info: 'http:// ohne Verschlüsselung: Passwort und Dateien gehen lesbar durchs Netz. https:// verwenden.' });
    steps.push({ step: 'WebDAV-Anmeldung', ...(await timed(async () => {
      const r = await storage.dav(davConn(c), 'PROPFIND', '', { headers: { Depth: '0', 'Content-Type': 'application/xml' }, body: storage.PROPFIND });
      storage.davOk(r, 'WebDAV');
      if (r.status !== 207) throw new Error(`Antwort ${r.status}, das ist kein WebDAV-Ordner`);
      return `OK (${r.status})`;
    })) });
  } else if (kind === 'sftp') {
    steps.push({ step: 'SFTP-Anmeldung (Schlüssel)', ...(await timed(async () => { await sftpRun(sftpConn(c), ['pwd'], { timeout: 20000 }); return 'Angemeldet'; })) });
  } else if (kind === 'smb') {
    steps.push({ step: 'Freigabe erreichbar', ...(await timed(async () => { if (!WIN) return 'Nur unter Windows prüfbar'; await fsp.readdir(c.url); return 'Ordner lesbar'; })) });
  }
  return steps;
}

module.exports = { makeRemoteOps, diagnose, sftpList, sftpMkdir, sftpRemove, sftpRename, sshTool, parseLs, davConn };
