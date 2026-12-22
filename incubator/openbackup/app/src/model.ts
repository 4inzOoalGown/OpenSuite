import type { ChangeKind, Child, CompareRow, Destination, Every, Health, HistoryEntry, Op, Outcome, Progress, Report, Schedule, ScheduledRun, ScheduleRow, SnapshotRow, Stat } from './api';

export type Lang = 'en' | 'de';
export const localeOf = (l: Lang) => (l === 'de' ? 'de-CH' : 'en-GB');

export function num(n: number, locale: string, min: number, max: number): string {
  return new Intl.NumberFormat(locale, { minimumFractionDigits: min, maximumFractionDigits: max }).format(n).replace(/'/g, '’');
}

export function formatCount(n: number, locale: string): string {
  return num(n, locale, 0, 0);
}

export function formatBytes(b: number, locale: string): string {
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  let v = b;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  const digits = i === 0 ? 0 : v >= 100 ? 0 : v >= 10 ? 1 : 2;
  return `${num(v, locale, digits, digits)} ${units[i]}`;
}

export function formatDuration(ms: number, locale: string): string {
  if (ms < 1000) return `${formatCount(ms, locale)} ms`;
  const s = ms / 1000;
  if (s < 60) return `${num(s, locale, 1, 1)} s`;
  const m = Math.floor(s / 60);
  const r = Math.round(s % 60);
  if (m < 60) return `${m} min ${r} s`;
  return `${Math.floor(m / 60)} h ${m % 60} min`;
}

export function formatTime(ms: number, locale: string): string {
  const d = new Date(ms);
  return `${new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(d)} ${new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false }).format(d)}`;
}

export const formatNs = (ns: number, locale: string) => formatTime(Math.floor(ns / 1e6), locale);
export const shortId = (id: string | null | undefined) => (id ? id.slice(0, 8) : '');

export function percent(done: number, total: number): number {
  if (!total) return 0;
  return Math.max(0, Math.min(100, (done * 100) / total));
}

export function speed(p: Pick<Progress, 'bytes_done' | 'elapsed_ms'>): number {
  return p.elapsed_ms > 0 ? (p.bytes_done * 1000) / p.elapsed_ms : 0;
}

export function stat(stats: Stat[] | undefined, key: string): number | undefined {
  return stats?.find((s) => s.key === key)?.value;
}

export function newestFirst<T extends { at?: number; time?: number }>(xs: T[]): T[] {
  return [...xs].sort((a, b) => (b.at ?? b.time ?? 0) - (a.at ?? a.time ?? 0));
}

export function outcomeTone(o: Outcome): 'ok' | 'warn' | 'error' {
  if (o === 'completed') return 'ok';
  if (o === 'warnings' || o === 'cancelled') return 'warn';
  return 'error';
}

export function parseRules(text: string): string[] {
  return text.split(/\r?\n/).map((l) => l.trim()).filter((l) => l.length > 0 && !l.startsWith('#'));
}

export function joinPath(base: string, name: string): string {
  if (!base) return name;
  return `${base.replace(/\/+$/, '')}/${name}`;
}

export function parentOf(path: string): string {
  const i = path.lastIndexOf('/');
  return i < 0 ? '' : path.slice(0, i);
}

export function crumbs(path: string): { name: string; path: string }[] {
  if (!path) return [];
  const parts = path.split('/');
  return parts.map((name, i) => ({ name, path: parts.slice(0, i + 1).join('/') }));
}

export function isCovered(path: string, selection: string[]): boolean {
  return selection.some((s) => path === s || path.startsWith(`${s}/`));
}

export function toggleSelection(selection: string[], path: string): string[] {
  if (selection.includes(path)) return selection.filter((s) => s !== path);
  if (isCovered(path, selection)) return selection;
  return [...selection.filter((s) => !s.startsWith(`${path}/`)), path].sort();
}

export function partly(path: string, selection: string[]): boolean {
  return selection.some((s) => s.startsWith(`${path}/`));
}

export function selectionTotals(selection: string[], known: Map<string, Child>): { files: number; bytes: number; unknown: number } {
  let files = 0;
  let bytes = 0;
  let unknown = 0;
  for (const s of selection) {
    const c = known.get(s);
    if (!c) { unknown++; continue; }
    files += c.type === 'file' ? 1 : c.files;
    bytes += c.size;
  }
  return { files, bytes, unknown };
}

export function dedupRatio(snapshots: SnapshotRow[], stored: number): number | null {
  const total = snapshots.reduce((a, s) => a + (s.summary?.bytes ?? 0), 0);
  if (!stored || !total) return null;
  return total / stored;
}

export function latestByOp(history: HistoryEntry[], op: Op, repoId?: string): HistoryEntry | undefined {
  return newestFirst(history.filter((h) => h.op === op && (!repoId || h.repo_id === repoId)))[0];
}

export function problemKinds(r: Report): { kind: string; n: number }[] {
  const m = new Map<string, number>();
  for (const p of r.problems) m.set(p.kind, (m.get(p.kind) ?? 0) + 1);
  return [...m.entries()].map(([kind, n]) => ({ kind, n })).sort((a, b) => b.n - a.n);
}

export function sortChildren(xs: Child[], key: 'name' | 'size' | 'mtime', dir: 1 | -1): Child[] {
  return [...xs].sort((a, b) => {
    if ((a.type === 'dir') !== (b.type === 'dir')) return a.type === 'dir' ? -1 : 1;
    const v = key === 'name' ? a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }) : key === 'size' ? a.size - b.size : a.mtime_ns - b.mtime_ns;
    return v * dir;
  });
}

export const MAX_MINUTES = 40_320;

export const defaultSchedule = (): Schedule => ({
  enabled: false, every: 'daily', minutes: 60, run_missed: true, verify: 'off', verify_every: 'weekly', verify_minutes: 1440, sample_percent: 10,
  notify: { success: true, failure: true, missed: true },
});

export const defaultDestination = (): Destination => ({ network: false, mount_point: null, fs_type: null, repo_id: null });

export function intervalMs(every: Every, minutes: number): number {
  if (every === 'hourly') return 3_600_000;
  if (every === 'daily') return 86_400_000;
  if (every === 'weekly') return 7 * 86_400_000;
  return Math.min(MAX_MINUTES, Math.max(1, Math.round(minutes))) * 60_000;
}

export function minutesParts(minutes: number): { n: number; unit: 'min' | 'h' | 'd' } {
  if (minutes >= 1440 && minutes % 1440 === 0) return { n: minutes / 1440, unit: 'd' };
  if (minutes >= 60 && minutes % 60 === 0) return { n: minutes / 60, unit: 'h' };
  return { n: minutes, unit: 'min' };
}

export type ScheduleIssue = 'minutes' | 'verifyMinutes' | 'sample';

export function scheduleIssues(s: Schedule): ScheduleIssue[] {
  const ok = (m: number) => Number.isInteger(m) && m >= 1 && m <= MAX_MINUTES;
  const out: ScheduleIssue[] = [];
  if (s.every === 'custom' && !ok(s.minutes)) out.push('minutes');
  if (s.verify !== 'off' && s.verify_every === 'custom' && !ok(s.verify_minutes)) out.push('verifyMinutes');
  if (s.verify === 'sampled' && !(Number.isInteger(s.sample_percent) && s.sample_percent >= 1 && s.sample_percent <= 100)) out.push('sample');
  return out;
}

export type SchedState = 'off' | 'unavailable' | 'needs_unlock' | 'failed' | 'warnings' | 'missed' | 'ok' | 'waiting';

export function scheduleState(r: ScheduleRow): SchedState {
  if (!r.schedule.enabled) return 'off';
  if (r.status && !r.status.available) return 'unavailable';
  if (r.encrypted && !r.unlocked) return 'needs_unlock';
  const last = [r.last_backup, r.last_verify].filter((x): x is ScheduledRun => !!x).sort((a, b) => b.at - a.at)[0];
  if (r.missed !== null && (!last || last.at < r.missed)) return 'missed';
  if (!last) return 'waiting';
  if (last.outcome === 'completed') return 'ok';
  if (last.outcome === 'warnings') return 'warnings';
  return 'failed';
}

export function nextScheduled(rows: ScheduleRow[]): { row: ScheduleRow; at: number } | null {
  let best: { row: ScheduleRow; at: number } | null = null;
  for (const row of rows) for (const at of [row.next_backup, row.next_verify]) if (at !== null && (!best || at < best.at)) best = { row, at };
  return best;
}

export function savableSchedule(s: Schedule): Schedule {
  if (s.enabled) return s;
  const d = defaultSchedule();
  const issues = scheduleIssues({ ...s, verify: s.verify === 'off' ? 'full' : s.verify, every: 'custom', verify_every: 'custom' });
  return {
    ...s,
    minutes: issues.includes('minutes') ? d.minutes : s.minutes,
    verify_minutes: issues.includes('verifyMinutes') ? d.verify_minutes : s.verify_minutes,
    sample_percent: Number.isInteger(s.sample_percent) && s.sample_percent >= 1 && s.sample_percent <= 100 ? s.sample_percent : d.sample_percent,
  };
}

export const WARN_DAYS = 7;
export const MAX_WARN_DAYS = 3650;
const DAY = 86_400_000;

export const validWarnDays = (d: number | null) => d === null || (Number.isInteger(d) && d >= 1 && d <= MAX_WARN_DAYS);

export function healthState(h: Health, now: number): { tone: 'ok' | 'warn' | 'error' | 'none'; old: boolean } {
  const old = h.warn_days !== null && (!h.backup || now - h.backup.at > h.warn_days * DAY);
  if (h.verify?.outcome === 'damaged') return { tone: 'error', old };
  if (old || (h.verify && outcomeTone(h.verify.outcome) !== 'ok')) return { tone: 'warn', old };
  return { tone: h.backup ? 'ok' : 'none', old };
}

export function formatAgo(ms: number, locale: string): string | null {
  const min = Math.floor(ms / 60_000);
  if (min < 1) return null;
  const f = new Intl.RelativeTimeFormat(locale, { numeric: 'always' });
  if (min < 60) return f.format(-min, 'minute');
  if (min < 1440) return f.format(-Math.floor(min / 60), 'hour');
  return f.format(-Math.floor(min / 1440), 'day').replace(/'/g, '’');
}

export const formatDays = (n: number, locale: string) => new Intl.NumberFormat(locale, { style: 'unit', unit: 'day', unitDisplay: 'long' }).format(n).replace(/'/g, '’');

export function sameProfile(a: SnapshotRow, b: SnapshotRow): boolean {
  return a.host === b.host && (a.profile ?? null) === (b.profile ?? null) && ((a.profile ?? null) !== null || a.source === b.source);
}

export function predecessor(snapshots: SnapshotRow[], id: string): SnapshotRow | null {
  const rows = newestFirst(snapshots.filter((s) => !s.error));
  const i = rows.findIndex((r) => r.id === id);
  if (i < 0) return null;
  const older = rows.slice(i + 1).filter((r) => sameProfile(r, rows[i]));
  return older.find((r) => r.source === rows[i].source) ?? older[0] ?? null;
}

export function filterRows(rows: CompareRow[], kind: ChangeKind | 'all', text: string): CompareRow[] {
  const q = text.trim().toLowerCase();
  return rows.filter((r) => (kind === 'all' || r.change === kind) && (!q || r.path.toLowerCase().includes(q) || !!r.from?.toLowerCase().includes(q)));
}

export function groupByFolder(rows: CompareRow[]): { folder: string; rows: CompareRow[] }[] {
  const m = new Map<string, CompareRow[]>();
  for (const r of rows) {
    const f = parentOf(r.path);
    const g = m.get(f);
    if (g) g.push(r); else m.set(f, [r]);
  }
  return [...m.entries()].map(([folder, rs]) => ({ folder, rows: rs })).sort((a, b) => (a.folder < b.folder ? -1 : 1));
}
