import type { Summary } from './api';

export type Locale = 'en-GB' | 'de-CH';
export type View = 'monitor' | 'history' | 'compare' | 'sources' | 'overlay' | 'games';
export type SortKey = 'name' | 'app' | 'source' | 'started_ms' | 'duration_ms' | 'frames' | 'avg_fps' | 'low1_fps' | 'low01_fps' | 'stutters';
export interface Sort { key: SortKey; dir: 1 | -1 }

const nf = new Map<string, Intl.NumberFormat>();
export function fmtNumber(v: number, locale: Locale, digits = 0): string {
  const k = String(digits);
  let f = nf.get(k);
  if (!f) { f = new Intl.NumberFormat('en-GB', { minimumFractionDigits: digits, maximumFractionDigits: digits }); nf.set(k, f); }
  const s = f.format(v);
  return locale === 'de-CH' ? s.replace(/,/g, '’') : s;
}

export const fmtCount = (v: number, locale: Locale) => fmtNumber(v, locale, 0);

export function fmtOpt(v: number | null | undefined, locale: Locale, digits = 1): string {
  return v == null || !Number.isFinite(v) ? '–' : fmtNumber(v, locale, digits);
}

export function fmtBytes(b: number, locale: Locale): string {
  const u = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  let v = b;
  let i = 0;
  while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
  return i === 0 ? `${fmtNumber(b, locale)} B` : `${fmtNumber(v, locale, 1)} ${u[i]}`;
}

const pad = (n: number) => String(n).padStart(2, '0');
export function fmtDate(ms: number, locale: Locale): string {
  const d = new Date(ms);
  if (locale === 'de-CH') return `${pad(d.getDate())}.${pad(d.getMonth() + 1)}.${d.getFullYear()} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  return `${pad(d.getDate())}/${pad(d.getMonth() + 1)}/${d.getFullYear()} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function fmtDuration(ms: number, locale: Locale): string {
  const s = ms / 1000;
  if (s < 60) return `${fmtNumber(s, locale, 1)} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}:${pad(Math.floor(s % 60))} min`;
  return `${Math.floor(m / 60)}:${pad(m % 60)}:${pad(Math.floor(s % 60))} h`;
}

export function fmtClock(ms: number): string {
  const s = Math.floor(ms / 1000);
  return `${pad(Math.floor(s / 60))}:${pad(s % 60)}`;
}

export interface Bands { min: Float32Array; max: Float32Array; avg: Float32Array; count: number }

export function decimate(ft: ArrayLike<number>, buckets: number): Bands {
  const n = ft.length;
  const b = Math.max(0, Math.min(buckets | 0, n));
  const min = new Float32Array(b);
  const max = new Float32Array(b);
  const avg = new Float32Array(b);
  for (let i = 0; i < b; i++) {
    const s = Math.floor((i * n) / b);
    const e = Math.max(s + 1, Math.floor(((i + 1) * n) / b));
    let lo = Infinity;
    let hi = -Infinity;
    let sum = 0;
    for (let j = s; j < e; j++) {
      const x = ft[j];
      if (x < lo) lo = x;
      if (x > hi) hi = x;
      sum += x;
    }
    min[i] = lo;
    max[i] = hi;
    avg[i] = sum / (e - s);
  }
  return { min, max, avg, count: b };
}

export function percentileOf(ft: ArrayLike<number>, p: number): number {
  const v = Array.from(ft).sort((a, b) => a - b);
  if (!v.length) return 0;
  const rank = Math.ceil((p * v.length) / 100 - 1e-9);
  return v[Math.min(v.length, Math.max(1, rank)) - 1];
}

export function niceMax(v: number): number {
  if (!(v > 0)) return 10;
  const steps = [5, 10, 16.7, 20, 25, 33.3, 40, 50, 66.7, 100, 150, 200, 250, 500, 1000];
  return steps.find((s) => s >= v) ?? Math.ceil(v / 500) * 500;
}

export function filterSessions(list: Summary[], q: string, source: string): Summary[] {
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  return list.filter((s) => {
    if (source && !s.source.startsWith(source)) return false;
    const hay = `${s.name} ${s.app} ${s.source_detail} ${s.notes}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

export function sortSessions(list: Summary[], sort: Sort): Summary[] {
  const k = sort.key;
  return [...list].sort((a, b) => {
    const val = (s: Summary) => (k === 'stutters' && s.source.startsWith('mangohud') ? -1 : s[k]);
    const x = val(a);
    const y = val(b);
    const c = typeof x === 'string' ? x.localeCompare(String(y), undefined, { sensitivity: 'base' }) : (x as number) - (y as number);
    return c * sort.dir || b.id - a.id;
  });
}

export function nextSort(s: Sort, k: SortKey): Sort {
  if (s.key !== k) return { key: k, dir: k === 'name' || k === 'app' || k === 'source' ? 1 : -1 };
  return { key: k, dir: s.dir === 1 ? -1 : 1 };
}

export function windowAround(ft: ArrayLike<number>, frame: number, halfMs: number): { from: number; to: number; startMs: number } {
  const i = Math.max(0, Math.min(ft.length - 1, frame - 1));
  let from = i;
  let to = i + 1;
  for (let ms = 0; from > 0 && ms < halfMs; from--) ms += ft[from - 1];
  for (let ms = 0; to < ft.length && ms < halfMs; to++) ms += ft[to];
  let startMs = 0;
  for (let j = 0; j < from; j++) startMs += ft[j];
  return { from, to, startMs };
}

export function longest<T extends { ms: number; frame: number }>(list: T[], max: number): T[] {
  if (list.length <= max) return list;
  return [...list].sort((a, b) => b.ms - a.ms || a.frame - b.frame).slice(0, max).sort((a, b) => a.frame - b.frame);
}

export function isEditable(el: Element | null): boolean {
  if (!el) return false;
  const t = el.tagName;
  return t === 'INPUT' || t === 'TEXTAREA' || t === 'SELECT' || (el as HTMLElement).isContentEditable;
}
