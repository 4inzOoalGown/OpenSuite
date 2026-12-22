import type { Query } from './api';

export const emptyQuery: Query = {
  text: '', regex: false, match_path: false, exts: [], kind: null, min_size: null, max_size: null,
  after: null, before: null, root: null, sort: 'name', desc: false, offset: 0, limit: 200, content: false,
};

export type SizePreset = 'any' | 'tiny' | 'small' | 'medium' | 'large' | 'huge';
export const sizePresets: Record<SizePreset, [number | null, number | null]> = {
  any: [null, null],
  tiny: [null, 16 * 1024],
  small: [16 * 1024, 1024 * 1024],
  medium: [1024 * 1024, 128 * 1024 * 1024],
  large: [128 * 1024 * 1024, 1024 * 1024 * 1024],
  huge: [1024 * 1024 * 1024, null],
};

export type DatePreset = 'any' | 'today' | 'week' | 'month' | 'year' | 'older';

export function dateRange(p: DatePreset, now: Date): [number | null, number | null] {
  const day = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime() / 1000;
  switch (p) {
    case 'today': return [day, null];
    case 'week': return [day - 6 * 86400, null];
    case 'month': return [day - 29 * 86400, null];
    case 'year': return [new Date(now.getFullYear(), 0, 1).getTime() / 1000, null];
    case 'older': return [null, new Date(now.getFullYear(), 0, 1).getTime() / 1000];
    default: return [null, null];
  }
}

export function sizePresetOf(q: Query): SizePreset {
  return (Object.keys(sizePresets) as SizePreset[]).find((k) => sizePresets[k][0] === q.min_size && sizePresets[k][1] === q.max_size) ?? 'any';
}

export function parseExts(s: string): string[] {
  return s.split(/[\s,;]+/).map((x) => x.trim().replace(/^\*?\./, '').toLowerCase()).filter(Boolean);
}

export function formatSize(n: number | null | undefined, locale: string): string {
  if (n === null || n === undefined) return '–';
  const nf = (v: number, d: number) => v.toLocaleString(locale, { minimumFractionDigits: d, maximumFractionDigits: d });
  if (n < 1024) return `${nf(n, 0)} B`;
  if (n < 1024 ** 2) return `${nf(n / 1024, 1)} KB`;
  if (n < 1024 ** 3) return `${nf(n / 1024 ** 2, 1)} MB`;
  return `${nf(n / 1024 ** 3, 2)} GB`;
}

export function formatTime(sec: number | null | undefined, locale: string): string {
  if (!sec) return '–';
  return new Date(sec * 1000).toLocaleString(locale, { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' });
}

export function formatClock(sec: number | null | undefined, locale: string): string {
  if (!sec) return '–';
  return new Date(sec * 1000).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit', second: '2-digit' });
}

export function formatCount(n: number, locale: string): string {
  return n.toLocaleString(locale);
}

export const PAGE = 200;

export function pagesFor(first: number, last: number): number[] {
  const out: number[] = [];
  for (let p = Math.floor(Math.max(0, first) / PAGE); p <= Math.floor(Math.max(0, last) / PAGE); p++) out.push(p);
  return out;
}

export const contentLimits = [256 * 1024, 1024 * 1024, 4 * 1024 * 1024, 16 * 1024 * 1024];

export type Mark = { text: string; hit: boolean };

export function snippetParts(s: string | undefined): Mark[] {
  if (!s) return [];
  const out: Mark[] = [];
  for (const [i, part] of s.split('\u0002').entries()) {
    if (i === 0) { if (part) out.push({ text: part, hit: false }); continue; }
    const end = part.indexOf('\u0003');
    if (end < 0) { out.push({ text: part, hit: true }); continue; }
    if (end > 0) out.push({ text: part.slice(0, end), hit: true });
    if (end + 1 < part.length) out.push({ text: part.slice(end + 1), hit: false });
  }
  return out.map((m) => ({ ...m, text: m.text.replace(/\s+/g, ' ') }));
}

export function hasContentTerm(text: string): boolean {
  return /(^|\s)content:/i.test(text);
}
