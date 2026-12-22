import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError, PERIODS } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/openlauncher-core/src/*.rs', '../../crates/openlauncher-core/src/stores/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'sbGames', { n: '1' })).toBe('1 game');
    expect(translate('en', 'sbGames', { n: '2' })).toBe('2 games');
    expect(translate('de', 'playTimeN', { d: '5 min', n: 1 })).toBe('5 min in 1 Sitzung');
    expect(translate('de', 'countOf', { n: '1’234' })).toBe('1’234 Spiele');
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(150);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
    for (const s of ['steam', 'epic', 'gog', 'heroic', 'lutris', 'manual']) expect(`store.${s}` in dicts.en, s).toBe(true);
    for (const s of ['steam', 'epic', 'gog', 'heroic', 'lutris']) expect(`storeHelp.${s}` in dicts.en && `folderHint.${s}` in dicts.en, s).toBe(true);
    for (const v of ['all', 'favourites', 'recent', 'manual', 'stores', 'stats']) expect(`view.${v}` in dicts.en, v).toBe(true);
  });

  it('every error code, reason, issue, warning and note of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    for (const c of ['required', 'invalid', 'not_found', 'io']) codes.add(c);
    expect(codes.size).toBeGreaterThan(25);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
    const reasons = [...core.matchAll(/reason: "([a-z_]+)"\.into\(\)/g)].map((m) => m[1]);
    expect(reasons.length).toBeGreaterThan(1);
    for (const r of reasons) expect(`reason.${r}` in dicts.en, r).toBe(true);
    const issues = [...core.matchAll(/issues\.push\("([a-z_]+)"\.into\(\)\)/g)].map((m) => m[1]);
    expect(new Set(issues).size).toBe(3);
    for (const i of issues) expect(`issue.${i}` in dicts.en, i).toBe(true);
    const warns = [...core.matchAll(/warnings\.push\("([a-z_]+)"\.into\(\)\)/g)].map((m) => m[1]);
    expect(new Set(warns).size).toBe(3);
    for (const w of warns) expect(`warn.${w}` in dicts.en, w).toBe(true);
    const notes = [...core.matchAll(/note = Some\("([a-z_]+)"\)/g)].map((m) => m[1]);
    expect(notes.length).toBe(2);
    const skipped = [...core.matchAll(/\.skip\(&\w+, "([a-z_]+)"/g)].map((m) => m[1]);
    expect(skipped.length).toBe(1);
    for (const s of skipped) expect(`skipped.${s}` in dicts.en, s).toBe(true);
    for (const u of ['day', 'month', 'year']) expect(`statsPer.${u}` in dicts.en && `statsUnit.${u}` in dicts.en, u).toBe(true);
    for (const p of PERIODS) expect(`period.${p}` in dicts.en, p).toBe(true);
    for (const n of notes) expect(`note.${n}` in dicts.en, n).toBe(true);
  });

  it('translates errors with field names and Swiss number formats', () => {
    expect(translateError('de', { code: 'required', message: '', params: { field: 'working_dir' } }, 'de-CH')).toBe('Arbeitsordner ist erforderlich');
    expect(translateError('en', { code: 'too_long', message: '', params: { field: 'name', max: 1200 } }, 'en-GB')).toBe('Name: at most 1,200 characters');
    expect(translateError('de', { code: 'too_long', message: '', params: { field: 'name', max: 1200 } }, 'de-CH')).toBe('Name: höchstens 1’200 Zeichen');
    expect(translateError('en', parseError(new Error('{"code":"spawn_failed","message":"m","params":{"program":"/x","detail":"denied"}}')), 'en-GB')).toBe('Could not start /x: denied');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
    expect(translate('de', 'countOf', { n: '1’024' })).toBe('1’024 Spiele');
  });
});
