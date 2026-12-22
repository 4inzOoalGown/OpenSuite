import type { Bucket, Category, Config, Defaults, ProfileName, Stats, Summary, TestId, TestInfo } from './api';

export const ALL_TESTS: TestId[] = [
  'cpu.integer.single', 'cpu.integer.multi', 'cpu.float.single', 'cpu.float.multi',
  'cpu.compress.single', 'cpu.compress.multi', 'cpu.decompress.single', 'cpu.decompress.multi',
  'cpu.sha256.single', 'cpu.sha256.multi', 'cpu.blake3.single', 'cpu.blake3.multi',
  'memory.read', 'memory.write', 'memory.copy', 'memory.latency',
  'storage.seq_write', 'storage.seq_read', 'storage.rand_read', 'storage.rand_write',
  'memory.read_mt', 'memory.write_mt', 'memory.copy_mt', 'storage.rand_read_mt', 'storage.rand_write_mt',
];
export const isMt = (id: TestId) => id.endsWith('_mt');
export const inProfile = (id: TestId, p: ProfileName) => p !== 'quick' || !isMt(id);

export function initialTests(current: TestId[] | null, before: TestId[] | null): TestId[] {
  if (current) return current;
  if (!before || ALL_TESTS.filter((x) => !isMt(x)).every((x) => before.includes(x))) return ALL_TESTS;
  return before;
}
export const CATEGORIES: Category[] = ['cpu', 'memory', 'storage'];

export function parts(id: TestId): { cat: Category; kind: string; mode: 'single' | 'multi' | null } {
  const [cat, kind, mode] = id.split('.');
  return { cat: cat as Category, kind, mode: (mode as 'single' | 'multi') ?? null };
}

export const categoryOf = (id: TestId) => parts(id).cat;

const fmt = (locale: string, o: Intl.NumberFormatOptions, v: number) => new Intl.NumberFormat(locale, o).format(v).replace(/'/g, '’');

export function fmtNum(v: number | null | undefined, locale: string, digits?: number): string {
  if (v == null || !Number.isFinite(v)) return '–';
  const a = Math.abs(v);
  const d = digits ?? (a >= 1000 ? 0 : a >= 100 ? 1 : a >= 10 ? 2 : 3);
  return fmt(locale, { minimumFractionDigits: d, maximumFractionDigits: d }, v);
}

export const fmtInt = (v: number | null | undefined, locale: string) => (v == null || !Number.isFinite(v) ? '–' : fmt(locale, { maximumFractionDigits: 0 }, v));

export function fmtPct(v: number | null | undefined, locale: string, signed = false): string {
  if (v == null || !Number.isFinite(v)) return '–';
  const s = fmt(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1, signDisplay: signed ? 'exceptZero' : 'auto' }, v);
  return `${s} %`;
}

export function fmtCi(ci: [number, number] | null | undefined, locale: string): string {
  if (!ci || !ci.every(Number.isFinite)) return '–';
  const f = (v: number) => fmt(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1, signDisplay: 'exceptZero' }, v);
  return `${f(ci[0])} … ${f(ci[1])} %`;
}

export function fmtBytes(b: number | null | undefined, locale: string): string {
  if (b == null || !Number.isFinite(b)) return '–';
  const u = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  let i = 0;
  let v = b;
  while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
  const d = i === 0 ? 0 : v >= 100 ? 0 : 1;
  return `${fmt(locale, { minimumFractionDigits: d, maximumFractionDigits: d }, v)} ${u[i]}`;
}

export function fmtDuration(ms: number, locale: string): string {
  const s = ms / 1000;
  if (s < 60) return `${fmt(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 }, s)} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min ${Math.round(s - m * 60)} s`;
  return `${Math.floor(m / 60)} h ${m % 60} min`;
}

export function fmtDate(ms: number, locale: string): string {
  const d = new Date(ms);
  const date = new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(d);
  const time = new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false }).format(d);
  return `${date} ${time}`;
}

export function fmtTemp(c: number | null | undefined, locale: string): string {
  return c == null ? '–' : `${fmt(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 }, c)} °C`;
}

export function niceMax(v: number): number {
  if (!(v > 0) || !Number.isFinite(v)) return 1;
  const e = Math.pow(10, Math.floor(Math.log10(v)));
  for (const m of [1, 1.2, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10]) if (m * e >= v) return m * e;
  return 10 * e;
}

export function ticks(max: number, n = 4): number[] {
  return Array.from({ length: n + 1 }, (_, i) => (max * i) / n);
}

export function trendScale(points: { min: number; max: number }[]): [number, number] {
  const lo = Math.min(...points.map((p) => p.min));
  const hi = Math.max(...points.map((p) => p.max));
  if (!Number.isFinite(lo) || !Number.isFinite(hi)) return [0, 1];
  const pad = Math.max((hi - lo) * 0.1, Math.abs(hi) * 0.02, 1e-9);
  return [Math.max(0, lo - pad), hi + pad];
}

export function rowMax(...stats: (Stats | null | undefined)[]): number {
  return niceMax(Math.max(0, ...stats.filter(Boolean).map((s) => s!.max)));
}

export function percentile(sorted: number[], p: number): number {
  if (!sorted.length) return Number.NaN;
  const r = (p / 100) * (sorted.length - 1);
  const lo = Math.floor(r);
  const hi = Math.ceil(r);
  return sorted[lo] + (sorted[hi] - sorted[lo]) * (r - lo);
}

export function summarize(xs: number[]): Stats | null {
  const v = xs.filter(Number.isFinite);
  if (!v.length) return null;
  const n = v.length;
  const mean = v.reduce((a, b) => a + b, 0) / n;
  const stdev = n > 1 ? Math.sqrt(v.reduce((a, b) => a + (b - mean) ** 2, 0) / (n - 1)) : 0;
  const s = [...v].sort((a, b) => a - b);
  return { n, mean, min: s[0], max: s[n - 1], median: percentile(s, 50), stdev, cv_percent: mean ? (stdev / Math.abs(mean)) * 100 : 0 };
}

export function bucketPosition(hist: Bucket[], us: number): number {
  if (!hist.length) return 0;
  for (let i = 0; i < hist.length; i++) {
    const hi = hist[i].le_us < 0 ? Infinity : hist[i].le_us;
    if (us <= hi) {
      const lo = i === 0 ? hi / 2 : hist[i - 1].le_us;
      if (!Number.isFinite(hi)) return i + 0.5;
      const f = lo > 0 && hi > lo ? (Math.log(us) - Math.log(lo)) / (Math.log(hi) - Math.log(lo)) : 0.5;
      return i + Math.max(0, Math.min(1, f));
    }
  }
  return hist.length;
}

export function effectiveConfig(d: Defaults, profile: ProfileName, custom: CustomSettings, tests: TestId[], folder: string): Config {
  const base = profile === 'custom' ? null : d.profiles[profile];
  const st = profile === 'custom' ? null : d.storage[profile];
  const wantsStorage = tests.some((t) => categoryOf(t) === 'storage');
  const c: Config = {
    profile,
    tests: ALL_TESTS.filter((t) => tests.includes(t) && inProfile(t, profile)),
    repetitions: base?.repetitions ?? custom.repetitions,
    warmup: base?.warmup ?? custom.warmup,
    threads: base?.threads ?? custom.threads,
    memory_mib: base?.memory_mib ?? custom.memory_mib,
    temp_limit_c: custom.temp_limit_c,
    storage: wantsStorage && folder.trim()
      ? { folder: folder.trim(), file_mib: st?.file_mib ?? custom.file_mib, random_seconds: st?.random_seconds ?? custom.random_seconds, direct: custom.direct }
      : null,
  };
  return c;
}

export interface CustomSettings {
  repetitions: number;
  warmup: boolean;
  threads: number;
  memory_mib: number;
  file_mib: number;
  random_seconds: number;
  direct: boolean;
  temp_limit_c: number;
}

export const DEFAULT_CUSTOM: CustomSettings = {
  repetitions: 3, warmup: true, threads: 0, memory_mib: 256, file_mib: 256, random_seconds: 3, direct: true, temp_limit_c: 90,
};

export function clampNum(v: number, lo: number, hi: number, fallback: number): number {
  return Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : fallback;
}

export function filterRuns(runs: Summary[], q: string): Summary[] {
  const s = q.trim().toLowerCase();
  if (!s) return runs;
  return runs.filter((r) => [r.id, r.label ?? '', r.cpu_model, r.profile, r.outcome, r.methodology_version].some((x) => x.toLowerCase().includes(s)));
}

export function estimateSeconds(c: Config, tests: TestInfo[]): number {
  let s = 0;
  const runs = c.repetitions + (c.warmup ? 1 : 0);
  for (const t of c.tests) {
    const info = tests.find((x) => x.id === t);
    if (!info) continue;
    if (info.category === 'cpu') s += runs * 0.4;
    else if (info.category === 'memory') s += runs * (isMt(t) ? 1 : 0.6) + 0.5;
    else if (t.startsWith('storage.rand_')) s += c.repetitions * (c.storage?.random_seconds ?? 0);
    else s += c.repetitions * ((c.storage?.file_mib ?? 0) / 500);
  }
  return s;
}

export function csvDownload(name: string, content: string, mime: string) {
  const url = URL.createObjectURL(new Blob([content], { type: mime }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
