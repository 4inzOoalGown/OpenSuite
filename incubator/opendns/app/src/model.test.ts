import { describe, expect, it } from 'vitest';
import { cacheHitRate, chartTicks, fmtBytes, fmtCount, fmtDate, fmtDay, fmtLeft, fmtMs, fmtNumber, fmtPct, fmtUptime, linesToList, move, slug } from './model';

describe('formats', () => {
  it('formats numbers the Swiss and British way', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2, 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2, 2)).toBe('1,234.50');
    expect(fmtCount(1_000_000, 'de-CH')).toBe('1’000’000');
    expect(fmtCount(null, 'de-CH')).toBe('–');
    expect(fmtPct(1, 3, 'de-CH')).toBe('33.3 %');
    expect(fmtPct(1, 0, 'de-CH')).toBe('–');
    expect(cacheHitRate(3, 1, 'en-GB')).toBe('75.0 %');
  });
  it('formats durations, sizes and dates', () => {
    expect(fmtMs(0.4, 'de-CH')).toBe('0.40 ms');
    expect(fmtMs(1234.56, 'de-CH')).toBe('1’234.6 ms');
    expect(fmtMs(null, 'de-CH')).toBe('–');
    expect(fmtBytes(512, 'en-GB')).toBe('512 B');
    expect(fmtBytes(5 * 1024 * 1024, 'de-CH')).toBe('5.0 MiB');
    const d = Date.UTC(2026, 11, 3, 12, 0);
    expect(fmtDate(d, 'de-CH')).toMatch(/^03\.12\.2026/);
    expect(fmtDay(d, 'en-GB')).toBe('03/12/2026');
    expect(fmtUptime(30_000)).toBe('< 1 min');
    expect(fmtUptime(83 * 60_000)).toBe('1 h 23 min');
    expect(fmtUptime(50 * 3_600_000)).toBe('2 d 2 h');
  });
});

describe('countdown', () => {
  it('shows whole seconds left and never goes below zero', () => {
    expect(fmtLeft(300_000)).toBe('5:00');
    expect(fmtLeft(299_001)).toBe('5:00');
    expect(fmtLeft(299_000)).toBe('4:59');
    expect(fmtLeft(3_600_000)).toBe('1:00:00');
    expect(fmtLeft(3_599_000)).toBe('59:59');
    expect(fmtLeft(1)).toBe('0:01');
    expect(fmtLeft(-5)).toBe('0:00');
  });
});

describe('helpers', () => {
  it('makes unique ids', () => {
    expect(slug('Ad list (EN)', [])).toBe('ad-list-en');
    expect(slug('Ad list', ['ad-list', 'ad-list-2'])).toBe('ad-list-3');
    expect(slug('!!!', [])).toBe('item');
  });
  it('splits lines and moves items', () => {
    expect(linesToList(' 192.168.1.0/24 \r\n\n10.0.0.1, 10.0.0.2 ')).toEqual(['192.168.1.0/24', '10.0.0.1', '10.0.0.2']);
    expect(move([1, 2, 3], 0, 1)).toEqual([2, 1, 3]);
    expect(move([1, 2, 3], 0, -1)).toEqual([1, 2, 3]);
  });
  it('picks round chart ticks', () => {
    expect(chartTicks(4, 0)).toEqual([0]);
    expect(chartTicks(4, 100)).toEqual([0, 50, 100]);
    expect(chartTicks(4, 130)).toEqual([0, 50, 100, 150]);
    expect(chartTicks(4, 7)).toEqual([0, 2, 4, 6, 8]);
    expect(chartTicks(4, 1)).toEqual([0, 1]);
  });
});
