import { describe, expect, it } from 'vitest';
import { fmtBytes, fmtDate, fmtDuration, fmtNumber, fmtRate, groupId, lines, rate, sortBy, splitPath, validId } from './model';

describe('formats', () => {
  it('uses Swiss grouping in German', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2, 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2, 2)).toBe('1,234.50');
    expect(fmtBytes(1536, 'de-CH')).toBe('1.5 KiB');
    expect(fmtBytes(5 * 1024 ** 3 * 1000, 'de-CH')).toBe('4.9 TiB');
    expect(fmtBytes(999, 'en-GB')).toBe('999 B');
    expect(fmtRate(rate(1024 * 1024, 1000), 'en-GB')).toBe('1.0 MiB/s');
    expect(fmtDuration(250, 'en-GB')).toBe('250 ms');
    expect(fmtDuration(2500, 'de-CH')).toBe('2.5 s');
    expect(fmtDuration(125000, 'en-GB')).toBe('2 min 05 s');
  });
  it('formats dates as dd.mm.yyyy for de-CH', () => {
    const d = new Date(2026, 11, 3, 14, 5).getTime();
    expect(fmtDate(d, 'de-CH')).toMatch(/^03\.12\.2026/);
    expect(fmtDate(d, 'en-GB')).toMatch(/^03\/12\/2026/);
  });
});

describe('device IDs and helpers', () => {
  const id = 'MFRGGZDFMZTWQ2LKNNWG23TPOBYXE43UOV3HO6DZPJQWEY3EMVTA';
  it('validates and groups', () => {
    expect(validId(id)).toBe(true);
    expect(validId(groupId(id).toLowerCase())).toBe(true);
    expect(validId(id.slice(1))).toBe(false);
    expect(validId(id.replace('M', '1'))).toBe(false);
    expect(groupId(id).split('-')).toHaveLength(13);
  });
  it('splits lines, paths and sorts naturally', () => {
    expect(lines(' a\n\n b \n')).toEqual(['a', 'b']);
    expect(splitPath('a/b/c.txt')).toEqual({ dir: 'a/b', name: 'c.txt' });
    expect(splitPath('c.txt')).toEqual({ dir: '', name: 'c.txt' });
    expect(sortBy([{ p: 'f10' }, { p: 'f2' }], (r) => r.p, 1).map((r) => r.p)).toEqual(['f2', 'f10']);
    expect(sortBy([{ n: 1 }, { n: 3 }], (r) => r.n, -1).map((r) => r.n)).toEqual([3, 1]);
  });
});
