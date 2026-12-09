import type { Category, Entry, EntryState, Item, State } from './api';
import type { Lang } from './i18n';

export const CATEGORIES: Category[] = ['diagnostics', 'advertising', 'permissions', 'activity', 'startup', 'tasks', 'defaults'];
export const STATES: State[] = ['on', 'off', 'limited', 'not_set', 'info', 'unavailable'];
export const ENTRY_STATES: EntryState[] = ['allow', 'deny', 'enabled', 'disabled', 'unknown', 'listed'];

export const stateTone = (s: State): string =>
  ({ on: 'ou-warn', off: 'ou-ok', limited: 'ou-ok', not_set: '', info: 'ou-info', unavailable: 'ou-error' })[s];
export const entryTone = (s: EntryState): string =>
  ({ allow: 'ou-warn', deny: 'ou-ok', enabled: 'ou-warn', disabled: 'ou-ok', unknown: '', listed: 'ou-info' })[s];

const norm = (s: string) => s.toLowerCase();

export function matches(q: string, ...fields: (string | null | undefined)[]): boolean {
  const t = norm(q.trim());
  if (!t) return true;
  return t.split(/\s+/).every((w) => fields.some((f) => f != null && norm(f).includes(w)));
}

export function filterItems(items: Item[], cat: Category | 'all', state: State | 'all', q: string): Item[] {
  return items.filter((i) =>
    (cat === 'all' || i.category === cat) && (state === 'all' || i.state === state) &&
    matches(q, i.title, i.value, ...i.sources.map((s) => `${s.location}\\${s.name} ${s.raw ?? ''}`), ...i.entries.map((e) => `${e.name} ${e.value}`)));
}

export function filterEntries(entries: Entry[], q: string): Entry[] {
  return entries.filter((e) => matches(q, e.name, e.value, e.location, e.detail));
}

export function countBy(items: Item[]): Record<Category | 'all', number> {
  const c = { all: items.length } as Record<Category | 'all', number>;
  for (const k of CATEGORIES) c[k] = items.filter((i) => i.category === k).length;
  return c;
}

export function primarySource(i: Item): string {
  const s = i.sources.find((x) => x.status === 'read') ?? i.sources[0];
  if (!s) return '–';
  return s.name === '*' || s.location.endsWith('.exe') ? s.location : `${s.location}\\${s.name}`;
}

const GROUP: Record<Lang, string> = { en: ',', de: '’' };

export function fmtInt(v: number, lang: Lang): string {
  return String(Math.trunc(Math.abs(v))).replace(/\B(?=(\d{3})+(?!\d))/g, GROUP[lang]).replace(/^/, v < 0 ? '-' : '');
}

const p2 = (n: number) => String(n).padStart(2, '0');

export function fmtDateTime(secs: number | null | undefined, lang: Lang): string {
  if (secs == null) return '–';
  const d = new Date(secs * 1000);
  const date = lang === 'de' ? `${p2(d.getDate())}.${p2(d.getMonth() + 1)}.${d.getFullYear()}` : `${p2(d.getDate())}/${p2(d.getMonth() + 1)}/${d.getFullYear()}`;
  return `${date} ${p2(d.getHours())}:${p2(d.getMinutes())}`;
}

export function stamp(secs: number): string {
  const d = new Date(secs * 1000);
  return `${d.getUTCFullYear()}${p2(d.getUTCMonth() + 1)}${p2(d.getUTCDate())}-${p2(d.getUTCHours())}${p2(d.getUTCMinutes())}${p2(d.getUTCSeconds())}`;
}

export function joinPath(dir: string, name: string): string {
  const sep = dir.includes('\\') && !dir.includes('/') ? '\\' : '/';
  return dir.endsWith(sep) ? dir + name : dir + sep + name;
}

export function exportName(secs: number, format: 'json' | 'html'): string {
  return `openprivacy-${stamp(secs)}.${format}`;
}

export type SortDir = 'asc' | 'desc';
export function sortBy<T>(rows: T[], get: (r: T) => string | number | null | undefined, dir: SortDir): T[] {
  const s = [...rows].sort((a, b) => {
    const x = get(a), y = get(b);
    if (x == null && y == null) return 0;
    if (x == null) return 1;
    if (y == null) return -1;
    return x < y ? -1 : x > y ? 1 : 0;
  });
  return dir === 'desc' ? s.reverse() : s;
}
