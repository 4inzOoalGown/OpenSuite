import { describe, expect, it } from 'vitest';
import { chartSeries, checkTarget, clampTarget, fmtDuration, fmtGrams, fmtNumber, fmtDay, fmtPercent, matchesMaterial, parseNumber, stateTone } from './model';

const lim = { max: 260, profile_max: 280, firmware_max: 260, confirm_above: 240 };

describe('formats', () => {
  it('uses de-CH grouping and en-GB dates', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2, 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2, 2)).toBe('1,234.50');
    expect(fmtDay(Date.UTC(2026, 11, 3, 12), 'de-CH')).toBe('03.12.2026');
    expect(fmtDay(Date.UTC(2026, 11, 3, 12), 'en-GB')).toBe('03/12/2026');
  });
  it('formats durations, grams and percent', () => {
    expect(fmtDuration(3723)).toBe('1 h 02 min');
    expect(fmtDuration(20)).toBe('< 1 min');
    expect(fmtDuration(null)).toBe('–');
    expect(fmtGrams(9.55, 'en-GB')).toBe('9.6 g');
    expect(fmtGrams(1250, 'de-CH')).toBe('1.25 kg');
    expect(fmtPercent(0.426, 'en-GB')).toBe('43 %');
  });
  it('parses numbers typed with either separator', () => {
    expect(parseNumber('215')).toBe(215);
    expect(parseNumber('1’000.5')).toBe(1000.5);
    expect(parseNumber('2,5')).toBe(2.5);
    expect(parseNumber('abc')).toBeNull();
    expect(parseNumber('')).toBeNull();
  });
});

describe('temperature set-points', () => {
  it('rejects values above the limit and asks above the threshold', () => {
    expect(checkTarget(270, lim)).toEqual({ ok: false, reason: 'above', limit: 260 });
    expect(checkTarget(250, lim)).toEqual({ ok: true, confirm: true });
    expect(checkTarget(240, lim)).toEqual({ ok: true, confirm: false });
    expect(checkTarget(-1, lim)).toEqual({ ok: false, reason: 'invalid' });
    expect(checkTarget(null, lim)).toEqual({ ok: false, reason: 'invalid' });
  });
  it('clamps typed values to the limit', () => {
    expect(clampTarget(999, lim)).toBe(260);
    expect(clampTarget(-5, lim)).toBe(0);
    expect(clampTarget(215.4, lim)).toBe(215);
  });
});

describe('chart and helpers', () => {
  it('maps samples into the plot area and skips missing values', () => {
    const now = 1_000_000;
    const s = chartSeries([
      { at: now - 60_000, heaters: [{ id: 'tool0', actual: 100, target: 200 }] },
      { at: now, heaters: [{ id: 'tool0', actual: 200, target: null }] },
    ], 100, 50, 200, ['tool0', 'bed'], now, 2);
    expect(s).toEqual([
      { id: 'tool0', kind: 'actual', points: '50.0,25.0 100.0,0.0' },
      { id: 'tool0', kind: 'target', points: '50.0,0.0' },
    ]);
  });
  it('compares materials loosely', () => {
    expect(matchesMaterial('PLA', 'pla')).toBe(true);
    expect(matchesMaterial('PETG;PETG', 'PETG')).toBe(true);
    expect(matchesMaterial('ASA', 'PLA')).toBe(false);
    expect(matchesMaterial(null, 'PLA')).toBeNull();
  });
  it('maps states to tones', () => {
    expect(stateTone('printing')).toBe('info');
    expect(stateTone('offline')).toBe('error');
    expect(stateTone('idle')).toBe('ok');
  });
});
