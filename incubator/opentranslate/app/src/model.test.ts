import { describe, expect, it } from 'vitest';
import type { Seg } from './api';
import { canJoin, codePoints, counts, filterSegs, fmtBytes, fmtDate, fmtDay, fmtNumber, fmtPercent, linesToPaths, markSource, nearestSplit, renderParts, splitPoints, tagsOf } from './model';

const seg = (n: number, unit: number, source: string, target: string, status: Seg['status'], lead = '', trail = '', issues: string[] = []): Seg =>
  ({ n, unit, lead, source, trail, target, status, engine: '', score: null, context: '', note: '', issues, missing: [], terms: 0 });

describe('formats', () => {
  it('formats numbers, sizes and dates for de-CH and en-GB', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2, 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2, 2)).toBe('1,234.50');
    expect(fmtBytes(1536, 'de-CH')).toBe('1.5 KiB');
    const d = new Date(2026, 11, 3, 14, 5).getTime();
    expect(fmtDay(d, 'de-CH')).toBe('03.12.2026');
    expect(fmtDay(d, 'en-GB')).toBe('03/12/2026');
    expect(fmtDate(d, 'de-CH')).toBe('03.12.2026, 14:05');
    expect(fmtPercent(1, 3, 'de-CH')).toBe('33 %');
    expect(fmtPercent(0, 0, 'en-GB')).toBe('–');
  });
});

describe('segments', () => {
  it('rebuilds the text with untranslated segments kept and marked', () => {
    const src = 'Hello world. Second one.\n\nNext para\n';
    const segs = [seg(1, 0, 'Hello world.', 'Hallo Welt.', 'translated', '', ' '), seg(2, 0, 'Second one.', '', 'new'), seg(3, 1, 'Next para', 'Nächster', 'approved')];
    const parts = renderParts(src, segs);
    expect(parts.map((p) => p.text).join('')).toBe('Hallo Welt. Second one.\n\nNächster\n');
    expect(parts.filter((p) => p.kind === 'untranslated').map((p) => p.n)).toEqual([2]);
  });

  it('counts and filters segments', () => {
    const segs = [seg(1, 0, 'Apple', 'Apfel', 'approved'), seg(2, 1, 'Pear', '', 'new'), seg(3, 2, 'Plum ⟦1⟧', 'Pflaume', 'draft', '', '', ['tags'])];
    expect(counts(segs)).toEqual({ new: 1, draft: 1, translated: 0, approved: 1, total: 3, issues: 1 });
    expect(filterSegs(segs, 'open', '').map((s) => s.n)).toEqual([2]);
    expect(filterSegs(segs, 'issues', '').map((s) => s.n)).toEqual([3]);
    expect(filterSegs(segs, 'all', 'apfel').map((s) => s.n)).toEqual([1]);
    expect(tagsOf('a ⟦1⟧ b ⟦12⟧')).toEqual(['⟦1⟧', '⟦12⟧']);
  });

  it('marks terms and tags in the source', () => {
    const m = markSource('Open the Settings ⟦1⟧now⟦2⟧', [{ source: 'settings', target: 'Einstellungen', note: '', in_target: false }]);
    expect(m.map((x) => x.text).join('')).toBe('Open the Settings ⟦1⟧now⟦2⟧');
    expect(m.find((x) => x.term)?.text).toBe('Settings');
    expect(m.find((x) => x.term)?.term?.ok).toBe(false);
    expect(m.filter((x) => x.tag).map((x) => x.text)).toEqual(['⟦1⟧', '⟦2⟧']);
  });

  it('finds places to split and segments to join', () => {
    const s = 'Open ⟦1⟧the⟦2⟧ door; then go';
    const p = splitPoints(s);
    expect(p.map((i) => s.slice(i).split(' ')[0])).toEqual(['⟦1⟧the⟦2⟧', 'door;', 'then', 'go']);
    expect(s.slice(nearestSplit(s, p, 0.5))).toBe('then go');
    expect(splitPoints(' one ')).toEqual([]);
    expect(splitPoints('你好吗')).toEqual([1, 2]);
    expect(codePoints('😀 a', 3)).toBe(2);
    const segs = [seg(1, 0, 'A', '', 'new'), seg(2, 0, 'B', '', 'new'), seg(3, 1, 'C', '', 'new')];
    expect([1, 2, 3, 9].map((n) => canJoin(segs, n))).toEqual([true, false, false, false]);
  });

  it('splits path lists', () => {
    expect(linesToPaths(' /a/b.md \n\n/c.po\r\n/a/b.md')).toEqual(['/a/b.md', '/c.po']);
  });
});
