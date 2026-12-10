import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError } from './i18n';

describe('i18n', () => {
  it('has every English key in German', () => {
    const en = Object.keys(dicts.en);
    const de = Object.keys(dicts.de);
    expect(de.sort()).toEqual(en.sort());
    for (const k of en) expect((dicts.de as Record<string, string>)[k].length).toBeGreaterThan(0);
  });
  it('keeps placeholders in both languages', () => {
    const ph = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
    for (const k of Object.keys(dicts.en) as (keyof typeof dicts.en)[]) expect(ph(dicts.de[k])).toEqual(ph(dicts.en[k]));
  });
  it('fills values', () => {
    expect(translate('de', 'sbQueue', { n: 3 })).toBe('Warteschlange: 3');
  });
  it('translates errors with field names and de-CH numbers', () => {
    expect(translateError('de', { code: 'out_of_range', message: 'x', params: { field: 'poll_s', min: 1, max: 1200 } }, 'de-CH')).toBe('Abfrageintervall muss zwischen 1 und 1’200 liegen');
    expect(translateError('en', { code: 'above_limit', message: 'x', params: { target: 300, limit: 260 } }, 'en-GB')).toBe('300 °C is above the limit of 260 °C');
    expect(translateError('en', { code: 'something_new', message: 'raw text', params: {} }, 'en-GB')).toBe('raw text');
  });
});
