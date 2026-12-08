// OpenFile: ZIP lesen und schreiben (mit ZIP64), gestreamt
const fs = require('fs');
const fsp = fs.promises;
const zlib = require('zlib');
const { Transform } = require('stream');
const { pipeline } = require('stream/promises');
const { FmError } = require('./safe.cjs');

const CP437 = 'ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■ ';
const cp437 = (b) => Array.from(b, (c) => (c < 128 ? String.fromCharCode(c) : CP437[c - 128])).join('');
const METHODS = { 0: 'gespeichert', 8: 'Deflate', 9: 'Deflate64', 12: 'BZIP2', 14: 'LZMA', 93: 'Zstandard', 95: 'XZ', 99: 'AES' };

async function readAt(fh, pos, len) {
  const b = Buffer.alloc(len);
  let got = 0;
  while (got < len) { const r = await fh.read(b, got, len - got, pos + got); if (!r.bytesRead) break; got += r.bytesRead; }
  return b.subarray(0, got);
}

function dosDate(t, d) {
  if (!d) return 0;
  return new Date(((d >> 9) & 127) + 1980, ((d >> 5) & 15) - 1, d & 31, (t >> 11) & 31, (t >> 5) & 63, (t & 31) * 2).getTime();
}

async function list(file, { maxEntries = 2000000 } = {}) {
  const fh = await fsp.open(file, 'r');
  try {
    const size = (await fh.stat()).size;
    const tailLen = Math.min(size, 65557 + 20);
    const tail = await readAt(fh, size - tailLen, tailLen);
    let eo = -1;
    for (let i = tail.length - 22; i >= 0; i--) if (tail.readUInt32LE(i) === 0x06054b50) { eo = i; break; }
    if (eo < 0) throw new FmError('Keine gültige ZIP-Datei (Ende nicht gefunden)', 'EZIP');
    let count = tail.readUInt16LE(eo + 10), cdSize = tail.readUInt32LE(eo + 12), cdOff = tail.readUInt32LE(eo + 16);
    const commentLen = tail.readUInt16LE(eo + 20);
    if (eo >= 20 && tail.readUInt32LE(eo - 20) === 0x07064b50) {
      const z64 = Number(tail.readBigUInt64LE(eo - 20 + 8));
      const r = await readAt(fh, z64, 56);
      if (r.readUInt32LE(0) === 0x06064b50) { count = Number(r.readBigUInt64LE(32)); cdSize = Number(r.readBigUInt64LE(40)); cdOff = Number(r.readBigUInt64LE(48)); }
    }
    if (count > maxEntries) throw new FmError(`Archiv hat zu viele Einträge (${count})`, 'EZIP');
    if (cdOff + cdSize > size) throw new FmError('ZIP-Datei ist beschädigt oder unvollständig', 'EZIP');
    const cd = await readAt(fh, cdOff, cdSize);
    const entries = [];
    let o = 0;
    for (let i = 0; i < count && o + 46 <= cd.length; i++) {
      if (cd.readUInt32LE(o) !== 0x02014b50) throw new FmError('ZIP-Verzeichnis ist beschädigt', 'EZIP');
      const flags = cd.readUInt16LE(o + 8), method = cd.readUInt16LE(o + 10);
      const time = cd.readUInt16LE(o + 12), date = cd.readUInt16LE(o + 14), crc = cd.readUInt32LE(o + 16);
      let csize = cd.readUInt32LE(o + 20), usize = cd.readUInt32LE(o + 24);
      const nlen = cd.readUInt16LE(o + 28), elen = cd.readUInt16LE(o + 30), clen = cd.readUInt16LE(o + 32);
      const eattr = cd.readUInt32LE(o + 38);
      let lho = cd.readUInt32LE(o + 42);
      const nameBuf = cd.subarray(o + 46, o + 46 + nlen);
      let name = flags & 0x800 ? nameBuf.toString('utf8') : cp437(nameBuf);
      const extra = cd.subarray(o + 46 + nlen, o + 46 + nlen + elen);
      for (let e = 0; e + 4 <= extra.length;) {
        const id = extra.readUInt16LE(e), sz = extra.readUInt16LE(e + 2);
        if (id === 0x0001) {
          let q = e + 4;
          if (usize === 0xffffffff) { usize = Number(extra.readBigUInt64LE(q)); q += 8; }
          if (csize === 0xffffffff) { csize = Number(extra.readBigUInt64LE(q)); q += 8; }
          if (lho === 0xffffffff) { lho = Number(extra.readBigUInt64LE(q)); q += 8; }
        } else if (id === 0x7075 && !(flags & 0x800) && sz > 5) name = extra.subarray(e + 9, e + 4 + sz).toString('utf8');
        e += 4 + sz;
      }
      name = name.replace(/\\/g, '/');
      const dir = name.endsWith('/') || ((eattr >>> 16) & 0o170000) === 0o040000 || (eattr & 0x10) === 0x10;
      const link = ((eattr >>> 16) & 0o170000) === 0o120000;
      entries.push({ name: name.replace(/\/+$/, ''), dir, link, size: usize, csize, crc, method, methodName: METHODS[method] || `Methode ${method}`, encrypted: !!(flags & 1), mtime: dosDate(time, date), lho });
      o += 46 + nlen + elen + clen;
    }
    const comment = commentLen ? tail.subarray(eo + 22, eo + 22 + commentLen).toString('utf8') : '';
    return { entries, comment, size };
  } finally { await fh.close(); }
}

function crcCheck(expected, limit) {
  let crc = 0, n = 0;
  return new Transform({
    transform(c, _e, cb) {
      n += c.length;
      if (n > limit) return cb(new FmError('Eintrag ist grösser als im Archiv angegeben (beschädigt oder Archivbombe)', 'EZIP'));
      crc = zlib.crc32(c, crc); cb(null, c);
    },
    flush(cb) { if (expected != null && (crc >>> 0) !== (expected >>> 0)) return cb(new FmError('Prüfsumme (CRC) stimmt nicht: Eintrag ist beschädigt', 'ECRC')); cb(); },
  });
}

async function entryStream(file, entry) {
  if (entry.encrypted) throw new FmError(`„${entry.name}“ ist verschlüsselt und kann nicht entpackt werden`, 'EZIP');
  if (entry.method !== 0 && entry.method !== 8) throw new FmError(`Kompression „${entry.methodName}“ wird nicht unterstützt`, 'EZIP');
  const fh = await fsp.open(file, 'r');
  let start;
  try {
    const h = await readAt(fh, entry.lho, 30);
    if (h.readUInt32LE(0) !== 0x04034b50) throw new FmError('ZIP-Eintrag ist beschädigt', 'EZIP');
    start = entry.lho + 30 + h.readUInt16LE(26) + h.readUInt16LE(28);
  } finally { await fh.close(); }
  const raw = entry.csize ? fs.createReadStream(file, { start, end: start + entry.csize - 1, highWaterMark: 1 << 20 }) : require('stream').Readable.from([]);
  const parts = [raw];
  if (entry.method === 8) parts.push(zlib.createInflateRaw());
  parts.push(crcCheck(entry.crc, entry.size));
  return parts;
}

async function readEntry(file, entry, max = 32 * 1048576) {
  const parts = await entryStream(file, entry);
  const chunks = [];
  let n = 0;
  const full = new Error('voll');
  try {
    await pipeline(...parts, new Transform({ transform(c, _e, cb) { const room = max - n; if (room > 0) chunks.push(room >= c.length ? c : c.subarray(0, room)); n += c.length; cb(n > max ? full : null); } }));
  } catch (e) { if (e !== full) throw e; }
  return { data: Buffer.concat(chunks), truncated: n > max };
}

function dosTime(ms) {
  const d = new Date(ms || Date.now());
  const y = Math.max(1980, d.getFullYear());
  return { time: (d.getHours() << 11) | (d.getMinutes() << 5) | (d.getSeconds() >> 1), date: ((y - 1980) << 9) | ((d.getMonth() + 1) << 5) | d.getDate() };
}

class ZipWriter {
  constructor(fh) { this.fh = fh; this.pos = 0; this.cd = []; }
  static async create(file) { return new ZipWriter(await fsp.open(file, 'wx')); }
  async write(buf) { await this.fh.write(buf, 0, buf.length, this.pos); this.pos += buf.length; }
  header(name, method, mtime, z64) {
    const nb = Buffer.from(name, 'utf8'), { time, date } = dosTime(mtime);
    const h = Buffer.alloc(30 + nb.length + (z64 ? 20 : 0));
    h.writeUInt32LE(0x04034b50, 0); h.writeUInt16LE(z64 ? 45 : 20, 4); h.writeUInt16LE(0x800, 6); h.writeUInt16LE(method, 8);
    h.writeUInt16LE(time, 10); h.writeUInt16LE(date, 12); h.writeUInt16LE(nb.length, 26); h.writeUInt16LE(z64 ? 20 : 0, 28);
    nb.copy(h, 30);
    if (z64) { h.writeUInt16LE(1, 30 + nb.length); h.writeUInt16LE(16, 32 + nb.length); }
    return { h, nb, time, date };
  }
  async addDir(name, mtime) {
    const n = name.replace(/\/*$/, '/');
    const off = this.pos, { h, nb, time, date } = this.header(n, 0, mtime, false);
    await this.write(h);
    this.cd.push({ nb, method: 0, time, date, crc: 0, csize: 0, usize: 0, off, dir: true });
  }
  async addFile(name, src, { size, mtime, level = 6, signal, onBytes } = {}) {
    const z64 = size >= 0xfff00000;
    const method = level === 0 ? 0 : 8;
    const off = this.pos, { h, nb, time, date } = this.header(name, method, mtime, z64);
    await this.write(h);
    let crc = 0, usize = 0, csize = 0;
    const self = this;
    const counter = new Transform({ transform(c, _e, cb) { if (signal?.aborted) return cb(new FmError('Abgebrochen', 'ECANCEL')); crc = zlib.crc32(c, crc); usize += c.length; onBytes?.(c.length); cb(null, c); } });
    const sink = new (require('stream').Writable)({ write(c, _e, cb) { csize += c.length; self.fh.write(c, 0, c.length, self.pos).then(() => { self.pos += c.length; cb(); }, cb); } });
    const parts = [fs.createReadStream(src, { highWaterMark: 1 << 20 }), counter];
    if (method === 8) parts.push(zlib.createDeflateRaw({ level }));
    parts.push(sink);
    await pipeline(...parts);
    const fix = Buffer.alloc(12);
    fix.writeUInt32LE(crc >>> 0, 0);
    fix.writeUInt32LE(z64 ? 0xffffffff : csize, 4); fix.writeUInt32LE(z64 ? 0xffffffff : usize, 8);
    await this.fh.write(fix, 0, 12, off + 14);
    if (z64) { const e = Buffer.alloc(16); e.writeBigUInt64LE(BigInt(usize), 0); e.writeBigUInt64LE(BigInt(csize), 8); await this.fh.write(e, 0, 16, off + 30 + nb.length + 4); }
    else if (usize > 0xffffffff || csize > 0xffffffff) throw new FmError('Datei wurde beim Packen grösser als erwartet', 'EZIP');
    this.cd.push({ nb, method, time, date, crc: crc >>> 0, csize, usize, off, dir: false });
  }
  async close() {
    const cdStart = this.pos;
    for (const e of this.cd) {
      const need64 = e.csize >= 0xffffffff || e.usize >= 0xffffffff || e.off >= 0xffffffff;
      const ex = need64 ? Buffer.alloc(28) : Buffer.alloc(0);
      if (need64) { ex.writeUInt16LE(1, 0); ex.writeUInt16LE(24, 2); ex.writeBigUInt64LE(BigInt(e.usize), 4); ex.writeBigUInt64LE(BigInt(e.csize), 12); ex.writeBigUInt64LE(BigInt(e.off), 20); }
      const c = Buffer.alloc(46);
      c.writeUInt32LE(0x02014b50, 0); c.writeUInt16LE((3 << 8) | 45, 4); c.writeUInt16LE(need64 ? 45 : 20, 6); c.writeUInt16LE(0x800, 8); c.writeUInt16LE(e.method, 10);
      c.writeUInt16LE(e.time, 12); c.writeUInt16LE(e.date, 14); c.writeUInt32LE(e.crc, 16);
      c.writeUInt32LE(need64 ? 0xffffffff : e.csize, 20); c.writeUInt32LE(need64 ? 0xffffffff : e.usize, 24);
      c.writeUInt16LE(e.nb.length, 28); c.writeUInt16LE(ex.length, 30);
      c.writeUInt32LE(e.dir ? ((0o040755 << 16) | 0x10) >>> 0 : (0o100644 << 16) >>> 0, 38);
      c.writeUInt32LE(need64 ? 0xffffffff : e.off, 42);
      await this.write(Buffer.concat([c, e.nb, ex]));
    }
    const cdSize = this.pos - cdStart, n = this.cd.length;
    const big = n >= 0xffff || cdStart >= 0xffffffff || cdSize >= 0xffffffff;
    if (big) {
      const z = Buffer.alloc(56), zOff = this.pos;
      z.writeUInt32LE(0x06064b50, 0); z.writeBigUInt64LE(44n, 4); z.writeUInt16LE(45, 12); z.writeUInt16LE(45, 14);
      z.writeBigUInt64LE(BigInt(n), 24); z.writeBigUInt64LE(BigInt(n), 32); z.writeBigUInt64LE(BigInt(cdSize), 40); z.writeBigUInt64LE(BigInt(cdStart), 48);
      const loc = Buffer.alloc(20); loc.writeUInt32LE(0x07064b50, 0); loc.writeBigUInt64LE(BigInt(zOff), 8); loc.writeUInt32LE(1, 16);
      await this.write(Buffer.concat([z, loc]));
    }
    const end = Buffer.alloc(22);
    end.writeUInt32LE(0x06054b50, 0); end.writeUInt16LE(Math.min(n, 0xffff), 8); end.writeUInt16LE(Math.min(n, 0xffff), 10);
    end.writeUInt32LE(Math.min(cdSize, 0xffffffff), 12); end.writeUInt32LE(Math.min(cdStart, 0xffffffff), 16);
    await this.write(end);
    await this.fh.close();
  }
  async abort() { try { await this.fh.close(); } catch { /* schon zu */ } }
}

module.exports = { list, entryStream, readEntry, ZipWriter };
