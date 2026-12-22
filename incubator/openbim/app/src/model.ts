import type { Changed, ChangeKind, ClashRow, Diff, ElementRow, ModelSummary, Room, Transform, V3 } from './api';

export type Locale = 'de-CH' | 'en-GB';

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
export const fmtLen = (m: number, locale: Locale, dec = 3) => `${fmtNumber(m, locale, dec)} m`;
export const fmtMm = (m: number, locale: Locale) => `${fmtNumber(m * 1000, locale, 0)} mm`;
export const fmtMs = (ms: number, locale: Locale) => `${fmtNumber(ms, locale, ms < 10 ? 1 : 0)} ms`;

export function fmtDate(ms: number | string, locale: Locale) {
  const d = typeof ms === 'string' ? new Date(ms) : new Date(ms);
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
  const t = s.trim().replace(/[’'\s]/g, '').replace(/,(?=\d{1,2}$)/, '.').replace(/,/g, '');
  if (!/^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$/i.test(t)) return null;
  const v = Number(t);
  return Number.isFinite(v) ? v : null;
}

export function b64bytes(s: string): Uint8Array {
  const bin = atob(s);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}
export const b64f32 = (s: string) => { const b = b64bytes(s); return new Float32Array(b.buffer, b.byteOffset, b.byteLength / 4); };
export const b64u32 = (s: string) => { const b = b64bytes(s); return new Uint32Array(b.buffer, b.byteOffset, b.byteLength / 4); };

let catLang: 'en' | 'de' = 'en';
export function setCategoryLang(l: 'en' | 'de') { catLang = l; }
const CAT_DE: Record<string, string> = {
  WALL: 'Wand', SLAB: 'Decke', DOOR: 'Tür', WINDOW: 'Fenster', COLUMN: 'Stütze', BEAM: 'Träger', MEMBER: 'Stab', FOOTING: 'Fundament', PLATE: 'Platte', ROOF: 'Dach', STAIR: 'Treppe',
  RAILING: 'Geländer', COVERING: 'Bekleidung', FURNITURE: 'Möbel', CURTAINWALL: 'Vorhangfassade', DUCTSEGMENT: 'Luftkanal', DUCTFITTING: 'Luftkanal-Formstück', PIPESEGMENT: 'Rohr',
  PIPEFITTING: 'Rohr-Formstück', AIRTERMINAL: 'Luftdurchlass', CABLECARRIERSEGMENT: 'Kabeltrasse', CABLECARRIERFITTING: 'Kabeltrassen-Formstück', CABLESEGMENT: 'Kabel',
  LIGHTFIXTURE: 'Leuchte', VALVE: 'Armatur', FLOWTERMINAL: 'Endgerät', FLOWSEGMENT: 'Leitungssegment', BUILDINGELEMENTPROXY: 'Platzhalter',
};
export function catLabel(c: string) {
  const s = c.replace(/^IFC/, '');
  const map: Record<string, string> = {
    WALL: 'Wall', SLAB: 'Slab', DOOR: 'Door', WINDOW: 'Window', COLUMN: 'Column', BEAM: 'Beam', MEMBER: 'Member', FOOTING: 'Footing', PLATE: 'Plate', ROOF: 'Roof', STAIR: 'Stair',
    RAILING: 'Railing', COVERING: 'Covering', FURNITURE: 'Furniture', CURTAINWALL: 'Curtain wall', DUCTSEGMENT: 'Duct segment', DUCTFITTING: 'Duct fitting', PIPESEGMENT: 'Pipe segment',
    PIPEFITTING: 'Pipe fitting', AIRTERMINAL: 'Air terminal', CABLECARRIERSEGMENT: 'Cable carrier segment', CABLECARRIERFITTING: 'Cable carrier fitting', CABLESEGMENT: 'Cable segment',
    LIGHTFIXTURE: 'Light fixture', VALVE: 'Valve', FLOWTERMINAL: 'Flow terminal', FLOWSEGMENT: 'Flow segment', BUILDINGELEMENTPROXY: 'Proxy',
  };
  return (catLang === 'de' ? CAT_DE[s] : undefined) ?? map[s] ?? s.charAt(0) + s.slice(1).toLowerCase();
}

const PALETTE: Record<string, V3> = {
  IFCWALL: [0.83, 0.81, 0.77], IFCSLAB: [0.66, 0.67, 0.69], IFCDOOR: [0.62, 0.45, 0.30], IFCWINDOW: [0.55, 0.75, 0.88], IFCCOLUMN: [0.60, 0.64, 0.74], IFCBEAM: [0.52, 0.58, 0.72],
  IFCMEMBER: [0.55, 0.62, 0.72], IFCFOOTING: [0.58, 0.58, 0.58], IFCSTAIR: [0.74, 0.70, 0.62], IFCRAILING: [0.45, 0.45, 0.45], IFCCOVERING: [0.90, 0.88, 0.82], IFCFURNITURE: [0.70, 0.55, 0.40],
  IFCDUCTSEGMENT: [0.33, 0.66, 0.62], IFCDUCTFITTING: [0.30, 0.60, 0.57], IFCAIRTERMINAL: [0.40, 0.75, 0.70], IFCPIPESEGMENT: [0.85, 0.45, 0.25], IFCPIPEFITTING: [0.80, 0.42, 0.24],
  IFCVALVE: [0.75, 0.30, 0.20], IFCCABLECARRIERSEGMENT: [0.85, 0.70, 0.20], IFCCABLECARRIERFITTING: [0.82, 0.66, 0.18], IFCLIGHTFIXTURE: [0.95, 0.85, 0.35],
};
const DISC: Record<string, V3> = { architectural: [0.80, 0.78, 0.74], structural: [0.55, 0.60, 0.72], mep_hvac: [0.35, 0.65, 0.62], electrical: [0.88, 0.72, 0.25], plumbing: [0.80, 0.45, 0.28], other: [0.7, 0.7, 0.7] };
export function catColor(c: string, discipline: string): V3 {
  return PALETTE[c] ?? DISC[discipline] ?? [0.72, 0.72, 0.72];
}

export function transformMatrix(t: Pick<Transform, 'tx' | 'ty' | 'tz' | 'rz_deg' | 'pivot'>): number[] {
  const a = (t.rz_deg * Math.PI) / 180;
  const c = Math.cos(a), s = Math.sin(a);
  const [px, py, pz] = t.pivot;
  const ox = px + t.tx - (c * px - s * py);
  const oy = py + t.ty - (s * px + c * py);
  const oz = pz + t.tz - pz;
  return [c, s, 0, 0, -s, c, 0, 0, 0, 0, 1, 0, ox, oy, oz, 1];
}

export function applyM(m: number[], p: V3): V3 {
  return [m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12], m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13], m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]];
}

export interface TreeGroup { key: string; category: string; elements: number[] }
export interface TreeNode { key: string; index: number; ty: string; name: string; elevation: number | null; children: TreeNode[]; groups: TreeGroup[]; count: number }

export function buildTree(s: Pick<ModelSummary, 'spatial' | 'elements'>, modelId: string): { roots: TreeNode[]; unplaced: TreeGroup[] } {
  const make = (i: number): TreeNode => {
    const n = s.spatial[i];
    const kids = n.children.filter((c) => s.spatial[c].ty !== 'IFCSPACE').map(make);
    kids.sort((a, b) => (a.elevation ?? 0) - (b.elevation ?? 0));
    const groups = groupElements(n.elements, s.elements, `${modelId}:${i}`);
    const count = groups.reduce((a, g) => a + g.elements.length, 0) + kids.reduce((a, k) => a + k.count, 0);
    return { key: `${modelId}:${i}`, index: i, ty: n.ty, name: n.name, elevation: n.elevation, children: kids, groups, count };
  };
  const roots = s.spatial.map((n, i) => (n.parent === null && n.ty !== 'IFCSPACE' ? i : -1)).filter((i) => i >= 0).map(make);
  const unplacedIdx = s.elements.map((e, i) => (e[4] < 0 ? i : -1)).filter((i) => i >= 0);
  return { roots, unplaced: groupElements(unplacedIdx, s.elements, `${modelId}:none`) };
}

function groupElements(ids: number[], rows: ElementRow[], prefix: string): TreeGroup[] {
  const m = new Map<string, number[]>();
  for (const i of ids) {
    const c = rows[i][1];
    let l = m.get(c);
    if (!l) { l = []; m.set(c, l); }
    l.push(i);
  }
  return [...m.entries()].sort((a, b) => a[0].localeCompare(b[0])).map(([category, elements]) => ({ key: `${prefix}:${category}`, category, elements }));
}

export function collectElements(n: TreeNode): number[] {
  return [...n.groups.flatMap((g) => g.elements), ...n.children.flatMap(collectElements)];
}

export interface ClashGroup { key: string; rows: ClashRow[]; open: number }
export function groupClashes(rows: ClashRow[], by: 'group' | 'storey' | 'status', filter: { status: string; q: string }): ClashGroup[] {
  const q = filter.q.trim().toLowerCase();
  const m = new Map<string, ClashRow[]>();
  for (const r of rows) {
    if (filter.status && r.status !== filter.status) continue;
    if (q && ![r.a.name, r.b.name, r.a.guid, r.b.guid, r.group, r.storey, r.id].some((x) => x.toLowerCase().includes(q))) continue;
    const k = by === 'group' ? r.group : by === 'storey' ? r.storey : r.status;
    let l = m.get(k);
    if (!l) { l = []; m.set(k, l); }
    l.push(r);
  }
  return [...m.entries()].sort((a, b) => a[0].localeCompare(b[0])).map(([key, rows]) => ({ key, rows, open: rows.filter((r) => r.status !== 'resolved' && r.status !== 'approved').length }));
}

export function isEditable(el: Element | null) {
  return !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || (el as HTMLElement).isContentEditable);
}

export function farFromOrigin(b: { min: V3; max: V3 } | null) {
  if (!b) return false;
  return [...b.min, ...b.max].some((v) => Math.abs(v) > 10000);
}

export function dist(a: V3, b: V3) {
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}

export interface ChangeRow {
  key: string; k: 'added' | 'removed' | 'changed'; kinds: ChangeKind[]; guid: string; name: string; category: string; storey: string;
  old: { model: string; index: number } | null; neu: { model: string; index: number } | null; changed: Changed | null;
}
export function changeRows(d: Diff, old: string, neu: string): ChangeRow[] {
  return [
    ...d.added.map((x) => ({ key: `added${x.guid}${x.index}`, k: 'added' as const, kinds: ['added' as const], guid: x.guid, name: x.name, category: x.category, storey: x.storey, old: null, neu: { model: neu, index: x.index }, changed: null })),
    ...d.removed.map((x) => ({ key: `removed${x.guid}${x.index}`, k: 'removed' as const, kinds: ['removed' as const], guid: x.guid, name: x.name, category: x.category, storey: x.storey, old: { model: old, index: x.index }, neu: null, changed: null })),
    ...d.changed.map((x) => ({ key: `changed${x.guid}${x.old_index}`, k: 'changed' as const, kinds: x.kinds, guid: x.guid, name: x.name, category: x.category, storey: x.storey, old: { model: old, index: x.old_index }, neu: { model: neu, index: x.new_index }, changed: x })),
  ];
}
export function filterChanges(rows: ChangeRow[], filter: string, q: string): ChangeRow[] {
  const s = q.trim().toLowerCase();
  return rows.filter((r) => (!filter || r.k === filter || r.kinds.includes(filter as ChangeKind))
    && (!s || [r.name, r.guid, r.storey, catLabel(r.category), ...(r.changed?.changes.flatMap((c) => [c.field, c.old, c.new]) ?? [])].some((x) => x.toLowerCase().includes(s))));
}

export function rowWindow(n: number, top: number, height: number, row: number, extra = 10) {
  const from = Math.max(0, Math.min(n, Math.floor(top / row) - extra));
  const to = Math.min(n, Math.ceil((top + height) / row) + extra);
  return { from, to: Math.max(from, to), before: from * row, after: (n - Math.max(from, to)) * row };
}

export function sharedGuids(models: Pick<ModelSummary, 'elements'>[]) {
  if (models.length < 2) return 0;
  const seen = new Map<string, number>();
  let n = 0;
  models.forEach((m, i) => { for (const e of m.elements) { const j = seen.get(e[0]); if (j === undefined) seen.set(e[0], i); else if (j !== i) n++; } });
  return n;
}

export function filterRooms(rooms: Room[], storey: string | null, q: string): Room[] {
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  return rooms.filter((r) => (storey === null || r.storey === storey) && words.every((w) => `${r.number}\n${r.name}\n${r.usage}\n${r.guid}`.toLowerCase().includes(w)));
}

export function roomSums(rooms: Room[], k: 'area' | 'volume') {
  const s = { file: 0, fileN: 0, calc: 0, calcN: 0, none: 0 };
  for (const r of rooms) {
    const a = r[k];
    if (a.value === null) s.none++;
    else if (a.calculated) { s.calc += a.value; s.calcN++; }
    else { s.file += a.value; s.fileN++; }
  }
  return s;
}
