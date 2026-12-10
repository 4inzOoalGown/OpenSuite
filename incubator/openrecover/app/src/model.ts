import type { Confidence, FsEntry, HistoryEntry, Kind, Overwrite, Progress, Recovered, Status } from './api';

const nf = (v: number, d: number, locale: string) => v.toLocaleString(locale, { minimumFractionDigits: d, maximumFractionDigits: d });

const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];

export function formatBytes(n: number | null | undefined, locale: string): string {
  if (n === null || n === undefined || !Number.isFinite(n)) return '–';
  let i = 0;
  let v = n;
  while (v >= 1024 && i < UNITS.length - 1) { v /= 1024; i++; }
  return i === 0 ? `${nf(v, 0, locale)} B` : `${nf(v, v >= 100 ? 0 : 1, locale)} ${UNITS[i]}`;
}

export function formatCount(n: number, locale: string): string {
  return n.toLocaleString(locale, { maximumFractionDigits: 0 });
}

export function formatOffset(n: number): string {
  return `0x${n.toString(16).padStart(12, '0')}`;
}

export function formatTime(sec: number, locale: string): string {
  return new Date(sec * 1000).toLocaleString(locale, { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' });
}

export function formatDuration(ms: number, locale: string): string {
  const s = ms / 1000;
  if (s < 60) return `${nf(s, 1, locale)} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min ${Math.round(s % 60)} s`;
  return `${Math.floor(m / 60)} h ${m % 60} min`;
}

export function speed(p: Pick<Progress, 'scanned' | 'elapsed_ms'>): number {
  return p.elapsed_ms > 0 ? (p.scanned * 1000) / p.elapsed_ms : 0;
}

export function percent(part: number, whole: number): number {
  return whole > 0 ? Math.min(100, Math.max(0, (part / whole) * 100)) : 0;
}

export const shortHash = (h: string) => h.slice(0, 12);

export function basename(p: string): string {
  const parts = p.split(/[\\/]/).filter(Boolean);
  return parts.length ? parts[parts.length - 1] : p;
}

export function joinPath(dir: string, name: string): string {
  const sep = dir.includes('\\') && !dir.includes('/') ? '\\' : '/';
  return dir.endsWith(sep) ? dir + name : dir + sep + name;
}

export interface HexRow { addr: string; hex: string; ascii: string }

export function hexRows(hex: string, base: number, perRow: number): HexRow[] {
  const bytes: number[] = [];
  for (let i = 0; i + 1 < hex.length; i += 2) bytes.push(parseInt(hex.slice(i, i + 2), 16));
  const rows: HexRow[] = [];
  const w = Math.max(8, (base + bytes.length).toString(16).length);
  for (let i = 0; i < bytes.length; i += perRow) {
    const b = bytes.slice(i, i + perRow);
    rows.push({
      addr: (base + i).toString(16).padStart(w, '0'),
      hex: b.map((x) => x.toString(16).padStart(2, '0')).join(' ').padEnd(perRow * 3 - 1, ' '),
      ascii: b.map((x) => (x >= 0x20 && x < 0x7f ? String.fromCharCode(x) : '.')).join(''),
    });
  }
  return rows;
}

export type TypeFilter = Kind | 'all';
export type StatusFilter = Status | 'all';

export function filterFiles(files: Recovered[], type: TypeFilter, status: StatusFilter): Recovered[] {
  return files.filter((f) => (type === 'all' || f.type === type) && (status === 'all' || f.status === status));
}

export function counts(files: Recovered[]) {
  const byType: Partial<Record<Kind, number>> = {};
  let complete = 0;
  for (const f of files) {
    byType[f.type] = (byType[f.type] ?? 0) + 1;
    if (f.status === 'complete') complete++;
  }
  return { total: files.length, complete, truncated: files.length - complete, byType };
}

export const PREVIEWABLE: Kind[] = ['jpeg', 'png', 'gif'];

export const MIB = 1024 * 1024;

export function capsToBytes(mib: Partial<Record<Kind, number>>): Partial<Record<Kind, number>> {
  const out: Partial<Record<Kind, number>> = {};
  for (const [k, v] of Object.entries(mib)) if (v && v > 0 && Number.isFinite(v)) out[k as Kind] = Math.round(v * MIB);
  return out;
}

export function clampMiB(v: number): number {
  return Math.min(1024 * 1024, Math.max(1, Math.round(v)));
}

export function newestFirst(h: HistoryEntry[]): HistoryEntry[] {
  return [...h].reverse();
}

export function formatStamp(sec: number | null | undefined, local: boolean, locale: string, seconds = true): string {
  if (sec === null || sec === undefined) return '–';
  return new Date(sec * 1000).toLocaleString(locale, { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', second: seconds ? '2-digit' : undefined, timeZone: local ? 'UTC' : undefined });
}

export interface EntryFilter { query: string; confidence: Confidence | 'all'; overwrite: Overwrite | 'all'; folders: boolean; live?: boolean }

export function filterEntries(entries: FsEntry[], f: EntryFilter): FsEntry[] {
  const q = f.query.trim().toLowerCase();
  return entries.filter((e) => (f.folders || !e.dir)
    && (f.live || !e.live)
    && (f.confidence === 'all' || e.confidence === f.confidence)
    && (f.overwrite === 'all' || e.overwritten === f.overwrite)
    && (!q || (e.path ?? e.name).toLowerCase().includes(q)));
}

export function folderOf(e: { path: string | null; name: string }): string {
  if (!e.path) return '?';
  const i = e.path.lastIndexOf('/');
  return i <= 0 ? '/' : e.path.slice(0, i);
}

export function entryCounts(entries: FsEntry[]) {
  const c = { files: 0, high: 0, medium: 0, low: 0, overwritten: 0, live: 0 };
  for (const e of entries) {
    if (e.dir) continue;
    if (e.live) { c.live++; continue; }
    c.files++;
    c[e.confidence]++;
    if (e.overwritten !== 'none') c.overwritten++;
  }
  return c;
}

export function imagingSummary(r: { outcome: string; verified: boolean | null; bad: unknown[] }): 'ok' | 'warn' | 'error' {
  if (r.outcome === 'completed') return r.verified && !r.bad.length ? 'ok' : r.verified ? 'warn' : 'error';
  return r.outcome === 'cancelled' ? 'warn' : 'error';
}
