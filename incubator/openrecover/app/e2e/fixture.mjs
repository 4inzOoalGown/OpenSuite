import { writeFileSync, openSync, closeSync, ftruncateSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { deflateSync, crc32 } from 'node:zlib';
import { join } from 'node:path';

let seed = 0x2545f491;
const rnd = (n) => {
  const b = Buffer.alloc(n);
  for (let i = 0; i < n; i++) { seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5; b[i] = seed & 0xff; }
  return b;
};
const u32be = (v) => { const b = Buffer.alloc(4); b.writeUInt32BE(v >>> 0); return b; };
const u32le = (v) => { const b = Buffer.alloc(4); b.writeUInt32LE(v >>> 0); return b; };
const u16le = (v) => { const b = Buffer.alloc(2); b.writeUInt16LE(v); return b; };
export const sha256 = (b) => createHash('sha256').update(b).digest('hex');

function chunk(type, data) {
  const td = Buffer.concat([Buffer.from(type, 'latin1'), data]);
  return Buffer.concat([u32be(data.length), td, u32be(crc32(td))]);
}

export function png(w, h) {
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const o = y * (w * 3 + 1) + 1 + x * 3;
    raw[o] = Math.round((x / w) * 255); raw[o + 1] = Math.round((y / h) * 255); raw[o + 2] = 160;
  }
  const ihdr = Buffer.concat([u32be(w), u32be(h), Buffer.from([8, 2, 0, 0, 0])]);
  return Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

export function gif(w, h) {
  const codes = [];
  for (let i = 0; i < w * h; i += 2) {
    codes.push(4);
    for (const j of [i, i + 1]) if (j < w * h) { const x = j % w, y = Math.floor(j / w); codes.push(((x >> 3) + (y >> 3)) % 4); }
  }
  codes.push(5);
  const bytes = [];
  let acc = 0, bits = 0;
  for (const c of codes) { acc |= c << bits; bits += 3; while (bits >= 8) { bytes.push(acc & 0xff); acc >>= 8; bits -= 8; } }
  if (bits) bytes.push(acc & 0xff);
  const blocks = [];
  for (let i = 0; i < bytes.length; i += 255) { const p = bytes.slice(i, i + 255); blocks.push(p.length, ...p); }
  return Buffer.from([
    ...Buffer.from('GIF89a'), ...u16le(w), ...u16le(h), 0x81, 0, 0,
    0x20, 0x60, 0xa0, 0xf0, 0xb0, 0x30, 0x30, 0x90, 0x50, 0xff, 0xff, 0xff,
    0x2c, 0, 0, 0, 0, ...u16le(w), ...u16le(h), 0, 2, ...blocks, 0, 0x3b,
  ]);
}

export function bmp(w, h) {
  const row = Math.ceil((w * 3) / 4) * 4;
  const px = Buffer.alloc(row * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const o = y * row + x * 3; px[o] = 200; px[o + 1] = (x * 4) & 255; px[o + 2] = (y * 4) & 255; }
  return Buffer.concat([Buffer.from('BM'), u32le(54 + px.length), u32le(0), u32le(54), u32le(40), u32le(w), u32le(h), u16le(1), u16le(24), u32le(0), u32le(px.length), u32le(2835), u32le(2835), u32le(0), u32le(0), px]);
}

export function wav(samples) {
  const d = Buffer.alloc(samples * 2);
  for (let i = 0; i < samples; i++) d.writeInt16LE(Math.round(Math.sin(i / 10) * 8000), i * 2);
  return Buffer.concat([Buffer.from('RIFF'), u32le(36 + d.length), Buffer.from('WAVEfmt '), u32le(16), u16le(1), u16le(1), u32le(44100), u32le(88200), u16le(2), u16le(16), Buffer.from('data'), u32le(d.length), d]);
}

export function pdf() {
  const parts = ['%PDF-1.4\n'];
  const offs = [];
  const add = (s) => { offs.push(parts.join('').length); parts.push(s); };
  add('1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n');
  add('2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n');
  add('3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] >>\nendobj\n');
  const x = parts.join('').length;
  parts.push(`xref\n0 4\n0000000000 65535 f \n${offs.map((o) => `${String(o).padStart(10, '0')} 00000 n \n`).join('')}trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n${x}\n%%EOF\n`);
  return Buffer.from(parts.join(''), 'latin1');
}

export function zip(files) {
  const local = [];
  const central = [];
  let off = 0;
  for (const [name, body] of files) {
    const n = Buffer.from(name);
    const h = Buffer.concat([u16le(20), u16le(0), u16le(0), u16le(0), u16le(0x5a21), u32le(crc32(body)), u32le(body.length), u32le(body.length), u16le(n.length), u16le(0)]);
    const l = Buffer.concat([Buffer.from('PK\x03\x04', 'latin1'), h, n, body]);
    central.push(Buffer.concat([Buffer.from('PK\x01\x02', 'latin1'), u16le(20), h, u16le(0), u16le(0), u16le(0), u32le(0), u32le(off), n]));
    local.push(l);
    off += l.length;
  }
  const cd = Buffer.concat(central);
  return Buffer.concat([...local, cd, Buffer.from('PK\x05\x06', 'latin1'), u16le(0), u16le(0), u16le(files.length), u16le(files.length), u32le(cd.length), u32le(off), u16le(0)]);
}

export function syntheticJpeg() {
  const scan = [];
  for (const b of rnd(20000)) { scan.push(b); if (b === 0xff) scan.push(0); }
  return Buffer.from([
    0xff, 0xd8, 0xff, 0xe0, 0, 16, ...Buffer.from('JFIF\0'), 1, 1, 0, 0, 1, 0, 1, 0, 0,
    0xff, 0xdb, 0, 67, 0, ...Array.from({ length: 64 }, (_, i) => i + 1),
    0xff, 0xc0, 0, 11, 8, 0, 8, 0, 8, 1, 1, 0x11, 0,
    0xff, 0xc4, 0, 20, 0, 0, 1, ...Array(14).fill(0), 0,
    0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0, ...scan, 0xff, 0xd9,
  ]);
}

export function makeImage(dir, jpeg = syntheticJpeg()) {
  const parts = [];
  const placed = [];
  let len = 0;
  const raw = (b) => { parts.push(b); len += b.length; };
  const put = (type, b, status = 'complete') => { placed.push({ type, offset: len, length: b.length, sha256: sha256(b), status }); raw(b); };
  raw(rnd(65536));
  put('jpeg', jpeg);
  raw(rnd(30000));
  put('png', png(96, 64));
  raw(Buffer.alloc(4096));
  put('gif', gif(48, 32));
  raw(rnd(7777));
  put('pdf', pdf());
  raw(rnd(1000));
  put('zip', zip([['readme.txt', Buffer.from('OpenRecover fixture\n')], ['data.bin', rnd(5000)]]));
  raw(rnd(333));
  put('bmp', bmp(64, 48));
  raw(Buffer.alloc(512));
  put('wav', wav(8000));
  raw(rnd(5000));
  const cut = png(120, 80);
  placed.push({ type: 'png', offset: len, status: 'truncated' });
  raw(cut.subarray(0, Math.floor(cut.length / 2)));
  raw(rnd(20000));
  raw(Buffer.from('ffd8ffe000104a46494600', 'hex'));
  raw(rnd(1 << 20));
  const path = join(dir, 'card.img');
  writeFileSync(path, Buffer.concat(parts));
  return { path, placed, size: len };
}

const box = (type, ...body) => { const b = Buffer.concat(body); return Buffer.concat([u32be(b.length + 8), Buffer.from(type), b]); };

export function mp4(media) {
  const ftyp = box('ftyp', Buffer.from('mp42\0\0\0\0mp42isom', 'latin1'));
  const mvhd = Buffer.alloc(100);
  mvhd.writeUInt32BE(3_800_000_000, 4); mvhd.writeUInt32BE(1000, 12); mvhd.writeUInt32BE(65_000, 16);
  const stco = box('stco', u32be(0), u32be(1), u32be(ftyp.length + 8));
  return Buffer.concat([ftyp, box('mdat', rnd(media)), box('moov', box('mvhd', mvhd), box('trak', box('mdia', box('minf', box('stbl', stco)))))]);
}

export function makeMedia(dir, jpeg, size) {
  const parts = [rnd(4096), jpeg, rnd(4096), mp4(300_000), rnd(4096),
    zip([['[Content_Types].xml', Buffer.from('<Types/>')], ['_rels/.rels', Buffer.from('<Relationships/>')], ['word/document.xml', rnd(3000)]]), rnd(4096), png(200, 100), rnd(4096)];
  const path = join(dir, size ? 'media-large.img' : 'media.img');
  writeFileSync(path, Buffer.concat(parts));
  if (size) { const fd = openSync(path, 'r+'); ftruncateSync(fd, size); closeSync(fd); }
  const at = (i) => parts.slice(0, i).reduce((a, b) => a + b.length, 0);
  return { path, files: ['jpeg', 'mp4', 'docx', 'png'].map((type, i) => ({ type, offset: at(i * 2 + 1), length: parts[i * 2 + 1].length, sha256: sha256(parts[i * 2 + 1]) })) };
}

export function makeSparse(dir, bytes) {
  const path = join(dir, 'large-sparse.img');
  const fd = openSync(path, 'w');
  ftruncateSync(fd, bytes);
  closeSync(fd);
  return path;
}
