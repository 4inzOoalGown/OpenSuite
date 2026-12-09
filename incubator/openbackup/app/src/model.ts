import type { Child, HistoryEntry, Op, Outcome, Progress, Report, SnapshotRow, Stat } from './api';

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
