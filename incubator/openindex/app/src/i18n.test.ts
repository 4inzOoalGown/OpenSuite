import { describe, expect, it } from 'vitest';
import appSrc from './App.tsx?raw';
import dlgSrc from './dialogs.tsx?raw';
import { dicts, translate, translateError } from './i18n';

describe('i18n', () => {
  it('has the same keys in English and German, none empty', () => {
    const en = Object.keys(dicts.en).sort();
    expect(Object.keys(dicts.de).sort()).toEqual(en);
    for (const k of en) expect(dicts.de[k as keyof typeof dicts.de].trim()).not.toBe('');
  });
  it('every key used in the UI exists', () => {
    const src = [appSrc, dlgSrc].join('\n').replace(/\r\n/g, '\n');
    const used = [...src.matchAll(/\bt\('([a-zA-Z0-9_.]+)'/g)].map((m) => m[1]);
    expect(used.length).toBeGreaterThan(50);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
  });
  it('plurals and error params', () => {
    expect(translate('de', 'resultsHead', { n: 1 })).toBe('1 Dokument');
    expect(translate('en', 'resultsHead', { n: '1’234' })).toBe('1’234 documents');
    expect(translateError('de', { code: 'folder_overlap', message: '', params: { path: '/a/b', other: '/a' } }, 'de-CH')).toBe('/a/b überschneidet sich mit dem indexierten Ordner /a');
    expect(translateError('en', { code: 'required', message: '', params: { field: 'endpoint' } }, 'en-GB')).toBe('Endpoint is required');
    expect(translateError('en', { code: 'weird', message: 'raw text', params: {} }, 'en-GB')).toBe('raw text');
  });
});
