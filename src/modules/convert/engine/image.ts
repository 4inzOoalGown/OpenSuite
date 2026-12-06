// Bilder lesen, skalieren und in andere Bildformate schreiben (alles im Browser, ohne Server).
import { GIFEncoder, quantize, applyPalette } from 'gifenc';
import UTIF from 'utif';
import { PDFDocument } from 'pdf-lib';
import { type Opts, type Out, UserError, base, blob, extOf } from './types';

export type Canvas = HTMLCanvasElement;

function newCanvas(w: number, h: number): Canvas {
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.round(w));
  c.height = Math.max(1, Math.round(h));
  return c;
}
const ctx2d = (c: Canvas) => c.getContext('2d', { willReadFrequently: true })!;

async function loadImg(url: string): Promise<HTMLImageElement> {
  const img = new Image();
  img.decoding = 'async';
  img.src = url;
  try { await img.decode(); } catch { throw new UserError('Bild konnte nicht gelesen werden (beschädigt oder Format nicht unterstützt).'); }
  return img;
}

/** SVG-Grösse aus width/height oder viewBox (Standard 1024 px) */
export function svgSize(text: string): { w: number; h: number } {
  const doc = new DOMParser().parseFromString(text, 'image/svg+xml');
  const svg = doc.documentElement;
  const px = (v: string | null) => {
    if (!v) return 0;
    const m = v.trim().match(/^([\d.]+)\s*(px|mm|cm|in|pt)?$/);
    if (!m) return 0;
    const n = parseFloat(m[1]);
    return n * ({ px: 1, mm: 96 / 25.4, cm: 96 / 2.54, in: 96, pt: 96 / 72 } as Record<string, number>)[m[2] || 'px'];
  };
  let w = px(svg.getAttribute('width')), h = px(svg.getAttribute('height'));
  const vb = svg.getAttribute('viewBox')?.split(/[\s,]+/).map(Number);
  if ((!w || !h) && vb && vb.length === 4) {
    if (w && !h) h = (w * vb[3]) / vb[2];
    else if (h && !w) w = (h * vb[2]) / vb[3];
    else { const k = 1024 / Math.max(vb[2], vb[3]); w = vb[2] * k; h = vb[3] * k; }
  }
  return { w: w || 1024, h: h || 1024 };
}

/** Beliebiges unterstütztes Bild → Canvas (bei SVG in Zielgrösse gerendert) */
export async function decodeImage(file: Blob, name: string, o: Pick<Opts, 'maxW' | 'maxH'>): Promise<Canvas> {
  const ext = extOf(name);
  if (ext === 'tif' || ext === 'tiff') {
    const buf = await file.arrayBuffer();
    const ifds = UTIF.decode(buf);
    if (!ifds.length) throw new UserError('TIFF enthält kein Bild.');
    UTIF.decodeImage(buf, ifds[0]);
    const rgba = UTIF.toRGBA8(ifds[0]);
    const w = ifds[0].width, h = ifds[0].height;
    const c = newCanvas(w, h);
    ctx2d(c).putImageData(new ImageData(new Uint8ClampedArray(rgba.buffer, rgba.byteOffset, w * h * 4), w, h), 0, 0);
    return fit(c, o);
  }
  if (ext === 'heic' || ext === 'heif') {
    const { decodeHeic } = await import('../../shared/heic');
    try { return fit(await decodeHeic(new Uint8Array(await file.arrayBuffer())), o); } catch (e: any) { throw new UserError(String(e?.message || e)); }
  }
  if (ext === 'svg') {
    const text = await file.text();
    let { w, h } = svgSize(text);
    // Vektor: direkt in Zielgrösse rendern, ohne Grenze auf max. 4096 px
    const lim = Math.min(o.maxW || 4096, o.maxH || 4096);
    const k = Math.min(1, (o.maxW || Infinity) / w, (o.maxH || Infinity) / h, lim / Math.max(w, h));
    if (!o.maxW && !o.maxH && Math.max(w, h) < 1024) { const up = 1024 / Math.max(w, h); w *= up; h *= up; }
    else { w *= k; h *= k; }
    const url = URL.createObjectURL(new Blob([text], { type: 'image/svg+xml' }));
    try {
      const img = await loadImg(url);
      const c = newCanvas(w, h);
      ctx2d(c).drawImage(img, 0, 0, c.width, c.height);
      return c;
    } finally { URL.revokeObjectURL(url); }
  }
  const url = URL.createObjectURL(file);
  try {
    const img = await loadImg(url);
    const c = newCanvas(img.naturalWidth, img.naturalHeight);
    ctx2d(c).drawImage(img, 0, 0);
    return fit(c, o);
  } finally { URL.revokeObjectURL(url); }
}

/** Auf max. Breite/Höhe verkleinern (nie vergrössern) */
export function fit(c: Canvas, o: Pick<Opts, 'maxW' | 'maxH'>): Canvas {
  const k = Math.min(1, o.maxW ? o.maxW / c.width : 1, o.maxH ? o.maxH / c.height : 1);
  if (k >= 1) return c;
  // in Halbschritten verkleinern, das gibt weniger Treppen als ein einziger Schritt
  let cur = c;
  const target = c.width * k;
  while (target < cur.width / 2 && cur.width > 2) {
    const n = newCanvas(cur.width / 2, cur.height / 2);
    const g = ctx2d(n); g.imageSmoothingQuality = 'high'; g.drawImage(cur, 0, 0, n.width, n.height);
    cur = n;
  }
  const out = newCanvas(c.width * k, c.height * k);
  const g = ctx2d(out); g.imageSmoothingQuality = 'high'; g.drawImage(cur, 0, 0, out.width, out.height);
  return out;
}

function hasAlpha(c: Canvas): boolean {
  const d = ctx2d(c).getImageData(0, 0, c.width, c.height).data;
  for (let i = 3; i < d.length; i += 4) if (d[i] < 255) return true;
  return false;
}

function onWhite(c: Canvas): Canvas {
  const n = newCanvas(c.width, c.height);
  const g = ctx2d(n);
  g.fillStyle = '#fff'; g.fillRect(0, 0, n.width, n.height); g.drawImage(c, 0, 0);
  return n;
}

const toBlob = (c: Canvas, type: string, q?: number) =>
  new Promise<Blob>((res, rej) => c.toBlob((b) => (b && b.type === type ? res(b) : rej(new UserError(`Dieser Browser kann kein ${type} schreiben.`))), type, q));

function encodeBMP(c: Canvas): Blob {
  const w = c.width, h = c.height, d = ctx2d(c).getImageData(0, 0, w, h).data;
  const row = Math.ceil((w * 3) / 4) * 4, size = 54 + row * h;
  const b = new DataView(new ArrayBuffer(size));
  b.setUint16(0, 0x424d); b.setUint32(2, size, true); b.setUint32(10, 54, true);
  b.setUint32(14, 40, true); b.setInt32(18, w, true); b.setInt32(22, h, true);
  b.setUint16(26, 1, true); b.setUint16(28, 24, true); b.setUint32(34, row * h, true);
  b.setInt32(38, 2835, true); b.setInt32(42, 2835, true);
  for (let y = 0; y < h; y++) {
    let o = 54 + (h - 1 - y) * row;
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4, a = d[i + 3] / 255;
      // Transparenz auf weiss
      b.setUint8(o++, Math.round(d[i + 2] * a + 255 * (1 - a)));
      b.setUint8(o++, Math.round(d[i + 1] * a + 255 * (1 - a)));
      b.setUint8(o++, Math.round(d[i] * a + 255 * (1 - a)));
    }
  }
  return blob(b.buffer, 'image/bmp');
}

function encodeGIF(c: Canvas): Blob {
  const { data } = ctx2d(c).getImageData(0, 0, c.width, c.height);
  const alpha = hasAlpha(c);
  const palette = quantize(data, 256, alpha ? { format: 'rgba4444', oneBitAlpha: true } : undefined);
  const index = applyPalette(data, palette, alpha ? 'rgba4444' : 'rgb565');
  const gif = GIFEncoder();
  const ti = alpha ? palette.findIndex((p: number[]) => p[3] === 0) : -1;
  gif.writeFrame(index, c.width, c.height, { palette, transparent: ti >= 0, transparentIndex: Math.max(0, ti) });
  gif.finish();
  return blob(gif.bytes(), 'image/gif');
}

async function encodeICO(c: Canvas): Promise<Blob> {
  // quadratisch machen, dann mehrere Grössen als PNG im ICO
  const s = Math.max(c.width, c.height);
  const sq = newCanvas(s, s);
  ctx2d(sq).drawImage(c, (s - c.width) / 2, (s - c.height) / 2);
  const sizes = [16, 24, 32, 48, 64, 128, 256].filter((x) => x <= Math.max(s, 16));
  const pngs: Uint8Array[] = [];
  for (const z of sizes) {
    const t = fit(sq, { maxW: z, maxH: z });
    const tt = t.width === z ? t : (() => { const n = newCanvas(z, z); const g = ctx2d(n); g.imageSmoothingQuality = 'high'; g.drawImage(t, 0, 0, z, z); return n; })();
    pngs.push(new Uint8Array(await (await toBlob(tt, 'image/png')).arrayBuffer()));
  }
  const head = 6 + 16 * sizes.length;
  const total = head + pngs.reduce((a, p) => a + p.length, 0);
  const out = new Uint8Array(total), v = new DataView(out.buffer);
  v.setUint16(2, 1, true); v.setUint16(4, sizes.length, true);
  let off = head;
  sizes.forEach((z, i) => {
    const e = 6 + 16 * i;
    out[e] = z >= 256 ? 0 : z; out[e + 1] = z >= 256 ? 0 : z;
    v.setUint16(e + 4, 1, true); v.setUint16(e + 6, 32, true);
    v.setUint32(e + 8, pngs[i].length, true); v.setUint32(e + 12, off, true);
    out.set(pngs[i], off); off += pngs[i].length;
  });
  return blob(out, 'image/x-icon');
}

function encodeTIFF(c: Canvas): Blob {
  const { data } = ctx2d(c).getImageData(0, 0, c.width, c.height);
  return blob(UTIF.encodeImage(data.buffer, c.width, c.height), 'image/tiff');
}

export async function canvasToPdfBytes(pages: Canvas[], jpeg: boolean, q: number): Promise<Uint8Array> {
  const pdf = await PDFDocument.create();
  for (const c of pages) {
    const useJpg = jpeg && !hasAlpha(c);
    const b = new Uint8Array(await (await toBlob(c, useJpg ? 'image/jpeg' : 'image/png', q)).arrayBuffer());
    const img = useJpg ? await pdf.embedJpg(b) : await pdf.embedPng(b);
    // 96 dpi angenommen: px → pt
    const w = (c.width * 72) / 96, h = (c.height * 72) / 96;
    const page = pdf.addPage([w, h]);
    page.drawImage(img, { x: 0, y: 0, width: w, height: h });
  }
  return pdf.save();
}

export async function encodeImage(c: Canvas, to: string, o: Opts): Promise<Blob> {
  switch (to) {
    case 'png': return toBlob(c, 'image/png');
    case 'jpg': return toBlob(onWhite(c), 'image/jpeg', o.quality);
    case 'webp': return toBlob(c, 'image/webp', o.quality);
    case 'bmp': return encodeBMP(c);
    case 'gif': return encodeGIF(c);
    case 'ico': return encodeICO(c);
    case 'tiff': return encodeTIFF(c);
    case 'pdf': return blob(await canvasToPdfBytes([c], true, o.quality), 'application/pdf');
  }
  throw new UserError(`Bild nach ${to.toUpperCase()} wird nicht unterstützt.`);
}

export async function convertImage(file: File, to: string, o: Opts): Promise<Out[]> {
  const c = await decodeImage(file, file.name, o);
  let out = await encodeImage(c, to, o);
  // Foto → JPG: Kameradaten (Aufnahmedatum, GPS) mitnehmen
  const ext = extOf(file.name);
  if (to === 'jpg' && /^(jpe?g|jfif|heic|heif)$/.test(ext)) {
    const { withExif } = await import('../../shared/heic');
    out = new Blob([withExif(new Uint8Array(await file.arrayBuffer()), new Uint8Array(await out.arrayBuffer())) as BlobPart], { type: 'image/jpeg' });
  }
  return [{ name: `${base(file.name)}.${to}`, blob: out }];
}
