import { describe, expect, it } from 'vitest';
import type { Article } from './api';
import { parseError } from './api';
import { basename, fmtDate, fmtDelta, fmtMoney, fmtQty, isMoney, isQty, nextSort, place, ScanBuffer, shortfall, sortArticles, stockValue, svgDataUrl } from './model';

const art = (o: Partial<Article>): Article => ({
  id: 1, number: 'A', name: 'a', category: '', manufacturer: '', manufacturer_number: '', supplier_id: null, supplier: null, supplier_number: '', unit: 'pcs',
  location_id: null, location: null, bin: '', min_stock: 0, price: null, currency: 'CHF', barcode: null, notes: '', archived: false, created_at: 0, updated_at: 0, stock: 0, low: false, ...o,
});

describe('formats', () => {
  it('uses de-CH and en-GB conventions', () => {
    expect(fmtQty(1234.5, 'de-CH')).toBe('1’234.5');
    expect(fmtQty(1234.5, 'en-GB')).toBe('1,234.5');
    expect(fmtQty(0.125, 'de-CH')).toBe('0.125');
    expect(fmtMoney(1234.5, 'CHF', 'de-CH')).toBe('CHF 1’234.50');
    expect(fmtMoney(8.9, 'EUR', 'en-GB')).toBe('EUR 8.90');
    expect(fmtDelta(-3, 'de-CH')).toBe('−3');
    expect(fmtDelta(2.5, 'en-GB')).toBe('+2.5');
    const d = new Date(2026, 11, 3, 14, 5).getTime();
    expect(fmtDate(d, 'de-CH')).toBe('03.12.2026, 14:05');
    expect(fmtDate(d, 'en-GB')).toBe('03/12/2026, 14:05');
  });

  it('validates quantities and prices like the core', () => {
    for (const ok of ['1', '2.5', '2,5', '0.001', '1’000', "1'000.25", '.5']) expect(isQty(ok), ok).toBe(true);
    for (const bad of ['', 'x', '1.0001', '-1', '1e3', '1.2.3']) expect(isQty(bad), bad).toBe(false);
    expect(isQty('-2', true)).toBe(true);
    for (const ok of ['', '8.90', '8,9', '1’234.50']) expect(isMoney(ok), ok).toBe(true);
    for (const bad of ['8.905', 'abc', '-1']) expect(isMoney(bad), bad).toBe(false);
  });
});

describe('articles', () => {
  it('computes shortfall, value and place', () => {
    expect(shortfall(art({ min_stock: 10, stock: 3.5 }))).toBe(6.5);
    expect(shortfall(art({ min_stock: 2, stock: 5 }))).toBe(0);
    expect(stockValue(art({ stock: 3, price: 0.35 }))).toBe(1.05);
    expect(stockValue(art({ stock: 3, price: null }))).toBeNull();
    expect(place(art({ location: 'SHELF-A', bin: 'A-03' }))).toBe('SHELF-A / A-03');
    expect(place(art({ bin: 'X' }))).toBe('X');
  });

  it('sorts naturally and by numbers', () => {
    const list = [art({ id: 1, number: 'P-10', stock: 5 }), art({ id: 2, number: 'P-9', stock: 50 }), art({ id: 3, number: 'p-100', stock: 1, min_stock: 9 })];
    expect(sortArticles(list, { key: 'number', dir: 1 }).map((a) => a.id)).toEqual([2, 1, 3]);
    expect(sortArticles(list, { key: 'stock', dir: -1 }).map((a) => a.id)).toEqual([2, 1, 3]);
    expect(sortArticles(list, { key: 'shortfall', dir: -1 })[0].id).toBe(3);
    expect(nextSort({ key: 'number', dir: 1 }, 'number')).toEqual({ key: 'number', dir: -1 });
    expect(nextSort({ key: 'number', dir: 1 }, 'shortfall')).toEqual({ key: 'shortfall', dir: -1 });
  });
});

describe('keyboard wedge scanner', () => {
  it('accepts fast input ending with Enter and ignores human typing', () => {
    const s = new ScanBuffer(60, 3);
    let t = 1000;
    const type = (text: string, gap: number) => { let r: string | null = null; for (const ch of text) { t += gap; r = s.key(ch, t); } return r; };
    type('P-1001', 8);
    expect(s.key('Enter', t + 8)).toBe('P-1001');
    type('P-1001', 180);
    expect(s.key('Enter', t + 10)).toBeNull();
    type('ab', 5);
    expect(s.key('Enter', t + 5)).toBeNull();
    type('X-1', 5);
    s.key('ArrowDown', t);
    expect(s.key('Enter', t + 5)).toBeNull();
    type('ÖL-5', 5);
    s.key('Shift', t + 1);
    expect(s.key('Enter', t + 6)).toBe('ÖL-5');
  });
});

describe('helpers', () => {
  it('parses structured errors from the core', () => {
    const e = parseError(new Error(JSON.stringify({ code: 'reason_required', message: 'an adjustment needs a reason', params: { field: 'reason' } })));
    expect([e.code, e.params.field, e.message]).toEqual(['reason_required', 'reason', 'an adjustment needs a reason']);
    expect(parseError('plain').code).toBe('other');
    expect(basename('/tmp/a/b.csv')).toBe('b.csv');
    expect(basename('C:\\x\\y.sqlite')).toBe('y.sqlite');
    expect(svgDataUrl('<svg>&</svg>')).toBe('data:image/svg+xml;charset=utf-8,%3Csvg%3E%26%3C%2Fsvg%3E');
  });
});
