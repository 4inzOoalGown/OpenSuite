import { ascii, be16, be32, be64, crc32, crc32be, entropy, inflateRaw, latin1, u16, u32, u64, utf16 } from './bytes.ts';
import type { Check, Source } from './types.ts';

export type Group = 'Bilder' | 'Dokumente' | 'Archive' | 'Video' | 'Audio' | 'Datenbanken';
type Fn = (s: Source) => Promise<Check | null>;
export interface Sig { id: string; ext: string; group: Group; magic: number[]; at?: number; max: number; check: Fn; label: string }

const MB = 1 << 20;
const ok = (size: number, notes: string[] = [], ext?: string): Check => ({ status: 'intact', size, notes, ext });
const part = (size: number, notes: string[], ext?: string): Check => ({ status: 'partial', size, notes, ext });
const bad = (size: number, notes: string[], ext?: string): Check => ({ status: 'corrupt', size, notes, ext });
const printable = (s: string) => /^[\x20-\x7e]{4}$/.test(s);

// Fenster zum Lesen ohne viele kleine Zugriffe
class Win {
  private b: Uint8Array = new Uint8Array(0);
  private at = -1;
  src: Source;
  constructor(src: Source) { this.src = src; }
  async get(o: number, n: number) {
    if (this.at < 0 || o < this.at || o + n > this.at + this.b.length) {
      this.at = o; this.b = await this.src.read(o, Math.max(n, 256 * 1024));
    }
    return this.b.subarray(o - this.at, o - this.at + n);
  }
}

async function lowEntropy(src: Source, from: number, to: number, stride = 1): Promise<number> {
  const step = 4096, blk = Math.ceil(from / step) * step;
  for (let o = blk; o + step <= to; o += step * stride) {
    const b = await src.read(o, step);
    if (b.length === step && entropy(b) < 1) return o;
  }
  return -1;
}

const jpg: Fn = async (s) => {
  const w = new Win(s), h = await w.get(0, 4);
  if (h[0] !== 0xff || h[1] !== 0xd8 || h[2] !== 0xff) return null;
  let o = 2, sof = false, sos = 0, entStart = 0, entEnd = 0;
  for (;;) {
    let m = await w.get(o, 4);
    if (m.length < 2) return sof ? part(o, ['Ende fehlt (abgeschnitten).']) : null;
    if (m[0] !== 0xff) return sof && sos ? part(o, ['Ungültige Daten nach dem Bildinhalt, Ende (EOI) fehlt.']) : null;
    while (m[1] === 0xff) { o++; m = await w.get(o, 4); if (m.length < 2) return part(o, ['Ende fehlt.']); }
    const t = m[1];
    if (t === 0xd9) {
      if (!sof || !sos) return bad(o + 2, ['Bildkopf unvollständig.']);
      const z = await lowEntropy(s, entStart, entEnd);
      return z >= 0 ? part(o + 2, [`Fremde oder leere Daten im Bildinhalt ab Byte ${z} (vermutlich fragmentiert oder überschrieben).`]) : ok(o + 2);
    }
    if ((t >= 0xd0 && t <= 0xd7) || t === 0x01) { o += 2; continue; }
    if (t < 0xc0 || t === 0xd8) return sof ? part(o, ['Ungültige Marke, Datei endet vorzeitig.']) : null;
    if (m.length < 4) return part(o, ['Ende fehlt.']);
    const len = be16(m, 2);
    if (len < 2) return sof ? bad(o, ['Ungültige Segmentlänge.']) : null;
    if ((t >= 0xc0 && t <= 0xc3) || (t >= 0xc5 && t <= 0xc7) || (t >= 0xc9 && t <= 0xcb) || (t >= 0xcd && t <= 0xcf)) sof = true;
    o += 2 + len;
    if (t === 0xda) {
      sos++;
      if (!entStart) entStart = o;
      let gap = -1;
      for (;;) {
        const c = await w.get(o, 65536);
        if (!c.length) return part(gap >= 0 ? gap : o, ['Ende fehlt (abgeschnitten).']);
        let i = 0, hit = -1;
        for (; i + 1 < c.length; i++) if (c[i] === 0xff && c[i + 1] !== 0 && !(c[i + 1] >= 0xd0 && c[i + 1] <= 0xd7)) { hit = i; break; }
        const scanned = hit >= 0 ? hit : c.length - 1;
        for (let k = Math.ceil(o / 4096) * 4096 - o; gap < 0 && k + 4096 <= scanned; k += 4096) if (entropy(c.subarray(k, k + 4096)) < 1) gap = o + k;
        if (hit >= 0) {
          o += hit;
          if (gap >= 0 && c[hit + 1] !== 0xd9) return part(gap, ['Bildinhalt bricht ab, danach folgen leere oder fremde Daten (abgeschnitten).']);
          break;
        }
        o += Math.max(1, c.length - 1);
        if (o >= s.size) return part(gap >= 0 ? gap : s.size, ['Ende fehlt (abgeschnitten).']);
      }
      entEnd = o;
    }
    if (o > s.size) return part(s.size, ['Ende fehlt (abgeschnitten).']);
  }
};

const png: Fn = async (s) => {
  const w = new Win(s);
  if (ascii(await w.get(0, 8), 0, 8) !== '\x89PNG\r\n\x1a\n') return null;
  let o = 8, n = 0;
  for (;;) {
    const h = await w.get(o, 8);
    if (h.length < 8) return n ? part(o, ['Ende fehlt (IEND nicht gefunden).']) : null;
    const len = be32(h, 0), type = ascii(h, 4, 4);
    if (!/^[A-Za-z]{4}$/.test(type) || len > 0x7fffffff) return n ? bad(o, [`Ungültiger Block nach ${n} Blöcken.`]) : null;
    if (n === 0 && type !== 'IHDR') return null;
    if (o + 12 + len > s.size) return part(s.size, [`Block ${type} abgeschnitten.`]);
    const d = await s.read(o + 4, len + 4), crc = be32(await s.read(o + 8 + len, 4), 0);
    if (crc32(d) !== crc) return bad(o + 12 + len, [`Prüfsumme von Block ${type} (Nr. ${n + 1}) falsch: Inhalt beschädigt oder fragmentiert.`]);
    o += 12 + len; n++;
    if (type === 'IEND') return ok(o);
  }
};

const gif: Fn = async (s) => {
  const w = new Win(s), h = await w.get(0, 13);
  if (!/^GIF8[79]a$/.test(ascii(h, 0, 6))) return null;
  let o = 13 + (h[10] & 0x80 ? 3 * 2 ** ((h[10] & 7) + 1) : 0), frames = 0;
  const blocks = async () => {
    for (;;) {
      const l = (await w.get(o, 1))[0];
      if (l === undefined) return false;
      o += 1 + l;
      if (!l) return true;
    }
  };
  for (;;) {
    const t = (await w.get(o, 1))[0];
    if (t === undefined) return part(o, ['Ende fehlt.']);
    if (t === 0x3b) return frames ? ok(o + 1) : bad(o + 1, ['Kein Bild enthalten.']);
    if (t === 0x21) { o += 2; if (!(await blocks())) return part(o, ['Ende fehlt.']); continue; }
    if (t === 0x2c) {
      const d = await w.get(o, 10);
      o += 10 + (d[9] & 0x80 ? 3 * 2 ** ((d[9] & 7) + 1) : 0) + 1;
      if (!(await blocks())) return part(o, ['Ende fehlt.']);
      frames++; continue;
    }
    return frames ? bad(o, ['Ungültiger Block, Datei endet vorzeitig.']) : null;
  }
};

const bmp: Fn = async (s) => {
  const h = await s.read(0, 54);
  if (h.length < 30 || ascii(h, 0, 2) !== 'BM') return null;
  const size = u32(h, 2), off = u32(h, 10), dib = u32(h, 14), bpp = u16(h, 28);
  if (u32(h, 6) !== 0 || ![12, 40, 52, 56, 108, 124].includes(dib) || off < 14 + dib || off >= size || u16(h, 26) !== 1 || ![1, 4, 8, 16, 24, 32].includes(bpp) || size > 512 * MB) return null;
  return size <= s.size ? ok(size, ['Unkomprimiert: keine Prüfsumme vorhanden, nur Kopf geprüft.']) : part(s.size, ['Ende fehlt.']);
};

const riff: Fn = async (s) => {
  const h = await s.read(0, 12);
  if (ascii(h, 0, 4) !== 'RIFF') return null;
  const form = ascii(h, 8, 4), ext = form === 'WEBP' ? 'webp' : form === 'WAVE' ? 'wav' : form === 'AVI ' ? 'avi' : null;
  if (!ext) return null;
  const size = u32(h, 4) + 8;
  if (size < 20) return null;
  const w = new Win(s);
  let o = 12, n = 0;
  while (o + 8 <= Math.min(size, s.size)) {
    const c = await w.get(o, 8);
    if (!printable(ascii(c, 0, 4))) return bad(Math.min(size, s.size), [`Ungültiger Abschnitt nach ${n} Abschnitten.`], ext);
    o += 8 + u32(c, 4) + (u32(c, 4) & 1); n++;
  }
  if (size > s.size) return part(s.size, ['Ende fehlt.'], ext);
  return o === size || o === size + 1 ? ok(size, [], ext) : bad(size, ['Abschnitte passen nicht zur Gesamtlänge.'], ext);
};

const BOXES = new Set(['ftyp', 'moov', 'mdat', 'free', 'skip', 'wide', 'uuid', 'meta', 'pnot', 'udta', 'moof', 'mfra', 'sidx', 'styp', 'emsg', 'prft', 'pdin', 'junk', 'iinf', 'iloc', 'idat', 'PICT', 'ssix', 'Xtra', 'beam']);
const mp4: Fn = async (s) => {
  const h = await s.read(0, 32);
  if (ascii(h, 4, 4) !== 'ftyp') return null;
  const brand = ascii(h, 8, 4), fl = be32(h, 0);
  if (fl < 8 || fl > 4096 || !printable(brand)) return null;
  const ext = brand === 'qt  ' ? 'mov' : /^(heic|heix|heim|heis|mif1|msf1)$/.test(brand) ? 'heic' : /^M4A /.test(brand) ? 'm4a' : /^3g/.test(brand) ? '3gp' : /^M4V/.test(brand) ? 'm4v' : 'mp4';
  let o = 0;
  const seen = new Set<string>();
  let mdat: [number, number] | null = null;
  while (o + 8 <= s.size) {
    const b = await s.read(o, 16);
    let len = be32(b, 0);
    const t = ascii(b, 4, 4);
    if (!BOXES.has(t)) break;
    if (len === 1) len = be64(b, 8);
    else if (len === 0) return seen.has('moov') ? part(s.size, ['Letzter Block ohne Längenangabe: Ende geschätzt.'], ext) : null;
    if (len < 8) break;
    if (t === 'mdat') mdat = [o + 8, o + len];
    seen.add(t); o += len;
  }
  if (o > s.size) return part(s.size, ['Ende fehlt (abgeschnitten).'], ext);
  const head = ext === 'heic' ? seen.has('meta') : seen.has('moov') || seen.has('moof');
  if (!head) return bad(o, ['Inhaltsverzeichnis (moov) fehlt: Video nicht abspielbar ohne Reparatur.'], ext);
  if (mdat) { const z = await lowEntropy(s, mdat[0], Math.min(mdat[1], s.size), mdat[1] - mdat[0] > 64 * MB ? 64 : 1); if (z >= 0) return part(o, [`Leere oder fremde Daten in den Mediendaten ab Byte ${z}.`], ext); }
  return ok(o, [], ext);
};

const vint = (b: Uint8Array, o: number) => {
  const f = b[o];
  let n = 1;
  while (n <= 8 && !(f & (0x80 >> (n - 1)))) n++;
  if (n > 8) return null;
  let v = f & (0xff >> n);
  for (let i = 1; i < n; i++) v = v * 256 + b[o + i];
  return { len: n, v, unknown: v === 2 ** (7 * n) - 1 };
};
const mkv: Fn = async (s) => {
  const b = await s.read(0, 64);
  if (be32(b, 0) !== 0x1a45dfa3) return null;
  const hl = vint(b, 4);
  if (!hl || hl.v > 48) return null;
  const doc = latin1(b.subarray(4 + hl.len, 4 + hl.len + hl.v));
  const ext = doc.includes('webm') ? 'webm' : doc.includes('matroska') ? 'mkv' : null;
  if (!ext) return null;
  const so = 4 + hl.len + hl.v, sb = await s.read(so, 12);
  if (be32(sb, 0) !== 0x18538067) return bad(so, ['Segment fehlt.'], ext);
  const sl = vint(sb, 4);
  if (!sl) return bad(so, ['Segmentlänge ungültig.'], ext);
  if (sl.unknown) return part(s.size, ['Segmentlänge unbekannt (Aufnahme nicht sauber beendet): Ende geschätzt.'], ext);
  const end = so + 4 + sl.len + sl.v;
  return end <= s.size ? ok(end, [], ext) : part(s.size, ['Ende fehlt.'], ext);
};

const BR1 = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320], BR2 = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
const SR = [[11025, 12000, 8000], [0, 0, 0], [22050, 24000, 16000], [44100, 48000, 32000]];
const mp3: Fn = async (s) => {
  const h = await s.read(0, 10);
  if (ascii(h, 0, 3) !== 'ID3' || h[3] > 4) return null;
  const tag = ((h[6] & 0x7f) << 21) | ((h[7] & 0x7f) << 14) | ((h[8] & 0x7f) << 7) | (h[9] & 0x7f);
  let o = 10 + tag + (h[5] & 0x10 ? 10 : 0), frames = 0;
  const w = new Win(s);
  while (o + 4 <= s.size) {
    const f = await w.get(o, 4);
    if (f.length < 4) break;
    if (!frames && f[0] === 0) { o++; if (o > 10 + tag + 4096) break; continue; }
    if (f[0] !== 0xff || (f[1] & 0xe0) !== 0xe0) break;
    const ver = (f[1] >> 3) & 3, layer = (f[1] >> 1) & 3, bi = f[2] >> 4, si = (f[2] >> 2) & 3, pad = (f[2] >> 1) & 1;
    if (ver === 1 || layer !== 1 || bi === 0 || bi === 15 || si === 3) break;
    const br = (ver === 3 ? BR1 : BR2)[bi] * 1000, sr = SR[ver][si];
    const len = Math.floor(((ver === 3 ? 144 : 72) * br) / sr) + pad;
    if (len < 4) break;
    o += len; frames++;
  }
  if (frames < 3) return frames ? part(o, ['Nur wenige Audio-Frames.']) : null;
  if (ascii(await s.read(o, 3), 0, 3) === 'TAG') o += 128;
  return o > s.size ? part(s.size, ['Letzter Frame abgeschnitten.']) : ok(o, ['Ende anhand der Audio-Frames bestimmt, keine Prüfsumme.']);
};

const ogg: Fn = async (s) => {
  const w = new Win(s);
  let o = 0, pages = 0;
  for (;;) {
    const h = await w.get(o, 27);
    if (h.length < 27 || ascii(h, 0, 4) !== 'OggS') return pages ? part(o, ['Ende des Datenstroms fehlt.']) : null;
    const ns = h[26], seg = await w.get(o + 27, ns);
    const body = seg.reduce((a, x) => a + x, 0), len = 27 + ns + body;
    if (o + len > s.size) return part(s.size, ['Letzte Seite abgeschnitten.']);
    const page = (await s.read(o, len)).slice(), crc = u32(page, 22);
    page.fill(0, 22, 26);
    if (crc32be(page) !== crc) return bad(o + len, [`Prüfsumme der Seite ${pages + 1} falsch.`]);
    o += len; pages++;
    if (h[5] & 4) return ok(o);
  }
};

const sevenz: Fn = async (s) => {
  const h = await s.read(0, 32);
  if (u32(h, 0) !== 0xafbc7a37 || u16(h, 4) !== 0x1c27) return null;
  if (crc32(h.subarray(12, 32)) !== u32(h, 8)) return null;
  const nOff = u64(h, 12), nLen = u64(h, 20), end = 32 + nOff + nLen;
  if (end > s.size) return part(s.size, ['Ende fehlt.']);
  if (nLen > 64 * MB) return ok(end, ['Verzeichnis zu gross für die Prüfung.']);
  return crc32(await s.read(32 + nOff, nLen)) === u32(h, 28) ? ok(end) : bad(end, ['Prüfsumme des Archivverzeichnisses falsch.']);
};

const sqlite: Fn = async (s) => {
  const h = await s.read(0, 100);
  if (ascii(h, 0, 16) !== 'SQLite format 3\x00') return null;
  const ps = be16(h, 16) === 1 ? 65536 : be16(h, 16), n = be32(h, 28);
  if (ps < 512 || ps & (ps - 1)) return null;
  if (!n || be32(h, 92) !== be32(h, 24)) return part(Math.min(s.size, 64 * MB), ['Grösse nicht im Kopf vermerkt: Ende geschätzt.']);
  const size = ps * n;
  return size <= s.size ? ok(size, ['Seitenanzahl stimmt, Inhalte nicht einzeln geprüft.']) : part(s.size, ['Ende fehlt.']);
};

const ole: Fn = async (s) => {
  const h = await s.read(0, 512);
  if (u32(h, 0) !== 0xe011cfd0 || u32(h, 4) !== 0xe11ab1a1 || u16(h, 28) !== 0xfffe) return null;
  const shift = u16(h, 30);
  if (shift !== 9 && shift !== 12) return null;
  const ss = 1 << shift, nf = u32(h, 44), sec = (n: number) => (n + 1) * ss;
  const fatSecs: number[] = [];
  for (let i = 0; i < Math.min(nf, 109); i++) fatSecs.push(u32(h, 76 + i * 4));
  const notes: string[] = [];
  if (nf > 109) notes.push('Sehr grosse Datei: nur ein Teil der Belegung geprüft.');
  let maxUsed = 0;
  const fat: number[] = [];
  for (const f of fatSecs) {
    const b = await s.read(sec(f), ss);
    if (b.length < ss) return part(s.size, ['Belegungstabelle abgeschnitten.']);
    for (let i = 0; i < ss / 4; i++) { const v = u32(b, i * 4); fat.push(v); if (v !== 0xffffffff) maxUsed = fat.length - 1; }
  }
  const size = (maxUsed + 2) * ss;
  let names = '', d = u32(h, 48), guard = 0;
  while (d < 0xfffffffa && guard++ < 64) {
    const b = await s.read(sec(d), ss);
    for (let i = 0; i + 128 <= b.length; i += 128) names += utf16(b, i, 32) + '|';
    d = fat[d] ?? 0xfffffffe;
  }
  const ext = /WordDocument/.test(names) ? 'doc' : /Workbook|\|Book\|/.test(names) ? 'xls' : /PowerPoint Document/.test(names) ? 'ppt' : /__substg/.test(names) ? 'msg' : 'ole';
  if (!names.includes('Root Entry')) return bad(Math.min(size, s.size), ['Verzeichnis fehlt.'], ext);
  return size <= s.size ? ok(size, notes, ext) : part(s.size, ['Ende fehlt.'], ext);
};

const rtf: Fn = async (s) => {
  const w = new Win(s), h = await w.get(0, 6);
  if (ascii(h, 0, 5) !== '{\\rtf') return null;
  let depth = 0;
  for (let o = 0; o < s.size;) {
    const c = await w.get(o, 65536);
    if (!c.length) break;
    for (let i = 0; i < c.length; i++) {
      const x = c[i];
      if (x === 0x5c) { i++; continue; }
      if (x === 0x7b) depth++;
      else if (x === 0x7d && --depth === 0) return ok(o + i + 1);
      else if (x === 0) return bad(o + i, ['Unerwartete Nullbytes: Ende fehlt oder überschrieben.']);
    }
    o += c.length;
  }
  return part(s.size, ['Ende fehlt.']);
};

const tar: Fn = async (s) => {
  let o = 0, n = 0;
  for (;;) {
    const b = await s.read(o, 512);
    if (b.length < 512) return n ? part(o, ['Ende fehlt.']) : null;
    if (b.every((x) => !x)) return n ? ok(Math.min(s.size, o + 1024)) : null;
    if (ascii(b, 257, 5) !== 'ustar') return n ? bad(o, ['Ungültiger Eintrag.']) : null;
    let sum = 0;
    for (let i = 0; i < 512; i++) sum += i >= 148 && i < 156 ? 32 : b[i];
    if (parseInt(ascii(b, 148, 8).replace(/[^0-7]/g, ''), 8) !== sum) return n ? bad(o, ['Prüfsumme eines Eintrags falsch.']) : null;
    const size = parseInt(ascii(b, 124, 12).replace(/[^0-7]/g, '') || '0', 8);
    o += 512 + Math.ceil(size / 512) * 512; n++;
    if (o > s.size) return part(s.size, ['Ende fehlt.']);
  }
};

const zipType = (names: string[], mimetype: string) => {
  if (mimetype.includes('opendocument.text')) return 'odt';
  if (mimetype.includes('opendocument.spreadsheet')) return 'ods';
  if (mimetype.includes('opendocument.presentation')) return 'odp';
  if (mimetype.includes('epub')) return 'epub';
  if (names.includes('[Content_Types].xml')) {
    if (names.some((n) => n.startsWith('word/'))) return 'docx';
    if (names.some((n) => n.startsWith('xl/'))) return 'xlsx';
    if (names.some((n) => n.startsWith('ppt/'))) return 'pptx';
  }
  if (names.includes('AndroidManifest.xml')) return 'apk';
  if (names.includes('META-INF/MANIFEST.MF')) return 'jar';
  return 'zip';
};
const td = new TextDecoder();
const zip: Fn = async (s) => {
  const w = new Win(s), h = await w.get(0, 30);
  if (u32(h, 0) !== 0x04034b50) return null;
  if (u16(h, 26) === 0 || u16(h, 26) > 1024 || u16(h, 8) > 99) return null;
  let o = 0, dd = false;
  while (o + 30 <= s.size) {
    const l = await w.get(o, 30);
    if (u32(l, 0) !== 0x04034b50) break;
    if (u16(l, 6) & 8) { dd = true; break; }
    if (u32(l, 18) === 0xffffffff) return { status: 'unchecked', size: Math.min(s.size, 4096 * MB), notes: ['ZIP64 wird nicht geprüft: Ende geschätzt.'], ext: 'zip' };
    o += 30 + u16(l, 26) + u16(l, 28) + u32(l, 18);
  }
  let eocd = -1;
  if (!dd) {
    while (o + 46 <= s.size) {
      const c = await w.get(o, 46);
      if (u32(c, 0) !== 0x02014b50) break;
      o += 46 + u16(c, 28) + u16(c, 30) + u16(c, 32);
    }
    const e = await w.get(o, 22);
    if (e.length === 22 && u32(e, 0) === 0x06054b50) eocd = o;
  }
  if (eocd < 0) {
    for (let p = dd ? o : 0; p < s.size; p += 1 * MB - 22) {
      const c = await s.read(p, 1 * MB);
      for (let i = 0; i + 22 <= c.length; i++) {
        if (c[i] !== 0x50 || c[i + 1] !== 0x4b || c[i + 2] !== 5 || c[i + 3] !== 6) continue;
        if (u32(c, i + 16) + u32(c, i + 12) === p + i) { eocd = p + i; break; }
      }
      if (eocd >= 0 || c.length < 1 * MB) break;
    }
  }
  if (eocd < 0) return part(Math.min(o, s.size), ['Inhaltsverzeichnis am Ende fehlt (abgeschnitten).']);
  const e = await s.read(eocd, 22), end = eocd + 22 + u16(e, 20), cdOff = u32(e, 16), cdLen = u32(e, 12);
  if (cdOff + cdLen !== eocd) return bad(end, ['Inhaltsverzeichnis passt nicht zum Archiv.']);
  const cd = await s.read(cdOff, cdLen), names: string[] = [];
  let mimetype = '', checked = 0, crcBad = 0, skipped = 0, total = 0;
  for (let p = 0; p + 46 <= cd.length && u32(cd, p) === 0x02014b50;) {
    const nl = u16(cd, p + 28), name = td.decode(cd.subarray(p + 46, p + 46 + nl)), method = u16(cd, p + 10);
    const crc = u32(cd, p + 16), cs = u32(cd, p + 20), us = u32(cd, p + 24), lo = u32(cd, p + 42);
    names.push(name); total++;
    const lh = await s.read(lo, 30);
    if (u32(lh, 0) !== 0x04034b50) crcBad++;
    else if ((method === 0 || method === 8) && checked + us <= 64 * MB) {
      const raw = await s.read(lo + 30 + u16(lh, 26) + u16(lh, 28), cs);
      try {
        const data = method === 0 ? raw : await inflateRaw(raw, us + 1024);
        if (crc32(data) !== crc) crcBad++;
        if (name === 'mimetype') mimetype = td.decode(data);
        checked += us;
      } catch { crcBad++; }
    } else skipped++;
    p += 46 + nl + u16(cd, p + 30) + u16(cd, p + 32);
  }
  const ext = zipType(names, mimetype);
  if (crcBad) return bad(end, [`${crcBad} von ${total} enthaltenen Dateien haben eine falsche Prüfsumme.`], ext);
  return ok(end, skipped ? [`${skipped} Einträge nicht geprüft (zu gross oder unbekannte Kompression).`] : [`Alle ${total} Einträge per Prüfsumme bestätigt.`], ext);
};

const pdf: Fn = async (s) => {
  const h = await s.read(0, 8);
  if (!/^%PDF-[12]\.\d/.test(ascii(h, 0, 8))) return null;
  let lastEof = -1, lastObj = 0;
  const CH = 1 * MB;
  for (let p = 0; p < s.size; p += CH - 16) {
    const t = latin1(await s.read(p, CH));
    if (!t.length) break;
    let i = -1;
    while ((i = t.indexOf('%%EOF', i + 1)) >= 0) lastEof = p + i;
    const ob = t.lastIndexOf('endobj');
    if (ob >= 0) lastObj = p + ob + 6;
    const nx = t.indexOf('%PDF-', p === 0 ? 8 : 0);
    if (nx >= 0 && (p + nx) % 512 === 0 && p + nx > 0) { if (lastEof < 0 || lastEof > p + nx) lastEof = -1; break; }
    if (lastEof >= 0 && p + t.length - lastEof > 4 * MB) break;
    if (t.length < CH) break;
  }
  if (lastEof < 0) return part(Math.max(lastObj, 8), ['Dateiende (%%EOF) fehlt: abgeschnitten.']);
  let end = lastEof + 5;
  const tail = await s.read(end, 2);
  if (tail[0] === 0x0d) end++;
  if (tail[tail[0] === 0x0d ? 1 : 0] === 0x0a) end++;
  const t = latin1(await s.read(Math.max(0, lastEof - 1024), Math.min(1024, lastEof)));
  const m = t.match(/startxref\s+(\d+)\s*$/);
  if (!m) return bad(end, ['Verweis auf das Objektverzeichnis (startxref) fehlt.']);
  const x = +m[1];
  if (x >= end) return bad(end, ['Objektverzeichnis zeigt hinter das Dateiende.']);
  const xr = latin1(await s.read(x, 64 * 1024));
  if (/^\d+\s+\d+\s+obj/.test(xr)) return ok(end, ['Objektverzeichnis als Stream: Lage bestätigt, Einträge nicht einzeln geprüft.']);
  if (!xr.startsWith('xref')) return bad(end, ['Objektverzeichnis nicht an der angegebenen Stelle: Datei vermutlich fragmentiert.']);
  const re = /(\d{10}) (\d{5}) n/g;
  let mm: RegExpExecArray | null, n = 0, wrong = 0;
  while ((mm = re.exec(xr)) && n < 60) {
    n++;
    const at = +mm[1];
    const o = latin1(await s.read(at, 24));
    if (!/^\s*\d+\s+\d+\s+obj/.test(o)) wrong++;
  }
  if (wrong) return bad(end, [`${wrong} von ${n} geprüften Objektverweisen zeigen ins Leere: Datei vermutlich fragmentiert oder überschrieben.`]);
  return ok(end, [`${n} Objektverweise geprüft.`]);
};

export const SIGS: Sig[] = [
  { id: 'jpg', ext: 'jpg', group: 'Bilder', label: 'JPEG-Bild', magic: [0xff, 0xd8, 0xff], max: 128 * MB, check: jpg },
  { id: 'png', ext: 'png', group: 'Bilder', label: 'PNG-Bild', magic: [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a], max: 256 * MB, check: png },
  { id: 'gif', ext: 'gif', group: 'Bilder', label: 'GIF-Bild', magic: [0x47, 0x49, 0x46, 0x38], max: 64 * MB, check: gif },
  { id: 'bmp', ext: 'bmp', group: 'Bilder', label: 'BMP-Bild', magic: [0x42, 0x4d], max: 512 * MB, check: bmp },
  { id: 'heic', ext: 'mp4', group: 'Video', label: 'MP4/MOV/HEIC', magic: [], at: 4, max: 64 * 1024 * MB, check: mp4 },
  { id: 'riff', ext: 'riff', group: 'Audio', label: 'WAV/AVI/WebP', magic: [0x52, 0x49, 0x46, 0x46], max: 4096 * MB, check: riff },
  { id: 'mkv', ext: 'mkv', group: 'Video', label: 'MKV/WebM', magic: [0x1a, 0x45, 0xdf, 0xa3], max: 64 * 1024 * MB, check: mkv },
  { id: 'mp3', ext: 'mp3', group: 'Audio', label: 'MP3 (mit ID3)', magic: [0x49, 0x44, 0x33], max: 512 * MB, check: mp3 },
  { id: 'ogg', ext: 'ogg', group: 'Audio', label: 'Ogg', magic: [0x4f, 0x67, 0x67, 0x53, 0x00, 0x02], max: 1024 * MB, check: ogg },
  { id: 'pdf', ext: 'pdf', group: 'Dokumente', label: 'PDF', magic: [0x25, 0x50, 0x44, 0x46, 0x2d], max: 1024 * MB, check: pdf },
  { id: 'zip', ext: 'zip', group: 'Dokumente', label: 'ZIP, DOCX, XLSX, PPTX, ODT …', magic: [0x50, 0x4b, 0x03, 0x04], max: 4096 * MB, check: zip },
  { id: 'ole', ext: 'doc', group: 'Dokumente', label: 'DOC, XLS, PPT (alt)', magic: [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1], max: 1024 * MB, check: ole },
  { id: 'rtf', ext: 'rtf', group: 'Dokumente', label: 'RTF', magic: [0x7b, 0x5c, 0x72, 0x74, 0x66], max: 256 * MB, check: rtf },
  { id: '7z', ext: '7z', group: 'Archive', label: '7-Zip', magic: [0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c], max: 64 * 1024 * MB, check: sevenz },
  { id: 'tar', ext: 'tar', group: 'Archive', label: 'TAR', magic: [0x75, 0x73, 0x74, 0x61, 0x72], at: 257, max: 64 * 1024 * MB, check: tar },
  { id: 'sqlite', ext: 'sqlite', group: 'Datenbanken', label: 'SQLite', magic: [0x53, 0x51, 0x4c, 0x69, 0x74, 0x65, 0x20, 0x66], max: 16 * 1024 * MB, check: sqlite },
];

export const EXT_SIG: Record<string, string> = {
  jpg: 'jpg', jpeg: 'jpg', jpe: 'jpg', png: 'png', gif: 'gif', bmp: 'bmp', mp4: 'heic', mov: 'heic', m4a: 'heic', m4v: 'heic', '3gp': 'heic', heic: 'heic', heif: 'heic',
  wav: 'riff', avi: 'riff', webp: 'riff', mkv: 'mkv', webm: 'mkv', mp3: 'mp3', ogg: 'ogg', oga: 'ogg', opus: 'ogg', pdf: 'pdf',
  zip: 'zip', docx: 'zip', xlsx: 'zip', pptx: 'zip', odt: 'zip', ods: 'zip', odp: 'zip', epub: 'zip', jar: 'zip', apk: 'zip',
  doc: 'ole', xls: 'ole', ppt: 'ole', msg: 'ole', rtf: 'rtf', '7z': '7z', tar: 'tar', sqlite: 'sqlite', db: 'sqlite',
};
export const GROUP_OF: Record<string, Group> = {};
for (const s of SIGS) GROUP_OF[s.ext] = s.group;
Object.assign(GROUP_OF, { jpeg: 'Bilder', heic: 'Bilder', webp: 'Bilder', mov: 'Video', m4v: 'Video', '3gp': 'Video', avi: 'Video', webm: 'Video', wav: 'Audio', m4a: 'Audio', docx: 'Dokumente', xlsx: 'Dokumente', pptx: 'Dokumente', odt: 'Dokumente', ods: 'Dokumente', odp: 'Dokumente', epub: 'Dokumente', xls: 'Dokumente', ppt: 'Dokumente', msg: 'Dokumente', txt: 'Dokumente', md: 'Dokumente', csv: 'Dokumente', jar: 'Archive', apk: 'Archive', zip: 'Archive', db: 'Datenbanken' });

// Signatur am Sektoranfang?
export function match(b: Uint8Array, o: number, sigs: Sig[]): Sig | null {
  for (const s of sigs) {
    if (s.id === 'heic') { if (b[o + 4] === 0x66 && b[o + 5] === 0x74 && b[o + 6] === 0x79 && b[o + 7] === 0x70 && b[o] === 0 && b[o + 1] === 0) return s; continue; }
    const at = o + (s.at || 0);
    let hit = true;
    for (let i = 0; i < s.magic.length; i++) if (b[at + i] !== s.magic[i]) { hit = false; break; }
    if (hit) return s;
  }
  return null;
}

export async function detect(src: Source): Promise<Check | null> {
  const h = await src.read(0, 512);
  const s = match(h, 0, SIGS);
  if (!s) return null;
  const c = await s.check(src);
  return c && { ...c, ext: c.ext || s.ext };
}
export const sigById = (id: string) => SIGS.find((s) => s.id === id);
