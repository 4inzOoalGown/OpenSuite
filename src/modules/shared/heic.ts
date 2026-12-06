// HEIC/HEIF (iPhone-Fotos) lesen: Bild mit libheif (WebAssembly), Kameradaten (EXIF) direkt aus der Datei.

export const isHeicName = (name: string) => /\.(heic|heif)$/i.test(name);

let lib: Promise<any> | null = null;
function libheif(): Promise<any> {
  if (!lib) lib = (async () => {
    const factory = (await import('libheif-js/libheif-wasm/libheif-bundle.mjs' as any)).default;
    return await new Promise<any>((resolve, reject) => {
      let m: any = null, done = false;
      const ok = () => { if (!done && m) { done = true; resolve(m); } };
      m = factory({ onRuntimeInitialized: () => setTimeout(ok), onAbort: (e: any) => reject(new Error('HEIC-Leser: ' + e)) });
      if (m && typeof m.then === 'function') m.then((x: any) => { m = x; ok(); }, reject);
      else if (m?.HeifDecoder && m.calledRun) ok();
    });
  })();
  return lib;
}

/** HEIC → Canvas (erstes Bild der Datei, bei Serien das Hauptbild) */
export async function decodeHeic(bytes: Uint8Array): Promise<HTMLCanvasElement> {
  const h = await libheif();
  const dec = new h.HeifDecoder();
  const imgs = dec.decode(bytes);
  if (!imgs?.length) throw new Error('HEIC-Datei enthält kein lesbares Bild.');
  const img = imgs.find((i: any) => i.is_primary?.()) || imgs[0];
  const w = img.get_width(), ht = img.get_height();
  const c = document.createElement('canvas'); c.width = w; c.height = ht;
  const g = c.getContext('2d')!;
  const data = g.createImageData(w, ht);
  await new Promise<void>((res, rej) => img.display(data, (d: any) => (d ? res() : rej(new Error('HEIC konnte nicht entschlüsselt werden.')))));
  g.putImageData(data, 0, 0);
  for (const i of imgs) { try { i.free?.(); } catch { /* egal */ } }
  return c;
}

/** EXIF-Block (TIFF, beginnt mit II/MM) aus einer HEIC holen, für die Kameradaten in der JPG */
export function heicExifTiff(b: Uint8Array): Uint8Array | null {
  try {
    const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
    const str = (o: number) => String.fromCharCode(b[o], b[o + 1], b[o + 2], b[o + 3]);
    const boxes = (start: number, end: number) => {
      const out: { type: string; s: number; e: number }[] = [];
      for (let o = start; o + 8 <= end;) {
        let size = dv.getUint32(o); const type = str(o + 4); let hdr = 8;
        if (size === 1) { size = Number(dv.getBigUint64(o + 8)); hdr = 16; } else if (size === 0) size = end - o;
        if (size < hdr) break;
        out.push({ type, s: o + hdr, e: Math.min(end, o + size) }); o += size;
      }
      return out;
    };
    const meta = boxes(0, b.length).find((x) => x.type === 'meta'); if (!meta) return null;
    const kids = boxes(meta.s + 4, meta.e);
    const iinf = kids.find((x) => x.type === 'iinf'), iloc = kids.find((x) => x.type === 'iloc');
    if (!iinf || !iloc) return null;
    const iv = b[iinf.s]; let p = iinf.s + 4 + (iv === 0 ? 2 : 4);
    let exifId = -1;
    for (const infe of boxes(p, iinf.e)) {
      if (infe.type !== 'infe') continue;
      const v = b[infe.s]; if (v < 2) continue;
      const id = v === 2 ? dv.getUint16(infe.s + 4) : dv.getUint32(infe.s + 4);
      const t = str(infe.s + 4 + (v === 2 ? 2 : 4) + 2);
      if (t === 'Exif') { exifId = id; break; }
    }
    if (exifId < 0) return null;
    const lv = b[iloc.s]; p = iloc.s + 4;
    const offSize = b[p] >> 4, lenSize = b[p] & 15, baseSize = b[p + 1] >> 4, idxSize = lv >= 1 ? b[p + 1] & 15 : 0; p += 2;
    const rd = (n: number) => { const v = n === 0 ? 0 : n === 4 ? dv.getUint32(p) : n === 8 ? Number(dv.getBigUint64(p)) : dv.getUint16(p); p += n; return v; };
    const count = lv < 2 ? rd(2) : rd(4);
    for (let i = 0; i < count; i++) {
      const id = lv < 2 ? rd(2) : rd(4);
      if (lv >= 1) rd(2);
      rd(2);
      const baseOff = rd(baseSize), ext = rd(2);
      let first = -1, len = 0;
      for (let k = 0; k < ext; k++) { if (lv >= 1 && idxSize) rd(idxSize); const o = rd(offSize), l = rd(lenSize); if (k === 0) { first = baseOff + o; len = l; } }
      if (id === exifId && first >= 0) {
        const skip = dv.getUint32(first);
        const t = first + 4 + skip;
        if (t + 8 <= b.length && ((b[t] === 0x49 && b[t + 1] === 0x49) || (b[t] === 0x4d && b[t + 1] === 0x4d))) return b.slice(t, first + len);
        return null;
      }
    }
  } catch { /* ungewöhnliche Datei */ }
  return null;
}

/** TIFF-Block als JPEG-APP1-Segment (Exif\0\0 + TIFF) */
export function exifApp1(tiff: Uint8Array): Uint8Array {
  const len = tiff.length + 8;
  const seg = new Uint8Array(len + 2);
  seg.set([0xff, 0xe1, len >> 8, len & 255, 0x45, 0x78, 0x69, 0x66, 0, 0]); seg.set(tiff, 10);
  return seg;
}

/** EXIF-Segment (APP1) einer JPEG oder HEIC holen */
export function exifSegment(orig: Uint8Array): Uint8Array | null {
  if (orig[0] !== 0xff || orig[1] !== 0xd8) { const t = heicExifTiff(orig); return t && t.length < 65000 ? exifApp1(t) : null; }
  let o = 2;
  while (o + 4 < orig.length && orig[o] === 0xff) {
    const marker = orig[o + 1], len = (orig[o + 2] << 8) | orig[o + 3];
    if (marker === 0xe1 && String.fromCharCode(...orig.slice(o + 4, o + 8)) === 'Exif') return orig.slice(o, o + 2 + len);
    if (marker === 0xda) break;
    o += 2 + len;
  }
  return null;
}
/** Kameradaten der Originaldatei in die neue JPG übernehmen, Ausrichtung auf „normal“ (das Bild ist schon gedreht) */
export function withExif(orig: Uint8Array, jpg: Uint8Array): Uint8Array {
  const seg = exifSegment(orig);
  if (!seg) return jpg;
  const t = 10, le = seg[t] === 0x49;
  const dv = new DataView(seg.buffer, seg.byteOffset, seg.byteLength);
  const u16 = (p: number) => dv.getUint16(p, le), u32 = (p: number) => dv.getUint32(p, le);
  try { const ifd = t + u32(t + 4), cnt = u16(ifd); for (let i = 0; i < cnt; i++) { const e = ifd + 2 + i * 12; if (u16(e) === 0x0112) dv.setUint16(e + 8, 1, le); } } catch { /* EXIF ungewöhnlich */ }
  const out = new Uint8Array(jpg.length + seg.length);
  out.set(jpg.slice(0, 2)); out.set(seg, 2); out.set(jpg.slice(2), 2 + seg.length);
  return out;
}
