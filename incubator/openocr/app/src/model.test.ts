import { describe, expect, it } from 'vitest';
import type { Doc, Word } from './api';
import { confLevel, filterDocs, fmtBytes, fmtConf, fmtDate, fmtMs, fmtNumber, nextLow, splitPaths, wordBox } from './model';

const w = (id: number, low: boolean): Word => ({ id, line: 0, text: `w${id}`, ocr_text: `w${id}`, edited: false, conf: low ? 20 : 90, low, bbox: [10, 20, 40, 30], quad: [[0, 0], [30, 2], [29, 12], [-1, 10]] });

describe('model', () => {
  it('formats numbers and dates for de-CH and en-GB', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2)).toBe('1,234.50');
    const d = new Date(2026, 11, 3, 14, 5).getTime();
    expect(fmtDate(d, 'de-CH')).toBe('03.12.2026 14:05');
    expect(fmtDate(d, 'en-GB')).toBe('03/12/2026 14:05');
    expect(fmtConf(null, 'en-GB')).toBe('–');
    expect(fmtConf(94.25, 'de-CH')).toBe('94.3');
    expect(fmtBytes(1536, 'en-GB')).toBe('1.5 KiB');
    expect(fmtMs(2527, 'en-GB')).toBe('2.5 s');
    expect(fmtMs(812, 'en-GB')).toBe('812 ms');
    expect(fmtMs(125_000, 'en-GB')).toBe('2 min 5 s');
  });

  it('classifies confidence', () => {
    expect(confLevel(59.9, 60)).toBe('low');
    expect(confLevel(60, 60)).toBe('mid');
    expect(confLevel(80, 60)).toBe('ok');
  });

  it('steps through uncertain words in both directions and wraps', () => {
    const ws = [w(0, false), w(1, true), w(2, false), w(3, true)];
    expect(nextLow(ws, null, 1)).toBe(1);
    expect(nextLow(ws, 1, 1)).toBe(3);
    expect(nextLow(ws, 3, 1)).toBe(1);
    expect(nextLow(ws, 1, -1)).toBe(3);
    expect(nextLow([w(0, false)], null, 1)).toBeNull();
  });

  it('uses the bbox for aligned views and the quad for the original', () => {
    const b = wordBox(w(0, false), 'aligned');
    expect([b.x, b.y, b.w, b.h]).toEqual([10, 20, 30, 10]);
    const o = wordBox(w(0, false), 'original');
    expect([o.x, o.y, o.w, o.h]).toEqual([-1, 0, 31, 12]);
    expect(o.points).toBe('0,0 30,2 29,12 -1,10');
  });

  it('splits pasted path lists and filters documents', () => {
    expect(splitPaths(' /a/b.png \r\n\n"C:\\x y\\c.tif"\n')).toEqual(['/a/b.png', 'C:\\x y\\c.tif']);
    const docs = [{ name: 'Invoice.png', path: '/s/Invoice.png', status: 'done' }, { name: 'scan.pdf', path: '/s/scan.pdf', status: 'new' }] as Doc[];
    expect(filterDocs(docs, 'inv', '').map((d) => d.name)).toEqual(['Invoice.png']);
    expect(filterDocs(docs, '', 'new').map((d) => d.name)).toEqual(['scan.pdf']);
    expect(filterDocs(docs, '/s/', '').length).toBe(2);
  });
});
