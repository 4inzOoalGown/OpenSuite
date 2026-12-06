// 2D-CAD: Datenmodell, Geometrie, Fang, DXF hin und zurück. Einheit mm, Y nach oben.
import type { Drawing } from '../convert/engine/cad';

export type Pt = { x: number; y: number };
export type Ent = { id: string; layer: string } & (
  | { t: 'line'; a: Pt; b: Pt }
  | { t: 'poly'; pts: Pt[]; closed: boolean }
  | { t: 'circle'; c: Pt; r: number }
  | { t: 'arc'; c: Pt; r: number; a0: number; a1: number } // Grad, im Gegenuhrzeigersinn von a0 nach a1
  | { t: 'text'; p: Pt; h: number; s: string; rot: number }
  | { t: 'dim'; a: Pt; b: Pt; off: number }
);
export interface Layer { name: string; color: string; visible: boolean; locked: boolean }
export interface Doc { ents: Ent[]; layers: Layer[]; cur: string; textH: number }

let n = 0;
export const uid = () => `e${Date.now().toString(36)}${(n++).toString(36)}`;
export const newDoc = (): Doc => ({ ents: [], layers: [{ name: '0', color: '#e8e9ea', visible: true, locked: false }, { name: 'Wände', color: '#d08a52', visible: true, locked: false }, { name: 'Elektro', color: '#6fa3ff', visible: true, locked: false }, { name: 'Bemassung', color: '#5cc27a', visible: true, locked: false }, { name: 'Text', color: '#f2c94c', visible: true, locked: false }], cur: '0', textH: 250 });

export const dist = (a: Pt, b: Pt) => Math.hypot(a.x - b.x, a.y - b.y);
const rad = (d: number) => (d * Math.PI) / 180;
export const deg = (r: number) => (r * 180) / Math.PI;
const norm360 = (a: number) => ((a % 360) + 360) % 360;
export const angleOf = (c: Pt, p: Pt) => norm360(deg(Math.atan2(p.y - c.y, p.x - c.x)));
const onArc = (e: { a0: number; a1: number }, ang: number) => { const s = norm360(e.a1 - e.a0) || 360; return norm360(ang - e.a0) <= s + 1e-9; };

function segDist(p: Pt, a: Pt, b: Pt) {
  const dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
  const t = l2 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
  return Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy);
}
export function segments(e: Ent): [Pt, Pt][] {
  if (e.t === 'line') return [[e.a, e.b]];
  if (e.t === 'poly') { const s: [Pt, Pt][] = []; for (let i = 1; i < e.pts.length; i++) s.push([e.pts[i - 1], e.pts[i]]); if (e.closed && e.pts.length > 2) s.push([e.pts[e.pts.length - 1], e.pts[0]]); return s; }
  return [];
}

/** Abstand Punkt → Element (Welt) */
export function hitDist(e: Ent, p: Pt, textW = (s: string, h: number) => s.length * h * 0.6): number {
  switch (e.t) {
    case 'line': case 'poly': return Math.min(...segments(e).map(([a, b]) => segDist(p, a, b)));
    case 'circle': return Math.abs(dist(p, e.c) - e.r);
    case 'arc': { const d = Math.abs(dist(p, e.c) - e.r); return onArc(e, angleOf(e.c, p)) ? d : Math.min(dist(p, arcEnd(e, 0)), dist(p, arcEnd(e, 1))); }
    case 'text': { const w = textW(e.s, e.h); const q = rotate(p, e.p, -e.rot); return q.x >= e.p.x && q.x <= e.p.x + w && q.y >= e.p.y && q.y <= e.p.y + e.h ? 0 : Math.min(dist(q, e.p), dist(q, { x: e.p.x + w, y: e.p.y + e.h / 2 })); }
    case 'dim': return Math.min(...dimGeo(e).lines.map(([a, b]) => segDist(p, a, b)));
  }
}
export const arcEnd = (e: { c: Pt; r: number; a0: number; a1: number }, which: 0 | 1): Pt => { const a = rad(which ? e.a1 : e.a0); return { x: e.c.x + e.r * Math.cos(a), y: e.c.y + e.r * Math.sin(a) }; };
export function rotate(p: Pt, c: Pt, ang: number): Pt { const r = rad(ang), s = Math.sin(r), k = Math.cos(r); return { x: c.x + (p.x - c.x) * k - (p.y - c.y) * s, y: c.y + (p.x - c.x) * s + (p.y - c.y) * k }; }

/** Bemassung: Massline parallel zu a–b im Abstand off, Hilfslinien, Text */
export function dimGeo(e: { a: Pt; b: Pt; off: number }) {
  const dx = e.b.x - e.a.x, dy = e.b.y - e.a.y, L = Math.hypot(dx, dy) || 1, nx = -dy / L, ny = dx / L;
  const a2 = { x: e.a.x + nx * e.off, y: e.a.y + ny * e.off }, b2 = { x: e.b.x + nx * e.off, y: e.b.y + ny * e.off };
  const ext = Math.sign(e.off || 1) * Math.min(Math.abs(e.off) * 0.15 + 0, L * 0.05);
  const tick = L * 0.025 + 20;
  const t = (p: Pt): [Pt, Pt] => [{ x: p.x - (dx / L + nx) * tick * 0.5, y: p.y - (dy / L + ny) * tick * 0.5 }, { x: p.x + (dx / L + nx) * tick * 0.5, y: p.y + (dy / L + ny) * tick * 0.5 }];
  let ang = deg(Math.atan2(dy, dx)); if (ang > 90.01 || ang < -89.99) ang += 180;
  const mid = { x: (a2.x + b2.x) / 2 + nx * Math.sign(e.off || 1) * tick * 0.4, y: (a2.y + b2.y) / 2 + ny * Math.sign(e.off || 1) * tick * 0.4 };
  return {
    lines: [[e.a, { x: a2.x + nx * ext, y: a2.y + ny * ext }], [e.b, { x: b2.x + nx * ext, y: b2.y + ny * ext }], [a2, b2], t(a2), t(b2)] as [Pt, Pt][],
    text: { p: mid, rot: norm360(ang) > 180 ? ang : ang, s: fmtLen(L) }, len: L,
  };
}
export const fmtLen = (l: number) => (Math.abs(l - Math.round(l)) < 0.05 ? String(Math.round(l)) : l.toFixed(1)).replace('.', ',');

// ---------- Fang ----------
export type SnapKind = 'end' | 'mid' | 'center' | 'quad' | 'inter' | 'grid' | 'near' | 'par';
/** guide: Hilfslinie zur Anzeige (Bezugslinie bzw. Ausrichtung), label: kurzer Hinweis am Cursor */
export interface Snap { p: Pt; kind: SnapKind; guide?: [Pt, Pt][]; label?: string }
function lineInter(a: Pt, b: Pt, c: Pt, d: Pt): Pt | null {
  const r = { x: b.x - a.x, y: b.y - a.y }, s = { x: d.x - c.x, y: d.y - c.y }, den = r.x * s.y - r.y * s.x;
  if (Math.abs(den) < 1e-12) return null;
  const t = ((c.x - a.x) * s.y - (c.y - a.y) * s.x) / den, u = ((c.x - a.x) * r.y - (c.y - a.y) * r.x) / den;
  return t >= -1e-9 && t <= 1 + 1e-9 && u >= -1e-9 && u <= 1 + 1e-9 ? { x: a.x + t * r.x, y: a.y + t * r.y } : null;
}
export function snapPoints(e: Ent): Snap[] {
  switch (e.t) {
    case 'line': return [{ p: e.a, kind: 'end' }, { p: e.b, kind: 'end' }, { p: { x: (e.a.x + e.b.x) / 2, y: (e.a.y + e.b.y) / 2 }, kind: 'mid' }];
    case 'poly': return [...e.pts.map((p) => ({ p, kind: 'end' as const })), ...segments(e).map(([a, b]) => ({ p: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }, kind: 'mid' as const }))];
    case 'circle': return [{ p: e.c, kind: 'center' }, ...[0, 90, 180, 270].map((a) => ({ p: { x: e.c.x + e.r * Math.cos(rad(a)), y: e.c.y + e.r * Math.sin(rad(a)) }, kind: 'quad' as const }))];
    case 'arc': return [{ p: e.c, kind: 'center' }, { p: arcEnd(e, 0), kind: 'end' }, { p: arcEnd(e, 1), kind: 'end' }];
    case 'text': return [{ p: e.p, kind: 'end' }];
    case 'dim': return [{ p: e.a, kind: 'end' }, { p: e.b, kind: 'end' }];
  }
}
/** besten Fangpunkt in Reichweite (Welt-Toleranz) finden */
export function findSnap(ents: Ent[], p: Pt, tol: number, opts: { grid: number | 0; snap: boolean }): Snap | null {
  if (opts.snap) {
    let best: Snap | null = null, bd = tol;
    const near = ents.filter((e) => hitDist(e, p) < tol * 4);
    for (const e of near) for (const s of snapPoints(e)) { const d = dist(s.p, p); if (d < bd) { bd = d; best = s; } }
    if (!best) {
      const segs = near.flatMap(segments);
      for (let i = 0; i < segs.length; i++) for (let j = i + 1; j < segs.length; j++) {
        const x = lineInter(segs[i][0], segs[i][1], segs[j][0], segs[j][1]);
        if (x && dist(x, p) < bd) { bd = dist(x, p); best = { p: x, kind: 'inter' }; }
      }
    }
    if (best) return best;
  }
  if (opts.grid) return { p: { x: Math.round(p.x / opts.grid) * opts.grid, y: Math.round(p.y / opts.grid) * opts.grid }, kind: 'grid' };
  return null;
}

/**
 * Parallel-Fang beim Zeichnen von last aus: Liegt die neue Linie fast parallel zu einer vorhandenen,
 * wird sie genau parallel ausgerichtet und rastet bei gleicher Länge oder bündig mit Anfang/Ende der anderen ein.
 */
export function trackSnap(ents: Ent[], last: Pt, p: Pt, tol: number, maxAngleDeg = 3): Snap | null {
  const vx = p.x - last.x, vy = p.y - last.y, len = Math.hypot(vx, vy);
  if (len < tol * 2) return null;
  const sinMax = Math.sin(rad(maxAngleDeg)), reach = len * 3 + tol * 50;
  let best: Snap | null = null, bestD = tol, dir: Snap | null = null, dirAng = Infinity, dirRef = Infinity;
  for (const e of ents) {
    for (const [a, b] of segments(e)) {
      const L = dist(a, b); if (L < 1e-9) continue;
      // nur Linien in der Nähe des Startpunkts
      if (segDist(last, a, b) > reach) continue;
      let ux = (b.x - a.x) / L, uy = (b.y - a.y) / L;
      const cross = (vx * uy - vy * ux) / len, dot = (vx * ux + vy * uy) / len;
      if (Math.abs(cross) > sinMax) continue;
      if (dot < 0) { ux = -ux; uy = -uy; }
      const s0 = dot < 0 ? b : a, s1 = dot < 0 ? a : b; // Bezugslinie in Zeichenrichtung
      const on = (t: number): Pt => ({ x: last.x + ux * t, y: last.y + uy * t });
      const t0 = (s0.x - last.x) * ux + (s0.y - last.y) * uy, t1 = (s1.x - last.x) * ux + (s1.y - last.y) * uy;
      const cands: { t: number; label: string; ref: Pt }[] = [{ t: L, label: 'gleich lang', ref: s1 }];
      if (t1 > tol) cands.push({ t: t1, label: 'bündig', ref: s1 });
      if (t0 > tol) cands.push({ t: t0, label: 'bündig', ref: s0 });
      for (const c of cands) {
        const q = on(c.t), d = dist(q, p);
        if (d < bestD) { bestD = d; best = { p: q, kind: 'par', label: `parallel, ${c.label}`, guide: [[s0, s1], [c.ref, q]] }; }
      }
      // ohne Längenfang: Richtung genau parallel (nächstliegende Bezugslinie)
      const ang = Math.abs(cross), dRef = segDist(last, a, b);
      if (ang < dirAng - 1e-6 || (Math.abs(ang - dirAng) < 1e-6 && dRef < dirRef)) {
        dirAng = ang; dirRef = dRef;
        const t = vx * ux + vy * uy;
        dir = { p: on(t), kind: 'par', label: 'parallel', guide: [[s0, s1]] };
      }
    }
  }
  return best || dir;
}

// ---------- Bearbeiten ----------
export function transform(e: Ent, f: (p: Pt) => Pt, dAng = 0): Ent {
  switch (e.t) {
    case 'line': return { ...e, a: f(e.a), b: f(e.b) };
    case 'poly': return { ...e, pts: e.pts.map(f) };
    case 'circle': return { ...e, c: f(e.c) };
    case 'arc': return { ...e, c: f(e.c), a0: norm360(e.a0 + dAng), a1: norm360(e.a1 + dAng) };
    case 'text': return { ...e, p: f(e.p), rot: norm360(e.rot + dAng) };
    case 'dim': return { ...e, a: f(e.a), b: f(e.b) };
  }
}
export function bounds(ents: Ent[]): { min: Pt; max: Pt } | null {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  const add = (p: Pt) => { x0 = Math.min(x0, p.x); y0 = Math.min(y0, p.y); x1 = Math.max(x1, p.x); y1 = Math.max(y1, p.y); };
  for (const e of ents) {
    if (e.t === 'circle' || e.t === 'arc') { add({ x: e.c.x - e.r, y: e.c.y - e.r }); add({ x: e.c.x + e.r, y: e.c.y + e.r }); }
    else if (e.t === 'text') { add(e.p); add({ x: e.p.x + e.s.length * e.h * 0.6, y: e.p.y + e.h }); }
    else if (e.t === 'dim') dimGeo(e).lines.flat().forEach(add);
    else snapPoints(e).forEach((s) => add(s.p));
  }
  return x0 === Infinity ? null : { min: { x: x0, y: y0 }, max: { x: x1, y: y1 } };
}

// ---------- DXF ----------
const hexToRgb = (h: string) => parseInt(h.replace('#', ''), 16);
export function toDrawing(doc: Doc, only?: (e: Ent) => boolean): Drawing {
  const d: Drawing = { polys: [], circles: [], arcs: [], texts: [] };
  const col = (l: string) => { const c = doc.layers.find((x) => x.name === l)?.color || '#000000'; const v = hexToRgb(c); return v > 0xe0e0e0 ? null : v; };
  for (const e of doc.ents) {
    if (only && !only(e)) continue;
    const L = e.layer, rgb = col(L);
    if (e.t === 'line') d.polys.push({ pts: [[e.a.x, e.a.y], [e.b.x, e.b.y]], closed: false, layer: L, rgb });
    if (e.t === 'poly') d.polys.push({ pts: e.pts.map((p) => [p.x, p.y] as [number, number]), closed: e.closed, layer: L, rgb });
    if (e.t === 'circle') d.circles.push({ c: [e.c.x, e.c.y], r: e.r, layer: L, rgb });
    if (e.t === 'arc') d.arcs.push({ c: [e.c.x, e.c.y], r: e.r, a0: e.a0, a1: e.a1, layer: L, rgb });
    if (e.t === 'text') d.texts.push({ p: [e.p.x, e.p.y], h: e.h, rot: e.rot, s: e.s, layer: L, rgb });
    if (e.t === 'dim') {
      const g = dimGeo(e);
      g.lines.forEach(([a, b]) => d.polys.push({ pts: [[a.x, a.y], [b.x, b.y]], closed: false, layer: L, rgb }));
      const h = doc.textH * 0.8;
      d.texts.push({ p: [g.text.p.x - (g.text.s.length * h * 0.3) * Math.cos(rad(g.text.rot)), g.text.p.y - (g.text.s.length * h * 0.3) * Math.sin(rad(g.text.rot))], h, rot: g.text.rot, s: g.text.s, layer: L, rgb });
    }
  }
  return d;
}

export function fromDrawing(dr: Drawing, base: Doc): Doc {
  const layers = new Map(base.layers.map((l) => [l.name, l]));
  const pal = ['#e8e9ea', '#d08a52', '#6fa3ff', '#5cc27a', '#f2c94c', '#ff6b78', '#b48cff', '#4dd0e1'];
  const addLayer = (name: string, rgb: number | null) => { if (!layers.has(name)) layers.set(name, { name, color: rgb != null && rgb > 0x202020 ? '#' + rgb.toString(16).padStart(6, '0') : pal[layers.size % pal.length], visible: true, locked: false }); };
  const ents: Ent[] = [];
  for (const p of dr.polys) { addLayer(p.layer, p.rgb); const pts = p.pts.map(([x, y]) => ({ x, y })); ents.push(pts.length === 2 && !p.closed ? { id: uid(), layer: p.layer, t: 'line', a: pts[0], b: pts[1] } : { id: uid(), layer: p.layer, t: 'poly', pts, closed: p.closed }); }
  for (const c of dr.circles) { addLayer(c.layer, c.rgb); ents.push({ id: uid(), layer: c.layer, t: 'circle', c: { x: c.c[0], y: c.c[1] }, r: c.r }); }
  for (const a of dr.arcs) { addLayer(a.layer, a.rgb); ents.push({ id: uid(), layer: a.layer, t: 'arc', c: { x: a.c[0], y: a.c[1] }, r: a.r, a0: norm360(a.a0), a1: norm360(a.a1) }); }
  for (const t of dr.texts) { addLayer(t.layer, t.rgb); ents.push({ id: uid(), layer: t.layer, t: 'text', p: { x: t.p[0], y: t.p[1] }, h: t.h, s: t.s, rot: t.rot }); }
  return { ...base, ents: [...base.ents, ...ents], layers: [...layers.values()] };
}

/** Eingabe auswerten: "4500" (Länge in Mausrichtung), "4500<90" (Länge und Winkel), "@1000;500" (relativ), "100;200" (absolut). Dezimalkomma erlaubt. */
export function parseInput(s: string, last: Pt | null, mouse: Pt): Pt | null {
  const t = s.trim().replace(/\s+/g, '');
  const num = (x: string) => Number(x.replace(',', '.'));
  let m = t.match(/^@(-?[\d.,]+);(-?[\d.,]+)$/);
  if (m && last) return { x: last.x + num(m[1]), y: last.y + num(m[2]) };
  m = t.match(/^(-?[\d.,]+);(-?[\d.,]+)$/);
  if (m) return { x: num(m[1]), y: num(m[2]) };
  m = t.match(/^(-?[\d.,]+)(?:<(-?[\d.,]+))?$/);
  if (m && last) {
    const L = num(m[1]);
    const a = m[2] != null ? rad(num(m[2])) : Math.atan2(mouse.y - last.y, mouse.x - last.x);
    return { x: last.x + L * Math.cos(a), y: last.y + L * Math.sin(a) };
  }
  return null;
}
