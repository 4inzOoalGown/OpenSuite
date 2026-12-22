import type { Asset, Query } from './api';

export type Locale = 'de-CH' | 'en-GB';
export type View =
  | { k: 'all' } | { k: 'missing' } | { k: 'problems' } | { k: 'duplicates' } | { k: 'textures' } | { k: 'similar' } | { k: 'moved' }
  | { k: 'like'; id: number; name: string }
  | { k: 'kind'; kind: 'image' | 'audio' | 'model' }
  | { k: 'folder'; library: number; path: string }
  | { k: 'collection'; id: number } | { k: 'project'; id: number } | { k: 'tag'; tag: string };

export interface Filters { format: string; minW: string; minH: string; minSize: string; maxSize: string; rating: number; color: string }
export const NO_FILTERS: Filters = { format: '', minW: '', minH: '', minSize: '', maxSize: '', rating: 0, color: '' };
export const COLORS = ['red', 'orange', 'brown', 'yellow', 'green', 'cyan', 'blue', 'purple', 'pink', 'black', 'grey', 'white'] as const;
export type Level = 'strict' | 'normal' | 'loose';
export type SortKey = 'name' | 'size' | 'mtime' | 'rating' | 'kind' | 'dimensions' | 'path';
export interface Sort { key: SortKey; desc: boolean }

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

const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
export function fmtBytes(b: number, locale: Locale) {
  let v = b;
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) { v /= 1024; i++; }
  if (i === 0) return `${fmtNumber(b, locale)} B`;
  return `${fmtNumber(v, locale, 1, 1)} ${UNITS[i]}`;
}

export function fmtDuration(ms: number, locale: Locale) {
  const s = ms / 1000;
  if (s < 60) return `${fmtNumber(s, locale, 2, 2)} s`;
  const m = Math.floor(s / 60);
  return `${m}:${String(Math.floor(s % 60)).padStart(2, '0')} min`;
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtTime(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function summaryLine(a: Asset, locale: Locale): string {
  if (a.kind === 'image' && a.width != null && a.height != null) return `${fmtNumber(a.width, locale)} × ${fmtNumber(a.height, locale)}`;
  if (a.kind === 'audio' && a.duration_ms != null) return fmtDuration(a.duration_ms, locale);
  if (a.kind === 'model' && a.triangles != null) return `${fmtNumber(a.triangles, locale)} △`;
  return '';
}

export function parseSize(s: string): number | null {
  const m = s.trim().toLowerCase().replace(/[’']/g, '').replace(',', '.').match(/^(\d+(?:\.\d+)?)\s*(b|k|kb|kib|m|mb|mib|g|gb|gib)?$/);
  if (!m) return null;
  const n = Number(m[1]);
  const u = (m[2] ?? 'b')[0];
  const mult = u === 'k' ? 1024 : u === 'm' ? 1024 ** 2 : u === 'g' ? 1024 ** 3 : 1;
  return Math.round(n * mult);
}

export function parseIntOrNull(s: string): number | null {
  const t = s.trim();
  if (!/^\d+$/.test(t)) return null;
  return Number(t);
}

export function buildQuery(view: View, q: string, f: Filters, sort: Sort, limit: number): Query {
  const base: Query = {
    q, sort: sort.key, desc: sort.desc, limit, offset: 0,
    format: f.format || null,
    min_width: parseIntOrNull(f.minW), min_height: parseIntOrNull(f.minH),
    min_size: parseSize(f.minSize), max_size: parseSize(f.maxSize),
    min_rating: f.rating > 0 ? f.rating : null, color: f.color || null,
  };
  switch (view.k) {
    case 'missing': return { ...base, status: 'missing' };
    case 'problems': return { ...base, status: 'problems' };
    case 'duplicates': return { ...base, duplicates: true, sort: sort.key === 'name' ? 'hash' : sort.key };
    case 'textures': return { ...base, kind: 'image', texture: true };
    case 'kind': return { ...base, kind: view.kind };
    case 'folder': return { ...base, library_id: view.library, folder: view.path || null };
    case 'collection': return { ...base, collection_id: view.id };
    case 'project': return { ...base, project_id: view.id };
    case 'tag': return { ...base, tag: view.tag };
    default: return base;
  }
}

export function sameView(a: View, b: View) {
  return JSON.stringify(a) === JSON.stringify(b);
}

export function parseTags(s: string): string[] {
  const out: string[] = [];
  for (const t of s.split(',')) {
    const x = t.trim();
    if (x && !out.some((y) => y.toLowerCase() === x.toLowerCase())) out.push(x);
  }
  return out;
}

export function listLines(s: string): string[] {
  const out: string[] = [];
  for (const t of s.split(/[\n,]/)) {
    const x = t.trim().toLowerCase();
    if (x && !out.includes(x)) out.push(x);
  }
  return out;
}

export function rangeSelect(ids: number[], anchor: number | null, target: number): number[] {
  const a = anchor == null ? -1 : ids.indexOf(anchor);
  const b = ids.indexOf(target);
  if (a < 0 || b < 0) return [target];
  const [lo, hi] = a < b ? [a, b] : [b, a];
  return ids.slice(lo, hi + 1);
}

export function toggle(sel: number[], id: number): number[] {
  return sel.includes(id) ? sel.filter((x) => x !== id) : [...sel, id];
}

export function moveIndex(i: number, key: string, n: number, cols: number): number {
  if (n === 0) return -1;
  const step = key === 'ArrowRight' ? 1 : key === 'ArrowLeft' ? -1 : key === 'ArrowDown' ? cols : key === 'ArrowUp' ? -cols : key === 'Home' ? -n : key === 'End' ? n : 0;
  if (i < 0) return 0;
  return Math.max(0, Math.min(n - 1, i + step));
}

export function progressPct(done: number, total: number) {
  if (total <= 0) return 0;
  return Math.min(100, Math.round((done / total) * 100));
}

export function base64ToBytes(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

export function isSafeUrl(u: string) {
  return /^https?:\/\/[^\s]+$/i.test(u.trim());
}
