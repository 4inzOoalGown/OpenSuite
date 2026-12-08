// OpenRecover: Datenträger auflisten, nur lesend öffnen, Dateien auf ein anderes Laufwerk retten, Abbilder erstellen.
const fs = require('fs');
const path = require('path');
const net = require('net');
const crypto = require('crypto');
const { execFile, spawn } = require('child_process');
const { isDevice, openReadOnly, errText, MAX_READ } = require('./recover-io.cjs');

const run = (cmd, args, timeout = 20000) => new Promise((resolve) => {
  execFile(cmd, args, { windowsHide: true, timeout, maxBuffer: 32 * 1024 * 1024 }, (err, out) => resolve(err ? null : String(out)));
});
const ps = async (script, timeout = 30000) => {
  const out = await run('powershell.exe', ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', script], timeout);
  try { return out ? JSON.parse(out) : null; } catch { return null; }
};
const arr = (v) => (v == null ? [] : Array.isArray(v) ? v : [v]);
const fmt = (n) => (n >= 1e12 ? (n / 1e12).toFixed(2) + ' TB' : n >= 1e9 ? (n / 1e9).toFixed(2) + ' GB' : n >= 1e6 ? (n / 1e6).toFixed(1) + ' MB' : Math.round(n / 1e3) + ' kB');

// ---------- Datenträger ----------
const WIN_LIST = String.raw`
$ErrorActionPreference = 'SilentlyContinue'
$pd = @{}; Get-PhysicalDisk | ForEach-Object { $pd[[string]$_.DeviceId] = $_ }
$out = foreach ($d in Get-Disk) {
  $p = $pd[[string]$d.Number]
  [ordered]@{ number = $d.Number; name = $d.FriendlyName; serial = [string]$d.SerialNumber; size = $d.Size; bus = [string]$d.BusType; style = [string]$d.PartitionStyle;
    system = [bool]($d.IsSystem -or $d.IsBoot); readOnly = [bool]$d.IsReadOnly; sector = $d.LogicalSectorSize; media = [string]$p.MediaType; health = [string]$d.HealthStatus;
    parts = @(Get-Partition -DiskNumber $d.Number | ForEach-Object { $v = $_ | Get-Volume; [ordered]@{ number = $_.PartitionNumber; offset = $_.Offset; size = $_.Size; letter = [string]$_.DriveLetter; fs = [string]$v.FileSystem; label = [string]$v.FileSystemLabel; type = [string]$_.Type } }) }
}
ConvertTo-Json -InputObject @($out) -Depth 4 -Compress
`;

function normWin(list) {
  return arr(list).map((d) => {
    const bus = d.bus || '';
    return {
      id: `PhysicalDrive${d.number}`, path: `\\\\.\\PhysicalDrive${d.number}`, name: d.name || `Datenträger ${d.number}`, serial: (d.serial || '').trim(), size: Number(d.size) || 0, sector: Number(d.sector) || 512,
      bus, ssd: d.media === 'SSD' ? true : d.media === 'HDD' ? false : null, trim: d.media === 'SSD' ? true : null, removable: /USB|SD|MMC/i.test(bus), system: !!d.system, readOnly: !!d.readOnly, health: d.health || '',
      parts: arr(d.parts).map((p) => {
        const letter = /^[A-Z]$/i.test(p.letter || '') ? p.letter.toUpperCase() : '';
        return { number: p.number, path: letter ? `\\\\.\\${letter}:` : '', start: Number(p.offset) || 0, size: Number(p.size) || 0, letter, fs: p.fs || '', label: p.label || '', mount: letter ? `${letter}:\\` : '', type: p.type || '' };
      }),
    };
  });
}

function parseLsblk(json) {
  const out = [];
  for (const d of arr(json && json.blockdevices)) {
    if (d.type !== 'disk' || !(d.size > 0) || /^(zram|ram|loop)/.test(d.name)) continue;
    const mounts = (x) => arr(x.mountpoints || [x.mountpoint]).filter(Boolean);
    const kids = arr(d.children);
    const all = [d, ...kids].flatMap(mounts);
    const sector = Number(d['log-sec']) || 512;
    out.push({
      id: d.name, path: d.path || `/dev/${d.name}`, name: (d.model || d.name).trim(), serial: (d.serial || '').trim(), size: Number(d.size), sector, bus: d.tran || '',
      ssd: d.rota === false || d.rota === '0' ? true : d.rota === true || d.rota === '1' ? false : null, trim: Number(d['disc-gran']) > 0, removable: !!(d.rm === true || d.rm === '1') || d.tran === 'usb',
      system: all.some((m) => m === '/' || m === '/boot' || m === '/boot/efi' || m === '/usr'), readOnly: d.ro === true || d.ro === '1', health: '',
      parts: kids.filter((k) => k.type === 'part').map((k, i) => ({ number: i + 1, path: k.path || `/dev/${k.name}`, start: (Number(k.start) || 0) * 512, size: Number(k.size) || 0, letter: '', fs: k.fstype || '', label: k.label || '', mount: mounts(k).join(', '), type: '' })),
    });
  }
  return out;
}

// macOS: diskutil -plist
function parsePlist(xml) {
  if (typeof xml !== 'string') return null;
  const re = /<(\/?)([A-Za-z]+)[^>]*?(\/?)>|([^<]+)/g;
  const toks = [];
  let m;
  while ((m = re.exec(xml))) {
    if (m[4] != null) { if (toks.length && toks[toks.length - 1].open) toks[toks.length - 1].text += m[4]; continue; }
    toks.push({ close: !!m[1], tag: m[2], empty: !!m[3], open: !m[1] && !m[3], text: '' });
  }
  let i = toks.findIndex((t) => t.tag === 'plist' && !t.close);
  if (i < 0) return null;
  i++;
  const unesc = (t) => t.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&amp;/g, '&');
  const value = () => {
    const t = toks[i++];
    if (!t || t.close) return undefined;
    if (t.empty) return t.tag === 'true' ? true : t.tag === 'false' ? false : t.tag === 'dict' ? {} : t.tag === 'array' ? [] : t.tag === 'string' ? '' : null;
    if (t.tag === 'dict') {
      const o = {};
      while (toks[i] && !(toks[i].close && toks[i].tag === 'dict')) {
        const k = toks[i++];
        if (k.tag !== 'key') return o;
        i++;
        o[unesc(k.text)] = value();
      }
      i++;
      return o;
    }
    if (t.tag === 'array') {
      const a = [];
      while (toks[i] && !(toks[i].close && toks[i].tag === 'array')) a.push(value());
      i++;
      return a;
    }
    i++;
    const x = t.text.trim();
    if (t.tag === 'integer' || t.tag === 'real') return Number(x);
    return t.tag === 'string' ? unesc(t.text) : x;
  };
  try { return value(); } catch { return null; }
}

const MAC_BUS_REMOVABLE = /USB|Thunderbolt|Secure Digital|SD|FireWire/i;

function normMac(list, infos, sysDisks = []) {
  const out = [];
  for (const d of arr(list && list.AllDisksAndPartitions)) {
    const id = d.DeviceIdentifier;
    const inf = infos[id] || {};
    if (!/^disk\d+$/.test(id || '') || inf.VirtualOrPhysical === 'Virtual') continue;
    const size = Number(inf.TotalSize || inf.Size || d.Size) || 0;
    if (!(size > 0)) continue;
    const bus = inf.BusProtocol || '';
    const parts = arr(d.Partitions).filter((q) => /^disk\d+s\d+$/.test(q.DeviceIdentifier || '')).map((q) => {
      const pi = infos[q.DeviceIdentifier] || {};
      return { number: Number(q.DeviceIdentifier.replace(/^disk\d+s/, '')), path: `/dev/r${q.DeviceIdentifier}`, start: Number(pi.PartitionMapPartitionOffset) || 0, size: Number(q.Size || pi.Size) || 0, letter: '', fs: pi.FilesystemType || q.Content || '', label: q.VolumeName || pi.VolumeName || '', mount: q.MountPoint || pi.MountPoint || '', type: q.Content || '' };
    });
    out.push({
      id, path: `/dev/r${id}`, name: (inf.MediaName || inf.IORegistryEntryName || id).trim(), serial: '', size, sector: Number(inf.DeviceBlockSize) || 512, bus,
      ssd: inf.SolidState === true ? true : inf.SolidState === false ? false : null, trim: inf.SolidState === true ? true : null,
      removable: !!(inf.Removable || inf.RemovableMedia || inf.Ejectable || inf.Internal === false || MAC_BUS_REMOVABLE.test(bus)),
      system: sysDisks.includes(id), readOnly: inf.WritableMedia === false, health: inf.SMARTStatus && inf.SMARTStatus !== 'Not Supported' ? inf.SMARTStatus : '',
      parts,
    });
  }
  return out;
}

const macInfo = async (id, r = run) => parsePlist(await r('diskutil', ['info', '-plist', id]));

async function listMac(r = run) {
  let list = parsePlist(await r('diskutil', ['list', '-plist', 'physical']));
  if (!list) list = parsePlist(await r('diskutil', ['list', '-plist']));
  if (!list) return [];
  const ids = arr(list.AllDisksAndPartitions).flatMap((d) => [d.DeviceIdentifier, ...arr(d.Partitions).map((q) => q.DeviceIdentifier)]).filter(Boolean);
  const infos = {};
  await Promise.all(ids.map(async (id) => { infos[id] = (await macInfo(id, r)) || {}; }));
  const sys = await diskOf('/', 'darwin', { run: r });
  return normMac(list, infos, (sys && sys.disks) || []);
}

async function listDisks(platform = process.platform, deps = {}) {
  const r = deps.run || run;
  if (platform === 'win32') return normWin(await ps(WIN_LIST, 60000));
  if (platform === 'linux') {
    const cols = 'NAME,PATH,SIZE,TYPE,MODEL,SERIAL,TRAN,ROTA,RM,RO,FSTYPE,LABEL,LOG-SEC,DISC-GRAN,START';
    let out = await r('lsblk', ['-J', '-b', '-o', cols + ',MOUNTPOINTS']);
    if (!out) out = await r('lsblk', ['-J', '-b', '-o', cols + ',MOUNTPOINT']);
    try { return parseLsblk(JSON.parse(out)); } catch { return []; }
  }
  if (platform === 'darwin') return listMac(r);
  return [];
}

// Physischer Datenträger, auf dem ein Pfad oder Gerät liegt
async function diskOf(p, platform = process.platform, deps = {}) {
  if (!p) return null;
  const r = deps.run || run;
  if (platform === 'win32') {
    let m = /^\\\\\.\\PhysicalDrive(\d+)$/i.exec(p);
    if (m) return { disks: [`PhysicalDrive${m[1]}`] };
    if (/^\\\\(?!\.\\)/.test(p)) return { network: true, disks: [] };
    m = /^(?:\\\\\.\\)?([A-Za-z]):/.exec(p);
    if (!m) return null;
    const r = await ps(`$ErrorActionPreference='SilentlyContinue'; $n = (Get-Partition -DriveLetter '${m[1].toUpperCase()}').DiskNumber; ConvertTo-Json -InputObject @($n | ForEach-Object { [ordered]@{ n = $_; serial = [string](Get-Disk -Number $_).SerialNumber } }) -Compress`);
    const list = arr(r).filter((x) => x && x.n != null);
    return list.length ? { disks: list.map((x) => `PhysicalDrive${x.n}`), serials: list.map((x) => (x.serial || '').trim()).filter(Boolean) } : null;
  }
  if (platform === 'linux') {
    let dev = p;
    if (!p.startsWith('/dev/')) {
      const out = await r('df', ['-P', '--', p]);
      dev = out && out.trim().split('\n').pop().split(/\s+/)[0];
      if (!dev) return null;
      if (/^[^/]+:|^\/\//.test(dev)) return { network: true, disks: [] };
      if (!dev.startsWith('/dev/')) return null;
    }
    const out = await r('lsblk', ['-s', '-n', '-l', '-o', 'NAME,TYPE,SERIAL', dev]);
    const rows = (out || '').trim().split('\n').map((l) => l.trim().split(/\s+/)).filter((r) => r[1] === 'disk');
    return rows.length ? { disks: rows.map((x) => x[0]), serials: rows.map((x) => x[2]).filter(Boolean) } : null;
  }
  if (platform === 'darwin') {
    let id;
    const m = /^\/dev\/r?(disk\d+(?:s\d+)*)$/.exec(p);
    if (m) id = m[1];
    else {
      const out = await r('df', ['-P', p]);
      const dev = out && out.trim().split('\n').pop().split(/\s+/)[0];
      if (!dev) return null;
      if (/^[^/]+:|^\/\/|@/.test(dev)) return { network: true, disks: [] };
      const d = /^\/dev\/(disk\d+(?:s\d+)*)$/.exec(dev);
      if (!d) return null;
      id = d[1];
    }
    const found = new Set(), seen = new Set();
    const walk = async (x, depth) => {
      if (seen.has(x) || depth > 4) return;
      seen.add(x);
      const inf = await macInfo(x, r);
      if (!inf) return;
      const stores = arr(inf.APFSPhysicalStores).map((s) => (typeof s === 'string' ? s : s && s.APFSPhysicalStore)).filter(Boolean);
      if (stores.length) { for (const s of stores) await walk(s, depth + 1); return; }
      const whole = inf.ParentWholeDisk || (/^disk\d+$/.test(x) ? x : x.replace(/s\d+.*$/, ''));
      if (whole !== x && !seen.has(whole)) {
        const wi = await macInfo(whole, r);
        seen.add(whole);
        const ws = arr(wi && wi.APFSPhysicalStores).map((s) => (typeof s === 'string' ? s : s && s.APFSPhysicalStore)).filter(Boolean);
        if (ws.length) { for (const s of ws) await walk(s, depth + 1); return; }
      }
      found.add(whole);
    };
    await walk(id, 0);
    return found.size ? { disks: [...found] } : null;
  }
  return null;
}

const sameDisk = (a, b) => !!(a && b && (a.disks.some((d) => b.disks.includes(d)) || (a.serials || []).some((s) => (b.serials || []).includes(s))));

// ---------- Ziel prüfen ----------
async function checkDestination({ source, dest, need }, deps = {}) {
  const fsx = deps.fs || fs, statfs = deps.statfs || ((d) => fs.statfsSync(d)), whereIs = deps.diskOf || diskOf;
  const errors = [], warnings = [];
  let free = 0;
  try {
    if (!fsx.statSync(dest).isDirectory()) errors.push('Das Ziel ist kein Ordner.');
    fsx.accessSync(dest, fs.constants.W_OK);
  } catch { errors.push('Der Zielordner ist nicht vorhanden oder nicht beschreibbar.'); }
  if (!errors.length) {
    try { const s = statfs(dest); free = Number(s.bavail) * Number(s.bsize); } catch { warnings.push('Freier Platz am Ziel konnte nicht ermittelt werden.'); free = -1; }
    if (free >= 0 && free < need) errors.push(`Zu wenig Platz am Ziel: ${fmt(free)} frei, ${fmt(need)} nötig.`);
  }
  const [a, b] = await Promise.all([whereIs(source.path), whereIs(dest)]);
  if (source.kind === 'device') {
    if (!b) errors.push('Der physische Datenträger des Ziels liess sich nicht bestimmen. Aus Sicherheit wird nicht auf ein unbekanntes Ziel geschrieben.');
    else if (!a) errors.push('Der physische Datenträger der Quelle liess sich nicht bestimmen.');
    else if (sameDisk(a, b)) errors.push('Das Ziel liegt auf demselben physischen Datenträger wie die Quelle. Gerettete Dateien würden gelöschte Daten überschreiben. Bitte ein anderes Laufwerk wählen.');
  } else if (a && b && sameDisk(a, b)) {
    warnings.push('Das Ziel liegt auf demselben Laufwerk wie das Abbild. Das Abbild selbst bleibt unverändert; liegt dort aber noch die Quelle der gelöschten Daten, besser ein anderes Laufwerk wählen.');
  }
  return { ok: !errors.length, errors, warnings, free, need, sourceDisk: a, destDisk: b };
}

// ---------- Dateien retten ----------
const RESERVED = /^(con|prn|aux|nul|com\d|lpt\d)$/i;
const safeName = (n) => {
  let s = String(n || 'Datei').replace(/[\x00-\x1f<>:"/\\|?*]/g, '_').replace(/[. ]+$/, '');
  if (!s || s === '.' || s === '..') s = 'Datei';
  if (RESERVED.test(s.split('.')[0])) s = '_' + s;
  return s.slice(0, 200);
};
const safeRel = (d) => String(d || '').split(/[/\\]+/).filter((x) => x && x !== '.' && x !== '..').map(safeName).join(path.sep);

function uniquePath(p, fsx = fs) {
  if (!fsx.existsSync(p)) return p;
  const ext = path.extname(p), base = p.slice(0, p.length - ext.length);
  for (let i = 2; i < 100000; i++) { const q = `${base} (${i})${ext}`; if (!fsx.existsSync(q)) return q; }
  throw new Error('Kein freier Dateiname.');
}

const STATUS = { intact: 'intakt', partial: 'teilweise', corrupt: 'beschädigt', unchecked: 'ungeprüft' };
const CHUNK = 1 << 20;

async function copyFiles(job, src, opts = {}) {
  const fsx = opts.fs || fs, progress = opts.progress || (() => {}), signal = opts.signal || {};
  const stamp = (opts.now || new Date()).toISOString().slice(0, 19).replace('T', ' ').replace(/:/g, '-');
  const root = uniquePath(path.join(job.dest, `OpenRecover ${stamp}`), fsx);
  fsx.mkdirSync(root, { recursive: true });
  const total = job.files.reduce((a, f) => a + (Number(f.size) || 0), 0);
  const results = [];
  let done = 0, stopped = null;
  for (const f of job.files) {
    if (signal.aborted) { stopped = 'Abgebrochen.'; break; }
    const dir = path.join(root, safeRel(f.dir));
    const target = uniquePath(path.join(dir, safeName(f.name)), fsx);
    const r = { name: f.name, dir: f.dir || '', path: path.relative(root, target), size: Number(f.size) || 0, status: f.status, notes: f.notes || [], origin: f.origin || '', ref: f.ref || '', sha256: '', verified: false, error: '' };
    let fd = null;
    try {
      if (!Array.isArray(f.runs) || f.runs.some((x) => !Array.isArray(x) || x.length !== 2 || !(x[1] >= 0) || (x[0] >= 0 && x[0] + x[1] > src.size))) throw new Error('Ungültige Lageangaben.');
      fsx.mkdirSync(dir, { recursive: true });
      fd = fsx.openSync(target, 'wx');
      const h = crypto.createHash('sha256');
      let left = r.size, short = false;
      const put = (b) => { let o = 0; while (o < b.length) o += fsx.writeSync(fd, b, o, b.length - o); h.update(b); left -= b.length; done += b.length; };
      if (f.inline && f.inline.length) put(Buffer.from(f.inline).subarray(0, left));
      for (const [off, len] of f.runs) {
        for (let k = 0; k < len && left > 0; k += CHUNK) {
          if (signal.aborted) throw Object.assign(new Error('Abgebrochen.'), { code: 'ABORT' });
          const n = Math.min(CHUNK, len - k, left);
          let b = off < 0 ? Buffer.alloc(n) : Buffer.from(await src.read(off + k, n));
          if (b.length < n) { short = true; b = Buffer.concat([b, Buffer.alloc(n - b.length)]); }
          put(b);
          progress({ phase: 'Dateien retten', done, total, file: f.name });
        }
      }
      if (left > 0) { short = true; put(Buffer.alloc(left)); }
      fsx.closeSync(fd); fd = null;
      r.sha256 = h.digest('hex');
      const v = crypto.createHash('sha256').update(fsx.readFileSync(target)).digest('hex');
      r.verified = v === r.sha256;
      if (!r.verified) r.error = 'Kontrolllesen am Ziel ergab eine andere Prüfsumme.';
      if (short) { r.notes = [...r.notes, 'Quelle endete vorzeitig, Rest mit Nullen aufgefüllt.']; if (r.status === 'intact') r.status = 'partial'; }
    } catch (e) {
      if (fd !== null) { try { fsx.closeSync(fd); } catch { /* */ } }
      try { if (fsx.existsSync(target)) fsx.unlinkSync(target); } catch { /* */ }
      r.path = '';
      if (e.code === 'ENOSPC' || e.code === 'EDQUOT') { r.error = 'Ziel ist voll.'; results.push(r); stopped = 'Das Ziel ist voll. Die Rettung wurde angehalten; bereits gerettete Dateien bleiben erhalten.'; break; }
      if (e.code === 'ABORT') { stopped = 'Abgebrochen.'; break; }
      r.error = errText(e);
    }
    results.push(r);
  }
  const report = writeReport(root, job, results, stopped, fsx);
  return { root, results, stopped, report, saved: results.filter((r) => r.path && !r.error).length, failed: results.filter((r) => r.error).length };
}

const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const csvCell = (s) => { const t = String(s ?? ''); return /[";\n]/.test(t) || /^[=+\-@]/.test(t) ? `"${(/^[=+\-@]/.test(t) ? "'" : '') + t.replace(/"/g, '""')}"` : t; };

function writeReport(root, job, results, stopped, fsx = fs) {
  const created = new Date().toISOString();
  const data = { programm: 'OpenRecover', erstellt: created, quelle: job.source || {}, ziel: root, abgebrochen: stopped || null, dateien: results };
  const out = {};
  try {
    fsx.writeFileSync(out.json = path.join(root, 'Bericht.json'), JSON.stringify(data, null, 2), { flag: 'wx' });
    const head = ['Datei', 'Ordner (ursprünglich)', 'Grösse', 'Zustand', 'SHA-256', 'Kontrolliert', 'Herkunft', 'Fehler', 'Hinweise'];
    const rows = results.map((r) => [r.path || r.name, r.dir, r.size, STATUS[r.status] || r.status, r.sha256, r.verified ? 'ja' : 'nein', r.ref, r.error, r.notes.join(' | ')]);
    fsx.writeFileSync(out.csv = path.join(root, 'Bericht.csv'), '﻿' + [head, ...rows].map((r) => r.map(csvCell).join(';')).join('\r\n'), { flag: 'wx' });
    const count = (s) => results.filter((r) => r.status === s && !r.error).length;
    const html = `<!doctype html><meta charset="utf-8"><title>OpenRecover Bericht</title>
<style>body{font:13px system-ui,sans-serif;margin:24px;color:#1b1f24}table{border-collapse:collapse;width:100%}td,th{border-bottom:1px solid #ddd;padding:4px 6px;text-align:left;vertical-align:top}th{background:#f2f2f2}.intact{color:#1a7f37}.partial{color:#9a6700}.corrupt,.err{color:#cf222e}code{font-size:11px}</style>
<h1>OpenRecover: Bericht</h1>
<p>Erstellt: ${esc(created)}<br>Quelle: ${esc((job.source && job.source.name) || '')}<br>Ziel: ${esc(root)}</p>
${stopped ? `<p class="err"><b>${esc(stopped)}</b></p>` : ''}
<p>${results.length} Dateien: ${count('intact')} intakt, ${count('partial')} teilweise, ${count('corrupt')} beschädigt, ${count('unchecked')} ungeprüft, ${results.filter((r) => r.error).length} mit Fehler.</p>
<p>„Intakt“ heisst: die Dateistruktur wurde vollständig geprüft. „Ungeprüft“ heisst: für diesen Typ gibt es keine Prüfung, der Inhalt kann trotzdem fehlerhaft sein.</p>
<table><tr>${head.map((h) => `<th>${esc(h)}</th>`).join('')}</tr>
${results.map((r) => `<tr><td>${esc(r.path || r.name)}</td><td>${esc(r.dir)}</td><td>${r.size}</td><td class="${r.status}">${esc(STATUS[r.status] || r.status)}</td><td><code>${esc(r.sha256)}</code></td><td>${r.verified ? 'ja' : 'nein'}</td><td>${esc(r.ref)}</td><td class="err">${esc(r.error)}</td><td>${r.notes.map(esc).join('<br>')}</td></tr>`).join('\n')}
</table>`;
    fsx.writeFileSync(out.html = path.join(root, 'Bericht.html'), html, { flag: 'wx' });
  } catch (e) { out.error = errText(e); }
  return out;
}

// ---------- Abbild erstellen ----------
async function makeImage(src, file, opts = {}) {
  const fsx = opts.fs || fs, progress = opts.progress || (() => {}), signal = opts.signal || {};
  const fd = fsx.openSync(file, 'wx');
  const h = crypto.createHash('sha256');
  let pos = 0, err = null;
  try {
    while (pos < src.size) {
      if (signal.aborted) throw Object.assign(new Error('Abgebrochen.'), { code: 'ABORT' });
      const n = Math.min(4 << 20, src.size - pos);
      let b = Buffer.from(await src.read(pos, n));
      if (b.length < n) b = Buffer.concat([b, Buffer.alloc(n - b.length)]);
      let o = 0;
      while (o < b.length) o += fsx.writeSync(fd, b, o, b.length - o);
      h.update(b);
      pos += n;
      progress({ phase: 'Abbild erstellen', done: pos, total: src.size, bad: src.badCount ? src.badCount() : 0 });
    }
  } catch (e) { err = e; }
  fsx.closeSync(fd);
  if (err) {
    try { fsx.unlinkSync(file); } catch { /* */ }
    if (err.code === 'ENOSPC' || err.code === 'EDQUOT') throw new Error('Das Ziel ist voll. Das unvollständige Abbild wurde entfernt.');
    throw err;
  }
  const bad = src.bad ? await src.bad() : { count: 0, ranges: [] };
  const info = {
    programm: 'OpenRecover', erstellt: new Date().toISOString(), quelle: opts.source || {}, groesse: src.size, sha256: h.digest('hex'),
    unlesbareSektoren: bad.count, unlesbareBereiche: bad.ranges, hinweis: bad.count ? 'Unlesbare Sektoren sind im Abbild mit Nullen gefüllt.' : 'Alle Sektoren gelesen.',
  };
  fsx.writeFileSync(file + '.json', JSON.stringify(info, null, 2), { flag: 'wx' });
  return info;
}

// ---------- Helfer mit Administratorrechten ----------
class Helper {
  constructor() { this.sock = null; this.n = 0; this.wait = new Map(); this.buf = ''; }
  get running() { return !!this.sock; }
  async start() {
    if (this.sock) return;
    const token = crypto.randomBytes(32).toString('hex');
    const server = net.createServer();
    await new Promise((r, j) => { server.once('error', j); server.listen(0, '127.0.0.1', r); });
    const port = server.address().port;
    const script = path.join(__dirname, 'recover-helper.cjs').replace(/app\.asar([\\/])/, 'app.asar.unpacked$1');
    const connected = new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error('Der Helfer hat sich nicht gemeldet (Anfrage abgelehnt oder abgelaufen).')), 120000);
      server.on('connection', (s) => {
        let first = '';
        s.setEncoding('utf8');
        const onData = (d) => {
          first += d;
          const i = first.indexOf('\n');
          if (i < 0) { if (first.length > 200) s.destroy(); return; }
          s.removeListener('data', onData);
          if (first.slice(0, i) !== token || this.sock) { s.destroy(); return; }
          clearTimeout(t);
          server.close();
          this.attach(s, first.slice(i + 1));
          resolve();
        };
        s.on('data', onData);
      });
      const fail = (e) => { clearTimeout(t); reject(e); };
      this.launch(script, port, token, fail).catch(fail);
    });
    try { await connected; } finally { server.close(); }
  }
  launch(script, port, token, fail = () => {}) {
    const exe = process.execPath;
    const denied = () => new Error('Administratorrechte wurden nicht erteilt.');
    if (process.platform === 'win32') {
      const q = (s) => `'${String(s).replace(/'/g, "''")}'`;
      const inner = `$env:ELECTRON_RUN_AS_NODE='1'; & ${q(exe)} ${q(script)} ${port} ${token}`;
      const enc = Buffer.from(inner, 'utf16le').toString('base64');
      const outer = `Start-Process -FilePath powershell.exe -Verb RunAs -WindowStyle Hidden -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-EncodedCommand','${enc}'`;
      return new Promise((res, rej) => execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', outer], { windowsHide: true, timeout: 120000 }, (err) => (err ? rej(denied()) : res())));
    }
    if (process.platform === 'linux') {
      return new Promise((res, rej) => {
        const p = spawn('pkexec', ['env', 'ELECTRON_RUN_AS_NODE=1', exe, script, String(port), token], { stdio: 'ignore', detached: true });
        p.on('error', () => rej(new Error('pkexec ist nicht verfügbar. OpenSuite alternativ mit sudo starten.')));
        p.on('spawn', res);
        p.on('exit', (c) => { if (c) fail(c === 126 || c === 127 ? denied() : new Error(`Der Helfer wurde beendet (Code ${c}).`)); });
        p.unref();
      });
    }
    if (process.platform === 'darwin') {
      return new Promise((res, rej) => execFile('osascript', ['-e', macScript(exe, script, port, token).as], { timeout: 120000 }, (err) => (err ? rej(denied()) : res())));
    }
    return Promise.reject(new Error('Auf diesem System können nur Abbilder untersucht werden.'));
  }
  attach(s, rest) {
    this.sock = s;
    s.on('data', (d) => this.onData(d));
    s.on('close', () => { this.sock = null; for (const [, [, j]] of this.wait) j(new Error('Der Helfer wurde beendet.')); this.wait.clear(); });
    if (rest) this.onData(rest);
  }
  onData(d) {
    this.buf += d;
    let i;
    while ((i = this.buf.indexOf('\n')) >= 0) {
      const line = this.buf.slice(0, i);
      this.buf = this.buf.slice(i + 1);
      let m; try { m = JSON.parse(line); } catch { continue; }
      const w = this.wait.get(m.id);
      if (!w) continue;
      this.wait.delete(m.id);
      m.ok ? w[0](m.result) : w[1](new Error(m.error));
    }
  }
  call(op, args) {
    if (!this.sock) return Promise.reject(new Error('Der Helfer läuft nicht.'));
    const id = ++this.n;
    return new Promise((res, rej) => { this.wait.set(id, [res, rej]); this.sock.write(JSON.stringify({ id, op, args }) + '\n'); });
  }
  stop() { this.sock?.destroy(); this.sock = null; }
}

function macScript(exe, script, port, token) {
  const sh = (x) => `'${String(x).replace(/'/g, `'\\''`)}'`;
  const cmd = `ELECTRON_RUN_AS_NODE=1 ${sh(exe)} ${sh(script)} ${Number(port)} ${String(token).replace(/[^0-9a-f]/g, '')} >/dev/null 2>&1 &`;
  return { cmd, as: `do shell script "${cmd.replace(/\\/g, '\\\\').replace(/"/g, '\\"')}" with administrator privileges with prompt "OpenRecover möchte Datenträger nur lesend öffnen."` };
}

// ---------- IPC ----------
function register(ipcMain, { app, BrowserWindow, dialog, shell }) {
  const handles = new Map(), jobs = new Map(), helper = new Helper();
  let disks = [], nextH = 1;
  const sessDir = () => path.join(app.getPath('userData'), 'OpenRecover', 'Sitzungen');
  const win = (e) => BrowserWindow.fromWebContents(e.sender) || undefined;
  const H = (h) => { const x = handles.get(h); if (!x) throw new Error('Quelle ist nicht mehr geöffnet.'); return x; };
  const addHandle = (o) => { const h = String(nextH++); handles.set(h, o); return { handle: h, size: o.size, kind: o.kind, path: o.path, name: o.name }; };

  const openImage = (p) => {
    if (typeof p !== 'string' || isDevice(p) || !fs.statSync(p).isFile()) throw new Error('Bitte eine Abbilddatei wählen.');
    const r = openReadOnly(p);
    return addHandle({ kind: 'image', path: p, name: path.basename(p), size: r.size, read: async (o, l) => r.read(o, l), bad: async () => ({ count: r.badCount, ranges: r.bad }), badCount: () => r.badCount, close: () => r.close() });
  };

  const ops = {
    platform: () => ({ platform: process.platform, raw: ['win32', 'linux', 'darwin'].includes(process.platform), helper: helper.running }),
    disks: async () => (disks = await listDisks()),
    chooseImage: async (e) => {
      const r = await dialog.showOpenDialog(win(e), { title: 'Abbild öffnen', properties: ['openFile'], filters: [{ name: 'Datenträgerabbilder', extensions: ['img', 'dd', 'raw', 'bin', 'iso', 'vhd', '001'] }, { name: 'Alle Dateien', extensions: ['*'] }] });
      return r.canceled ? null : openImage(r.filePaths[0]);
    },
    openImage: (_e, { path: p }) => openImage(p),
    openDisk: async (_e, { path: p }) => {
      const d = disks.find((x) => x.path === p) || disks.flatMap((x) => x.parts.map((q) => ({ ...q, sector: x.sector, name: `${x.name} – Partition ${q.number}` }))).find((q) => q.path === p);
      if (!d || !isDevice(p)) throw new Error('Unbekannter Datenträger. Bitte die Liste neu laden.');
      const name = d.name || p;
      if (helper.running) {
        const { h, size } = await helper.call('open', { path: p, size: d.size, sector: d.sector });
        let bad = 0;
        return addHandle({
          kind: 'device', path: p, name, size,
          read: async (o, l) => { const r = await helper.call('read', { h, off: o, len: l }); bad = r.bad; return Buffer.from(r.data, 'base64'); },
          bad: () => helper.call('bad', { h }), badCount: () => bad, close: () => helper.call('close', { h }).catch(() => {}),
        });
      }
      try {
        const r = openReadOnly(p, { size: d.size, sector: d.sector });
        return addHandle({ kind: 'device', path: p, name, size: r.size, read: async (o, l) => r.read(o, l), bad: async () => ({ count: r.badCount, ranges: r.bad }), badCount: () => r.badCount, close: () => r.close() });
      } catch (err) {
        if (err.code === 'EACCES' || err.code === 'EPERM') return { needAdmin: true };
        throw new Error(errText(err));
      }
    },
    elevate: async () => { await helper.start(); await helper.call('ping'); return { ok: true }; },
    read: async (_e, { handle, off, len }) => {
      if (!(len > 0 && len <= MAX_READ)) throw new Error('Ungültiger Lesebereich.');
      return new Uint8Array(await H(handle).read(off, len));
    },
    badSectors: async (_e, { handle }) => { const x = H(handle); return { count: x.badCount() }; },
    close: async (_e, { handle }) => { const x = handles.get(handle); handles.delete(handle); await x?.close(); return true; },
    smart: (_e, { id }) => smart(id, disks),
    chooseDest: async (e) => {
      const r = await dialog.showOpenDialog(win(e), { title: 'Zielordner für gerettete Dateien', properties: ['openDirectory', 'createDirectory'] });
      return r.canceled ? null : r.filePaths[0];
    },
    checkDest: (_e, { handle, dest, need }) => { const x = H(handle); return checkDestination({ source: x, dest, need: Number(need) || 0 }); },
    recover: async (e, { handle, dest, files, job: id }) => {
      const x = H(handle);
      const need = arr(files).reduce((a, f) => a + (Number(f.size) || 0), 0) + arr(files).length * 4096 + (1 << 20);
      const chk = await checkDestination({ source: x, dest, need });
      if (!chk.ok) return { ok: false, errors: chk.errors };
      const signal = { aborted: false };
      jobs.set(id, signal);
      try {
        const r = await copyFiles({ dest, files: arr(files), source: { name: x.name, path: x.path, kind: x.kind, size: x.size } }, x, { signal, progress: throttle((p) => e.sender.send('recover-progress', { job: id, ...p })) });
        return { ok: true, warnings: chk.warnings, ...r };
      } finally { jobs.delete(id); }
    },
    chooseImageTarget: async (e, { name }) => {
      const r = await dialog.showSaveDialog(win(e), { title: 'Abbild speichern', defaultPath: `${safeName(name || 'Datenträger')}.img`, filters: [{ name: 'Rohes Abbild', extensions: ['img'] }] });
      return r.canceled ? null : r.filePath;
    },
    image: async (e, { handle, file, job: id }) => {
      const x = H(handle);
      if (fs.existsSync(file)) return { ok: false, errors: ['Die Zieldatei existiert bereits. Es wird nichts überschrieben.'] };
      const chk = await checkDestination({ source: x, dest: path.dirname(file), need: x.size + (1 << 20) });
      if (!chk.ok) return { ok: false, errors: chk.errors };
      const signal = { aborted: false };
      jobs.set(id, signal);
      try { return { ok: true, file, info: await makeImage(x, file, { signal, source: { name: x.name, path: x.path }, progress: throttle((p) => e.sender.send('recover-progress', { job: id, ...p })) }) }; }
      finally { jobs.delete(id); }
    },
    cancel: (_e, { job: id }) => { const s = jobs.get(id); if (s) s.aborted = true; return !!s; },
    showFolder: (_e, { path: p }) => shell.openPath(p),
    sessionSave: (_e, { id, state }) => {
      const dir = sessDir();
      fs.mkdirSync(dir, { recursive: true });
      const name = /^[\w-]{1,64}$/.test(id || '') ? id : crypto.randomBytes(8).toString('hex');
      const tmp = path.join(dir, name + '.json.tmp');
      fs.writeFileSync(tmp, JSON.stringify(state));
      fs.renameSync(tmp, path.join(dir, name + '.json'));
      return name;
    },
    sessionList: () => {
      const dir = sessDir();
      if (!fs.existsSync(dir)) return [];
      return fs.readdirSync(dir).filter((f) => f.endsWith('.json')).map((f) => {
        try {
          const st = JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8'));
          return { id: f.slice(0, -5), source: st.source, updated: st.updated, files: (st.files || []).length, deep: st.deep };
        } catch { return null; }
      }).filter(Boolean).sort((a, b) => String(b.updated).localeCompare(String(a.updated)));
    },
    sessionLoad: (_e, { id }) => { if (!/^[\w-]{1,64}$/.test(id)) throw new Error('Ungültige Sitzung.'); return JSON.parse(fs.readFileSync(path.join(sessDir(), id + '.json'), 'utf8')); },
    sessionDelete: (_e, { id }) => { if (!/^[\w-]{1,64}$/.test(id)) throw new Error('Ungültige Sitzung.'); fs.rmSync(path.join(sessDir(), id + '.json'), { force: true }); return true; },
  };

  ipcMain.handle('recover', async (e, op, args) => {
    if (!Object.prototype.hasOwnProperty.call(ops, op)) throw new Error('Unbekannte Anfrage.');
    try { return await ops[op](e, args || {}); }
    catch (err) { throw new Error(errText(err)); }
  });
  app.on('before-quit', () => { for (const x of handles.values()) x.close(); helper.stop(); });
}

const throttle = (fn, ms = 200) => { let t = 0; return (p) => { const n = Date.now(); if (n - t >= ms || p.done >= p.total) { t = n; fn(p); } }; };

// ---------- SMART ----------
async function smart(id, disks) {
  const d = disks.find((x) => x.id === id);
  if (!d) throw new Error('Unbekannter Datenträger.');
  if (process.platform === 'win32') {
    const n = Number(String(id).replace('PhysicalDrive', ''));
    const r = await ps(`$ErrorActionPreference='SilentlyContinue'; $p = Get-PhysicalDisk | Where-Object DeviceId -eq '${n}'; $c = $p | Get-StorageReliabilityCounter; ConvertTo-Json -InputObject ([ordered]@{ health = [string]$p.HealthStatus; status = [string]($p.OperationalStatus -join ', '); temp = $c.Temperature; wear = $c.Wear; hours = $c.PowerOnHours; readErr = $c.ReadErrorsUncorrected; readTotal = $c.ReadErrorsTotal; writeErr = $c.WriteErrorsUncorrected; starts = $c.StartStopCycleCount }) -Compress`);
    if (!r) return { available: false, reason: 'Keine Zustandsdaten erhalten.' };
    const rows = [['Zustand (Windows)', r.health], ['Betriebsstatus', r.status], ['Temperatur', r.temp != null ? `${r.temp} °C` : ''], ['Verschleiss', r.wear != null ? `${r.wear} %` : ''], ['Betriebsstunden', r.hours], ['Nicht korrigierbare Lesefehler', r.readErr], ['Lesefehler gesamt', r.readTotal], ['Nicht korrigierbare Schreibfehler', r.writeErr], ['Starts', r.starts]].filter(([, v]) => v !== '' && v != null);
    const failing = /Unhealthy|Warning/i.test(r.health || '') || Number(r.readErr) > 0;
    return { available: true, rows, failing, note: rows.length <= 2 ? 'Detailwerte gibt Windows oft nur mit Administratorrechten heraus.' : '' };
  }
  if (process.platform === 'linux' || process.platform === 'darwin') {
    const mac = process.platform === 'darwin';
    const dev = mac ? d.path.replace('/dev/rdisk', '/dev/disk') : d.path;
    let j = null;
    for (const bin of mac ? ['smartctl', '/opt/homebrew/bin/smartctl', '/usr/local/bin/smartctl'] : ['smartctl']) {
      try { j = JSON.parse(await run(bin, ['-j', '-H', '-A', dev], 30000)); } catch { j = null; }
      if (j) break;
    }
    if (!j && mac && d.health) {
      return { available: true, rows: [['SMART-Status (macOS)', d.health]], failing: /Failing/i.test(d.health), note: 'Mehr Werte zeigt smartctl (z. B. über Homebrew: smartmontools).' };
    }
    if (!j) return { available: false, reason: mac ? 'macOS meldet für diesen Datenträger keinen SMART-Status. Für Details smartmontools installieren.' : 'smartctl (smartmontools) ist nicht installiert oder braucht Root-Rechte.' };
    const attr = Object.fromEntries(arr(j.ata_smart_attributes && j.ata_smart_attributes.table).map((a) => [a.id, a.raw && a.raw.value]));
    const nv = j.nvme_smart_health_information_log || {};
    const rows = [['Selbsttest', j.smart_status ? (j.smart_status.passed ? 'bestanden' : 'NICHT bestanden') : ''], ['Temperatur', j.temperature ? `${j.temperature.current} °C` : ''], ['Betriebsstunden', j.power_on_time ? j.power_on_time.hours : ''],
      ['Umgelagerte Sektoren', attr[5]], ['Ausstehende Sektoren', attr[197]], ['Nicht korrigierbare Sektoren', attr[198]], ['Verschleiss (NVMe)', nv.percentage_used != null ? `${nv.percentage_used} %` : ''], ['Medienfehler (NVMe)', nv.media_errors]].filter(([, v]) => v !== '' && v != null);
    const failing = (j.smart_status && !j.smart_status.passed) || Number(attr[5]) > 0 || Number(attr[197]) > 0 || Number(attr[198]) > 0 || Number(nv.media_errors) > 0;
    return { available: true, rows, failing };
  }
  return { available: false, reason: 'Auf diesem System nicht verfügbar.' };
}

module.exports = register;
Object.assign(module.exports, { listDisks, parseLsblk, normWin, parsePlist, normMac, macScript, diskOf, sameDisk, checkDestination, copyFiles, makeImage, safeName, safeRel, uniquePath, Helper });
