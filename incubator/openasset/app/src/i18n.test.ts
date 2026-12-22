import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError } from './api';
import { COLORS } from './model';
import { LEVELS } from './Similar';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/openasset-core/src/*.rs', '../../crates/openasset-core/src/meta/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
    expect(Object.keys(dicts.de).sort()).toEqual(Object.keys(dicts.en).sort());
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'assetsN', { n: '1' })).toBe('1 asset');
    expect(translate('en', 'assetsN', { n: '2' })).toBe('2 assets');
    expect(translate('de', 'assetsN', { n: '1’234' })).toBe('1’234 Assets');
    expect(translate('de', 'sbIssues', { n: 1 })).toBe('1 Problem');
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(150);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
    for (const k of ['image', 'audio', 'model']) expect(`kind.${k}` in dicts.en, k).toBe(true);
    for (const s of ['ok', 'error', 'unreadable', 'missing']) expect(`status.${s}` in dicts.en, s).toBe(true);
    for (const s of ['done', 'cancelled', 'failed', 'running']) expect(`scanState.${s}` in dicts.en, s).toBe(true);
  });

  it('every colour, strictness and move reason of the core has a translation', () => {
    const similar = core.slice(core.indexOf('pub const COLORS'), core.indexOf('pub fn color_key'));
    const colors = [...similar.matchAll(/^\s+\("([a-z]+)"/gm)].map((m) => m[1]);
    expect(colors).toEqual([...COLORS]);
    for (const c of COLORS) expect(`color.${c}` in dicts.en, c).toBe(true);
    for (const l of LEVELS) expect(core.includes(`"${l}" =>`) && `level.${l}` in dicts.en, l).toBe(true);
    const why = [...core.matchAll(/Verdict::\w+(?:\(_\))? => "([a-z]+)"/g)].map((m) => m[1]);
    expect(why.length).toBe(5);
    for (const w of why) expect(`moveWhy.${w}` in dicts.en, w).toBe(true);
  });

  it('never calls similar images the same', () => {
    for (const k of ['similarHelp', 'groupLooksSimilar', 'likeN', 'similarN', 'empty.similar'] as Key[]) {
      expect(dicts.en[k]).toMatch(/look(s)? similar/i);
      expect(dicts.en[k]).not.toMatch(/\bsame\b/i);
      expect(dicts.de[k]).toMatch(/ähnlich/);
      expect(dicts.de[k]).not.toMatch(/gleich|dasselbe/);
    }
  });

  it('every error code and issue code of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    expect(codes.size).toBeGreaterThan(15);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
    const issues = new Set([...core.matchAll(/"(unreadable_dir|unreadable|parse_error)"/g)].map((m) => m[1]));
    for (const m of core.matchAll(/INTO issues\([^)]*\) VALUES\([^)]*'([a-z_]+)'/g)) issues.add(m[1]);
    expect(issues.size).toBe(4);
    for (const i of issues) expect(`issue.${i}` in dicts.en, i).toBe(true);
  });

  it('translates errors with field names and Swiss number formats', () => {
    expect(translateError('en', { code: 'too_long', message: '', params: { field: 'name', max: 1200 } }, 'en-GB')).toMatch(/1,200/);
    expect(translateError('de', { code: 'too_long', message: '', params: { field: 'name', max: 1200 } }, 'de-CH')).toMatch(/höchstens 1’200 Zeichen$/);
    expect(translateError('de', parseError(new Error('{"code":"already_added","message":"m","params":{"path":"/x"}}')), 'de-CH')).toBe('Bereits ein Bibliotheksordner: /x');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
  });
});
