// OpenFile: Archive (ZIP eingebaut, 7z/TAR über 7-Zip oder Windows-tar)
const fs = require('fs');
const fsp = fs.promises;
const path = require('path');
const { spawn } = require('child_process');
const zip = require('./zip.cjs');
const { FmError, isInside, WIN } = require('./safe.cjs');

const KIND = (f) => {
  const n = f.toLowerCase();
  if (/\.(zip|jar|docx|xlsx|pptx|odt|ods|epub|apk|3mf|knxproj)$/.test(n)) return 'zip';
  if (n.endsWith('.7z')) return '7z';
  if (/\.(tar|tgz|tar\.gz|tbz2|tar\.bz2|txz|tar\.xz)$/.test(n)) return 'tar';
  if (/\.(rar|iso|cab)$/.test(n)) return 'other';
  return null;
};

let toolCache;
function tools() {
  if (toolCache) return toolCache;
  const cand7 = WIN ? [process.env.ProgramFiles, process.env['ProgramFiles(x86)']].filter(Boolean).map((p) => path.join(p, '7-Zip', '7z.exe')) : ['/usr/bin/7z', '/usr/bin/7za', '/usr/bin/7zz', '/usr/local/bin/7z', '/opt/homebrew/bin/7z'];
  const candTar = WIN ? [path.join(process.env.SystemRoot || 'C:/Windows', 'System32', 'tar.exe')] : ['/usr/bin/bsdtar', '/usr/local/bin/bsdtar'];
  const gnuTar = WIN ? null : ['/usr/bin/tar', '/bin/tar', '/usr/local/bin/tar'].find((f) => fs.existsSync(f)) || null;
  toolCache = { sevenZip: cand7.find((f) => fs.existsSync(f)) || null, bsdtar: candTar.find((f) => fs.existsSync(f)) || null, gnuTar };
  return toolCache;
}

function proc(exe, args, { cwd, signal, onLine } = {}) {
  return new Promise((resolve, reject) => {
    const p = spawn(exe, args, { cwd, windowsHide: true });
    let out = '', err = '';
    const kill = () => p.kill();
    signal?.addEventListener('abort', kill, { once: true });
    p.stdout.on('data', (b) => { const s = b.toString('utf8'); out += s; if (onLine) s.split(/\r?\n/).forEach((l) => l && onLine(l)); });
    p.stderr.on('data', (b) => { err = (err + b.toString('utf8')).slice(-4000); });
    p.on('error', (e) => reject(new FmError(`${path.basename(exe)} konnte nicht gestartet werden: ${e.message}`)));
    p.on('close', (code) => {
      signal?.removeEventListener('abort', kill);
      if (signal?.aborted) return reject(new FmError('Abgebrochen', 'ECANCEL'));
      if (code !== 0) return reject(new FmError(`${path.basename(exe)}: ${err.trim().split(/\r?\n/).slice(-2).join(' ') || 'Fehlercode ' + code}`));
      resolve(out);
    });
  });
}

function capabilities() {
  const t = tools();
  return { zip: { read: true, write: true }, '7z': { read: !!(t.sevenZip || t.bsdtar), write: !!(t.sevenZip || t.bsdtar) }, tar: { read: !!(t.sevenZip || t.bsdtar || t.gnuTar), write: !!(t.bsdtar || t.gnuTar) }, tool: t.sevenZip ? '7-Zip' : t.bsdtar ? 'tar (libarchive)' : t.gnuTar ? 'GNU tar' : '' };
}

function parse7zSlt(out) {
  const entries = [];
  const blocks = out.split(/\r?\n----------\r?\n/).slice(1).join('\n\n').split(/\r?\n\r?\n/);
  for (const b of blocks) {
    const kv = Object.fromEntries(b.split(/\r?\n/).map((l) => { const i = l.indexOf(' = '); return i > 0 ? [l.slice(0, i), l.slice(i + 3)] : null; }).filter(Boolean));
    if (!kv.Path) continue;
    entries.push({ name: kv.Path.replace(/\\/g, '/'), dir: kv.Folder === '+' || /D/.test(kv.Attributes || ''), link: false, size: +kv.Size || 0, csize: +kv['Packed Size'] || 0, crc: kv.CRC ? parseInt(kv.CRC, 16) : null, method: 0, methodName: kv.Method || '', encrypted: kv.Encrypted === '+', mtime: kv.Modified ? Date.parse(kv.Modified.replace(' ', 'T')) || 0 : 0 });
  }
  return entries;
}

function parseTarTv(out) {
  return out.split(/\r?\n/).filter(Boolean).map((l) => {
    const m = l.match(/^([dl\-bcps])\S*\s+\d+\s+\S+\s+\S+\s+(\d+)\s+(\w{3}\s+\d+\s+[\d:]+|\d{4}-\d\d-\d\d\s+[\d:]+)\s+(.*)$/) || l.match(/^([dl\-bcps])\S*\s+\S+\s+(\d+)\s+(\d{4}-\d\d-\d\d\s+[\d:]+)\s+(.*)$/);
    if (!m) return null;
    const name = m[4].replace(/ -> .*$/, '').replace(/\/+$/, '');
    return { name, dir: m[1] === 'd', link: m[1] === 'l', size: +m[2], csize: 0, crc: null, method: 0, methodName: '', encrypted: false, mtime: Date.parse(m[3]) || 0 };
  }).filter(Boolean);
}

async function list(file) {
  const k = KIND(file);
  if (k === 'zip') return { kind: k, ...(await zip.list(file)) };
  const t = tools();
  if (t.sevenZip) return { kind: k || 'other', entries: parse7zSlt(await proc(t.sevenZip, ['l', '-slt', '-sccUTF-8', '--', file])), comment: '' };
  if (t.bsdtar) return { kind: k || 'other', entries: parseTarTv(await proc(t.bsdtar, ['-tvf', file])), comment: '' };
  if (k === 'tar' && t.gnuTar) return { kind: k, entries: parseTarTv(await proc(t.gnuTar, ['--full-time', '-tvf', file])), comment: '' };
  throw new FmError('Für dieses Archiv fehlt ein Entpacker (7-Zip installieren oder Windows 10/11 verwenden)', 'ENOTOOL');
}

async function verifyTree(root) {
  const real = await fsp.realpath(root);
  const stack = [root];
  while (stack.length) {
    const d = stack.pop();
    for (const e of await fsp.readdir(d, { withFileTypes: true })) {
      const p = path.join(d, e.name);
      if (e.isSymbolicLink()) {
        const t = await fsp.realpath(p).catch(() => null);
        if (!t || !isInside(real, t)) { await fsp.rm(p, { force: true }); continue; }
      }
      if (e.isDirectory()) stack.push(p);
    }
  }
}

async function extractExternal(file, dest, names, signal) {
  const t = tools(), k = KIND(file);
  if (t.sevenZip) await proc(t.sevenZip, ['x', '-y', '-aou', '-snl-', '-spd', `-o${dest}`, '--', file, ...(names || [])], { signal });
  else if (t.bsdtar) await proc(t.bsdtar, ['-xf', file, '-C', dest, '--', ...(names || [])], { signal });
  else if (k === 'tar' && t.gnuTar) await proc(t.gnuTar, ['-xf', file, '-C', dest, '--no-same-owner', '--no-wildcards', '--', ...(names || [])], { signal });
  else throw new FmError('Für dieses Archiv fehlt ein Entpacker', 'ENOTOOL');
  await verifyTree(dest);
}

async function create(out, items, { format = 'zip', signal, onBytes, onFile } = {}) {
  if (format === 'zip') throw new FmError('ZIP wird direkt geschrieben');
  const t = tools();
  const cwd = path.dirname(items[0]);
  const rel = items.map((i) => path.relative(cwd, i));
  if (t.sevenZip) await proc(t.sevenZip, ['a', format === '7z' ? '-t7z' : '-ttar', '-snl', '-spd', out, '--', ...rel], { cwd, signal, onLine: onFile });
  else if (t.bsdtar) await proc(t.bsdtar, [format === '7z' ? '--format=7zip' : '--format=pax', '-cf', out, '--', ...rel], { cwd, signal });
  else if (format === 'tar' && t.gnuTar) await proc(t.gnuTar, ['-cf', out, '--', ...rel], { cwd, signal });
  else throw new FmError(`${format.toUpperCase()} kann hier nicht geschrieben werden (7-Zip fehlt)`, 'ENOTOOL');
  onBytes?.(0);
}

module.exports = { KIND, tools, capabilities, list, extractExternal, create, verifyTree, parse7zSlt, parseTarTv };
