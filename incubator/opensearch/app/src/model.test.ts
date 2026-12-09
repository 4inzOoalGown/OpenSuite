import { describe, expect, it } from 'vitest';
import { dateRange, emptyQuery, formatSize, formatTime, pagesFor, parseExts, sizePresetOf, sizePresets } from './model';

describe('model', () => {
  it('parses extension lists', () => {
    expect(parseExts('.PDF, docx  *.Txt;;')).toEqual(['pdf', 'docx', 'txt']);
    expect(parseExts('  ')).toEqual([]);
  });
  it('maps size presets both ways', () => {
    const [min, max] = sizePresets.medium;
    expect(sizePresetOf({ ...emptyQuery, min_size: min, max_size: max })).toBe('medium');
    expect(sizePresetOf({ ...emptyQuery, min_size: 5, max_size: null })).toBe('any');
  });
  it('computes date ranges from local midnight', () => {
    const now = new Date(2026, 11, 9, 15, 30);
    const [today] = dateRange('today', now);
    expect(today).toBe(new Date(2026, 11, 9).getTime() / 1000);
    expect(dateRange('week', now)[0]).toBe(today! - 6 * 86400);
    expect(dateRange('older', now)).toEqual([null, new Date(2026, 0, 1).getTime() / 1000]);
    expect(dateRange('any', now)).toEqual([null, null]);
  });
  it('formats sizes and times in Swiss and British style', () => {
    expect(formatSize(1536, 'de-CH')).toBe('1.5 KB');
    expect(formatSize(5 * 1024 ** 3, 'en-GB')).toBe('5.00 GB');
    expect(formatSize(12, 'de-CH')).toBe('12 B');
    expect(formatTime(Date.UTC(2026, 11, 9, 12) / 1000, 'de-CH')).toMatch(/^09\.12\.2026/);
    expect(formatTime(0, 'en-GB')).toBe('–');
  });
  it('lists the pages a visible range needs', () => {
    expect(pagesFor(0, 40)).toEqual([0]);
    expect(pagesFor(190, 230)).toEqual([0, 1]);
    expect(pagesFor(1000, 1001)).toEqual([5]);
  });
});
