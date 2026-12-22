import type { Change, Device, Field, Flag, Format, Module, SnapshotEntry, Status, What } from './api';
import type { Lang } from './i18n';

export type View = 'all' | 'problem' | 'unsigned' | 'no_driver' | 'not_present' | 'tainted' | 'modules';
export const VIEWS: View[] = ['all', 'problem', 'unsigned', 'no_driver', 'not_present', 'tainted', 'modules'];
export const STATUSES: Status[] = ['problem', 'no_driver', 'not_present', 'ok', 'unknown'];

export const statusTone = (s: Status | null): string =>
  ({ problem: 'ou-error', no_driver: 'ou-warn', not_present: '', ok: 'ou-ok', unknown: '' })[s ?? 'unknown'];
export const flagTone = (f: Flag): string =>
  ({ problem: 'ou-error', unsigned: 'ou-warn', no_driver: 'ou-warn', not_present: '', tainted: 'ou-warn' })[f];

const norm = (s: string) => s.toLowerCase();

export function matches(q: string, ...fields: (string | null | undefined)[]): boolean {
  const t = norm(q.trim());
  if (!t) return true;
  return t.split(/\s+/).every((w) => fields.some((f) => f != null && norm(f).includes(w)));
}

export function inView(d: Device, v: View): boolean {
  return v === 'all' || (v !== 'modules' && d.flags.includes(v));
}

export function filterDevices(devs: Device[], view: View, cls: string | null, status: Status | 'all', q: string): Device[] {
  return devs.filter((d) =>
    inView(d, view) && (cls == null || norm((d.class ?? '').trim()) === norm(cls.trim())) && (status === 'all' || (d.status ?? 'unknown') === status) &&
    matches(q, d.name, d.class, d.driver, d.provider, d.module, d.manufacturer, d.inf, d.version, d.id, d.modalias, ...d.hardware_ids,
      d.problem ? `${d.problem.code} ${d.problem.meaning}` : null));
}

export function filterModules(mods: Module[], q: string): Module[] {
  return mods.filter((m) => matches(q, m.name, m.version, m.srcversion, m.state, m.taint, ...m.used_by));
}

export function viewCounts(devs: Device[], mods: Module[]): Record<View, number> {
  const c = {} as Record<View, number>;
  for (const v of VIEWS) c[v] = v === 'modules' ? mods.length : devs.filter((d) => inView(d, v)).length;
  return c;
}

export function classCounts(devs: Device[]): [string, number][] {
  const m = new Map<string, { n: number; spellings: Map<string, number> }>();
  for (const d of devs) {
    const c = (d.class ?? '').trim();
    const g = m.get(norm(c)) ?? { n: 0, spellings: new Map<string, number>() };
    g.n += 1;
    g.spellings.set(c, (g.spellings.get(c) ?? 0) + 1);
    m.set(norm(c), g);
  }
  const best = (s: Map<string, number>) => [...s.entries()].reduce((a, b) => (b[1] > a[1] ? b : a))[0];
  return [...m.values()].map((g): [string, number] => [best(g.spellings), g.n]).sort((a, b) => norm(a[0]).localeCompare(norm(b[0])));
}

const GROUP: Record<Lang, string> = { en: ',', de: '’' };

export function fmtInt(v: number, lang: Lang): string {
  return String(Math.trunc(Math.abs(v))).replace(/\B(?=(\d{3})+(?!\d))/g, GROUP[lang]).replace(/^/, v < 0 ? '-' : '');
}

export function fmtKib(bytes: number | null, lang: Lang): string {
  if (bytes == null) return '–';
  const k = bytes / 1024;
  const [i, f] = k.toFixed(1).split('.');
  return `${fmtInt(Number(i), lang)}.${f} KiB`;
}

const p2 = (n: number) => String(n).padStart(2, '0');

export function fmtDate(iso: string | null, lang: Lang): string {
  const m = iso?.match(/^(\d{4})-(\d{2})-(\d{2})$/);
  if (!m) return iso ?? '–';
  return lang === 'de' ? `${m[3]}.${m[2]}.${m[1]}` : `${m[3]}/${m[2]}/${m[1]}`;
}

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

export function exportName(secs: number, format: Format): string {
  return `opendriver-${stamp(secs)}.${format}`;
}

export const changesName = (secs: number): string => `opendriver-changes-${stamp(secs)}.csv`;

export type Page = 'devices' | 'changes' | 'computer';
export const PAGES: Page[] = ['changes', 'computer'];
export const NOW = 'now';
export const WHATS: What[] = ['added', 'removed', 'moved', 'driver', 'status', 'signature'];
export const FIELDS: Field[] = ['location', 'status', 'problem_code', 'driver', 'provider', 'version', 'date', 'inf', 'signed', 'signer'];

export const whatTone = (w: What): string =>
  ({ added: 'ou-ok', removed: 'ou-error', moved: 'ou-info', driver: 'ou-info', status: 'ou-warn', signature: 'ou-warn' })[w];

export function defaultSides(items: SnapshotEntry[]): [string, string] | null {
  const ok = items.filter((s) => !s.unreadable);
  return ok.length ? [(ok[1] ?? ok[0]).id, NOW] : null;
}

export function filterChanges(list: Change[], what: What | 'all', q: string): Change[] {
  return list.filter((c) => (what === 'all' || c.what.includes(what)) &&
    matches(q, c.name, c.class, c.id, c.previous_id, ...c.fields.flatMap((f) => [f.old, f.new])));
}

export function whatCounts(list: Change[]): Record<What, number> {
  const n = {} as Record<What, number>;
  for (const w of WHATS) n[w] = list.filter((c) => c.what.includes(w)).length;
  return n;
}

export type SortDir = 'asc' | 'desc';
export function sortBy<T>(rows: T[], get: (r: T) => string | number | null | undefined, dir: SortDir): T[] {
  const k = dir === 'desc' ? -1 : 1;
  return [...rows].sort((a, b) => {
    const x = get(a), y = get(b);
    if (x == null && y == null) return 0;
    if (x == null) return 1;
    if (y == null) return -1;
    return x < y ? -k : x > y ? k : 0;
  });
}
