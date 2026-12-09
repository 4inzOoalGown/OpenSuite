import { describe, expect, it } from 'vitest';
import { CHARTS, formatMHz, formatRate, formatSize, formatTime, formatUnit, nextRuleId, niceMax, parseCharts, path, val, visibleRange } from './model';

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
