import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob('../../crates/openparts-core/src/*.rs', { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(150);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
    for (const prefix of ['kind', 'book', 'keys', 'done']) for (const k of ['receipt', 'issue', 'adjustment', 'transfer']) expect(`${prefix}.${k}` in dicts.en, `${prefix}.${k}`).toBe(true);
    for (const v of ['articles', 'low', 'movements', 'archived', 'locations', 'suppliers', 'picks', 'stocktakes']) expect(`view.${v}` in dicts.en && `empty.${v}` in dicts.en, v).toBe(true);
  });

  it('every error code of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/(?:Error::new|file_error)\(\s*"([a-z_0-9]+)"/g)].map((m) => m[1]));
    for (const c of ['required', 'invalid', 'not_found', 'busy', 'db', 'io']) codes.add(c);
    expect(codes.size).toBeGreaterThan(30);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
  });

  it('row errors arrive as plain objects and are translated', () => {
    const row = { field: 'price', code: 'invalid_number', message: 'price: 4.505 is not a number', params: { field: 'price', scale: 2 } };
    expect(translateError('en', parseError(row), 'en-GB')).toBe('Price: enter a number with at most 2 decimals');
    expect(parseError(new Error('{"code":"busy","message":"m","params":{}}')).code).toBe('busy');
    expect(parseError('plain').code).toBe('other');
  });

  it('translates errors with field names and Swiss number formats', () => {
    const e = { code: 'insufficient_stock', message: 'x', params: { field: 'qty', number: 'P-1', location: 'A1', available: 1234.5, requested: 2000, unit: 'm' } };
    expect(translateError('de', e, 'de-CH')).toBe('Zu wenig Bestand von P-1 an A1: 1’234.5 m verfügbar, 2’000 m verlangt');
    expect(translateError('en', e, 'en-GB')).toBe('Not enough stock of P-1 at A1: 1,234.5 m available, 2,000 m requested');
    expect(translateError('de', { code: 'required', message: '', params: { field: 'reason' } }, 'de-CH')).toBe('Grund ist erforderlich');
    expect(translateError('de', { code: 'missing_column', message: '', params: { column: 'number' } }, 'de-CH')).toBe('Die Spalte number (Artikelnummer) fehlt');
    expect(translateError('en', { code: 'not_found', message: '', params: { what: 'location', key: '9' } }, 'en-GB')).toBe('Location not found (9)');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(translateError('de', { code: 'code128', message: '', params: { char: 'Ö', position: 1, text: 'ÖL-1' } }, 'de-CH')).toBe('Zeichen Ö an Position 1 ist kein druckbares ASCII (Code128-B)');
    expect(translate('en', 'code128Unavailable', { r: 'x' })).toBe('Code128 unavailable for this article: x. The label has the QR code only.');
    expect(translate('de', 'countOf', { n: '1’024' })).toBe('1’024 Einträge');
  });

  it('translates purchasing, GTIN and label errors', () => {
    const over = { code: 'over_receive', message: 'x', params: { field: 'qty', number: 'P-1', order: 'PO-2026-0001', unit: 'pcs', ordered: 1500, received: 1000, requested: 600 } };
    expect(translateError('de', over, 'de-CH')).toBe('600 pcs von P-1 ist mehr als in PO-2026-0001 bestellt (bestellt 1’500, geliefert 1’000). Bestätigen Sie die Mehrlieferung.');
    expect(translateError('en', { code: 'order_state', message: '', params: { number: 'PO-1', status: 'cancelled', action: 'receive' } }, 'en-GB')).toBe('Order PO-1 is Cancelled; this is not possible');
    expect(translateError('de', { code: 'gtin_check', message: '', params: { field: 'gtin', value: '4006381333932', got: 2, expected: 1 } }, 'de-CH')).toBe('Falsche Prüfziffer in 4006381333932: Die letzte Ziffer ist 2, sie muss 1 sein');
    expect(translateError('en', { code: 'out_of_range', message: '', params: { field: 'width', min: 10, max: 210 } }, 'en-GB')).toBe('Label width must be between 10 and 210');
    expect(translate('de', 'moduleInfo', { k: 'EAN-13', m: '0.339', d: 4, r: 300, n: 95 })).toBe('EAN-13: Modul 0.339 mm = 4 Punkte bei 300 dpi, 95 Module');
  });
});
