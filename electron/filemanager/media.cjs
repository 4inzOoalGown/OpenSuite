// OpenFile: Audio und Video für die Vorschau streamen (nur 127.0.0.1, ein Token pro Datei)
const http = require('http');
const fs = require('fs');
const fsp = fs.promises;
const path = require('path');
const crypto = require('crypto');
const { FmError, absPath } = require('./safe.cjs');

const TYPES = { mp3: 'audio/mpeg', wav: 'audio/wav', ogg: 'audio/ogg', oga: 'audio/ogg', opus: 'audio/ogg', flac: 'audio/flac', m4a: 'audio/mp4', aac: 'audio/aac', weba: 'audio/webm', mp4: 'video/mp4', m4v: 'video/mp4', webm: 'video/webm', mkv: 'video/webm', mov: 'video/quicktime', ogv: 'video/ogg' };
const MAX_TOKENS = 6, TTL = 6 * 3600e3;
const tokens = new Map();
let server = null, port = 0, starting = null;

function serve(req, res) {
  const fail = (code) => { res.writeHead(code, { 'Content-Type': 'text/plain' }); res.end(String(code)); };
  if (req.headers.host !== `127.0.0.1:${port}`) return fail(403);
  if (req.method !== 'GET' && req.method !== 'HEAD') return fail(405);
  const t = tokens.get(String(req.url || '').slice(1).split(/[/?]/)[0]);
  if (!t || Date.now() - t.at > TTL) return fail(404);
  fs.stat(t.file, (err, st) => {
    if (err || !st.isFile()) return fail(404);
    const size = st.size;
    const head = { 'Content-Type': TYPES[path.extname(t.file).slice(1).toLowerCase()] || 'application/octet-stream', 'Accept-Ranges': 'bytes', 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff' };
    let start = 0, end = size - 1, code = 200;
    const m = /^bytes=(\d*)-(\d*)$/.exec(req.headers.range || '');
    if (m && size) {
      if (m[1] === '') { start = Math.max(0, size - (+m[2] || 0)); } else { start = +m[1]; if (m[2] !== '') end = Math.min(+m[2], size - 1); }
      if (start > end || start >= size) { res.writeHead(416, { 'Content-Range': `bytes */${size}` }); return res.end(); }
      code = 206; head['Content-Range'] = `bytes ${start}-${end}/${size}`;
    }
    head['Content-Length'] = size ? end - start + 1 : 0;
    res.writeHead(code, head);
    if (req.method === 'HEAD' || !size) return res.end();
    const rs = fs.createReadStream(t.file, { start, end });
    rs.on('error', () => res.destroy());
    res.on('close', () => rs.destroy());
    rs.pipe(res);
  });
}

function ensure() {
  if (server) return Promise.resolve();
  if (!starting) starting = new Promise((resolve, reject) => {
    const s = http.createServer(serve);
    s.on('error', (e) => { starting = null; reject(e); });
    s.listen(0, '127.0.0.1', () => { server = s; port = s.address().port; s.unref(); resolve(); });
  });
  return starting;
}

async function url(file) {
  const f = absPath(file);
  const st = await fsp.stat(f).catch(() => null);
  if (!st || !st.isFile()) throw new FmError('Datei nicht gefunden', 'ENOENT');
  if (!TYPES[path.extname(f).slice(1).toLowerCase()]) throw new FmError('Keine Audio- oder Videodatei');
  await ensure();
  const token = crypto.randomBytes(24).toString('base64url');
  tokens.set(token, { file: f, at: Date.now() });
  while (tokens.size > MAX_TOKENS) tokens.delete(tokens.keys().next().value);
  return `http://127.0.0.1:${port}/${token}`;
}

function drop(u) {
  const m = /^http:\/\/127\.0\.0\.1:\d+\/([\w-]+)$/.exec(String(u || ''));
  if (m) tokens.delete(m[1]);
  return true;
}

function close() { server?.close(); server = null; starting = null; tokens.clear(); }

module.exports = { url, drop, close, TYPES };
