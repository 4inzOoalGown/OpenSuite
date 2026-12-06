// Baustellenfotos: Ordner lesen (mit Aufnahmedatum aus EXIF), umbenennen/kopieren mit Rückgängig, Dateien schreiben.
const fs = require('fs');
const path = require('path');

const IMG = /\.(jpe?g|png|heic|heif|tiff?|webp)$/i;
/** Aufnahmedatum aus einem TIFF-Block (EXIF): DateTimeOriginal, sonst DateTime */
function tiffDate(buf, t) {
  const le = buf.toString('latin1', t, t + 2) === 'II';
  const u16 = (p) => (le ? buf.readUInt16LE(p) : buf.readUInt16BE(p)), u32 = (p) => (le ? buf.readUInt32LE(p) : buf.readUInt32BE(p));
  const ifd = (start, tag) => { const cnt = u16(t + start); for (let i = 0; i < cnt; i++) { const e = t + start + 2 + i * 12; if (u16(e) === tag) return { type: u16(e + 2), count: u32(e + 4), val: e + 8 }; } return null; };
  const ex = ifd(u32(t + 4), 0x8769);
  const pick = (ex ? ifd(u32(ex.val), 0x9003) : null) || ifd(u32(t + 4), 0x0132);
  if (!pick) return null;
  const s = buf.toString('latin1', t + u32(pick.val), t + u32(pick.val) + 19);
  const m = s.match(/^(\d{4}):(\d{2}):(\d{2}) (\d{2}):(\d{2}):(\d{2})/);
  return m ? `${m[1]}-${m[2]}-${m[3]}T${m[4]}:${m[5]}:${m[6]}` : null;
}
/** HEIC/HEIF (iPhone): EXIF-Element über meta/iinf/iloc finden */
function heicDate(fd) {
  const head = Buffer.alloc(262144); const n = fs.readSync(fd, head, 0, head.length, 0);
  const boxes = (s, e) => { const out = []; for (let o = s; o + 8 <= e;) { let size = head.readUInt32BE(o); const type = head.toString('latin1', o + 4, o + 8); let h = 8; if (size === 1) { size = Number(head.readBigUInt64BE(o + 8)); h = 16; } else if (size === 0) size = e - o; if (size < h) break; out.push({ type, s: o + h, e: Math.min(e, o + size) }); o += size; } return out; };
  if (head.toString('latin1', 4, 8) !== 'ftyp') return null;
  const meta = boxes(0, n).find((x) => x.type === 'meta'); if (!meta) return null;
  const kids = boxes(meta.s + 4, meta.e), iinf = kids.find((x) => x.type === 'iinf'), iloc = kids.find((x) => x.type === 'iloc');
  if (!iinf || !iloc) return null;
  let id0 = -1;
  for (const b of boxes(iinf.s + 4 + (head[iinf.s] === 0 ? 2 : 4), iinf.e)) {
    const v = head[b.s]; if (b.type !== 'infe' || v < 2) continue;
    const id = v === 2 ? head.readUInt16BE(b.s + 4) : head.readUInt32BE(b.s + 4);
    if (head.toString('latin1', b.s + 4 + (v === 2 ? 2 : 4) + 2, b.s + 4 + (v === 2 ? 2 : 4) + 6) === 'Exif') { id0 = id; break; }
  }
  if (id0 < 0) return null;
  const lv = head[iloc.s]; let p = iloc.s + 4;
  const os = head[p] >> 4, ls = head[p] & 15, bs = head[p + 1] >> 4, is = lv >= 1 ? head[p + 1] & 15 : 0; p += 2;
  const rd = (k) => { const v = k === 0 ? 0 : k === 4 ? head.readUInt32BE(p) : k === 8 ? Number(head.readBigUInt64BE(p)) : head.readUInt16BE(p); p += k; return v; };
  const cnt = lv < 2 ? rd(2) : rd(4);
  for (let i = 0; i < cnt; i++) {
    const id = lv < 2 ? rd(2) : rd(4); if (lv >= 1) rd(2); rd(2);
    const base = rd(bs), ext = rd(2); let off = -1, len = 0;
    for (let k = 0; k < ext; k++) { if (lv >= 1 && is) rd(is); const o = rd(os), l = rd(ls); if (k === 0) { off = base + o; len = l; } }
    if (id === id0 && off >= 0) {
      const ex = Buffer.alloc(Math.min(len, 131072)); fs.readSync(fd, ex, 0, ex.length, off);
      const t = 4 + ex.readUInt32BE(0);
      return t + 8 < ex.length ? tiffDate(ex, t) : null;
    }
  }
  return null;
}
/** Aufnahmedatum (DateTimeOriginal) aus einer JPEG oder HEIC lesen */
function exifDate(file) {
  let fd;
  try {
    fd = fs.openSync(file, 'r');
    if (/\.hei[cf]$/i.test(file)) return heicDate(fd);
    const buf = Buffer.alloc(131072); const n = fs.readSync(fd, buf, 0, buf.length, 0);
    if (buf[0] !== 0xff || buf[1] !== 0xd8) return null;
    let o = 2;
    while (o + 4 < n) {
      if (buf[o] !== 0xff) return null;
      const marker = buf[o + 1], len = buf.readUInt16BE(o + 2);
      if (marker === 0xe1 && buf.toString('latin1', o + 4, o + 10) === 'Exif\0\0') {
        return tiffDate(buf, o + 10);
      }
      if (marker === 0xda) return null;
      o += 2 + len;
    }
  } catch { /* nicht lesbar */ } finally { if (fd) fs.closeSync(fd); }
  return null;
}

const LOG = '.opensuite-umbenennen.json';
// Ortszeit wie die Kameradaten (EXIF hat keine Zeitzone), sonst ergibt ein Foto kurz nach Mitternacht den Vortag
const localIso = (d) => new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 19);

module.exports = function register(ipcMain) {
  ipcMain.handle('photos-list', (_e, dir) => {
    if (!dir || !fs.existsSync(dir)) throw new Error('Ordner nicht gefunden');
    return fs.readdirSync(dir).filter((f) => IMG.test(f)).map((f) => {
      const p = path.join(dir, f), st = fs.statSync(p);
      return { name: f, size: st.size, mtime: localIso(st.mtime), taken: /\.(jpe?g|hei[cf])$/i.test(f) ? exifDate(p) : null };
    });
  });
  ipcMain.handle('photos-read', (_e, dir, name) => new Uint8Array(fs.readFileSync(path.join(dir, path.basename(name)))));
  ipcMain.handle('photos-write', (_e, dir, name, data) => {
    fs.mkdirSync(dir, { recursive: true });
    const t = path.join(dir, path.basename(String(name)));
    if (fs.existsSync(t)) throw new Error('Datei gibt es schon: ' + path.basename(t));
    fs.writeFileSync(t, Buffer.from(data)); return t;
  });
  // Umbenennen im Ordner, zweistufig (gegen Namenskonflikte), mit Protokoll für Rückgängig
  ipcMain.handle('photos-rename', (_e, dir, pairs) => {
    const bad = pairs.find((p) => !p.to || /[<>:"/\|?*]/.test(p.to));
    if (bad) throw new Error('Ungültiger Dateiname: ' + bad.to);
    const targets = new Set(pairs.map((p) => p.to.toLowerCase()));
    if (targets.size !== pairs.length) throw new Error('Mehrere Fotos bekämen denselben Namen. Muster mit {Nr} verwenden.');
    const keep = fs.readdirSync(dir).filter((f) => !pairs.some((p) => p.from === f)).map((f) => f.toLowerCase());
    const clash = pairs.find((p) => keep.includes(p.to.toLowerCase()));
    if (clash) throw new Error(`Im Ordner gibt es schon eine andere Datei „${clash.to}“.`);
    const tmp = pairs.map((p, i) => ({ ...p, tmp: `.os-tmp-${Date.now()}-${i}${path.extname(p.from)}` }));
    for (const p of tmp) fs.renameSync(path.join(dir, p.from), path.join(dir, p.tmp));
    for (const p of tmp) fs.renameSync(path.join(dir, p.tmp), path.join(dir, p.to));
    fs.writeFileSync(path.join(dir, LOG), JSON.stringify({ date: new Date().toISOString(), pairs }, null, 1));
    return pairs.length;
  });
  ipcMain.handle('photos-undo-info', (_e, dir) => { try { return JSON.parse(fs.readFileSync(path.join(dir, LOG), 'utf8')); } catch { return null; } });
  ipcMain.handle('photos-undo', (_e, dir) => {
    const log = JSON.parse(fs.readFileSync(path.join(dir, LOG), 'utf8'));
    const tmp = log.pairs.filter((p) => fs.existsSync(path.join(dir, p.to))).map((p, i) => ({ ...p, tmp: `.os-tmp-u-${Date.now()}-${i}${path.extname(p.to)}` }));
    for (const p of tmp) fs.renameSync(path.join(dir, p.to), path.join(dir, p.tmp));
    for (const p of tmp) fs.renameSync(path.join(dir, p.tmp), path.join(dir, p.from));
    fs.rmSync(path.join(dir, LOG), { force: true });
    return tmp.length;
  });
};
