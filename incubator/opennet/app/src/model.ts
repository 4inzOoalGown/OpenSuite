import type { TopoEdge, TopoNode } from './api';

export type Locale = 'de-CH' | 'en-GB';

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

export function fmtNumber(n: number, locale: Locale, min = 0, max = 0) {
  const s = numberFormat(min, max).format(n);
  return locale === 'de-CH' ? s.replace(/,/g, '’') : s;
}

export function fmtMs(ms: number | null | undefined, locale: Locale) {
  if (ms == null) return '–';
  const d = ms < 10 ? 2 : ms < 100 ? 1 : 0;
  return `${fmtNumber(ms, locale, d, d)} ms`;
}

export function fmtPct(p: number | null | undefined, locale: Locale) {
  if (p == null) return '–';
  return `${fmtNumber(p, locale, 1, 1)} %`;
}

const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
export function fmtBytes(b: number | null | undefined, locale: Locale) {
  if (b == null) return '–';
  let v = b;
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) { v /= 1024; i++; }
  if (i === 0) return `${fmtNumber(b, locale)} B`;
  return `${fmtNumber(v, locale, 1, 1)} ${UNITS[i]}`;
}

export function fmtBps(b: number | null | undefined, locale: Locale) {
  if (b == null) return '–';
  if (b >= 1e9) return `${fmtNumber(b / 1e9, locale, 0, 1)} Gbit/s`;
  if (b >= 1e6) return `${fmtNumber(b / 1e6, locale, 0, 1)} Mbit/s`;
  return `${fmtNumber(b / 1e3, locale, 0, 1)} kbit/s`;
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' }).format(new Date(ms));
}

export function fmtTime(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', second: '2-digit' }).format(new Date(ms));
}

export function fmtDay(date: string, locale: Locale) {
  const [y, m, d] = date.split('-');
  return locale === 'de-CH' ? `${d}.${m}.${y}` : `${d}/${m}/${y}`;
}

export function fmtDuration(ms: number) {
  const s = Math.floor(ms / 1000);
  if (s < 60) return `${s} s`;
  if (s < 3600) return s % 60 ? `${Math.floor(s / 60)} min ${s % 60} s` : `${s / 60} min`;
  if (s < 172_800) return `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`;
  return `${Math.floor(s / 86_400)} d ${Math.floor((s % 86_400) / 3600)} h`;
}

export function dayTicks(from: number, to: number) {
  const out: number[] = [];
  for (let h = 0; h < 24; h += 3) {
    const d = new Date(from);
    d.setHours(h, 0, 0, 0);
    if (d.getTime() >= from && d.getTime() < to) out.push(d.getTime());
  }
  return out;
}

export function fmtAxisTime(ms: number, span: number, locale: Locale) {
  const o: Intl.DateTimeFormatOptions = span > 2 * 86_400_000 ? { day: '2-digit', month: '2-digit' } : { hour: '2-digit', minute: '2-digit' };
  return new Intl.DateTimeFormat(locale, o).format(new Date(ms));
}

export function parsePorts(s: string): number[] | null {
  const t = s.trim();
  if (!t) return [];
  const parts = t.split(/[\s,;]+/).filter(Boolean);
  const out: number[] = [];
  for (const p of parts) {
    if (!/^\d{1,5}$/.test(p)) return null;
    const n = Number(p);
    if (n < 1 || n > 65535) return null;
    if (!out.includes(n)) out.push(n);
  }
  return out;
}

export function isEditable(el: Element | null) {
  return !!el && (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement || (el as HTMLElement).isContentEditable);
}

export function niceMax(v: number) {
  if (v <= 0) return 1;
  const p = 10 ** Math.floor(Math.log10(v));
  for (const m of [1, 2, 2.5, 5, 10]) if (m * p >= v) return m * p;
  return 10 * p;
}

export function ipKey(ip: string): string {
  if (ip.includes(':')) return `b${ip.split(':').map((x) => x.padStart(4, '0')).join(':')}`;
  return `a${ip.split('.').map((x) => x.padStart(3, '0')).join('.')}`;
}

export type Sort<K extends string> = { key: K; dir: 1 | -1 };
export function nextSort<K extends string>(s: Sort<K>, key: K): Sort<K> {
  return s.key === key ? { key, dir: s.dir === 1 ? -1 : 1 } : { key, dir: 1 };
}
export function cmp(a: unknown, b: unknown): number {
  if (a == null && b == null) return 0;
  if (a == null) return 1;
  if (b == null) return -1;
  if (typeof a === 'number' && typeof b === 'number') return a - b;
  return String(a).localeCompare(String(b), undefined, { numeric: true, sensitivity: 'base' });
}

export interface Placed extends TopoNode { x: number; y: number }
export const NODE_W = 168;
export const NODE_H = 40;
const COL = 230;
const ROW = 60;

export function layout(nodes: TopoNode[], edges: TopoEdge[]): { nodes: Placed[]; width: number; height: number } {
  const layers = new Map<number, TopoNode[]>();
  for (const n of nodes) {
    const l = layers.get(n.layer) ?? [];
    l.push(n);
    layers.set(n.layer, l);
  }
  const keys = [...layers.keys()].sort((a, b) => a - b);
  const pos = new Map<string, number>();
  const parents = new Map<string, string[]>();
  for (const e of edges) parents.set(e.to, [...(parents.get(e.to) ?? []), e.from]);
  const order: TopoNode[][] = [];
  for (const k of keys) {
    const l = layers.get(k)!;
    const score = (n: TopoNode) => {
      const ps = (parents.get(n.id) ?? []).map((p) => pos.get(p)).filter((x): x is number => x != null);
      return ps.length ? ps.reduce((a, b) => a + b, 0) / ps.length : 0;
    };
    l.sort((a, b) => score(a) - score(b) || ipKey(a.ip ?? a.label).localeCompare(ipKey(b.ip ?? b.label)));
    l.forEach((n, i) => pos.set(n.id, i));
    order.push(l);
  }
  const maxRows = Math.max(1, ...order.map((l) => l.length));
  const height = maxRows * ROW + 40;
  const placed: Placed[] = [];
  order.forEach((l, ci) => {
    const off = (height - l.length * ROW) / 2;
    l.forEach((n, i) => placed.push({ ...n, x: 24 + ci * COL, y: off + i * ROW + (ROW - NODE_H) / 2 }));
  });
  return { nodes: placed, width: 48 + Math.max(0, order.length - 1) * COL + NODE_W, height };
}
