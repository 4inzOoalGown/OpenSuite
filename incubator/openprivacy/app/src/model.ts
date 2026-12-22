import type { BadSnapshot, Category, Comparison, Entry, EntryState, Inventory, Item, JournalEntry, JournalState, Plan, SnapshotEntry, State } from './api';
import type { Key, Lang } from './i18n';

export const CATEGORIES: Category[] = ['diagnostics', 'advertising', 'permissions', 'activity', 'startup', 'tasks', 'defaults', 'general'];
export const JOURNAL_STATES: JournalState[] = ['pending', 'applied', 'write_failed', 'verify_failed', 'restore_pending', 'restored', 'restore_failed'];
export const BAD_SNAPSHOTS: BadSnapshot[] = ['io', 'damaged', 'too_large', 'newer', 'other_source'];
export const NOW = 'now';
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

export const fmtSeconds = (secs: number, lang: Lang): string => `${fmtDateTime(secs, lang)}:${p2(new Date(secs * 1000).getSeconds())}`;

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

export interface ChangeAction { enabled: boolean; reason: string | null }

export function changeAction(item: Item | null, inv: Inventory | null): ChangeAction | null {
  if (!item?.setting || !inv) return null;
  if (!inv.changes.available) return { enabled: false, reason: inv.changes.reason };
  return { enabled: true, reason: null };
}

export const canApply = (plan: Plan | null, approved: boolean, busy: boolean): boolean => !!plan && plan.can_apply && approved && !busy;

export const journalTone = (s: JournalState): string =>
  ({ pending: 'ou-warn', applied: 'ou-ok', write_failed: 'ou-error', verify_failed: 'ou-error', restore_pending: 'ou-warn', restored: '', restore_failed: 'ou-error' })[s];

export const canRestore = (e: JournalEntry | null): boolean => !!e && !['restored', 'write_failed'].includes(e.state);

export interface RestoreStep { kind: 'set' | 'delete'; target: string; value: string | null }

export function restoreStep(e: JournalEntry): RestoreStep {
  const target = `${e.key}\\${e.name}`;
  return e.original.existed ? { kind: 'set', target, value: e.original.display } : { kind: 'delete', target, value: null };
}

export function changeSummary(e: JournalEntry): string {
  return `${e.original.display} → ${e.written.display}`;
}

export function defaultSides(items: SnapshotEntry[]): [string, string] | null {
  const ok = items.filter((s) => !s.unreadable);
  return ok.length ? [(ok[1] ?? ok[0]).id, NOW] : null;
}

export const isReversed = (c: Comparison): boolean => c.from.at > c.to.at || (c.from.id === NOW && c.to.id !== NOW);

export const byAppKey = (v: boolean | null): Key => (v == null ? 'unknown' : v ? 'yes' : 'no');
