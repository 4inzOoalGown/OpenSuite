import { describe, expect, it } from 'vitest';
import type { Article } from './api';
import { parseError } from './api';
import {
  basename, checkGtin, dayEnd, dayInput, dayStart, fmtBytes, fmtDate, fmtDelta, fmtMm, fmtMoney, fmtQty, gtinCheckDigit, isMoney, isOpenOrder, isQty, nextSort, orderAllows, overReceipt,
  place, presetRange, ScanBuffer, sheetCount, shortfall, sortArticles, stockValue, svgDataUrl,
} from './model';

const art = (o: Partial<Article>): Article => ({
  id: 1, number: 'A', name: 'a', category: '', manufacturer: '', manufacturer_number: '', supplier_id: null, supplier: null, supplier_number: '', unit: 'pcs',
  location_id: null, location: null, bin: '', min_stock: 0, price: null, currency: 'CHF', barcode: null, gtin: null, on_order: 0, attachments: 0, notes: '', archived: false, created_at: 0, updated_at: 0, stock: 0, low: false, ...o,
});

import { countPlace, countSummary } from './model';

describe('stocktaking', () => {
  const l = { counted: 8, difference: -2, value: -0.7, currency: 'CHF' as const, confirmed: true, state: 'difference' as const };
  it('sums differences and confirmed values per currency', () => {
    const s = countSummary([l, { ...l, value: 0.1, difference: 1, confirmed: false }, { ...l, currency: 'EUR', value: 4 }, { ...l, counted: null, difference: null, value: null }, { ...l, difference: 0, value: 0 }]);
    expect(s).toEqual({ uncounted: 1, differences: 3, confirmed: 2, value: { CHF: -0.6, EUR: 4 }, confirmedValue: { CHF: -0.7, EUR: 4 } });
  });
  it('finds the place to count at', () => {
    const lines = [{ article_id: 1, location_id: 5 }, { article_id: 2, location_id: 5 }, { article_id: 2, location_id: 6 }];
    expect(countPlace(lines, { id: 1, location_id: 9 }, null)).toBe(5);
    expect(countPlace(lines, { id: 2, location_id: 5 }, null)).toBeNull();
    expect(countPlace(lines, { id: 2, location_id: 5 }, 6)).toBe(6);
    expect(countPlace(lines, { id: 3, location_id: 9 }, null)).toBe(9);
  });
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

describe('GTIN check digits', () => {
  it('computes the check digit of the published examples', () => {
    expect(gtinCheckDigit('400638133393')).toBe(1);
    expect(gtinCheckDigit('629104150021')).toBe(3);
    expect(gtinCheckDigit('978030640615')).toBe(7);
    expect(gtinCheckDigit('9638507')).toBe(4);
    expect(gtinCheckDigit('000000000000')).toBe(0);
  });
  it('validates without fixing wrong digits', () => {
    expect(checkGtin('')).toEqual({ state: 'empty' });
    expect(checkGtin('400-6381 333931')).toEqual({ state: 'ok', code: '4006381333931' });
    expect(checkGtin('96385074')).toEqual({ state: 'ok', code: '96385074' });
    expect(checkGtin('4006381333932')).toEqual({ state: 'check', got: 2, expected: 1 });
    expect(checkGtin('12345')).toEqual({ state: 'format', length: 5 });
    expect(checkGtin('40063813339x1')).toEqual({ state: 'format', length: 13 });
    for (let d = 0; d < 10; d++) expect(checkGtin(`400638133393${d}`).state).toBe(d === 1 ? 'ok' : 'check');
  });
});

describe('purchase orders', () => {
  it('allows actions per status like the core state table', () => {
    expect(orderAllows('draft', 'edit') && orderAllows('draft', 'order') && orderAllows('draft', 'cancel')).toBe(true);
    expect(orderAllows('draft', 'receive')).toBe(false);
    expect(orderAllows('ordered', 'receive') && orderAllows('partial', 'receive') && orderAllows('partial', 'cancel')).toBe(true);
    expect(orderAllows('ordered', 'edit')).toBe(false);
    for (const a of ['edit', 'order', 'receive', 'cancel'] as const) {
      expect(orderAllows('received', a)).toBe(false);
      expect(orderAllows('cancelled', a)).toBe(false);
    }
    expect(['draft', 'ordered', 'partial', 'received', 'cancelled'].filter((s) => isOpenOrder(s as 'draft'))).toEqual(['ordered', 'partial']);
  });
  it('computes the over-receipt of a line', () => {
    expect(overReceipt({ qty: 5, received: 3 }, 2)).toBe(0);
    expect(overReceipt({ qty: 5, received: 3 }, 3)).toBe(1);
    expect(overReceipt({ qty: 0.3, received: 0.1 }, 0.2)).toBe(0);
  });
});

describe('periods, sheets and sizes', () => {
  it('converts local days to a half-open range', () => {
    const s = dayStart('2026-12-03')!;
    expect(dayInput(s)).toBe('2026-12-03');
    expect(dayEnd('2026-12-03')! - s).toBe(86_400_000);
    expect(dayStart('2026-02-30')).toBeNull();
    expect(dayStart('3.12.2026')).toBeNull();
  });
  it('builds period presets', () => {
    const now = new Date(2026, 11, 10, 15).getTime();
    expect(presetRange('month', now)).toEqual({ from: '2026-12-01', to: '2026-12-10' });
    expect(presetRange('lastMonth', now)).toEqual({ from: '2026-11-01', to: '2026-11-30' });
    expect(presetRange('d30', now)).toEqual({ from: '2026-11-11', to: '2026-12-10' });
    expect(presetRange('year', new Date(2026, 0, 5).getTime())).toEqual({ from: '2026-01-01', to: '2026-01-05' });
  });
  it('counts sheets with skipped labels', () => {
    expect(sheetCount(24, 31, 2)).toBe(2);
    expect(sheetCount(24, 22, 2)).toBe(1);
    expect(sheetCount(24, 23, 2)).toBe(2);
    expect(sheetCount(24, 0, 5)).toBe(0);
    expect(sheetCount(24, 1, 99)).toBe(1);
    expect(sheetCount(1, 3, 9)).toBe(3);
  });
  it('formats millimetres and file sizes in both locales', () => {
    expect(fmtMm(48.5, 'de-CH')).toBe('48.5 mm');
    expect(fmtMm(1234.25, 'de-CH')).toBe('1’234.25 mm');
    expect(fmtBytes(512, 'en-GB')).toBe('512 B');
    expect(fmtBytes(2048, 'de-CH')).toBe('2 KB');
    expect(fmtBytes(5.5 * 1048576, 'en-GB')).toBe('5.5 MB');
  });
});
