import { ascii, be16, be32, inflateRaw, latin1, u16, u32 } from './bytes.ts';
import type { Source } from './types.ts';

type Meta = [string, string][];
const td = new TextDecoder();

function exif(b: Uint8Array, o: number, out: Meta) {
  const le = ascii(b, o, 2) === 'II';
  const r16 = (p: number) => (le ? u16(b, o + p) : be16(b, o + p)), r32 = (p: number) => (le ? u32(b, o + p) : be32(b, o + p));
  const str = (p: number, n: number) => ascii(b, o + p, n).replace(/\0.*$/, '').trim();
  const ifd = (p: number, want: Record<number, string>, sub?: (tag: number, val: number) => void) => {
    if (p <= 0 || o + p + 2 > b.length) return;
    const n = r16(p);
    for (let i = 0; i < n && i < 200; i++) {
      const e = p + 2 + i * 12;
      if (o + e + 12 > b.length) break;
      const tag = r16(e), type = r16(e + 2), cnt = r32(e + 4), v = r32(e + 8);
      if (want[tag] && type === 2) out.push([want[tag], str(cnt <= 4 ? e + 8 : v, cnt)]);
      sub?.(tag, v);
    }
  };
  let gps = false;
  ifd(r32(4), { 0x10f: 'Kamera-Hersteller', 0x110: 'Kamera', 0x132: 'Geändert (Kamera)', 0x131: 'Software' }, (tag, v) => {
    if (tag === 0x8769) ifd(v, { 0x9003: 'Aufgenommen', 0x9004: 'Digitalisiert' });
    if (tag === 0x8825) gps = true;
  });
  if (gps) out.push(['GPS', 'Ortsangabe vorhanden']);
}

async function jpeg(s: Source, out: Meta) {
  const b = await s.read(0, 256 * 1024);
  let o = 2;
  while (o + 4 < b.length && b[o] === 0xff) {
    const m = b[o + 1], len = be16(b, o + 2);
    if (m === 0xe1 && ascii(b, o + 4, 6) === 'Exif\0\0') exif(b.subarray(0, o + 2 + len), o + 10, out);
    if (m >= 0xc0 && m <= 0xcf && m !== 0xc4 && m !== 0xc8 && m !== 0xcc) { out.push(['Abmessungen', `${be16(b, o + 7)} × ${be16(b, o + 5)} px`]); break; }
    if (m === 0xda) break;
    o += 2 + len;
  }
}

async function zipMeta(s: Source, out: Meta) {
  const tailLen = Math.min(s.size, 66000), tail = await s.read(s.size - tailLen, tailLen);
  let e = -1;
  for (let i = tail.length - 22; i >= 0; i--) if (u32(tail, i) === 0x06054b50) { e = i; break; }
  if (e < 0) return;
  const cd = await s.read(u32(tail, e + 16), u32(tail, e + 12));
  let n = 0;
  for (let p = 0; p + 46 <= cd.length && u32(cd, p) === 0x02014b50;) {
    const nl = u16(cd, p + 28), name = td.decode(cd.subarray(p + 46, p + 46 + nl));
    n++;
    if (name === 'docProps/core.xml' || name === 'meta.xml') {
      const lo = u32(cd, p + 42), lh = await s.read(lo, 30), raw = await s.read(lo + 30 + u16(lh, 26) + u16(lh, 28), u32(cd, p + 20));
      try {
        const x = td.decode(u16(cd, p + 10) === 8 ? await inflateRaw(raw, 1 << 20) : raw);
        const g = (re: RegExp) => x.match(re)?.[1]?.trim();
        for (const [k, re] of [['Titel', /<dc:title>([^<]*)</], ['Autor', /<dc:creator>([^<]*)</], ['Zuletzt bearbeitet von', /<cp:lastModifiedBy>([^<]*)</], ['Erstellt', /<(?:dcterms:created|meta:creation-date)[^>]*>([^<]*)</], ['Geändert', /<(?:dcterms:modified|dc:date)[^>]*>([^<]*)</]] as const) {
          const v = g(re); if (v) out.push([k, v]);
        }
      } catch { /* ohne Eigenschaften */ }
    }
    p += 46 + nl + u16(cd, p + 30) + u16(cd, p + 32);
  }
  out.push(['Einträge im Archiv', String(n)]);
}

async function pdfMeta(s: Source, out: Meta) {
  const head = latin1(await s.read(0, 1024)), m = head.match(/%PDF-(\d\.\d)/);
  if (m) out.push(['PDF-Version', m[1]]);
  const t = latin1(await s.read(Math.max(0, s.size - 256 * 1024), 256 * 1024)) + latin1(await s.read(0, Math.min(s.size, 256 * 1024)));
  const pdfStr = (v?: string) => v?.replace(/\\([()\\])/g, '$1').replace(/^D:(\d{4})(\d{2})(\d{2})(\d{2})?(\d{2})?.*/, '$3.$2.$1 $4:$5').replace(/ :$/, '');
  for (const [k, key] of [['Titel', 'Title'], ['Autor', 'Author'], ['Erstellt mit', 'Producer'], ['Erstellt', 'CreationDate'], ['Geändert', 'ModDate']]) {
    const v = t.match(new RegExp(`/${key}\\s*\\(((?:\\\\.|[^\\\\)])*)\\)`))?.[1];
    if (v && /^[\x20-\x7e\xa0-\xff]*$/.test(v)) out.push([k, pdfStr(v)!]);
  }
  const pages = t.match(/\/Type\s*\/Pages[^>]*\/Count\s+(\d+)/) || t.match(/\/Count\s+(\d+)[^>]*\/Type\s*\/Pages/);
  if (pages) out.push(['Seiten', pages[1]]);
}

async function mp4Meta(s: Source, out: Meta) {
  let o = 0;
  while (o + 8 <= s.size) {
    const h = await s.read(o, 16), len = be32(h, 0) === 1 ? be32(h, 12) + be32(h, 8) * 2 ** 32 : be32(h, 0), t = ascii(h, 4, 4);
    if (len < 8) break;
    if (t === 'moov') {
      const m = await s.read(o + 8, Math.min(len - 8, 4 * 1024 * 1024));
      const i = latin1(m.subarray(0, Math.min(m.length, 1 << 16))).indexOf('mvhd');
      if (i >= 4) {
        const v = m[i + 4], p = i + 8;
        const ct = v === 1 ? be32(m, p + 4) : be32(m, p), ts = v === 1 ? be32(m, p + 16) : be32(m, p + 8), du = v === 1 ? be32(m, p + 24) : be32(m, p + 12);
        if (ct) out.push(['Aufgenommen', new Date((ct - 2082844800) * 1000).toLocaleString('de-CH')]);
        if (ts) out.push(['Dauer', `${(du / ts).toFixed(1)} s`]);
      }
      break;
    }
    o += len;
  }
}

export async function extractMeta(s: Source, ext: string): Promise<Meta> {
  const out: Meta = [];
  try {
    const h = await s.read(0, 32);
    if (h[0] === 0xff && h[1] === 0xd8) await jpeg(s, out);
    else if (ascii(h, 1, 3) === 'PNG') { out.push(['Abmessungen', `${be32(h, 16)} × ${be32(h, 20)} px`]); }
    else if (ascii(h, 0, 4) === 'GIF8') out.push(['Abmessungen', `${u16(h, 6)} × ${u16(h, 8)} px`]);
    else if (ascii(h, 0, 2) === 'BM') out.push(['Abmessungen', `${u32(h, 18)} × ${Math.abs(u32(h, 22) | 0)} px`]);
    else if (ascii(h, 0, 5) === '%PDF-') await pdfMeta(s, out);
    else if (u32(h, 0) === 0x04034b50) await zipMeta(s, out);
    else if (ascii(h, 4, 4) === 'ftyp') { out.push(['Format', ascii(h, 8, 4).trim()]); await mp4Meta(s, out); }
    else if (ascii(h, 0, 3) === 'ID3') {
      const b = await s.read(0, 4096), t = latin1(b);
      for (const [k, id] of [['Titel', 'TIT2'], ['Interpret', 'TPE1'], ['Album', 'TALB']]) {
        const i = t.indexOf(id);
        if (i >= 0) { const n = be32(b, i + 4); const v = b.subarray(i + 11, i + 10 + n); const enc = b[i + 10]; out.push([k, enc === 1 ? new TextDecoder('utf-16').decode(v) : td.decode(v)]); }
      }
    }
  } catch { /* ohne Metadaten */ }
  if (!out.length && ext) out.push(['Typ', ext.toUpperCase()]);
  return out.filter(([, v]) => v);
}
