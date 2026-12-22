import type { Avail, Device, Level, Partition, SmartAttribute } from './api';

export function val<T>(a: Avail<T> | undefined): T | null {
  return a && a.state === 'available' ? a.value : null;
}

const nf = (v: number, d: number, locale: string) => v.toLocaleString(locale, { minimumFractionDigits: d, maximumFractionDigits: d });

export function formatBytes(n: number | null | undefined, locale: string): string {
  if (n === null || n === undefined) return '–';
  if (n < 1e3) return `${nf(n, 0, locale)} B`;
  if (n < 1e6) return `${nf(n / 1e3, 1, locale)} kB`;
  if (n < 1e9) return `${nf(n / 1e6, 1, locale)} MB`;
  if (n < 1e12) return `${nf(n / 1e9, 1, locale)} GB`;
  return `${nf(n / 1e12, 2, locale)} TB`;
}

export function formatCount(n: number, locale: string): string {
  return n.toLocaleString(locale, { maximumFractionDigits: 0 });
}

export function formatTemp(c: number, locale: string): string {
  return `${nf(c, 1, locale)} °C`;
}

export function formatTime(sec: number, locale: string, seconds = false): string {
  return new Date(sec * 1000).toLocaleString(locale, { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', ...(seconds ? { second: '2-digit' } : {}) });
}

export function percent(part: number, whole: number): number {
  return whole > 0 ? Math.min(100, Math.max(0, (part / whole) * 100)) : 0;
}

export interface Segment {
  type: 'partition' | 'free' | 'whole';
  start: number;
  size: number;
  partition?: Partition;
  index?: number;
}

export const MIN_GAP = 1024 * 1024;

export function segments(d: Device): Segment[] {
  if (!d.partitions.length) {
    return d.size > 0 ? [{ type: d.mounts.length ? 'whole' : 'free', start: 0, size: d.size }] : [];
  }
  const parts = [...d.partitions].sort((a, b) => a.start - b.start);
  const out: Segment[] = [];
  let pos = 0;
  parts.forEach((p, index) => {
    if (p.start - pos > MIN_GAP) out.push({ type: 'free', start: pos, size: p.start - pos });
    out.push({ type: 'partition', start: p.start, size: p.size, partition: p, index });
    pos = Math.max(pos, p.start + p.size);
  });
  if (d.size - pos > MIN_GAP) out.push({ type: 'free', start: pos, size: d.size - pos });
  return out;
}

export function unallocated(d: Device): number {
  return segments(d).filter((s) => s.type === 'free').reduce((n, s) => n + s.size, 0);
}

export const CRITICAL_BITS = ['spare', 'temperature', 'reliability', 'readOnly', 'backup', 'pmr'] as const;

export function criticalWarnings(v: number): (typeof CRITICAL_BITS)[number][] {
  return CRITICAL_BITS.filter((_, i) => (v >> i) & 1);
}

export type SmartState = 'ok' | 'failing' | 'failedBefore' | 'unknown';

export function smartState(a: SmartAttribute): SmartState {
  const t = val(a.threshold);
  if (t === null) return 'unknown';
  if (t === 0) return 'ok';
  if (a.current <= t) return 'failing';
  if (a.worst <= t) return 'failedBefore';
  return 'ok';
}

export function mediaKind(d: Device): 'ssd' | 'hdd' | null {
  const r = val(d.rotational);
  return r === null ? null : r ? 'hdd' : 'ssd';
}

export function deviceTitle(d: Device): string {
  return val(d.model) ?? d.name;
}

export function deviceKey(d: Device): string {
  const s = val(d.serial);
  return s ? `${d.name}#${s}` : d.name;
}

export interface Point { at: number; value: number | null }

export function reportName(format: 'json' | 'csv' | 'text' | 'html', at: Date = new Date()): string {
  const stamp = at.toISOString().slice(0, 19).replace(/[:T]/g, '-');
  return `opendisk-report-${stamp}.${format === 'text' ? 'txt' : format}`;
}

export const MIME = { json: 'application/json', csv: 'text/csv', text: 'text/plain', html: 'text/html' } as const;

export function assessed(d: Device): Level {
  return d.assessment?.level ?? 'not_assessable';
}

export interface SensorRow { device: Device; label: string; current: number; origin: string; location: string; primary: boolean }

export function sensorRows(devices: Device[]): SensorRow[] {
  return devices.flatMap((d) => d.health.sensors.map((s, i) => ({ device: d, label: s.label, current: s.current_c, origin: s.origin, location: s.location, primary: i === 0 })));
}

export function matches(q: string, ...fields: (string | null | undefined)[]): boolean {
  const n = q.trim().toLowerCase();
  return !n || fields.some((f) => f && f.toLowerCase().includes(n));
}
