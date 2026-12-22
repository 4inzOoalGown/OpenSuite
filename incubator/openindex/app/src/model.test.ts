import { describe, expect, it } from 'vitest';
import { citeText, dayEnd, dayStart, fmtBytes, fmtNumber, lines, pct, segLabel, splitMark } from './model';

const w = { page: 'page', sheet: 'sheet', slide: 'slide', line: 'line', row: 'row', paragraph: 'paragraph', whole: 'whole document', chapter: 'chapter', notes: 'notes for slide', attachment: 'attachment' };

describe('model', () => {
  it('formats numbers the Swiss way in German', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2, 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2, 2)).toBe('1,234.50');
    expect(fmtBytes(1536, 'de-CH')).toBe('1.5 KiB');
  });
  it('builds citations from structured locations', () => {
    expect(citeText({ seg: 2, kind: 'page', label: '2', unit: null, line: null }, w)).toBe('page 2');
    expect(citeText({ seg: 1, kind: 'sheet', label: 'Budget', unit: 'row', line: 12 }, w)).toBe('sheet ‘Budget’, row 12');
    expect(citeText({ seg: 1, kind: 'section', label: '1-400', unit: 'line', line: 7 }, w)).toBe('line 7');
    expect(citeText({ seg: 1, kind: 'section', label: '', unit: null, line: null }, w)).toBe('whole document');
    expect(citeText({ seg: 3, kind: 'chapter', label: '3', unit: 'paragraph', line: 5 }, w)).toBe('chapter 3, paragraph 5');
    expect(citeText({ seg: 4, kind: 'notes', label: '2', unit: null, line: null }, w)).toBe('notes for slide 2');
    expect(citeText({ seg: 2, kind: 'attachment', label: 'a.pdf (1/2)', unit: null, line: null }, w)).toBe('attachment ‘a.pdf (1/2)’');
    expect(segLabel('attachment', 'b.txt', 2, 1, w)).toBe('attachment ‘b.txt’');
    expect(segLabel('slide', '3', 3, 1, w)).toBe('slide 3');
    expect(segLabel('sheet', 'Data', 2, 2001, w)).toBe('sheet ‘Data’ (row 2001)');
  });
  it('splits the marked passage by UTF-16 offsets', () => {
    expect(splitMark('ab😀cd', [2, 4])).toEqual(['ab', '😀', 'cd']);
    expect(splitMark('abc', null)).toEqual(['abc', '', '']);
  });
  it('parses pattern lines and date ranges', () => {
    expect(lines(' *.pdf \r\n\r\nreports/**\n')).toEqual(['*.pdf', 'reports/**']);
    expect(dayEnd('2026-12-03')! - dayStart('2026-12-03')!).toBe(86_400_000);
    expect(dayStart('03.12.2026')).toBeNull();
    expect(pct(5, 0)).toBe(0);
    expect(pct(1, 3)).toBe(33);
  });
});
