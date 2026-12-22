import { KINDS } from './api';
import type { Confidence, FsEntry, HistoryEntry, Integrity, Kind, Overwrite, Progress, Recovered, Status } from './api';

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

export const SIZE_BANDS = ['tiny', 'small', 'medium', 'large'] as const;
export type SizeBand = (typeof SIZE_BANDS)[number];

export function sizeBand(n: number): SizeBand {
  if (n < 100 * 1024) return 'tiny';
  if (n < 1024 * 1024) return 'small';
  return n < 20 * 1024 * 1024 ? 'medium' : 'large';
}

const fits = (e: { integrity?: Integrity | null }, bytes: number, size?: SizeBand | 'all', integrity?: Integrity | 'all') =>
  (!size || size === 'all' || sizeBand(bytes) === size) && (!integrity || integrity === 'all' || e.integrity === integrity);

export function filterFiles(files: Recovered[], type: TypeFilter, status: StatusFilter, size?: SizeBand | 'all', integrity?: Integrity | 'all'): Recovered[] {
  return files.filter((f) => (type === 'all' || f.type === type) && (status === 'all' || f.status === status) && fits(f, f.length, size, integrity));
}

export function countIntegrity(list: { integrity?: Integrity | null }[]): Partial<Record<Integrity, number>> {
  const out: Partial<Record<Integrity, number>> = {};
  for (const x of list) if (x.integrity) out[x.integrity] = (out[x.integrity] ?? 0) + 1;
  return out;
}

export function toggleAll<T>(checked: Set<T>, shown: T[], on: boolean): Set<T> {
  const n = new Set(checked);
  for (const x of shown) if (on) n.add(x); else n.delete(x);
  return n;
}

const FIRST_KINDS: Kind[] = ['jpeg', 'png', 'gif', 'pdf', 'zip', 'bmp', 'wav'];
const FROM_ZIP: Kind[] = ['docx', 'xlsx', 'pptx', 'odt', 'epub'];

// saved choice from a version that knew fewer types
export function migrateKinds(saved: Kind[] | null, known: Kind[] | null): Kind[] {
  if (!saved) return KINDS;
  const old = known ?? FIRST_KINDS;
  const all = old.every((k) => saved.includes(k));
  return KINDS.filter((k) => saved.includes(k) || (!old.includes(k) && (all || (saved.includes('zip') && FROM_ZIP.includes(k)))));
}

export function formatClock(ms: number): string {
  const s = Math.round(ms / 1000);
  const two = (n: number) => String(n).padStart(2, '0');
  const h = Math.floor(s / 3600);
  return `${h ? `${h}:${two(Math.floor((s % 3600) / 60))}` : Math.floor(s / 60)}:${two(s % 60)}`;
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

export interface EntryFilter { query: string; confidence: Confidence | 'all'; overwrite: Overwrite | 'all'; folders: boolean; live?: boolean; type?: string; size?: SizeBand | 'all'; integrity?: Integrity | 'all'; from?: string; to?: string }

export function extOf(name: string): string {
  const m = /^.+\.([A-Za-z0-9]{1,10})$/.exec(name);
  return m ? m[1].toLowerCase() : '';
}

export function extCounts(entries: FsEntry[], max = 60): [string, number][] {
  const c = new Map<string, number>();
  for (const e of entries) if (!e.dir) c.set(extOf(e.name), (c.get(extOf(e.name)) ?? 0) + 1);
  return [...c].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).slice(0, max);
}

export function dayOf(sec: number, local: boolean): string {
  const d = new Date(sec * 1000);
  const two = (n: number) => String(n).padStart(2, '0');
  return local ? `${d.getUTCFullYear()}-${two(d.getUTCMonth() + 1)}-${two(d.getUTCDate())}` : `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
}

function inDays(e: FsEntry, from?: string, to?: string): boolean {
  if (!from && !to) return true;
  if (e.modified === null) return false;
  const day = dayOf(e.modified, e.local_time);
  return (!from || day >= from) && (!to || day <= to);
}

export function filterEntries(entries: FsEntry[], f: EntryFilter): FsEntry[] {
  const q = f.query.trim().toLowerCase();
  return entries.filter((e) => (f.folders || !e.dir)
    && (f.live || !e.live)
    && (f.confidence === 'all' || e.confidence === f.confidence)
    && (f.overwrite === 'all' || e.overwritten === f.overwrite)
    && (f.type === undefined || f.type === 'all' || (!e.dir && extOf(e.name) === f.type))
    && (!e.dir || !f.size || f.size === 'all')
    && fits(e, e.size, f.size, f.integrity)
    && inDays(e, f.from, f.to)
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
