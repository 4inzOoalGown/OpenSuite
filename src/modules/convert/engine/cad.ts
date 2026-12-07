// CAD und Vektor: PDF/SVG/Bild → DXF, DXF → SVG/PDF/PNG.
// Alles in Millimetern, Y nach oben (wie im CAD).
import { OPS } from 'pdfjs-dist';
import { PDFDocument, StandardFonts, degrees, rgb as pdfRgb } from 'pdf-lib';
import { centerlines } from './centerline';
import { openPdf } from './docs';
import { decodeImage, encodeImage, fit } from './image';
import { type Ctx, type Opts, type Out, UserError, base, blob, extOf } from './types';

type P = [number, number];
type M = [number, number, number, number, number, number];
interface Poly { pts: P[]; closed: boolean; layer: string; rgb: number | null }
interface Circ { c: P; r: number; layer: string; rgb: number | null }
/** Bogen, Winkel in Grad, im Gegenuhrzeigersinn von a0 nach a1 */
interface Arc { c: P; r: number; a0: number; a1: number; layer: string; rgb: number | null }
interface Txt { p: P; h: number; rot: number; s: string; layer: string; rgb: number | null }
export interface Drawing { polys: Poly[]; circles: Circ[]; arcs: Arc[]; texts: Txt[] }

const empty = (): Drawing => ({ polys: [], circles: [], arcs: [], texts: [] });
const ID: M = [1, 0, 0, 1, 0, 0];
const mul = (A: M, B: M): M => [
  A[0] * B[0] + A[2] * B[1], A[1] * B[0] + A[3] * B[1],
  A[0] * B[2] + A[2] * B[3], A[1] * B[2] + A[3] * B[3],
  A[0] * B[4] + A[2] * B[5] + A[4], A[1] * B[4] + A[3] * B[5] + A[5],
];
const ap = (m: M, x: number, y: number): P => [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
const dist = (a: P, b: P) => Math.hypot(a[0] - b[0], a[1] - b[1]);

// ---------- Kurven in Strecken zerlegen ----------
function cubic(out: P[], p0: P, p1: P, p2: P, p3: P, tol: number) {
  const len = dist(p0, p1) + dist(p1, p2) + dist(p2, p3);
  const n = Math.max(2, Math.min(64, Math.ceil(len / tol)));
  for (let i = 1; i <= n; i++) {
    const t = i / n, u = 1 - t;
    out.push([
      u * u * u * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t * t * t * p3[0],
      u * u * u * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t * t * t * p3[1],
    ]);
  }
}
const quad = (out: P[], p0: P, p1: P, p2: P, tol: number) =>
  cubic(out, p0, [p0[0] + (2 / 3) * (p1[0] - p0[0]), p0[1] + (2 / 3) * (p1[1] - p0[1])], [p2[0] + (2 / 3) * (p1[0] - p2[0]), p2[1] + (2 / 3) * (p1[1] - p2[1])], p2, tol);

/** SVG-Bogen (Endpunkt-Form) → Punkte, nach SVG-Spezifikation F.6.5 */
function svgArc(out: P[], p0: P, rx: number, ry: number, phi: number, large: boolean, sweep: boolean, p: P, tol: number) {
  if (!rx || !ry) { out.push(p); return; }
  rx = Math.abs(rx); ry = Math.abs(ry);
  const c = Math.cos(phi), s = Math.sin(phi);
  const dx = (p0[0] - p[0]) / 2, dy = (p0[1] - p[1]) / 2;
  const x1 = c * dx + s * dy, y1 = -s * dx + c * dy;
  const lam = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
  if (lam > 1) { rx *= Math.sqrt(lam); ry *= Math.sqrt(lam); }
  const num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
  let k = Math.sqrt(Math.max(0, num / (rx * rx * y1 * y1 + ry * ry * x1 * x1)));
  if (large === sweep) k = -k;
  const cx1 = (k * rx * y1) / ry, cy1 = (-k * ry * x1) / rx;
  const cx = c * cx1 - s * cy1 + (p0[0] + p[0]) / 2, cy = s * cx1 + c * cy1 + (p0[1] + p[1]) / 2;
  const ang = (ux: number, uy: number, vx: number, vy: number) => Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy);
  const t1 = ang(1, 0, (x1 - cx1) / rx, (y1 - cy1) / ry);
  let dt = ang((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry);
  if (!sweep && dt > 0) dt -= 2 * Math.PI;
  if (sweep && dt < 0) dt += 2 * Math.PI;
  const n = Math.max(4, Math.min(128, Math.ceil((Math.abs(dt) * Math.max(rx, ry)) / tol)));
  for (let i = 1; i <= n; i++) {
    const t = t1 + (dt * i) / n;
    out.push([cx + rx * Math.cos(t) * c - ry * Math.sin(t) * s, cy + rx * Math.cos(t) * s + ry * Math.sin(t) * c]);
  }
}

/** SVG-Pfad (d) → Teilpfade in Benutzerkoordinaten */
export function parseSvgPath(d: string, tol = 1): { pts: P[]; closed: boolean }[] {
  const toks = d.match(/[a-zA-Z]|[-+]?(?:\d*\.\d+|\d+\.?)(?:[eE][-+]?\d+)?/g) || [];
  const subs: { pts: P[]; closed: boolean }[] = [];
  let i = 0, cmd = '', cur: P = [0, 0], start: P = [0, 0], lastC: P | null = null, lastQ: P | null = null;
  let sp: { pts: P[]; closed: boolean } | null = null;
  const n = () => parseFloat(toks[i++]);
  const flag = () => {
    // Flags dürfen ohne Trennzeichen stehen ("a1 1 0 001 1")
    const t = toks[i];
    if (t.length > 1 && (t[0] === '0' || t[0] === '1') && !t.startsWith('0.') ) { toks[i] = t.slice(1); return t[0] === '1'; }
    i++; return t === '1';
  };
  const begin = (p: P) => { sp = { pts: [p], closed: false }; subs.push(sp); };
  while (i < toks.length) {
    if (/[a-zA-Z]/.test(toks[i])) cmd = toks[i++];
    else if (!cmd) { i++; continue; }
    const rel = cmd === cmd.toLowerCase(), C = cmd.toUpperCase();
    const R = (x: number, y: number): P => (rel ? [cur[0] + x, cur[1] + y] : [x, y]);
    if (C === 'Z') { if (sp) (sp as { closed: boolean }).closed = true; cur = start; sp = null; lastC = lastQ = null; continue; }
    if (C === 'M') { cur = R(n(), n()); start = cur; begin(cur); cmd = rel ? 'l' : 'L'; lastC = lastQ = null; continue; }
    if (!sp) begin(cur);
    const pts = sp!.pts;
    switch (C) {
      case 'L': cur = R(n(), n()); pts.push(cur); lastC = lastQ = null; break;
      case 'H': { const x = n(); cur = [rel ? cur[0] + x : x, cur[1]]; pts.push(cur); lastC = lastQ = null; break; }
      case 'V': { const y = n(); cur = [cur[0], rel ? cur[1] + y : y]; pts.push(cur); lastC = lastQ = null; break; }
      case 'C': { const a = R(n(), n()), b = R(n(), n()), e = R(n(), n()); cubic(pts, cur, a, b, e, tol); lastC = b; lastQ = null; cur = e; break; }
      case 'S': { const a: P = lastC ? [2 * cur[0] - lastC[0], 2 * cur[1] - lastC[1]] : cur; const b = R(n(), n()), e = R(n(), n()); cubic(pts, cur, a, b, e, tol); lastC = b; lastQ = null; cur = e; break; }
      case 'Q': { const a = R(n(), n()), e = R(n(), n()); quad(pts, cur, a, e, tol); lastQ = a; lastC = null; cur = e; break; }
      case 'T': { const a: P = lastQ ? [2 * cur[0] - lastQ[0], 2 * cur[1] - lastQ[1]] : cur; const e = R(n(), n()); quad(pts, cur, a, e, tol); lastQ = a; lastC = null; cur = e; break; }
      case 'A': { const rx = n(), ry = n(), rot = n(), la = flag(), sw = flag(); const e = R(n(), n()); svgArc(pts, cur, rx, ry, (rot * Math.PI) / 180, la, sw, e, tol); cur = e; lastC = lastQ = null; break; }
      default: i++;
    }
  }
  return subs.filter((s) => s.pts.length > 1);
}

// ---------- Farben ----------
const hexToRgb = (c: unknown): number | null => {
  if (typeof c === 'string') { const m = c.match(/^#([0-9a-f]{6})$/i); return m ? parseInt(m[1], 16) : null; }
  if (Array.isArray(c) && c.length >= 3) return ((c[0] & 255) << 16) | ((c[1] & 255) << 8) | (c[2] & 255);
  return null;
};
function cssToRgb(s: string): number | null {
  const m = s.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\)/);
  if (!m || (m[4] !== undefined && +m[4] === 0)) return null;
  return (+m[1] << 16) | (+m[2] << 8) | +m[3];
}
/** RGB → AutoCAD-Farbnummer (grob: Grau- und Grundfarben) */
export function aci(rgb: number | null): number {
  if (rgb == null) return 7;
  const r = (rgb >> 16) / 255, g = ((rgb >> 8) & 255) / 255, b = (rgb & 255) / 255;
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b), l = (mx + mn) / 2;
  if (mx - mn < 0.15) return l < 0.3 ? 7 : l < 0.65 ? 8 : l < 0.92 ? 9 : 7;
  let h = 0;
  if (mx === r) h = ((g - b) / (mx - mn) + 6) % 6; else if (mx === g) h = (b - r) / (mx - mn) + 2; else h = (r - g) / (mx - mn) + 4;
  return [1, 2, 3, 4, 5, 6][Math.round(h) % 6];
}
const ACI_RGB: Record<number, number> = { 1: 0xff0000, 2: 0xffff00, 3: 0x00ff00, 4: 0x00ffff, 5: 0x0000ff, 6: 0xff00ff, 7: 0x000000, 8: 0x808080, 9: 0xc0c0c0 };
const cssColor = (rgb: number | null) => {
  if (rgb == null) return '#000';
  const r = rgb >> 16, g = (rgb >> 8) & 255, b = rgb & 255;
  // sehr helle Linien (CAD: weiss auf schwarz) auf weissem Papier schwarz zeichnen
  if (0.299 * r + 0.587 * g + 0.114 * b > 215) return '#000';
  return '#' + rgb.toString(16).padStart(6, '0');
};

// ---------- DXF schreiben (R12, ASCII: öffnet in praktisch jedem CAD) ----------
const f6 = (v: number) => (Math.abs(v) < 1e-9 ? '0.0' : String(+v.toFixed(6)));
const dxfStr = (s: string) => s.replace(/[\u0000-\u001f]/g, ' ').replace(/[^\x20-\x7e]/g, (c) => `\\U+${c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0')}`);

export function writeDxf(d: Drawing): string {
  const L: string[] = [];
  const g = (c: number, v: string | number) => { L.push(String(c), typeof v === 'number' ? f6(v) : v); };
  const layers = new Set<string>(['0']);
  [...d.polys, ...d.circles, ...d.arcs, ...d.texts].forEach((e) => layers.add(e.layer));
  const bb = bbox(d);
  g(0, 'SECTION'); g(2, 'HEADER');
  g(9, '$ACADVER'); g(1, 'AC1009');
  g(9, '$INSBASE'); g(10, 0); g(20, 0); g(30, 0);
  g(9, '$EXTMIN'); g(10, bb[0]); g(20, bb[1]); g(30, 0);
  g(9, '$EXTMAX'); g(10, bb[2]); g(20, bb[3]); g(30, 0);
  g(9, '$INSUNITS'); g(70, '4');
  g(9, '$MEASUREMENT'); g(70, '1');
  g(0, 'ENDSEC');
  g(0, 'SECTION'); g(2, 'TABLES');
  g(0, 'TABLE'); g(2, 'LTYPE'); g(70, '1');
  g(0, 'LTYPE'); g(2, 'CONTINUOUS'); g(70, '0'); g(3, 'Solid line'); g(72, '65'); g(73, '0'); g(40, 0);
  g(0, 'ENDTAB');
  g(0, 'TABLE'); g(2, 'LAYER'); g(70, String(layers.size));
  layers.forEach((n) => { g(0, 'LAYER'); g(2, n); g(70, '0'); g(62, '7'); g(6, 'CONTINUOUS'); });
  g(0, 'ENDTAB');
  g(0, 'TABLE'); g(2, 'STYLE'); g(70, '1');
  g(0, 'STYLE'); g(2, 'STANDARD'); g(70, '0'); g(40, 0); g(41, 1); g(50, 0); g(71, '0'); g(42, 2.5); g(3, 'txt'); g(4, '');
  g(0, 'ENDTAB');
  g(0, 'ENDSEC');
  g(0, 'SECTION'); g(2, 'ENTITIES');
  const head = (type: string, e: { layer: string; rgb: number | null }) => { g(0, type); g(8, e.layer); const c = aci(e.rgb); if (c !== 7) g(62, String(c)); };
  for (const p of d.polys) {
    if (p.pts.length === 2 && !p.closed) {
      head('LINE', p); g(10, p.pts[0][0]); g(20, p.pts[0][1]); g(30, 0); g(11, p.pts[1][0]); g(21, p.pts[1][1]); g(31, 0);
      continue;
    }
    head('POLYLINE', p); g(66, '1'); g(10, 0); g(20, 0); g(30, 0); g(70, p.closed ? '1' : '0');
    for (const v of p.pts) { g(0, 'VERTEX'); g(8, p.layer); g(10, v[0]); g(20, v[1]); g(30, 0); }
    g(0, 'SEQEND'); g(8, p.layer);
  }
  for (const c of d.circles) { head('CIRCLE', c); g(10, c.c[0]); g(20, c.c[1]); g(30, 0); g(40, c.r); }
  for (const a of d.arcs) { head('ARC', a); g(10, a.c[0]); g(20, a.c[1]); g(30, 0); g(40, a.r); g(50, a.a0); g(51, a.a1); }
  for (const t of d.texts) {
    const lines = t.s.split('\n');
    const rad = (t.rot * Math.PI) / 180;
    lines.forEach((s, i) => {
      if (!s.trim()) return;
      const off = i * t.h * 1.5;
      head('TEXT', t);
      g(10, t.p[0] + Math.sin(rad) * off); g(20, t.p[1] - Math.cos(rad) * off); g(30, 0);
      g(40, t.h); g(1, dxfStr(s)); if (Math.abs(t.rot) > 1e-6) g(50, t.rot);
    });
  }
  g(0, 'ENDSEC'); g(0, 'EOF');
  return L.join('\r\n') + '\r\n';
}

function bbox(d: Drawing): [number, number, number, number] {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  const add = (x: number, y: number) => { if (x < x0) x0 = x; if (y < y0) y0 = y; if (x > x1) x1 = x; if (y > y1) y1 = y; };
  d.polys.forEach((p) => p.pts.forEach((q) => add(q[0], q[1])));
  d.circles.forEach((c) => { add(c.c[0] - c.r, c.c[1] - c.r); add(c.c[0] + c.r, c.c[1] + c.r); });
  d.arcs.forEach((c) => { add(c.c[0] - c.r, c.c[1] - c.r); add(c.c[0] + c.r, c.c[1] + c.r); });
  d.texts.forEach((t) => { add(t.p[0], t.p[1]); add(t.p[0] + t.s.length * t.h * 0.6, t.p[1] + t.h); });
  return x0 === Infinity ? [0, 0, 100, 100] : [x0, y0, x1, y1];
}
const count = (d: Drawing) => d.polys.length + d.circles.length + d.arcs.length + d.texts.length;

// ---------- PDF → Zeichnung ----------
const STROKE = new Set([OPS.stroke, OPS.closeStroke, OPS.fillStroke, OPS.eoFillStroke, OPS.closeFillStroke, OPS.closeEOFillStroke]);
const FILL = new Set([OPS.fill, OPS.eoFill]);

export async function pdfToDrawings(file: Blob, o: Opts, ctx?: Ctx): Promise<Drawing[]> {
  const doc = await openPdf(file);
  const pages: Drawing[] = [];
  const k = (25.4 / 72) * (o.cadScale || 1);
  for (let pi = 1; pi <= doc.numPages; pi++) {
    const page = await doc.getPage(pi);
    const vp = page.getViewport({ scale: 1 });
    const vt = vp.transform as M;
    const out = (q: P): P => [q[0] * k, (vp.height - q[1]) * k];
    const d = empty();
    const ops = await page.getOperatorList();
    let ctm: M = vt, stroke: number | null = null, fillc: number | null = null, images = 0, imgArea = 0;
    const stack: [M, number | null, number | null][] = [];
    const tolPt = 0.25; // Kurven-Genauigkeit in pt (ca. 0.09 mm)
    for (let i = 0; i < ops.fnArray.length; i++) {
      const fn = ops.fnArray[i], a = ops.argsArray[i] as any;
      switch (fn) {
        case OPS.save: stack.push([ctm, stroke, fillc]); break;
        case OPS.restore: { const s = stack.pop(); if (s) [ctm, stroke, fillc] = s; break; }
        case OPS.transform: ctm = mul(ctm, a as M); break;
        case OPS.paintFormXObjectBegin: stack.push([ctm, stroke, fillc]); if (a?.[0]) ctm = mul(ctm, a[0] as M); break;
        case OPS.paintFormXObjectEnd: { const s = stack.pop(); if (s) [ctm, stroke, fillc] = s; break; }
        case OPS.paintImageXObject: case OPS.paintInlineImageXObject: case OPS.paintImageMaskXObject: images++; imgArea += Math.abs(ctm[0] * ctm[3] - ctm[1] * ctm[2]); break;
        case OPS.setStrokeRGBColor: stroke = hexToRgb(a?.[0] ?? a); break;
        case OPS.setFillRGBColor: fillc = hexToRgb(a?.[0] ?? a); break;
        case OPS.constructPath: {
          const op = a[0] as number, data = a[1]?.[0] as Float32Array | number[] | null;
          if (!data) break;
          const isStroke = STROKE.has(op), isFill = FILL.has(op);
          if (!isStroke && !(isFill && o.cadFills)) break; // Clip-Pfade (endPath) und Flächen auslassen
          const layer = isStroke ? 'PDF-LINIEN' : 'PDF-FLAECHEN', color = isStroke ? stroke : fillc;
          let sub: P[] = [], first: P | null = null, last: P = [0, 0];
          const push = (closed: boolean) => {
            if (sub.length > 1) d.polys.push({ pts: sub.map(out), closed, layer, rgb: color });
            sub = []; first = null;
          };
          for (let j = 0; j < data.length;) {
            switch (data[j++]) {
              case 0: { push(false); last = ap(ctm, data[j++], data[j++]); first = last; sub = [last]; break; }
              case 1: { last = ap(ctm, data[j++], data[j++]); if (!sub.length) sub.push(first || last); sub.push(last); break; }
              case 2: { const p1 = ap(ctm, data[j++], data[j++]), p2 = ap(ctm, data[j++], data[j++]), p3 = ap(ctm, data[j++], data[j++]); if (!sub.length) sub.push(last); cubic(sub, last, p1, p2, p3, tolPt); last = p3; break; }
              case 3: { const p1 = ap(ctm, data[j++], data[j++]), p2 = ap(ctm, data[j++], data[j++]); if (!sub.length) sub.push(last); quad(sub, last, p1, p2, tolPt); last = p2; break; }
              case 4: { const f = first; push(true); if (f) last = f; break; }
              default: j = data.length;
            }
          }
          push(false);
          break;
        }
      }
    }
    if (o.cadText) {
      const tc = await page.getTextContent();
      for (const it of tc.items as any[]) {
        if (typeof it.str !== 'string' || !it.str.trim()) continue;
        const t = it.transform as M;
        const p = out(ap(vt, t[4], t[5]));
        const dir = [vt[0] * t[0] + vt[2] * t[1], -(vt[1] * t[0] + vt[3] * t[1])];
        const h = Math.hypot(t[2], t[3]) * k;
        d.texts.push({ p, h: h || 2.5, rot: (Math.atan2(dir[1], dir[0]) * 180) / Math.PI, s: it.str, layer: 'PDF-TEXT', rgb: null });
      }
    }
    // Scan (Bild über grosse Teile der Seite oder kaum Linien): ganze Seite rendern und Mittellinien nachzeichnen.
    // Die Vektorlinien sind dann im Bild enthalten und werden mit nachgezeichnet. Viele Vektorlinien (echter Plan
    // mit Hintergrundbild, z. B. Luftbild) haben Vorrang.
    if (images && (d.polys.length < 20 || (imgArea > 0.3 * vp.width * vp.height && d.polys.length < 500)) && o.traceMode !== 'umriss') {
      const dpi = Math.min(300, 5000 / (Math.max(vp.width, vp.height) / 72));
      const sv = page.getViewport({ scale: dpi / 72 });
      const c = document.createElement('canvas');
      c.width = Math.ceil(sv.width); c.height = Math.ceil(sv.height);
      const g = c.getContext('2d', { willReadFrequently: true })!;
      g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height);
      await page.render({ canvas: c, canvasContext: g, viewport: sv }).promise;
      const t = traceCanvas(c, (25.4 / dpi) * (o.cadScale || 1));
      d.polys = t.polys;
    }
    pages.push(d);
    page.cleanup();
    ctx?.progress(pi / doc.numPages);
  }
  await doc.loadingTask.destroy();
  return pages;
}

// ---------- SVG → Zeichnung ----------
const SKIP = 'defs,clipPath,mask,symbol,marker,pattern,metadata,title,desc';

export function svgToDrawing(svgText: string, o: Pick<Opts, 'cadScale' | 'cadText'>, opts: { dropWhite?: boolean } = {}): Drawing {
  const doc = new DOMParser().parseFromString(svgText, 'image/svg+xml');
  const root = doc.documentElement;
  if (root.nodeName.toLowerCase() !== 'svg' || doc.querySelector('parsererror')) throw new UserError('Die SVG-Datei ist fehlerhaft.');
  const vb = root.getAttribute('viewBox')?.split(/[\s,]+/).map(Number);
  if (vb?.length === 4 && (!root.getAttribute('width') || /%$/.test(root.getAttribute('width')!))) { root.setAttribute('width', String(vb[2])); root.setAttribute('height', String(vb[3])); }
  const host = document.createElement('div');
  host.style.cssText = 'position:fixed;left:-100000px;top:0;opacity:0;pointer-events:none';
  const svg = document.importNode(root, true) as unknown as SVGSVGElement;
  host.appendChild(svg);
  document.body.appendChild(host);
  try {
    const H = svg.getBoundingClientRect().height || parseFloat(svg.getAttribute('height') || '0') || 1000;
    const k = (25.4 / 96) * (o.cadScale || 1);
    const out = (q: P): P => [q[0] * k, (H - q[1]) * k];
    const d = empty();
    svg.querySelectorAll('path,line,polyline,polygon,rect,circle,ellipse,text').forEach((el) => {
      if (el.closest(SKIP)) return;
      const g = el as SVGGraphicsElement;
      const cs = getComputedStyle(g);
      if (cs.display === 'none' || cs.visibility === 'hidden') return;
      const ctm = g.getCTM();
      if (!ctm) return;
      const m: M = [ctm.a, ctm.b, ctm.c, ctm.d, ctm.e, ctm.f];
      const stroke = cs.stroke && cs.stroke !== 'none' ? cssToRgb(cs.stroke) : null;
      const fill = cs.fill && cs.fill !== 'none' ? cssToRgb(cs.fill) : null;
      const color = stroke ?? fill;
      if (opts.dropWhite && fill != null && stroke == null) {
        const r = fill >> 16, gg = (fill >> 8) & 255, b = fill & 255;
        if (0.299 * r + 0.587 * gg + 0.114 * b > 200) return;
      }
      const layer = 'SVG';
      const num = (a: string) => parseFloat(g.getAttribute(a) || '0') || 0;
      const sc = Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])) || 1;
      const addPts = (pts: P[], closed: boolean) => { if (pts.length > 1) d.polys.push({ pts: pts.map((q) => out(ap(m, q[0], q[1]))), closed, layer, rgb: color }); };
      const tag = el.tagName.toLowerCase();
      if (tag === 'path') parseSvgPath(g.getAttribute('d') || '', 0.35 / sc).forEach((s) => addPts(s.pts, s.closed));
      else if (tag === 'line') addPts([[num('x1'), num('y1')], [num('x2'), num('y2')]], false);
      else if (tag === 'polyline' || tag === 'polygon') {
        const v = (g.getAttribute('points') || '').trim().split(/[\s,]+/).map(Number);
        const pts: P[] = []; for (let i = 0; i + 1 < v.length; i += 2) pts.push([v[i], v[i + 1]]);
        addPts(pts, tag === 'polygon');
      } else if (tag === 'rect') {
        const x = num('x'), y = num('y'), w = num('width'), h = num('height');
        if (w > 0 && h > 0) addPts([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], true);
      } else if (tag === 'circle' || tag === 'ellipse') {
        const cx = num('cx'), cy = num('cy'), rx = tag === 'circle' ? num('r') : num('rx'), ry = tag === 'circle' ? num('r') : num('ry');
        if (rx <= 0 || ry <= 0) return;
        const sx = Math.hypot(m[0], m[1]), sy = Math.hypot(m[2], m[3]);
        const uniform = Math.abs(sx - sy) < 1e-6 * sx && Math.abs(m[0] * m[2] + m[1] * m[3]) < 1e-6 * sx * sx && Math.abs(rx - ry) < 1e-9;
        if (uniform) { d.circles.push({ c: out(ap(m, cx, cy)), r: rx * sx * k, layer, rgb: color }); return; }
        const pts: P[] = []; for (let i = 0; i < 72; i++) { const t = (i / 72) * 2 * Math.PI; pts.push([cx + rx * Math.cos(t), cy + ry * Math.sin(t)]); }
        addPts(pts, true);
      } else if (tag === 'text' && o.cadText) {
        const s = (g.textContent || '').trim();
        if (!s) return;
        const fs = parseFloat(cs.fontSize) || 16;
        const p = out(ap(m, num('x'), num('y')));
        const dir: P = [m[0], -m[1]];
        d.texts.push({ p, h: fs * 0.72 * Math.hypot(m[2], m[3]) * k, rot: (Math.atan2(dir[1], dir[0]) * 180) / Math.PI, s, layer: 'SVG-TEXT', rgb: color });
      }
    });
    return d;
  } finally { host.remove(); }
}

// ---------- Bild nachzeichnen ----------
/** Mittellinien eines Bildes als Zeichnung; mm = Millimeter pro Pixel */
export function traceCanvas(c: HTMLCanvasElement, mm: number): Drawing {
  const img = c.getContext('2d', { willReadFrequently: true })!.getImageData(0, 0, c.width, c.height);
  const { lines, outlines } = centerlines(img);
  const d = empty();
  for (const l of [...outlines, ...lines]) {
    if (l.length < 2) continue;
    const closed = l.length > 3 && l[0][0] === l[l.length - 1][0] && l[0][1] === l[l.length - 1][1];
    const pts = (closed ? l.slice(0, -1) : l).map(([x, y]) => [x * mm, (c.height - y) * mm] as P);
    d.polys.push({ pts, closed, layer: 'NACHGEZEICHNET', rgb: null });
  }
  return d;
}

/** Auflösung aus der Bilddatei (PNG pHYs, JPEG JFIF/EXIF, TIFF), sonst null */
export function imageDpi(b: Uint8Array): number | null {
  const dv = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const ok = (v: number) => (v >= 100 && v <= 4800 ? v : null);
  if (b[0] === 0x89 && b[1] === 0x50) {
    for (let i = 8; i + 12 <= b.length;) {
      const len = dv.getUint32(i), type = String.fromCharCode(b[i + 4], b[i + 5], b[i + 6], b[i + 7]);
      if (type === 'pHYs' && b[i + 16] === 1) return ok(Math.round(dv.getUint32(i + 8) * 0.0254));
      if (type === 'IDAT') break;
      i += 12 + len;
    }
    return null;
  }
  const tiff = (o: number): number | null => {
    const le = b[o] === 0x49, u16 = (p: number) => dv.getUint16(o + p, le), u32 = (p: number) => dv.getUint32(o + p, le);
    const ifd = u32(4), n = u16(ifd);
    let x: number | null = null, unit = 2;
    for (let k = 0; k < n; k++) {
      const e = ifd + 2 + k * 12, tag = u16(e);
      if (tag === 282) { const p = u32(e + 8); x = u32(p) / (u32(p + 4) || 1); }
      if (tag === 296) unit = u16(e + 8);
    }
    return x == null ? null : ok(Math.round(unit === 3 ? x * 2.54 : x));
  };
  if ((b[0] === 0x49 && b[1] === 0x49) || (b[0] === 0x4d && b[1] === 0x4d)) { try { return tiff(0); } catch { return null; } }
  if (b[0] === 0xff && b[1] === 0xd8) {
    for (let i = 2; i + 4 < b.length && b[i] === 0xff;) {
      const m = b[i + 1], len = dv.getUint16(i + 2);
      if (m === 0xe0 && String.fromCharCode(...b.slice(i + 4, i + 8)) === 'JFIF') {
        const u = b[i + 11], x = dv.getUint16(i + 12);
        if (u === 1) return ok(x); if (u === 2) return ok(Math.round(x * 2.54));
      }
      if (m === 0xe1 && String.fromCharCode(...b.slice(i + 4, i + 8)) === 'Exif') { try { const r = tiff(i + 10); if (r) return r; } catch { /* weiter */ } }
      if (m === 0xda) break;
      i += 2 + len;
    }
  }
  return null;
}

export async function traceToSvg(file: File, o: Opts): Promise<string> {
  const c = fit(await decodeImage(file, file.name, { maxW: 0, maxH: 0 }), { maxW: 2400, maxH: 2400 });
  const img = c.getContext('2d')!.getImageData(0, 0, c.width, c.height);
  const { default: ImageTracer } = await import('imagetracerjs');
  const n = Math.max(2, Math.min(16, o.traceColors || 2));
  return ImageTracer.imagedataToSVG(img, {
    numberofcolors: n, colorsampling: n <= 2 ? 0 : 2, colorquantcycles: 3, mincolorratio: 0,
    ltres: 1, qtres: 1, pathomit: 8, rightangleenhance: true, blurradius: 0,
    strokewidth: 0, linefilter: true, roundcoords: 2, viewbox: true, desc: false, scale: 1,
  });
}

// ---------- DXF lesen ----------
const MTEXT = (s: string) => s.replace(/\\P/g, '\n').replace(/\\[ACcFfHhQqTtWw][^;\\]*;/g, '').replace(/\\[LlOoKk]/g, '').replace(/\\~/g, ' ').replace(/[{}]/g, '')
  .replace(/\\U\+([0-9a-fA-F]{4})/g, (_, h) => String.fromCharCode(parseInt(h, 16))).replace(/%%[cC]/g, 'Ø').replace(/%%[dD]/g, '°').replace(/%%[pP]/g, '±');

function bspline(ctrl: P[], knots: number[], deg: number, segs: number): P[] {
  const n = ctrl.length;
  if (n < 2) return ctrl;
  if (!knots || knots.length !== n + deg + 1) return ctrl;
  const out: P[] = [];
  const t0 = knots[deg], t1 = knots[n];
  for (let s = 0; s <= segs; s++) {
    const t = Math.min(t1 - 1e-10, t0 + ((t1 - t0) * s) / segs);
    let k = deg; while (k < n - 1 && !(t >= knots[k] && t < knots[k + 1])) k++;
    const dpts = ctrl.slice(k - deg, k + 1).map((p) => [p[0], p[1]] as P);
    for (let r = 1; r <= deg; r++) for (let j = deg; j >= r; j--) {
      const i = k - deg + j, den = knots[i + deg - r + 1] - knots[i];
      const a = den ? (t - knots[i]) / den : 0;
      dpts[j] = [(1 - a) * dpts[j - 1][0] + a * dpts[j][0], (1 - a) * dpts[j - 1][1] + a * dpts[j][1]];
    }
    out.push(dpts[deg]);
  }
  return out;
}

// ---------- DWG (AutoCAD) über LibreDWG (WebAssembly) → DXF-Text ----------
let dwgLib: Promise<any> | null = null;
export async function dwgToDxf(bytes: Uint8Array): Promise<string> {
  dwgLib ??= (async () => {
    const mod: any = await import('@mlightcad/libredwg-web');
    const wasmUrl = (await import('../../../../node_modules/@mlightcad/libredwg-web/wasm/libredwg-web.wasm?url' as any)).default;
    return mod.LibreDwg.createByWasmInstance(await mod.createModule({ locateFile: () => wasmUrl }));
  })();
  const lib = await dwgLib;
  if (String.fromCharCode(...bytes.slice(0, 2)) !== 'AC') throw new UserError('Das ist keine DWG-Datei.');
  let dxf: Uint8Array | null = null;
  try { dxf = lib.dwg_write_dxf(bytes); } catch (e: any) { throw new UserError('DWG konnte nicht gelesen werden: ' + String(e?.message || e).slice(0, 120)); }
  if (!dxf?.length) throw new UserError(`DWG konnte nicht gelesen werden (Version ${String.fromCharCode(...bytes.slice(0, 6))}).`);
  // neuere DWG schreiben UTF-8, ältere die Windows-Codepage
  try { return new TextDecoder('utf-8', { fatal: true }).decode(dxf); } catch { return new TextDecoder('windows-1252').decode(dxf); }
}

export async function dxfToDrawing(text: string): Promise<Drawing> {
  const { default: DxfParser } = await import('dxf-parser');
  let dxf: any;
  try { dxf = new DxfParser().parseSync(text); } catch (e: any) { throw new UserError('DXF konnte nicht gelesen werden: ' + String(e?.message || e).slice(0, 120)); }
  if (!dxf) throw new UserError('DXF ist leer.');
  const layers = dxf.tables?.layer?.layers || {};
  const d = empty();
  const colorOf = (e: any, inherit: number | null): number | null => {
    if (e.colorIndex === 0) return inherit; // BYBLOCK
    if (typeof e.color === 'number' && e.colorIndex !== 256) return e.color;
    const l = layers[e.layer];
    return l && typeof l.color === 'number' ? l.color : inherit;
  };
  const walk = (ents: any[], m: M, depth: number, inheritColor: number | null) => {
    const sc = Math.hypot(m[0], m[1]);
    for (const e of ents || []) {
      if (layers[e.layer]?.visible === false || layers[e.layer]?.frozen) continue;
      const layer = e.layer || '0', rgb = colorOf(e, inheritColor);
      const T = (p: any): P => ap(m, p.x, p.y);
      switch (e.type) {
        case 'LINE': d.polys.push({ pts: [T(e.vertices[0]), T(e.vertices[1])], closed: false, layer, rgb }); break;
        case 'LWPOLYLINE': case 'POLYLINE': {
          const vs = (e.vertices || []).filter((v: any) => !v.faces);
          if (vs.length < 2) break;
          const pts: P[] = [];
          const closed = !!e.shape;
          const segs = closed ? vs.length : vs.length - 1;
          pts.push([vs[0].x, vs[0].y]);
          for (let i = 0; i < segs; i++) {
            const a = vs[i], b = vs[(i + 1) % vs.length];
            if (a.bulge) {
              const th = 4 * Math.atan(a.bulge), ch = Math.hypot(b.x - a.x, b.y - a.y);
              const r = ch / (2 * Math.sin(th / 2));
              svgArc(pts, [a.x, a.y], Math.abs(r), Math.abs(r), 0, Math.abs(th) > Math.PI, th > 0, [b.x, b.y], Math.max(ch / 32, 1e-3));
            } else pts.push([b.x, b.y]);
          }
          if (closed) pts.pop();
          d.polys.push({ pts: pts.map((p) => ap(m, p[0], p[1])), closed, layer, rgb });
          break;
        }
        case 'CIRCLE': d.circles.push({ c: T(e.center), r: e.radius * sc, layer, rgb }); break;
        case 'ARC': {
          const rot = (Math.atan2(m[1], m[0]) * 180) / Math.PI;
          const mirror = m[0] * m[3] - m[1] * m[2] < 0;
          let a0 = (e.startAngle * 180) / Math.PI, a1 = (e.endAngle * 180) / Math.PI;
          if (mirror) [a0, a1] = [180 - a1, 180 - a0];
          d.arcs.push({ c: T(e.center), r: e.radius * sc, a0: a0 + rot, a1: a1 + rot, layer, rgb });
          break;
        }
        case 'ELLIPSE': {
          const c = e.center, mj = e.majorAxisEndPoint, ratio = e.axisRatio || 1;
          let t0 = e.startAngle ?? 0, t1 = e.endAngle ?? 2 * Math.PI;
          if (t1 <= t0) t1 += 2 * Math.PI;
          const pts: P[] = [], n = Math.max(16, Math.ceil(((t1 - t0) / (2 * Math.PI)) * 96));
          const minor = [-mj.y * ratio, mj.x * ratio];
          for (let i = 0; i <= n; i++) { const t = t0 + ((t1 - t0) * i) / n; pts.push(ap(m, c.x + mj.x * Math.cos(t) + minor[0] * Math.sin(t), c.y + mj.y * Math.cos(t) + minor[1] * Math.sin(t))); }
          const closed = Math.abs(t1 - t0 - 2 * Math.PI) < 1e-6;
          if (closed) pts.pop();
          d.polys.push({ pts, closed, layer, rgb });
          break;
        }
        case 'SPLINE': {
          let pts: P[];
          if (e.controlPoints?.length) pts = bspline(e.controlPoints.map((p: any) => [p.x, p.y]), e.knotValues, e.degreeOfSplineCurve || 3, Math.max(24, e.controlPoints.length * 8));
          else pts = (e.fitPoints || []).map((p: any) => [p.x, p.y]);
          if (pts.length > 1) d.polys.push({ pts: pts.map((p) => ap(m, p[0], p[1])), closed: !!e.closed, layer, rgb });
          break;
        }
        case 'SOLID': case '3DFACE': {
          const vs = (e.points || e.vertices || []).map(T);
          if (vs.length >= 3) d.polys.push({ pts: e.type === 'SOLID' && vs.length === 4 ? [vs[0], vs[1], vs[3], vs[2]] : vs, closed: true, layer, rgb });
          break;
        }
        case 'TEXT': case 'MTEXT': case 'ATTRIB': {
          const p = e.startPoint || e.position;
          if (!p || !e.text) break;
          const h = (e.textHeight || e.height || 2.5) * Math.hypot(m[2], m[3]);
          let rot = e.rotation || 0;
          if (e.type === 'MTEXT' && e.directionVector) rot = (Math.atan2(e.directionVector.y, e.directionVector.x) * 180) / Math.PI;
          rot += (Math.atan2(m[1], m[0]) * 180) / Math.PI;
          // MTEXT liegt mit der Oberkante am Punkt: auf die Grundlinie der ersten Zeile schieben
          const q = T(p), r = (rot * Math.PI) / 180;
          const base: P = e.type === 'MTEXT' ? [q[0] + Math.sin(r) * h, q[1] - Math.cos(r) * h] : q;
          d.texts.push({ p: base, h, rot, s: e.type === 'MTEXT' ? MTEXT(e.text) : MTEXT(e.text), layer, rgb });
          break;
        }
        case 'INSERT': case 'DIMENSION': {
          const name = e.type === 'INSERT' ? e.name : e.block;
          const blk = dxf.blocks?.[name];
          if (!blk || depth > 8) break;
          if (e.type === 'DIMENSION') { walk(blk.entities, m, depth + 1, rgb); break; }
          const bp = blk.position || { x: 0, y: 0 };
          const r = ((e.rotation || 0) * Math.PI) / 180, sx = e.xScale ?? 1, sy = e.yScale ?? 1;
          const cols = e.columnCount || 1, rows = e.rowCount || 1;
          for (let ci = 0; ci < cols; ci++) for (let ri = 0; ri < rows; ri++) {
            const ox = ci * (e.columnSpacing || 0), oy = ri * (e.rowSpacing || 0);
            const local: M = mul(mul([1, 0, 0, 1, e.position.x, e.position.y], [Math.cos(r), Math.sin(r), -Math.sin(r), Math.cos(r), 0, 0]), mul([sx, 0, 0, sy, 0, 0], [1, 0, 0, 1, ox - bp.x, oy - bp.y]));
            walk(blk.entities, mul(m, local), depth + 1, rgb);
          }
          break;
        }
      }
    }
  };
  walk(dxf.entities, ID, 0, null);
  if (!count(d)) throw new UserError('Die DXF enthält keine darstellbaren Elemente.');
  return d;
}

// ---------- Zeichnung → SVG / PDF ----------
export function drawingToSvg(d: Drawing): string {
  const [x0, y0, x1, y1] = bbox(d);
  const w = Math.max(x1 - x0, 1e-3), h = Math.max(y1 - y0, 1e-3), pad = Math.max(w, h) * 0.02;
  const X = (x: number) => +(x - x0 + pad).toFixed(4), Y = (y: number) => +(y1 - y + pad).toFixed(4);
  const W = w + 2 * pad, H = h + 2 * pad;
  const sw = Math.max(W, H) / 1500;
  const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');
  const byColor = new Map<string, string[]>();
  const add = (c: string, s: string) => { let a = byColor.get(c); if (!a) byColor.set(c, (a = [])); a.push(s); };
  d.polys.forEach((p) => add(cssColor(p.rgb), 'M' + p.pts.map((q) => `${X(q[0])} ${Y(q[1])}`).join('L') + (p.closed ? 'Z' : '')));
  d.circles.forEach((c) => add(cssColor(c.rgb), `M${X(c.c[0] - c.r)} ${Y(c.c[1])}a${c.r} ${c.r} 0 1 0 ${2 * c.r} 0a${c.r} ${c.r} 0 1 0 ${-2 * c.r} 0`));
  d.arcs.forEach((a) => {
    let sweep = ((a.a1 - a.a0) % 360 + 360) % 360; if (sweep === 0) sweep = 360;
    const r0 = (a.a0 * Math.PI) / 180, r1 = ((a.a0 + sweep) * Math.PI) / 180;
    const p0: P = [a.c[0] + a.r * Math.cos(r0), a.c[1] + a.r * Math.sin(r0)], p1: P = [a.c[0] + a.r * Math.cos(r1), a.c[1] + a.r * Math.sin(r1)];
    add(cssColor(a.rgb), `M${X(p0[0])} ${Y(p0[1])}A${a.r} ${a.r} 0 ${sweep > 180 ? 1 : 0} 1 ${X(p1[0])} ${Y(p1[1])}`);
  });
  const paths = [...byColor].map(([c, ds]) => `<path fill="none" stroke="${c}" stroke-width="${+sw.toFixed(4)}" stroke-linecap="round" stroke-linejoin="round" d="${ds.join('')}"/>`).join('\n');
  const texts = d.texts.map((t) => `<text x="${X(t.p[0])}" y="${Y(t.p[1])}" font-size="${+t.h.toFixed(4)}" fill="${cssColor(t.rgb)}"${t.rot ? ` transform="rotate(${+(-t.rot).toFixed(3)} ${X(t.p[0])} ${Y(t.p[1])})"` : ''}>${esc(t.s.replace(/\n/g, ' '))}</text>`).join('\n');
  return `<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" width="${+W.toFixed(3)}mm" height="${+H.toFixed(3)}mm" viewBox="0 0 ${+W.toFixed(3)} ${+H.toFixed(3)}">\n<rect width="100%" height="100%" fill="#fff"/>\n${paths}\n<g font-family="Arial, sans-serif">\n${texts}\n</g>\n</svg>\n`;
}

export async function drawingToPdf(d: Drawing): Promise<Uint8Array> {
  const [x0, y0, x1, y1] = bbox(d);
  const w = Math.max(x1 - x0, 1e-3), h = Math.max(y1 - y0, 1e-3);
  // A3, Ausrichtung nach Seitenverhältnis, 10 mm Rand, auf Blatt eingepasst
  const mm = 72 / 25.4, land = w >= h;
  const PW = (land ? 420 : 297) * mm, PH = (land ? 297 : 420) * mm, mg = 10 * mm;
  const s = Math.min((PW - 2 * mg) / w, (PH - 2 * mg) / h);
  const ox = (PW - w * s) / 2, oy = (PH - h * s) / 2;
  const X = (x: number) => +(ox + (x - x0) * s).toFixed(3), Y = (y: number) => +(oy + (y1 - y) * s).toFixed(3); // von oben gemessen
  const pdf = await PDFDocument.create();
  const page = pdf.addPage([PW, PH]);
  const font = await pdf.embedFont(StandardFonts.Helvetica);
  const col = (c: string) => { const n = parseInt(c.length === 4 ? c.slice(1).split('').map((x) => x + x).join('') : c.slice(1), 16); return pdfRgb((n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255); };
  const byColor = new Map<string, string[]>();
  const add = (c: string, sp: string) => { let a = byColor.get(c); if (!a) byColor.set(c, (a = [])); a.push(sp); };
  d.polys.forEach((p) => add(cssColor(p.rgb), 'M' + p.pts.map((q) => `${X(q[0])} ${Y(q[1])}`).join('L') + (p.closed ? 'Z' : '')));
  d.circles.forEach((c) => { const r = c.r * s; add(cssColor(c.rgb), `M${X(c.c[0]) - r} ${Y(c.c[1])}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0`); });
  d.arcs.forEach((a) => {
    let sweep = ((a.a1 - a.a0) % 360 + 360) % 360; if (sweep === 0) sweep = 360;
    const pts: P[] = []; const n = Math.max(8, Math.ceil(sweep / 5));
    for (let i = 0; i <= n; i++) { const t = ((a.a0 + (sweep * i) / n) * Math.PI) / 180; pts.push([a.c[0] + a.r * Math.cos(t), a.c[1] + a.r * Math.sin(t)]); }
    add(cssColor(a.rgb), 'M' + pts.map((q) => `${X(q[0])} ${Y(q[1])}`).join('L'));
  });
  for (const [c, ds] of byColor) {
    // in Stücken, damit sehr grosse Pläne den Pfad-Parser nicht überlasten
    for (let i = 0; i < ds.length; i += 400) page.drawSvgPath(ds.slice(i, i + 400).join(''), { x: 0, y: PH, borderColor: col(c), borderWidth: 0.35 });
  }
  const okc = new Map<string, boolean>();
  const clean = (str: string) => [...str].map((ch) => { if (!okc.has(ch)) { try { font.encodeText(ch); okc.set(ch, true); } catch { okc.set(ch, false); } } return okc.get(ch) ? ch : '?'; }).join('');
  for (const t of d.texts) {
    const size = t.h * s;
    if (size < 1) continue;
    page.drawText(clean(t.s.replace(/\n/g, ' ')), { x: X(t.p[0]), y: PH - Y(t.p[1]), size, font, color: col(cssColor(t.rgb)), rotate: degrees(t.rot) });
  }
  return pdf.save();
}

async function svgToRaster(svg: string, to: string, o: Opts, name: string): Promise<Blob> {
  // Pixelgrösse unabhängig von der Zeicheneinheit (ein Plan in Metern wäre sonst nur ein paar Pixel gross)
  const vb = svg.match(/viewBox="0 0 ([\d.]+) ([\d.]+)"/);
  if (vb) {
    const vw = +vb[1], vh = +vb[2], lim = Math.min(o.maxW || 3000, o.maxH || 3000), k = lim / Math.max(vw, vh);
    svg = svg.replace(/width="[\d.]+mm" height="[\d.]+mm"/, `width="${Math.round(vw * k)}" height="${Math.round(vh * k)}"`);
  }
  const c = await decodeImage(new Blob([svg], { type: 'image/svg+xml' }), name.replace(/\.[^.]+$/, '') + '.svg', { maxW: o.maxW || 3000, maxH: o.maxH || 3000 });
  return encodeImage(c, to, o);
}

// ---------- Einstieg ----------
export async function convertCad(file: File, to: string, o: Opts, ctx: Ctx): Promise<Out[]> {
  const ext = extOf(file.name), b = base(file.name);
  // DWG: erst DXF erzeugen, dann mit LibreDWG (Desktop-App) als DWG 2000 speichern
  if (to === 'dwg') {
    const { desktop } = await import('../../../suite/platform');
    if (!desktop?.dxfToDwg) throw new UserError('DWG speichern geht nur in der Desktop-App. Hier als DXF speichern, das öffnet jedes CAD-Programm.');
    const dxfs = ext === 'dxf' ? [{ name: `${b}.dxf`, blob: file as Blob }] : await convertCad(file, 'dxf', o, { ...ctx, progress: (p) => ctx.progress(p * 0.8) });
    const out: Out[] = [];
    for (const d of dxfs) {
      try { out.push({ name: d.name.replace(/\.dxf$/i, '.dwg'), blob: blob(await desktop.dxfToDwg(await d.blob.text()), 'image/vnd.dwg') }); }
      catch (e: any) { throw new UserError(String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '')); }
    }
    ctx.progress(1);
    return out;
  }
  const dxfOut = (ds: Drawing[], suffix = '') => ds.filter((d) => count(d)).map((d, i, all) => ({
    name: all.length > 1 ? `${b}${suffix}-S${i + 1}.dxf` : `${b}${suffix}.dxf`, blob: blob(writeDxf(d), 'image/vnd.dxf'),
  }));
  if (ext === 'pdf') {
    const pages = await pdfToDrawings(file, o, ctx);
    if (!pages.some(count)) throw new UserError('In der PDF wurden keine Linien gefunden.');
    if (to === 'dxf') return dxfOut(pages);
    if (to === 'svg') return pages.filter(count).map((d, i, all) => ({ name: all.length > 1 ? `${b}-S${i + 1}.svg` : `${b}.svg`, blob: blob(drawingToSvg(d), 'image/svg+xml') }));
  }
  if (ext === 'svg' && to === 'dxf') {
    const d = svgToDrawing(await file.text(), o);
    if (!count(d)) throw new UserError('In der SVG wurden keine Formen gefunden.');
    return dxfOut([d]);
  }
  if (ext === 'dwg' && to === 'dxf') {
    ctx.progress(0.2);
    return [{ name: `${b}.dxf`, blob: blob(await dwgToDxf(new Uint8Array(await file.arrayBuffer())), 'image/vnd.dxf') }];
  }
  if (ext === 'dxf' || ext === 'dwg') {
    const d = await dxfToDrawing(ext === 'dwg' ? await dwgToDxf(new Uint8Array(await file.arrayBuffer())) : await file.text());
    ctx.progress(0.5);
    const svg = drawingToSvg(d);
    if (to === 'svg') return [{ name: `${b}.svg`, blob: blob(svg, 'image/svg+xml') }];
    if (to === 'pdf') return [{ name: `${b}.pdf`, blob: blob(await drawingToPdf(d), 'application/pdf') }];
    if (to === 'png' || to === 'jpg') return [{ name: `${b}.${to}`, blob: await svgToRaster(svg, to, o, file.name) }];
  }
  // Bild nachzeichnen: Linien (Mittellinie)
  if ((to === 'svg' || to === 'dxf') && o.traceMode !== 'umriss') {
    const raw = new Uint8Array(await file.arrayBuffer());
    const full = await decodeImage(new Blob([raw]), file.name, { maxW: 0, maxH: 0 });
    const c = fit(full, { maxW: 4000, maxH: 4000 });
    ctx.progress(0.2);
    const dpi = imageDpi(raw) || 96;
    const d = traceCanvas(c, (25.4 / dpi) * (full.width / c.width) * (o.cadScale || 1));
    ctx.progress(0.8);
    if (!count(d)) throw new UserError('Beim Nachzeichnen wurden keine Linien gefunden.');
    if (to === 'svg') return [{ name: `${b}.svg`, blob: blob(drawingToSvg(d), 'image/svg+xml') }];
    return dxfOut([d]);
  }
  // Bild nachzeichnen: Umrisse
  if (to === 'svg' || to === 'dxf') {
    const svg = await traceToSvg(file, o);
    ctx.progress(0.7);
    if (to === 'svg') return [{ name: `${b}.svg`, blob: blob(svg, 'image/svg+xml') }];
    const d = svgToDrawing(svg, { ...o, cadText: false }, { dropWhite: true });
    if (!count(d)) throw new UserError('Beim Nachzeichnen wurden keine Linien gefunden.');
    return dxfOut([d]);
  }
  throw new UserError(`${ext.toUpperCase()} nach ${to.toUpperCase()} wird nicht unterstützt.`);
}
