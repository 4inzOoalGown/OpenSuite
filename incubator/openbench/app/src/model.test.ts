import { describe, expect, it } from 'vitest';
import type { Defaults, Summary } from './api';
import { ALL_TESTS, bucketPosition, DEFAULT_CUSTOM, effectiveConfig, filterRuns, fmtBytes, fmtCi, fmtDate, fmtDuration, fmtNum, fmtPct, initialTests, isMt, niceMax, parts, percentile, rowMax, summarize, ticks, trendScale } from './model';

describe('formatting', () => {
  it('formats numbers with locale grouping and adaptive digits', () => {
    expect(fmtNum(1234.56, 'en-GB')).toBe('1,235');
    expect(fmtNum(1234.56, 'de-CH')).toBe('1’235');
    expect(fmtNum(123.456, 'en-GB')).toBe('123.5');
    expect(fmtNum(12.3456, 'de-CH')).toBe('12.35');
    expect(fmtNum(1.23456, 'en-GB')).toBe('1.235');
    expect(fmtNum(1234.5, 'de-CH', 2)).toBe('1’234.50');
    expect(fmtNum(null, 'en-GB')).toBe('–');
    expect(fmtNum(Number.NaN, 'en-GB')).toBe('–');
  });
  it('formats percent, bytes, durations and dates', () => {
    expect(fmtPct(3.14159, 'en-GB')).toBe('3.1 %');
    expect(fmtPct(-2.5, 'en-GB', true)).toBe('-2.5 %');
    expect(fmtPct(2.5, 'en-GB', true)).toBe('+2.5 %');
    expect(fmtCi([-1.25, 8.5], 'en-GB')).toBe('-1.3 … +8.5 %');
    expect(fmtCi([1234.5, 2000], 'de-CH')).toBe('+1’234.5 … +2’000.0 %');
    expect(fmtCi(null, 'en-GB')).toBe('–');
    expect(fmtBytes(16 * 1024 ** 3, 'en-GB')).toBe('16.0 GiB');
    expect(fmtBytes(1536, 'de-CH')).toBe('1.5 KiB');
    expect(fmtDuration(32_700, 'en-GB')).toBe('32.7 s');
    expect(fmtDuration(125_000, 'en-GB')).toBe('2 min 5 s');
    const d = new Date(2026, 11, 3, 14, 5, 9).getTime();
    expect(fmtDate(d, 'de-CH')).toBe('03.12.2026 14:05:09');
    expect(fmtDate(d, 'en-GB')).toBe('03/12/2026 14:05:09');
  });
});

describe('statistics', () => {
  it('matches the core definitions (sample stdev, CV in percent)', () => {
    const s = summarize([2, 4, 4, 4, 5, 5, 7, 9])!;
    expect(s.mean).toBe(5);
    expect(s.stdev).toBeCloseTo(Math.sqrt(32 / 7), 12);
    expect(s.cv_percent).toBeCloseTo((Math.sqrt(32 / 7) / 5) * 100, 12);
    expect(s.median).toBe(4.5);
    expect(summarize([3])!.stdev).toBe(0);
    expect(summarize([])).toBeNull();
    expect(percentile([1, 2, 3, 4], 50)).toBe(2.5);
  });
  it('chooses readable chart scales', () => {
    expect(niceMax(44.3)).toBe(50);
    expect(niceMax(111.5)).toBe(120);
    expect(niceMax(0.0123)).toBeCloseTo(0.015, 10);
    expect(niceMax(0)).toBe(1);
    expect(ticks(100, 4)).toEqual([0, 25, 50, 75, 100]);
    expect(rowMax({ n: 1, mean: 9, min: 9, max: 9, median: 9, stdev: 0, cv_percent: 0 }, null)).toBe(10);
  });
  it('scales trend charts around the values', () => {
    const [lo, hi] = trendScale([{ min: 95, max: 100 }, { min: 98, max: 105 }]);
    expect(lo).toBeLessThan(95);
    expect(lo).toBeGreaterThan(80);
    expect(hi).toBeGreaterThan(105);
    expect(trendScale([{ min: 0, max: 0 }])[0]).toBe(0);
    expect(trendScale([])).toEqual([0, 1]);
  });
  it('places percentiles inside the log-scale histogram', () => {
    const h = [{ le_us: 50, count: 1 }, { le_us: 100, count: 5 }, { le_us: 200, count: 2 }, { le_us: -1, count: 0 }];
    expect(bucketPosition(h, 100)).toBe(2);
    expect(bucketPosition(h, 75)).toBeGreaterThan(1);
    expect(bucketPosition(h, 75)).toBeLessThan(2);
    expect(bucketPosition(h, 5000)).toBe(3.5);
  });
});

const defaults = {
  profiles: {
    quick: { profile: 'quick', tests: ALL_TESTS, repetitions: 3, warmup: true, threads: 0, memory_mib: 256, storage: null, temp_limit_c: 90 },
    standard: { profile: 'standard', tests: ALL_TESTS, repetitions: 5, warmup: true, threads: 0, memory_mib: 256, storage: null, temp_limit_c: 90 },
  },
  storage: { quick: { file_mib: 256, random_seconds: 3 }, standard: { file_mib: 1024, random_seconds: 10 } },
} as unknown as Defaults;

describe('configuration', () => {
  it('uses fixed profile values and the chosen tests in canonical order', () => {
    const c = effectiveConfig(defaults, 'standard', { ...DEFAULT_CUSTOM, repetitions: 9 }, ['storage.seq_read', 'cpu.integer.single'], '/data');
    expect(c.repetitions).toBe(5);
    expect(c.tests).toEqual(['cpu.integer.single', 'storage.seq_read']);
    expect(c.storage).toEqual({ folder: '/data', file_mib: 1024, random_seconds: 10, direct: true });
  });
  it('uses custom values and drops storage without storage tests', () => {
    const c = effectiveConfig(defaults, 'custom', { ...DEFAULT_CUSTOM, repetitions: 7, direct: false, temp_limit_c: 80 }, ['memory.read'], '/data');
    expect(c.repetitions).toBe(7);
    expect(c.temp_limit_c).toBe(80);
    expect(c.storage).toBeNull();
  });
  it('leaves the tests with several threads out of the quick profile', () => {
    expect(effectiveConfig(defaults, 'quick', DEFAULT_CUSTOM, ALL_TESTS, '/data').tests).toHaveLength(20);
    expect(effectiveConfig(defaults, 'standard', DEFAULT_CUSTOM, ALL_TESTS, '/data').tests).toHaveLength(25);
    expect(effectiveConfig(defaults, 'custom', DEFAULT_CUSTOM, ['memory.read_mt'], '').tests).toEqual(['memory.read_mt']);
  });
  it('takes over a saved test selection', () => {
    const old = ALL_TESTS.filter((x) => !isMt(x));
    expect(initialTests(null, null)).toEqual(ALL_TESTS);
    expect(initialTests(null, old)).toEqual(ALL_TESTS);
    expect(initialTests(null, ['memory.read'])).toEqual(['memory.read']);
    expect(initialTests(old, null)).toEqual(old);
  });
  it('splits test ids', () => {
    expect(parts('cpu.sha256.multi')).toEqual({ cat: 'cpu', kind: 'sha256', mode: 'multi' });
    expect(parts('storage.rand_read')).toEqual({ cat: 'storage', kind: 'rand_read', mode: null });
  });
  it('filters the history', () => {
    const runs = [{ id: 'a', label: 'Laptop on battery', cpu_model: 'Ryzen', profile: 'quick', outcome: 'completed', methodology_version: '1.0' }, { id: 'b', label: null, cpu_model: 'Xeon', profile: 'standard', outcome: 'cancelled', methodology_version: '1.0' }] as Summary[];
    expect(filterRuns(runs, 'battery').map((r) => r.id)).toEqual(['a']);
    expect(filterRuns(runs, 'XEON').map((r) => r.id)).toEqual(['b']);
    expect(filterRuns(runs, ' ')).toHaveLength(2);
  });
});
