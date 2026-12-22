import type { BoxInfo, Change, V3 } from './api';

export type Locale = 'en-GB' | 'de-CH';

const nf = new Map<string, Intl.NumberFormat>();
export function fmtNumber(n: number, locale: Locale, min = 0, max = min) {
  const k = `${min}|${max}`;
  let f = nf.get(k);
  if (!f) {
    f = new Intl.NumberFormat('en-US', { minimumFractionDigits: min, maximumFractionDigits: max });
    nf.set(k, f);
  }
  const s = f.format(Object.is(n, -0) ? 0 : n);
  return locale === 'de-CH' ? s.replace(/,/g, '’') : s;
}

export const fmtCount = (n: number, locale: Locale) => fmtNumber(n, locale);
export const fmtMs = (ms: number, locale: Locale) => `${fmtNumber(ms, locale, ms < 10 ? 1 : 0)} ms`;

export function decimalsFor(v: number) {
  const a = Math.abs(v);
  if (a === 0) return 0;
  if (a >= 100) return 2;
  if (a >= 1) return 3;
  return Math.min(6, Math.max(3, 2 - Math.floor(Math.log10(a)) + 1));
}

export function fmtValue(v: number, locale: Locale, dec?: number) {
  if (!Number.isFinite(v)) return '–';
  const d = dec ?? decimalsFor(v);
  return fmtNumber(v, locale, Math.min(d, 2), d);
}

const UNIT_ABBR: Record<string, string> = { micron: 'µm', millimeter: 'mm', centimeter: 'cm', meter: 'm', inch: 'in', foot: 'ft' };
export const unitAbbr = (u: string) => UNIT_ABBR[u] ?? u;
export const UNIT_MM: Record<string, number> = { micron: 0.001, millimeter: 1, centimeter: 10, meter: 1000, inch: 25.4, foot: 304.8 };

export const fmtLen = (v: number, unit: string, locale: Locale) => `${fmtValue(v, locale)} ${unitAbbr(unit)}`;
export const fmtArea = (v: number, unit: string, locale: Locale) => `${fmtValue(v, locale)} ${unitAbbr(unit)}²`;
export const fmtVol = (v: number, unit: string, locale: Locale) => `${fmtValue(v, locale)} ${unitAbbr(unit)}³`;
export const fmtDeg = (v: number, locale: Locale) => `${fmtNumber(v, locale, 1, 2)}°`;
export const fmtV3 = (p: V3, locale: Locale) => p.map((x) => fmtValue(x, locale)).join(' / ');

export function fmtDate(ms: number, locale: Locale) {
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return String(ms);
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(d);
}

export function fmtBytes(b: number, locale: Locale) {
  const u = ['B', 'KiB', 'MiB', 'GiB'];
  let v = b;
  let i = 0;
  while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
  return i === 0 ? `${fmtNumber(b, locale)} B` : `${fmtNumber(v, locale, 1)} ${u[i]}`;
}

export function parseNum(s: string): number | null {
  const t = s.trim().replace(/[’'\s]/g, '').replace(/,(?=\d+$)/, '.').replace(/,/g, '');
  if (!/^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$/i.test(t)) return null;
  const v = Number(t);
  return Number.isFinite(v) ? v : null;
}

export interface MeshBuffer { vertices: number; faces: number; rev: number; origin: V3; positions: Float32Array; indices: Uint32Array }

export function parseMeshBuffer(buf: ArrayBuffer): MeshBuffer {
  if (buf.byteLength < 48) throw new Error('mesh buffer too short');
  const dv = new DataView(buf);
  const magic = String.fromCharCode(dv.getUint8(0), dv.getUint8(1), dv.getUint8(2), dv.getUint8(3));
  if (magic !== 'OM3D') throw new Error('not a mesh buffer');
  const version = dv.getUint32(4, true);
  if (version !== 1) throw new Error(`unsupported mesh buffer version ${version}`);
  const nv = dv.getUint32(8, true);
  const nf = dv.getUint32(12, true);
  const rev = dv.getUint32(16, true);
  const origin: V3 = [dv.getFloat64(24, true), dv.getFloat64(32, true), dv.getFloat64(40, true)];
  const need = 48 + nv * 12 + nf * 12;
  if (buf.byteLength < need) throw new Error('mesh buffer truncated');
  const positions = new Float32Array(buf, 48, nv * 3);
  const indices = new Uint32Array(buf, 48 + nv * 12, nf * 3);
  return { vertices: nv, faces: nf, rev, origin, positions, indices };
}

export interface Overlay { edges: boolean; count: number; rev: number; data: Uint32Array }

export function parseOverlay(buf: ArrayBuffer): Overlay {
  if (buf.byteLength < 16) throw new Error('overlay too short');
  const dv = new DataView(buf);
  const magic = String.fromCharCode(dv.getUint8(0), dv.getUint8(1), dv.getUint8(2), dv.getUint8(3));
  if (magic !== 'OMOV') throw new Error('not an overlay');
  const edges = dv.getUint32(4, true) === 1;
  const count = dv.getUint32(8, true);
  const rev = dv.getUint32(12, true);
  if (buf.byteLength < 16 + count * 4) throw new Error('overlay truncated');
  return { edges, count, rev, data: new Uint32Array(buf, 16, count) };
}

export type ChangeLine = { key: string; n: number };

export function changeLines(c: Change): ChangeLine[] {
  const out: ChangeLine[] = [];
  const push = (key: string, n: number) => { if (n) out.push({ key, n }); };
  push('chg.merged', c.merged_vertices);
  push('chg.split', c.split_vertices);
  push('chg.removedFaces', c.removed_faces);
  push('chg.addedFaces', c.added_faces);
  push('chg.flipped', c.flipped_faces);
  push('chg.holesFilled', c.holes_filled);
  push('chg.holesUnfilled', c.unfilled.length);
  push('chg.shellsRemoved', c.shells_removed);
  push('chg.removedVertices', c.removed_vertices);
  push('chg.moved', c.moved_vertices);
  push('chg.conflicts', c.conflicts);
  return out;
}

export function isNoop(c: Change) {
  return changeLines(c).length === 0 && c.faces_before === c.faces_after && c.vertices_before === c.vertices_after;
}

export function dist(a: V3, b: V3) {
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}

export function angleDeg(a: V3, b: V3, c: V3) {
  const u = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const v = [c[0] - b[0], c[1] - b[1], c[2] - b[2]];
  const lu = Math.hypot(...u);
  const lv = Math.hypot(...v);
  if (!lu || !lv) return null;
  const d = (u[0] * v[0] + u[1] * v[1] + u[2] * v[2]) / (lu * lv);
  return (Math.acos(Math.max(-1, Math.min(1, d))) * 180) / Math.PI;
}

export function suggestedEdge(bboxDiag: number, faces: number, area: number) {
  if (!faces || !area) return Math.max(bboxDiag / 50, 1e-6);
  const mean = Math.sqrt((area / faces) * 2.31);
  const v = Number(mean.toPrecision(2));
  return v > 0 ? v : bboxDiag / 50;
}

export function exportName(name: string, format: string) {
  const base = name.replace(/[\\/:*?"<>|]+/g, '_').trim() || 'mesh';
  return `${base}.${format}`;
}

export type SectionAxis = 'x' | 'y' | 'z' | 'free';
export interface SectionState { on: boolean; axis: SectionAxis; pos: number; normal: V3 }

const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

export function sectionNormal(s: SectionState): V3 | null {
  if (s.axis !== 'free') return [s.axis === 'x' ? 1 : 0, s.axis === 'y' ? 1 : 0, s.axis === 'z' ? 1 : 0];
  const l = Math.hypot(...s.normal);
  return l > 0 ? (s.normal.map((x) => x / l) as V3) : null;
}

export function sectionRange(s: SectionState, b: BoxInfo): [number, number] {
  const n = sectionNormal(s);
  if (!n) return [0, 0];
  const lo = n.map((x, i) => Math.min(x * b.min[i], x * b.max[i]));
  const hi = n.map((x, i) => Math.max(x * b.min[i], x * b.max[i]));
  return [lo[0] + lo[1] + lo[2], hi[0] + hi[1] + hi[2]];
}

export function sectionPlane(s: SectionState, b: BoxInfo): { origin: V3; normal: V3 } | null {
  const n = sectionNormal(s);
  if (!n) return null;
  const c = b.min.map((m, i) => (m + b.max[i]) / 2) as V3;
  const d = s.pos - dot(n, c);
  return { origin: s.axis === 'free' ? (c.map((x, i) => x + n[i] * d) as V3) : (c.map((x, i) => (n[i] ? s.pos : x)) as V3), normal: n };
}

export function centredSection(s: SectionState, b: BoxInfo): SectionState {
  const [lo, hi] = sectionRange(s, b);
  return { ...s, pos: (lo + hi) / 2 };
}
