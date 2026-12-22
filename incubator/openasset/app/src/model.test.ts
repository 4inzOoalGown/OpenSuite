import { describe, expect, it } from 'vitest';
import { NO_FILTERS, base64ToBytes, buildQuery, fmtBytes, fmtDate, fmtDuration, fmtNumber, isSafeUrl, listLines, moveIndex, parseIntOrNull, parseSize, parseTags, progressPct, rangeSelect, sameView, summaryLine, toggle } from './model';
import type { Asset } from './api';

const asset = (p: Partial<Asset>) => ({ id: 1, kind: 'image', width: null, height: null, duration_ms: null, triangles: null, ...p }) as unknown as Asset;

describe('formats', () => {
  it('uses Swiss and British number formats', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2, 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2, 2)).toBe('1,234.50');
    expect(fmtNumber(1234567, 'de-CH')).toBe('1’234’567');
  });
  it('formats dates as dd.mm.yyyy in German', () => {
    const ms = new Date(2026, 11, 3, 14, 5).getTime();
    expect(fmtDate(ms, 'de-CH')).toMatch(/^03\.12\.2026/);
    expect(fmtDate(ms, 'en-GB')).toMatch(/^03\/12\/2026/);
  });
  it('formats sizes and durations', () => {
    expect(fmtBytes(512, 'de-CH')).toBe('512 B');
    expect(fmtBytes(1536, 'de-CH')).toBe('1.5 KiB');
    expect(fmtBytes(5 * 1024 ** 3, 'en-GB')).toBe('5.0 GiB');
    expect(fmtDuration(950, 'en-GB')).toBe('0.95 s');
    expect(fmtDuration(125000, 'en-GB')).toBe('2:05 min');
  });
  it('summarises an asset by kind', () => {
    expect(summaryLine(asset({ width: 1920, height: 1080 }), 'de-CH')).toBe('1’920 × 1’080');
    expect(summaryLine(asset({ kind: 'audio', duration_ms: 1500 }), 'en-GB')).toBe('1.50 s');
    expect(summaryLine(asset({ kind: 'model', triangles: 12 }), 'en-GB')).toBe('12 △');
    expect(summaryLine(asset({ kind: 'model' }), 'en-GB')).toBe('');
  });
});

describe('input parsing', () => {
  it('parses sizes with units', () => {
    expect(parseSize('2 MB')).toBe(2 * 1024 * 1024);
    expect(parseSize('1.5k')).toBe(1536);
    expect(parseSize('1’024')).toBe(1024);
    expect(parseSize('0,5 GiB')).toBe(512 * 1024 * 1024);
    expect(parseSize('abc')).toBeNull();
    expect(parseSize('')).toBeNull();
  });
  it('parses integers strictly', () => {
    expect(parseIntOrNull(' 640 ')).toBe(640);
    expect(parseIntOrNull('6.4')).toBeNull();
    expect(parseIntOrNull('-1')).toBeNull();
  });
  it('parses tags and rule lists without duplicates', () => {
    expect(parseTags(' wood, Metal ,wood,metal,, ')).toEqual(['wood', 'Metal']);
    expect(listLines('Textures\nMaps, textures\n\n')).toEqual(['textures', 'maps']);
  });
  it('accepts only http and https source URLs', () => {
    expect(isSafeUrl('https://example.org/a')).toBe(true);
    expect(isSafeUrl('javascript:alert(1)')).toBe(false);
    expect(isSafeUrl('file:///etc/passwd')).toBe(false);
  });
});

describe('queries', () => {
  const sort = { key: 'name' as const, desc: false };
  it('maps views to queries', () => {
    expect(buildQuery({ k: 'missing' }, '', NO_FILTERS, sort, 500).status).toBe('missing');
    expect(buildQuery({ k: 'textures' }, '', NO_FILTERS, sort, 500)).toMatchObject({ kind: 'image', texture: true });
    expect(buildQuery({ k: 'duplicates' }, '', NO_FILTERS, sort, 500)).toMatchObject({ duplicates: true, sort: 'hash' });
    expect(buildQuery({ k: 'folder', library: 3, path: '' }, '', NO_FILTERS, sort, 500)).toMatchObject({ library_id: 3, folder: null });
    expect(buildQuery({ k: 'tag', tag: 'wood' }, 'q', NO_FILTERS, sort, 10)).toMatchObject({ tag: 'wood', q: 'q', limit: 10 });
  });
  it('passes filters', () => {
    const q = buildQuery({ k: 'all' }, '', { ...NO_FILTERS, format: 'png', minW: '100', minSize: '1 MB', rating: 3, color: 'blue' }, sort, 500);
    expect(q).toMatchObject({ format: 'png', min_width: 100, min_height: null, min_size: 1048576, max_size: null, min_rating: 3, color: 'blue' });
  });
  it('compares views', () => {
    expect(sameView({ k: 'collection', id: 1 }, { k: 'collection', id: 1 })).toBe(true);
    expect(sameView({ k: 'collection', id: 1 }, { k: 'project', id: 1 })).toBe(false);
  });
});

describe('selection', () => {
  it('selects ranges and toggles', () => {
    expect(rangeSelect([1, 2, 3, 4, 5], 4, 2)).toEqual([2, 3, 4]);
    expect(rangeSelect([1, 2, 3], null, 2)).toEqual([2]);
    expect(toggle([1, 2], 2)).toEqual([1]);
    expect(toggle([1], 2)).toEqual([1, 2]);
  });
  it('moves through a grid', () => {
    expect(moveIndex(0, 'ArrowDown', 10, 4)).toBe(4);
    expect(moveIndex(9, 'ArrowRight', 10, 4)).toBe(9);
    expect(moveIndex(5, 'Home', 10, 4)).toBe(0);
    expect(moveIndex(-1, 'ArrowDown', 10, 4)).toBe(0);
    expect(moveIndex(0, 'ArrowDown', 0, 4)).toBe(-1);
  });
  it('computes progress and decodes base64', () => {
    expect(progressPct(1, 3)).toBe(33);
    expect(progressPct(5, 0)).toBe(0);
    expect(progressPct(7, 5)).toBe(100);
    expect([...base64ToBytes('AAEC/w==')]).toEqual([0, 1, 2, 255]);
  });
});
