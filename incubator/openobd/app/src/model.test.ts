import { hexGroups, hexParts } from './coding';
import { describe, expect, it } from 'vitest';
import type { Dtc, PidDef, Sample } from './api';
import { appendSamples, channelDecimals, channelUnit, filterDtcs, fmtDate, fmtDuration, fmtNumber, hex2, niceRange, parsePids, series } from './model';

const dtc = (p: Partial<Dtc>): Dtc => ({ code: 'P0133', kind: 'stored', ecu: '7E8', system: 'powertrain', scope: 'generic', group: 'fuel_air', description: null, raw: '01 33', ...p });
const def = (pid: number, unit: string, decimals: number): PidDef => ({ pid, key: 'k', en: 'E', de: 'D', unit, formula: 'A', min: 0, max: 1, decimals, supported: true });

describe('formats', () => {
  it('formats numbers for de-CH and en-GB', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2)).toBe('1,234.50');
    expect(fmtNumber(-40, 'de-CH')).toBe('−40');
    expect(fmtNumber(-0.04, 'de-CH', 1)).toBe('0.0');
    expect(fmtNumber(1234567, 'de-CH')).toBe('1’234’567');
  });
  it('formats dates and durations', () => {
    const d = Date.UTC(2026, 11, 3, 12, 0);
    expect(fmtDate(d, 'de-CH')).toMatch(/^03\.12\.2026/);
    expect(fmtDate(d, 'en-GB')).toMatch(/^03\/12\/2026/);
    expect(fmtDuration(42_000)).toBe('42 s');
    expect(fmtDuration(125_000)).toBe('2 min 05 s');
    expect(fmtDuration(3_720_000)).toBe('1 h 02 min');
    expect(hex2(0x0c)).toBe('0C');
  });
});

describe('live data helpers', () => {
  it('parses saved PID lists and falls back to defaults', () => {
    expect(parsePids(null)).toEqual(['0C', '0D', '05', '10']);
    expect(parsePids(' 0c, 0d ,zz,123,5E')).toEqual(['0C', '0D', '5E']);
    expect(parsePids(Array.from({ length: 20 }, (_, i) => hex2(i + 4)).join(','))).toHaveLength(16);
  });
  it('appends samples by sequence and keeps a cap', () => {
    const s = (seq: number): Sample => ({ seq, t: seq * 100, v: { '0C': seq } });
    let list = appendSamples([], [s(1), s(2)]);
    list = appendSamples(list, [s(2), s(3)]);
    expect(list.map((x) => x.seq)).toEqual([1, 2, 3]);
    expect(appendSamples(list, [s(4), s(5)], 3).map((x) => x.seq)).toEqual([3, 4, 5]);
    expect(series(list, '0C', 150)).toEqual([[200, 2], [300, 3]]);
    expect(series(list, '0D', 0)).toEqual([]);
  });
  it('knows units and decimals of calculated channels', () => {
    const defs = [def(0x0c, 'rpm', 0), def(0x10, 'g/s', 2)];
    expect(channelUnit('fuel_l100', defs)).toBe('L/100 km');
    expect(channelUnit('10', defs)).toBe('g/s');
    expect(channelDecimals('0C', defs)).toBe(0);
    expect(channelDecimals('fuel_lph', defs)).toBe(1);
  });
  it('chooses readable chart ranges', () => {
    expect(niceRange(0, 7800)).toEqual([0, 8000, 2000]);
    expect(niceRange(5, 5)[0]).toBeLessThan(5);
    expect(niceRange(NaN, 1)).toEqual([0, 1, 0.5]);
  });
});

describe('trouble code list', () => {
  const list = [dtc({ code: 'P0420' }), dtc({ code: 'P0301', kind: 'pending' }), dtc({ code: 'P0420', kind: 'permanent' }), dtc({ code: 'P0715', ecu: '7E9' }), dtc({ code: 'U0100', system: 'network', kind: 'pending' })];
  it('filters by type and text and sorts stored first', () => {
    const f = (k: Parameters<typeof filterDtcs>[1], q = '') => filterDtcs(list, k, q).map((d) => `${d.kind}:${d.code}`);
    expect(f('all')).toEqual(['stored:P0420', 'stored:P0715', 'pending:P0301', 'pending:U0100', 'permanent:P0420']);
    expect(f('pending')).toEqual(['pending:P0301', 'pending:U0100']);
    expect(f('all', '7e9')).toEqual(['stored:P0715']);
    expect(f('all', 'network')).toEqual(['pending:U0100']);
    expect(f('permanent', 'p03')).toEqual([]);
  });
});

describe('coding values', () => {
  it('marks the bytes that differ', () => {
    expect(hexGroups('223000')).toBe('22 30 00');
    expect(hexParts('010203', '01FF03').map((p) => p.d)).toEqual([false, true, false]);
    expect(hexParts('0102', '01').map((p) => p.d)).toEqual([false, true]);
    expect(hexParts('01', null)[0].d).toBe(true);
  });
});
