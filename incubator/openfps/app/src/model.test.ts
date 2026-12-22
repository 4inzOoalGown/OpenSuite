import { describe, expect, it } from 'vitest';
import type { Summary } from './api';
import { decimate, filterSessions, fmtBytes, fmtClock, fmtDate, fmtDuration, fmtNumber, fmtOpt, isEditable, longest, nextSort, niceMax, percentileOf, sortSessions, windowAround } from './model';

const sum = (o: Partial<Summary>): Summary => ({
  id: 1, name: 'Run', app: 'game.exe', source: 'presentmon_csv', source_detail: '', started_ms: 0, duration_ms: 1000, frames: 60,
  avg_fps: 60, low1_fps: 50, low01_fps: 40, stutters: 0, synthetic: false, sampled: false, notes: '', ...o,
} as Summary);

describe('formats', () => {
  it('formats numbers for de-CH and en-GB', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2)).toBe('1,234.50');
    expect(fmtOpt(null, 'de-CH')).toBe('–');
    expect(fmtOpt(Number.NaN, 'de-CH')).toBe('–');
    expect(fmtBytes(512, 'en-GB')).toBe('512 B');
    expect(fmtBytes(8 * 1024 ** 3, 'de-CH')).toBe('8.0 GiB');
  });

  it('formats dates and durations', () => {
    const ms = new Date(2026, 11, 3, 9, 5).getTime();
    expect(fmtDate(ms, 'de-CH')).toBe('03.12.2026 09:05');
    expect(fmtDate(ms, 'en-GB')).toBe('03/12/2026 09:05');
    expect(fmtDuration(12_345, 'de-CH')).toBe('12.3 s');
    expect(fmtDuration(125_000, 'en-GB')).toBe('2:05 min');
    expect(fmtDuration(3_725_000, 'en-GB')).toBe('1:02:05 h');
    expect(fmtClock(65_900)).toBe('01:05');
  });
});

describe('graph helpers', () => {
  it('decimates 100k frames to min/max/avg buckets without losing spikes', () => {
    const ft = new Float32Array(100_000).fill(16);
    ft[54_321] = 250;
    ft[7] = 2;
    const t0 = performance.now();
    const b = decimate(ft, 1000);
    const ms = performance.now() - t0;
    expect(b.count).toBe(1000);
    expect(Math.max(...b.max)).toBe(250);
    expect(Math.min(...b.min)).toBe(2);
    expect(b.max[543]).toBe(250);
    expect(b.avg[1]).toBe(16);
    expect(ms).toBeLessThan(200);
  });

  it('handles fewer frames than buckets and empty input', () => {
    expect(decimate([1, 2, 3], 10).count).toBe(3);
    expect(decimate([], 10).count).toBe(0);
  });

  it('uses nearest-rank percentiles', () => {
    const v = Array.from({ length: 1000 }, (_, i) => i + 1);
    expect(percentileOf(v, 99)).toBe(990);
    expect(percentileOf(v, 99.9)).toBe(999);
    expect(percentileOf(v, 100)).toBe(1000);
    expect(percentileOf([5], 50)).toBe(5);
    expect(percentileOf([], 50)).toBe(0);
  });

  it('rounds the y axis to readable steps', () => {
    expect(niceMax(14)).toBe(16.7);
    expect(niceMax(30)).toBe(33.3);
    expect(niceMax(0)).toBe(10);
    expect(niceMax(1700)).toBe(2000);
  });
});

describe('history list', () => {
  const list = [
    sum({ id: 1, name: 'Cyberpunk high', app: 'Cyberpunk2077.exe', avg_fps: 72 }),
    sum({ id: 2, name: 'Mango run', app: 'vkcube', source: 'mangohud_csv', avg_fps: 140, notes: 'driver 550' }),
    sum({ id: 3, name: 'synthetic', app: 'Synthetic', source: 'synthetic', avg_fps: 60 }),
  ];

  it('filters by words and source', () => {
    expect(filterSessions(list, 'cyber high', '').map((s) => s.id)).toEqual([1]);
    expect(filterSessions(list, 'driver', '').map((s) => s.id)).toEqual([2]);
    expect(filterSessions(list, '', 'mangohud').map((s) => s.id)).toEqual([2]);
    expect(filterSessions(list, '', 'presentmon').map((s) => s.id)).toEqual([1]);
  });

  it('sorts and toggles direction', () => {
    expect(sortSessions(list, { key: 'avg_fps', dir: -1 }).map((s) => s.id)).toEqual([2, 1, 3]);
    expect(sortSessions(list, { key: 'name', dir: 1 }).map((s) => s.id)).toEqual([1, 2, 3]);
    expect(nextSort({ key: 'avg_fps', dir: -1 }, 'avg_fps')).toEqual({ key: 'avg_fps', dir: 1 });
    expect(nextSort({ key: 'avg_fps', dir: -1 }, 'name')).toEqual({ key: 'name', dir: 1 });
    expect(nextSort({ key: 'name', dir: 1 }, 'frames')).toEqual({ key: 'frames', dir: -1 });
  });

  it('detects editable elements', () => {
    expect(isEditable(null)).toBe(false);
    expect(isEditable({ tagName: 'INPUT' } as Element)).toBe(true);
    expect(isEditable({ tagName: 'DIV', isContentEditable: false } as unknown as Element)).toBe(false);
  });

  it('cuts a window around a frame and keeps the longest stutters in time order', () => {
    const ft = Array.from({ length: 100 }, () => 10);
    expect(windowAround(ft, 51, 100)).toEqual({ from: 40, to: 61, startMs: 400 });
    expect(windowAround(ft, 1, 100)).toEqual({ from: 0, to: 11, startMs: 0 });
    expect(windowAround(ft, 100, 100)).toEqual({ from: 89, to: 100, startMs: 890 });
    const l = [{ frame: 1, ms: 30 }, { frame: 2, ms: 50 }, { frame: 3, ms: 40 }];
    expect(longest(l, 2).map((x) => x.frame)).toEqual([2, 3]);
    expect(longest(l, 5)).toBe(l);
  });

  it('sorts runs without a stutter count last', () => {
    const l = [sum({ id: 1, stutters: 0 }), sum({ id: 2, stutters: 9, source: 'mangohud_csv' }), sum({ id: 3, stutters: 4 })];
    expect(sortSessions(l, { key: 'stutters', dir: -1 }).map((s) => s.id)).toEqual([3, 1, 2]);
  });
});
