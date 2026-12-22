import { describe, expect, it } from 'vitest';
import { appendBounded, BACKGROUND_MS, CHARTS, FORMAT_CACHE_MAX, formatCacheSize, formatCount, formatMHz, formatNumber, formatPct, formatRate, formatSize, formatTime, formatUnit, HISTORY_OPTIONS, nextRuleId, niceMax, numberFormat, parseCharts, path, pollPlan, val, visibleRange } from './model';

describe('model', () => {
  it('rounds axis maxima up', () => {
    expect(niceMax(0, 1e6)).toBe(1e6);
    expect(niceMax(3.2e6, 1e6)).toBe(5e6);
    expect(niceMax(100, 100)).toBe(100);
  });
  it('draws the newest value at the right edge and breaks lines at gaps', () => {
    expect(path([0, 50, 100], 100, 100, 10, 3)).toBe('M0.0,10.0 L50.0,5.0 L100.0,0.0');
    expect(path([20], 100, 100, 10, 3)).toBe('M100.0,8.0');
    expect(path([0, null, 100], 100, 100, 10, 3)).toBe('M0.0,10.0 M100.0,0.0');
    expect(path([], 100, 100, 10, 3)).toBe('');
  });
  it('formats rates, sizes and clocks with Swiss separators', () => {
    expect(formatRate(1_234_567, 'de-CH')).toBe('1.2 MB/s');
    expect(formatRate(999, 'en-GB')).toBe('999 B/s');
    expect(formatSize(1_234_567_890_123, 'de-CH')).toBe('1.23 TB');
    expect(formatSize(1234.5, 'de-CH')).toBe('1.2 kB');
    expect(formatMHz(2300, 'de-CH')).toBe('2.30 GHz');
    expect(formatMHz(800, 'en-GB')).toBe('800 MHz');
    expect(formatUnit(1234.5, 'B/s', 'de-CH')).toBe('1.2 kB/s');
    expect(formatUnit(55.25, '°C', 'en-GB')).toBe('55.3 °C');
    expect(formatUnit(12345, 'x', 'de-CH')).toMatch(/^12['’]345\.0 x$/);
  });
  it('writes Swiss dates', () => {
    const d = new Date(2026, 11, 3, 9, 5, 7).getTime();
    expect(formatTime(d, 'de-CH')).toBe('03.12.2026, 09:05:07');
    expect(formatTime(d, 'en-GB')).toBe('03/12/2026, 09:05:07');
  });
  it('renders only the visible process rows', () => {
    expect(visibleRange(0, 280, 28, 1000, 0)).toEqual({ start: 0, end: 10 });
    expect(visibleRange(2800, 280, 28, 1000, 5)).toEqual({ start: 95, end: 115 });
    expect(visibleRange(0, 280, 28, 3)).toEqual({ start: 0, end: 3 });
    expect(visibleRange(99999, 280, 28, 10, 2)).toEqual({ start: 10, end: 10 });
  });
  it('remembers chart visibility and picks rule ids', () => {
    expect([...parseCharts(null)]).toEqual([...CHARTS]);
    expect([...parseCharts('cpu,bogus,net')]).toEqual(['cpu', 'net']);
    expect(parseCharts('').size).toBe(0);
    expect(nextRuleId([{ id: 4 }, { id: 2 }])).toBe(5);
    expect(nextRuleId([])).toBe(1);
    expect(val({ state: 'available', value: 3 })).toBe(3);
    expect(val({ state: 'unavailable', code: 'x', reason: 'y' })).toBeNull();
  });
});

describe('bounded buffers and background polling', () => {
  it('keeps at most the newest samples', () => {
    let l: number[] = [];
    for (let i = 0; i < 1000; i++) {
      l = appendBounded(l, [i, i + 0.5], 120);
      expect(l.length).toBeLessThanOrEqual(120);
    }
    expect(l[0]).toBe(940);
    expect(l[119]).toBe(999.5);
    expect(appendBounded([1, 2], [], 120)).toEqual([1, 2]);
    expect(appendBounded([1, 2], [3, 4, 5, 6], 3)).toEqual([4, 5, 6]);
    expect(appendBounded([1, 2, 3], [4], 3)).toEqual([2, 3, 4]);
  });
  it('stops sample and process polling while hidden and slows alert polling', () => {
    expect(pollPlan(false, false, 1000)).toEqual({ samplesMs: 500, alertsMs: 1000, processesMs: 1000 });
    expect(pollPlan(false, false, 250).samplesMs).toBe(250);
    expect(pollPlan(false, true, 1000).samplesMs).toBeNull();
    expect(pollPlan(true, false, 1000)).toEqual({ samplesMs: null, alertsMs: BACKGROUND_MS, processesMs: null });
  });
  it('offers history sizes within the service limits', () => {
    expect(Math.min(...HISTORY_OPTIONS)).toBeGreaterThanOrEqual(60);
    expect(Math.max(...HISTORY_OPTIONS)).toBeLessThanOrEqual(36000);
    expect(HISTORY_OPTIONS).toContain(3600);
  });
});

describe('locale formatters are reused', () => {
  it('returns the same formatter for the same locale and digits', () => {
    expect(numberFormat('de-CH', 1, 1)).toBe(numberFormat('de-CH', 1, 1));
    expect(numberFormat('de-CH', 1, 1)).not.toBe(numberFormat('en-GB', 1, 1));
  });
  it('formats like toLocaleString', () => {
    for (const [v, d] of [[1234.567, 1], [0.25, undefined], [98765.4321, 2], [3, undefined]] as const) {
      for (const l of ['de-CH', 'en-GB']) expect(formatNumber(v, l, d)).toBe(v.toLocaleString(l, { maximumFractionDigits: d }));
    }
    expect(formatCount(1234567, 'de-CH')).toBe((1234567).toLocaleString('de-CH'));
    expect(formatPct(12.345, 'en-GB')).toBe('12.3 %');
  });
  it('keeps the cache bounded while formatting many values', () => {
    for (let i = 0; i < 20000; i++) {
      formatPct(i / 7, i % 2 ? 'de-CH' : 'en-GB');
      formatRate(i * 1234, 'de-CH');
      formatNumber(i / 3, 'en-GB', i % 4);
      formatTime(i * 1000, 'de-CH');
    }
    expect(formatCacheSize()).toBeLessThanOrEqual(24);
    for (let d = 0; d < 3 * FORMAT_CACHE_MAX; d++) numberFormat('en-GB', 0, d % 21);
    for (let d = 0; d < 3 * FORMAT_CACHE_MAX; d++) numberFormat(`en-GB-u-nu-latn-x-${d}`, 0, 0);
    expect(formatCacheSize()).toBeLessThanOrEqual(2 * FORMAT_CACHE_MAX);
  });
  it('no view formats numbers through a new Intl object per call', () => {
    const files = import.meta.glob<string>(['./*.ts', './*.tsx', '!./*.test.ts', '!./*.d.ts'], { query: '?raw', import: 'default', eager: true });
    expect(Object.keys(files)).toContain('./views.tsx');
    for (const [f, src] of Object.entries(files)) {
      expect(src, f).not.toMatch(/\.toLocale(String|DateString|TimeString)\(/);
      if (f !== './model.ts') expect(src, f).not.toMatch(/new Intl\./);
    }
  });
});
