import type { Avail, Metric } from './api';

export const val = <T,>(a: Avail<T> | undefined): T | null => (a && a.state === 'available' ? a.value : null);

export function niceMax(v: number, floor: number): number {
  const m = Math.max(v, floor);
  const p = 10 ** Math.floor(Math.log10(m));
  for (const f of [1, 2, 2.5, 5, 10]) if (f * p >= m) return f * p;
  return 10 * p;
}

export function path(values: (number | null)[], max: number, w: number, h: number, slots: number): string {
  if (!values.length) return '';
  const dx = w / Math.max(1, slots - 1);
  const x0 = w - (values.length - 1) * dx;
  let out = '';
  let pen = false;
  values.forEach((v, i) => {
    if (v === null || !Number.isFinite(v)) { pen = false; return; }
    out += `${out ? ' ' : ''}${pen ? 'L' : 'M'}${(x0 + i * dx).toFixed(1)},${(h - (Math.max(0, Math.min(v, max)) / max) * h).toFixed(1)}`;
    pen = true;
  });
  return out;
}

export const FORMAT_CACHE_MAX = 64;
const numberFormats = new Map<string, Intl.NumberFormat>();
const dateFormats = new Map<string, Intl.DateTimeFormat>();

function cached<F>(cache: Map<string, F>, key: string, make: () => F): F {
  let f = cache.get(key);
  if (!f) {
    if (cache.size >= FORMAT_CACHE_MAX) cache.clear();
    f = make();
    cache.set(key, f);
  }
  return f;
}

export function numberFormat(locale: string, min: number | undefined, max: number | undefined): Intl.NumberFormat {
  return cached(numberFormats, `${locale}|${min ?? ''}|${max ?? ''}`, () => new Intl.NumberFormat(locale, { minimumFractionDigits: min, maximumFractionDigits: max }));
}

export const formatCacheSize = () => numberFormats.size + dateFormats.size;

const nf = (v: number, locale: string, d: number) => numberFormat(locale, d, d).format(v);

export function formatNumber(v: number, locale: string, maxDigits?: number): string {
  return numberFormat(locale, undefined, maxDigits).format(v);
}

export function formatRate(bps: number, locale: string): string {
  if (bps < 1000) return `${nf(bps, locale, 0)} B/s`;
  if (bps < 1e6) return `${nf(bps / 1e3, locale, 1)} kB/s`;
  if (bps < 1e9) return `${nf(bps / 1e6, locale, 1)} MB/s`;
  return `${nf(bps / 1e9, locale, 2)} GB/s`;
}

export function formatBytes(b: number, locale: string): string {
  return `${nf(b / 1e9, locale, 1)} GB`;
}

export function formatSize(b: number, locale: string): string {
  if (b < 1000) return `${nf(b, locale, 0)} B`;
  if (b < 1e6) return `${nf(b / 1e3, locale, 1)} kB`;
  if (b < 1e9) return `${nf(b / 1e6, locale, 1)} MB`;
  if (b < 1e12) return `${nf(b / 1e9, locale, 1)} GB`;
  return `${nf(b / 1e12, locale, 2)} TB`;
}

export function formatPct(v: number, locale: string): string {
  return `${nf(v, locale, 1)} %`;
}

export function formatMHz(mhz: number, locale: string): string {
  return mhz >= 1000 ? `${nf(mhz / 1000, locale, 2)} GHz` : `${nf(mhz, locale, 0)} MHz`;
}

export function formatTemp(c: number, locale: string): string {
  return `${nf(c, locale, 1)} °C`;
}

export function formatWatts(w: number, locale: string): string {
  return `${nf(w, locale, 1)} W`;
}

export function formatCount(n: number, locale: string): string {
  return numberFormat(locale, undefined, undefined).format(n);
}

export function formatTime(ms: number, locale: string): string {
  return cached(dateFormats, locale, () => new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' })).format(ms);
}

export function formatDuration(ms: number, locale: string): string {
  if (ms < 3_600_000) return `${nf(ms / 60_000, locale, ms % 60_000 ? 1 : 0)} min`;
  return `${nf(ms / 3_600_000, locale, ms % 3_600_000 ? 1 : 0)} h`;
}

export function formatUnit(v: number, unit: string, locale: string): string {
  switch (unit) {
    case '%': return formatPct(v, locale);
    case 'MHz': return formatMHz(v, locale);
    case '°C': return formatTemp(v, locale);
    case 'W': return formatWatts(v, locale);
    case 'B': return formatSize(v, locale);
    case 'B/s': return formatRate(v, locale);
    default: return `${nf(v, locale, 1)} ${unit}`.trim();
  }
}

export function visibleRange(scrollTop: number, height: number, rowH: number, count: number, overscan = 6): { start: number; end: number } {
  const start = Math.min(count, Math.max(0, Math.floor(scrollTop / rowH) - overscan));
  const end = Math.min(count, Math.ceil((scrollTop + height) / rowH) + overscan);
  return { start, end: Math.max(start, end) };
}

export const METRICS: Record<Metric, { unit: string; below: boolean; max: number }> = {
  cpu: { unit: '%', below: false, max: 100 },
  memory: { unit: '%', below: false, max: 100 },
  swap: { unit: '%', below: false, max: 100 },
  temperature: { unit: '°C', below: false, max: 150 },
  cpu_temperature: { unit: '°C', below: false, max: 150 },
  disk_free: { unit: '%', below: true, max: 100 },
  gpu_util: { unit: '%', below: false, max: 100 },
  gpu_temperature: { unit: '°C', below: false, max: 150 },
};

export function nextRuleId(rules: { id: number }[]): number {
  return rules.reduce((m, r) => Math.max(m, r.id), 0) + 1;
}

export const CHARTS = ['cpu', 'mem', 'disk', 'net', 'gpu', 'cores', 'sensors'] as const;
export type ChartId = (typeof CHARTS)[number];

export function parseCharts(s: string | null): Set<ChartId> {
  if (s === null) return new Set(CHARTS);
  return new Set(s.split(',').filter((x): x is ChartId => (CHARTS as readonly string[]).includes(x)));
}

export function appendBounded<T>(list: T[], fresh: T[], max: number): T[] {
  if (!fresh.length) return list;
  const keep = Math.max(0, max - fresh.length);
  const head = keep === 0 ? [] : list.slice(-keep);
  return head.concat(fresh.length > max ? fresh.slice(-max) : fresh);
}

export const HISTORY_OPTIONS = [600, 1800, 3600, 7200, 14400] as const;
export const BACKGROUND_MS = 5000;

export interface PollPlan { samplesMs: number | null; alertsMs: number; processesMs: number | null }

export function pollPlan(hidden: boolean, paused: boolean, interval: number): PollPlan {
  if (hidden) return { samplesMs: null, alertsMs: BACKGROUND_MS, processesMs: null };
  return { samplesMs: paused ? null : Math.min(interval, 500), alertsMs: 1000, processesMs: 1000 };
}
