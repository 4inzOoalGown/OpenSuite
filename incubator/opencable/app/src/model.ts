import type { Analysis, Cable, CableRoute, Done, Equipment, FillState, Node, Project, SegmentLoad, Status } from './api';

export type Locale = 'de-CH' | 'en-GB';
export type View = 'plan' | 'cables' | 'types' | 'equipment' | 'network' | 'pulling' | 'materials' | 'rules' | 'issues' | 'drums' | 'progress' | 'labels';
export const VIEWS: View[] = ['plan', 'cables', 'types', 'equipment', 'network', 'pulling', 'materials', 'rules', 'issues', 'drums', 'progress', 'labels'];
export const VIEW_GROUPS: { title: 'nav.planning' | 'nav.site' | 'nav.output'; views: View[] }[] = [
  { title: 'nav.planning', views: VIEWS.slice(0, 5) }, { title: 'nav.site', views: VIEWS.slice(9) }, { title: 'nav.output', views: VIEWS.slice(5, 9) },
];
export type Sel = { kind: 'cable' | 'segment' | 'node' | 'equipment' | 'type'; id: string } | null;

const nf = new Map<string, Intl.NumberFormat>();
function numberFormat(min: number, max: number) {
  const k = `${min}|${max}`;
  let f = nf.get(k);
  if (!f) {
    f = new Intl.NumberFormat('en-US', { minimumFractionDigits: min, maximumFractionDigits: max });
    nf.set(k, f);
  }
  return f;
}

export function fmtNumber(n: number, locale: Locale, min = 0, max = min) {
  const s = numberFormat(min, max).format(n);
  return locale === 'de-CH' ? s.replace(/,/g, '’') : s;
}

export function parseNumber(s: string): number | null {
  const t = s.trim().replace(/[’'\s]/g, '').replace(/,(?=\d{3}(\D|$))/g, '').replace(',', '.');
  if (!t || !/^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$/i.test(t)) return null;
  const v = Number(t);
  return Number.isFinite(v) ? v : null;
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function parseDay(s: string): string | null {
  const t = s.trim();
  if (!t) return '';
  const iso = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(t);
  const day = /^(\d{1,2})[./](\d{1,2})[./](\d{4})$/.exec(t);
  const [y, m, d] = iso ? iso.slice(1).map(Number) : day ? day.slice(1).map(Number).reverse() : [0, 0, 0];
  const x = new Date(Date.UTC(y, m - 1, d));
  if (y < 1900 || y > 2200 || x.getUTCMonth() !== m - 1 || x.getUTCDate() !== d) return null;
  return x.toISOString().slice(0, 10);
}

export function fmtDay(iso: string, locale: Locale) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  return m ? [m[3], m[2], m[1]].join(locale === 'de-CH' ? '.' : '/') : iso;
}

export function stepsOf(c: Cable): (Done | null)[] {
  if (c.status === 'planned') return [null, null, null, null];
  const i = c.install ?? {};
  const ends = c.status === 'connected' ? {} : null;
  return [i.pulled ?? {}, i.end_a ?? ends, i.end_b ?? ends, i.tested ?? null];
}

export function losesRecords(c: Cable, to: Status) {
  const i = c.install;
  if (!i || to === c.status || to === 'connected') return false;
  return to === 'planned' || !!i.end_a || !!i.end_b;
}

export function naturalCmp(a: string, b: string) {
  return a.localeCompare(b, 'en', { numeric: true, sensitivity: 'base' });
}

export interface Index {
  nodes: Map<string, Node>;
  equipment: Map<string, Equipment>;
  loads: Map<string, SegmentLoad>;
  routes: Map<string, CableRoute>;
  cableBySegment: Map<string, string[]>;
  tags: Map<string, string>;
}

export function index(p: Project, a: Analysis): Index {
  const routes = new Map<string, CableRoute>();
  const cableBySegment = new Map<string, string[]>();
  a.routes.forEach((r) => {
    routes.set(r.cable, r);
    for (const s of r.steps) {
      const l = cableBySegment.get(s.segment);
      if (l) l.push(r.cable); else cableBySegment.set(s.segment, [r.cable]);
    }
  });
  return {
    nodes: new Map(p.nodes.map((n) => [n.id, n])),
    equipment: new Map(p.equipment.map((e) => [e.id, e])),
    loads: new Map(a.segments.map((s) => [s.segment, s])),
    routes,
    cableBySegment,
    tags: new Map(p.cables.map((c) => [c.id, c.tag])),
  };
}

export type CableSortKey = 'tag' | 'type' | 'from' | 'to' | 'system' | 'status' | 'length' | 'state' | 'drum';
export type Sort<K extends string = string> = { key: K; dir: 1 | -1 };

export function nextSort<K extends string>(s: Sort<K>, key: K): Sort<K> {
  return s.key === key ? { key, dir: s.dir === 1 ? -1 : 1 } : { key, dir: 1 };
}

export interface CableFilter { q: string; status: string; state: string }

export function cableRows(p: Project, ix: Index, f: CableFilter, sort: Sort<CableSortKey>) {
  const types = new Map(p.cable_types.map((t) => [t.id, t]));
  const q = f.q.trim().toLowerCase();
  const rows = p.cables
    .map((c) => {
      const r = ix.routes.get(c.id);
      return {
        c,
        type: types.get(c.type_id)?.name ?? c.type_id,
        from: ix.equipment.get(c.from)?.tag ?? c.from,
        to: ix.equipment.get(c.to)?.tag ?? c.to,
        length: r && (r.state === 'routed' || r.state === 'locked') ? r.length_m : null,
        state: r?.state ?? 'unconnected',
        over: r?.over_capacity ?? false,
      };
    })
    .filter((r) => {
      if (f.status && r.c.status !== f.status) return false;
      if (f.state === 'problems' && r.state !== 'no_route' && r.state !== 'invalid' && r.state !== 'unconnected' && !r.over) return false;
      if (f.state && f.state !== 'problems' && r.state !== f.state) return false;
      if (!q) return true;
      return [r.c.tag, r.type, r.from, r.to, r.c.system, r.c.drum, r.c.notes].some((x) => x.toLowerCase().includes(q));
    });
  const val = (r: (typeof rows)[number]): string | number => {
    switch (sort.key) {
      case 'tag': return r.c.tag;
      case 'type': return r.type;
      case 'from': return r.from;
      case 'to': return r.to;
      case 'system': return r.c.system;
      case 'status': return r.c.status;
      case 'length': return r.length ?? -1;
      case 'state': return r.state;
      case 'drum': return r.c.drum;
    }
  };
  return rows.sort((a, b) => {
    const x = val(a);
    const y = val(b);
    const o = typeof x === 'number' && typeof y === 'number' ? x - y : naturalCmp(String(x), String(y));
    return (o || naturalCmp(a.c.tag, b.c.tag)) * sort.dir;
  });
}

export function windowRows(scrollTop: number, height: number, rowH: number, total: number, overscan = 8) {
  const start = Math.max(0, Math.floor(scrollTop / rowH) - overscan);
  const end = Math.min(total, Math.ceil((scrollTop + height) / rowH) + overscan);
  return { start, end, top: start * rowH, bottom: Math.max(0, (total - end) * rowH) };
}

export interface ViewBox { scale: number; ox: number; oy: number }

export function fitView(pts: { x: number; y: number }[], w: number, h: number, pad = 40): ViewBox {
  if (!pts.length || w <= 0 || h <= 0) return { scale: 10, ox: w / 2, oy: h / 2 };
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const p of pts) { x0 = Math.min(x0, p.x); y0 = Math.min(y0, p.y); x1 = Math.max(x1, p.x); y1 = Math.max(y1, p.y); }
  const dx = Math.max(x1 - x0, 1);
  const dy = Math.max(y1 - y0, 1);
  const scale = Math.max(0.01, Math.min((w - 2 * pad) / dx, (h - 2 * pad) / dy));
  return { scale, ox: w / 2 - ((x0 + x1) / 2) * scale, oy: h / 2 + ((y0 + y1) / 2) * scale };
}

export const toScreen = (v: ViewBox, x: number, y: number) => ({ x: x * v.scale + v.ox, y: -y * v.scale + v.oy });
export const toWorld = (v: ViewBox, sx: number, sy: number) => ({ x: (sx - v.ox) / v.scale, y: -(sy - v.oy) / v.scale });

export function zoomAt(v: ViewBox, sx: number, sy: number, factor: number): ViewBox {
  const scale = Math.max(0.05, Math.min(2000, v.scale * factor));
  const f = scale / v.scale;
  return { scale, ox: sx - (sx - v.ox) * f, oy: sy - (sy - v.oy) * f };
}

export function gridStep(scale: number) {
  for (const s of [0.1, 0.25, 0.5, 1, 2, 5, 10, 20, 50, 100, 200, 500, 1000]) if (s * scale >= 24) return s;
  return 1000;
}

export const snap = (v: number, step = 0.5) => Math.round(v / step) * step;

export function fillClass(s: FillState | undefined) {
  return `oc-fill-${s ?? 'empty'}`;
}

export function routePoints(c: Cable, r: CableRoute | undefined, ix: Index): { x: number; y: number }[] {
  const pts: { x: number; y: number }[] = [];
  const a = ix.equipment.get(c.from);
  const b = ix.equipment.get(c.to);
  if (a) pts.push(a);
  for (const n of r?.nodes ?? []) { const nd = ix.nodes.get(n); if (nd) pts.push(nd); }
  if (b) pts.push(b);
  return pts;
}

export function isEditable(el: Element | null) {
  if (!el) return false;
  const tag = el.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || (el as HTMLElement).isContentEditable;
}
