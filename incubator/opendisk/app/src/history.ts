import type { DeviceSnapshot, Snapshot } from './api';
import type { Point } from './model';

export const DAY = 86_400;
export const PERIODS = ['7d', '30d', '1y', 'all'] as const;
export type Period = (typeof PERIODS)[number];
const DAYS: Record<Exclude<Period, 'all'>, number> = { '7d': 7, '30d': 30, '1y': 365 };
const MIN_INTERVAL = 0.8 * DAY;

export function domain(period: Period, first: number, now: number): [number, number] {
  return [period === 'all' ? Math.min(first, now - DAY) : now - DAYS[period] * DAY, now];
}

export function gapLimit(span: number): number {
  return Math.max(2 * DAY, span / 25);
}

export function points(history: Snapshot[], key: string, pick: (d: DeviceSnapshot) => number | null | undefined, from: number, to: number): Point[] {
  return history
    .filter((h) => h.at >= from && h.at <= to)
    .map((h) => {
      const d = h.devices.find((x) => x.key === key);
      return { at: h.at, value: (d && pick(d)) ?? null };
    })
    .sort((a, b) => a.at - b.at);
}

export interface Reading { at: number; value: number }

export function runs(list: Point[], limit: number): { runs: Reading[][]; gaps: [number, number][] } {
  const out: Reading[][] = [];
  const gaps: [number, number][] = [];
  let last: Reading | null = null;
  let broken = false;
  for (const p of list) {
    if (p.value === null) { broken = true; continue; }
    const r = { at: p.at, value: p.value };
    if (last && !broken && r.at - last.at <= limit) out[out.length - 1].push(r);
    else {
      if (last) gaps.push([last.at, r.at]);
      out.push([r]);
    }
    last = r;
    broken = false;
  }
  return { runs: out, gaps };
}

export interface Bar { from: number; to: number; value: number }

export function writtenPerDay(list: Point[], limit: number): { bars: Bar[]; gaps: [number, number][]; average: number | null; days: number } {
  const bars: Bar[] = [];
  const gaps: [number, number][] = [];
  let anchor: Reading | null = null;
  let last: Reading | null = null;
  let bytes = 0;
  let seconds = 0;
  for (const p of list) {
    if (p.value === null) continue;
    const r = { at: p.at, value: p.value };
    if (!last || !anchor || r.value < last.value) { anchor = r; last = r; continue; }
    bytes += r.value - last.value;
    seconds += r.at - last.at;
    last = r;
    const span = r.at - anchor.at;
    if (span < MIN_INTERVAL) continue;
    if (span > limit) gaps.push([anchor.at, r.at]);
    else bars.push({ from: anchor.at, to: r.at, value: ((r.value - anchor.value) / span) * DAY });
    anchor = r;
  }
  return { bars, gaps, average: seconds >= MIN_INTERVAL ? (bytes / seconds) * DAY : null, days: seconds / DAY };
}

export type Scale = 'percent' | 'count' | 'fit';

export function yRange(values: number[], scale: Scale): [number, number] {
  const lo = Math.min(...values);
  const hi = Math.max(...values);
  if (scale === 'percent') return [0, Math.max(100, hi)];
  if (scale === 'count') return [0, Math.max(1, hi)];
  return lo === hi ? [lo - 1, hi + 1] : [lo, hi];
}

export function nearest<T extends { at: number }>(list: T[], at: number): T | null {
  return list.reduce<T | null>((best, p) => (!best || Math.abs(p.at - at) < Math.abs(best.at - at) ? p : best), null);
}
