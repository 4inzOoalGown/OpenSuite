import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError } from './api';
import { BANDS, GROUPS, LABELS, SLIDERS } from './model';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/openphoto-core/src/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');
const has = (k: string) => k in dicts.en;

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'countOf', { n: '1' })).toBe('1 photo');
    expect(translate('en', 'countOf', { n: '2' })).toBe('2 photos');
    expect(translate('de', 'countOf', { n: '1’234' })).toBe('1’234 Fotos');
    expect(translate('de', 'starsN', { n: 1 })).toBe('1 Stern');
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(250);
    for (const k of used) expect(has(k), k).toBe(true);
  });

  it('every key built at run time exists', () => {
    for (const s of Object.values(SLIDERS)) expect(has(`ctl.${s.path}`), s.path).toBe(true);
    for (const g of GROUPS) expect(has(`group.${g}`), g).toBe(true);
    for (const b of BANDS) expect(has(`band.${b}`), b).toBe(true);
    for (const l of LABELS) expect(has(`label.${l}`), l).toBe(true);
    for (const m of ['file', 'edit', 'photo', 'view']) expect(has(`menu.${m}`), m).toBe(true);
    for (const v of ['all', 'picks', 'rejects', 'edited', 'raw']) expect(has(`view.${v}`), v).toBe(true);
    for (const m of ['after', 'before', 'split']) expect(has(`mode.${m}`), m).toBe(true);
    for (const k of ['h', 's', 'l']) expect(has(`hsl.${k}`) && has(`crop.${k === 's' ? 'w' : k === 'l' ? 'x' : 'h'}`), k).toBe(true);
    for (const k of ['none', 'low', 'standard', 'high']) expect(has(`sharpen.${k}`), k).toBe(true);
    for (const k of ['all', 'copyright', 'none']) expect(has(`meta.${k}`), k).toBe(true);
    for (const k of ['exists', 'duplicate', 'original']) expect(has(`conflict.${k}`), k).toBe(true);
    for (const k of ['captured', 'captured_desc', 'name', 'rating_desc', 'imported_desc', 'edited_desc']) expect(has(`sort.${k}`), k).toBe(true);
    for (const k of ['play', 'pause']) expect(has(`show.${k}`), k).toBe(true);
    for (const k of ['rating', 'label', 'title', 'caption', 'keywords']) expect(has(`field.${k}`), k).toBe(true);
    const labels = [...src.matchAll(/commit\([^)]*?'([a-z_]+)'\)/g)].map((m) => m[1]);
    expect(labels.length).toBeGreaterThan(5);
    for (const l of [...labels, 'paste', 'virtual_copy']) expect(has(`hist.${l}`), l).toBe(true);
  });

  it('every error code of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_0-9]+)"/g)].map((m) => m[1]));
    expect(codes.size).toBeGreaterThan(25);
    for (const c of codes) expect(has(`err.${c}`), c).toBe(true);
    for (const c of ['unreachable', 'desktop_only']) expect(has(`err.${c}`), c).toBe(true);
  });

  it('translates errors with field names and Swiss number formats', () => {
    expect(translateError('de', { code: 'required', message: '', params: { field: 'dir' } }, 'de-CH')).toBe('Zielordner ist erforderlich');
    expect(translateError('en', { code: 'out_of_range', message: '', params: { field: 'exposure', min: -5, max: 5 } }, 'en-GB')).toBe('Exposure must be between -5 and 5');
    expect(translateError('de', { code: 'out_of_range', message: '', params: { field: 'temperature', min: 1667, max: 25000 } }, 'de-CH')).toBe('Temperatur muss zwischen 1’667 und 25’000 liegen');
    expect(translateError('en', { code: 'too_long', message: '', params: { field: 'caption', max: 2000 } }, 'en-GB')).toBe('Caption: at most 2,000 characters');
    expect(translateError('en', { code: 'bad_token', message: '', params: { token: 'nope' } }, 'en-GB')).toBe('Unknown token {nope}');
    expect(translateError('en', parseError(new Error('{"code":"missing_original","message":"m","params":{"path":"/p/a.jpg"}}')), 'en-GB')).toBe('The original is missing: /p/a.jpg');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
  });
});
