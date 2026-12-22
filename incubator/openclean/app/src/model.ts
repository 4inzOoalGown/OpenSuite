import type { Analysis, Category, Item, Options, Usage } from './api';

export const GiB = 1024 ** 3;
export const MiB = 1024 ** 2;

export function defaultOptions(temp_dirs: string[], cache_dirs: string[]): Options {
  return { temp: true, cache: true, temp_dirs, cache_dirs, temp_min_age_days: 2, large_roots: [], large_min: 256 * MiB, dupe_roots: [], dupe_min: MiB, excludes: [] };
}

export function recommended(a: Analysis): Set<number> {
  const safe = (i: Item) => i.recommended === true && (i.kind === 'os-temp' || i.kind === 'known-cache') && i.category !== 'large' && i.category !== 'duplicate';
  return new Set(a.items.filter(safe).map((i) => i.id));
}

export interface RemoteInfo {
  count: number;
  kinds: string[];
}

export function remoteSelection(a: Analysis | null, sel: Set<number>): RemoteInfo {
  const out: RemoteInfo = { count: 0, kinds: [] };
  if (!a?.roots) return out;
  const roots = new Map(a.roots.map((r) => [r.path, r.volume ?? null]));
  for (const i of a.items) {
    if (!sel.has(i.id)) continue;
    const v = roots.get(i.location) ?? null;
    if (v && v.class === 'local') continue;
    out.count++;
    const k = v ? `${v.class} (${v.fs_type})` : 'unknown';
    if (!out.kinds.includes(k)) out.kinds.push(k);
  }
  return out;
}

export interface Capacity {
  held: number;
  after: number;
  limit: number | null;
  overLimit: boolean;
}

export function capacity(u: Usage | null | undefined, adding: number): Capacity | null {
  if (!u) return null;
  const after = u.bytes + adding;
  return { held: u.bytes, after, limit: u.limit, overLimit: u.limit !== null && after > u.limit };
}

export function parseAmount(text: string, unit: number): number | null | undefined {
  const s = text.trim().replace(',', '.');
  if (s === '') return null;
  const n = Number(s);
  if (!Number.isFinite(n) || n < 0) return undefined;
  return Math.round(n * unit);
}

export interface SelectionInfo {
  count: number;
  bytes: number;
  documents: number;
  byCategory: Record<Category, number>;
  wholeGroups: number[];
}

export function selectionInfo(a: Analysis | null, sel: Set<number>): SelectionInfo {
  const info: SelectionInfo = { count: 0, bytes: 0, documents: 0, byCategory: { temp: 0, cache: 0, large: 0, duplicate: 0 }, wholeGroups: [] };
  if (!a) return info;
  for (const i of a.items) {
    if (!sel.has(i.id)) continue;
    info.count++;
    info.bytes += i.size;
    info.documents += i.documents;
    info.byCategory[i.category]++;
  }
  info.wholeGroups = a.groups.filter((g) => g.items.every((id) => sel.has(id))).map((g) => g.id);
  return info;
}

export function selectDuplicatesKeepingOldest(a: Analysis, sel: Set<number>): Set<number> {
  const out = new Set(sel);
  const byId = new Map(a.items.map((i) => [i.id, i]));
  for (const g of a.groups) {
    const members = g.items.map((id) => byId.get(id)!).sort((x, y) => x.mtime - y.mtime || x.path.localeCompare(y.path));
    members.forEach((m, n) => (n === 0 ? out.delete(m.id) : out.add(m.id)));
  }
  return out;
}

export type SortKey = 'path' | 'size' | 'mtime' | 'category';

export function sortItems(items: Item[], key: SortKey, desc: boolean): Item[] {
  const cmp = (a: Item, b: Item) => {
    switch (key) {
      case 'size': return a.size - b.size || a.path.localeCompare(b.path);
      case 'mtime': return a.mtime - b.mtime || a.path.localeCompare(b.path);
      case 'category': return a.category.localeCompare(b.category) || (a.group ?? 0) - (b.group ?? 0) || a.path.localeCompare(b.path);
      default: return a.path.localeCompare(b.path);
    }
  };
  const out = [...items].sort(cmp);
  return desc ? out.reverse() : out;
}

export function baseName(p: string): string {
  return p.split(/[\\/]/).filter(Boolean).pop() ?? p;
}

export function parentPath(p: string): string {
  const cut = Math.max(p.lastIndexOf('/'), p.lastIndexOf('\\'));
  if (cut < 0) return p;
  return cut === 0 || p[cut - 1] === ':' ? p.slice(0, cut + 1) : p.slice(0, cut);
}

export function share(part: number, whole: number): number {
  return whole > 0 ? Math.min(1, Math.max(0, part / whole)) : 0;
}

export function formatShare(v: number, locale: string): string {
  if (v > 0 && v < 0.001) return `< ${(0.001).toLocaleString(locale, { style: 'percent', minimumFractionDigits: 1 })}`;
  return v.toLocaleString(locale, { style: 'percent', minimumFractionDigits: 1, maximumFractionDigits: 1 });
}

export function formatSize(n: number | null | undefined, locale: string): string {
  if (n === null || n === undefined) return '–';
  const nf = (v: number, d: number) => v.toLocaleString(locale, { minimumFractionDigits: d, maximumFractionDigits: d });
  if (n < 1024) return `${nf(n, 0)} B`;
  if (n < MiB) return `${nf(n / 1024, 1)} KB`;
  if (n < GiB) return `${nf(n / MiB, 1)} MB`;
  return `${nf(n / GiB, 2)} GB`;
}

export function formatTime(sec: number | null | undefined, locale: string): string {
  if (!sec) return '–';
  return new Date(sec * 1000).toLocaleString(locale, { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' });
}

export function formatCount(n: number, locale: string): string {
  return n.toLocaleString(locale);
}

export function batchTime(id: string, created: number, locale: string): string {
  return formatTime(created, locale) || id;
}
