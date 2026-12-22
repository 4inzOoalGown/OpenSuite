import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/openfps-core/src/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

describe('i18n', () => {
  it('German has every key with the same placeholders and no extra keys', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
    expect(Object.keys(dicts.de).sort()).toEqual(Object.keys(dicts.en).sort());
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(150);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
  });

  it('every dynamic key family is complete', () => {
    const fam = (p: string, xs: string[]) => { for (const x of xs) expect(`${p}.${x}` in dicts.en, `${p}.${x}`).toBe(true); };
    fam('view', ['monitor', 'history', 'compare', 'sources', 'overlay', 'games']);
    fam('brake', ['gpu', 'cpu', 'limit', 'unclear', 'why.missing', 'why.few', 'why.between']);
    fam('hint', ['game', 'source', 'length', 'driver', 'hardware', 'unknown']);
    fam('stutter', ['mangohud_rows']);
    fam('source', ['presentmon', 'mangohud', 'synthetic', 'presentmon_csv', 'mangohud_csv']);
    fam('status', ['idle', 'running', 'error', 'waiting', 'recording', 'saving']);
    fam('metric', ['fps', 'frametime', 'low1', 'cpu', 'gpu_util', 'vram', 'ram', 'cpu_temp', 'gpu_temp', 'graph']);
    fam('corner', ['top-left', 'top-right', 'bottom-left', 'bottom-right', 'custom']);
    fam('tel', ['cpu', 'gpu_util', 'ram', 'vram', 'cpu_temp', 'gpu_temp']);
    fam('stat', ['avg_fps', 'low1_fps', 'low01_fps', 'ft_avg', 'ft_min', 'ft_p50', 'ft_p90', 'ft_p95', 'ft_p99', 'ft_p999', 'ft_max', 'ft_stddev', 'stutters', 'stutters_per_min', 'stutter_max_ms', 'stutter_share', 'frames', 'dropped']);
  });

  it('every error code, warning, reason and field of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_.]+)"/g)].map((m) => m[1]));
    for (const c of ['presentmon.denied', 'presentmon.session', 'presentmon.missing', 'presentmon.not_set', 'presentmon.exited', 'mangohud.folder', 'synthetic.off']) {
      expect(core.includes(`"${c}"`), c).toBe(true);
      codes.add(c);
    }
    expect(codes.size).toBeGreaterThan(20);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
    const warns = new Set([...core.matchAll(/warnings\.push\((?:format!\()?"([a-z_]+)/g)].map((m) => m[1]));
    expect(warns.size).toBe(4);
    for (const w of warns) expect(`warn.${w}` in dicts.en, w).toBe(true);
    const reasons = new Set([...core.matchAll(/(?:finish\(|finish = Some\()"([a-z_]+)"/g)].map((m) => m[1]));
    expect(reasons.size).toBe(3);
    for (const r of reasons) expect(`reason.${r}` in dicts.en, r).toBe(true);
    const origins = new Set([...core.matchAll(/origin: "([a-z]+)"/g)].map((m) => m[1]));
    expect(origins.size).toBe(3);
    for (const o of origins) expect(`origin.${o}` in dicts.en, o).toBe(true);
    const fields = new Set([...core.matchAll(/Error::(?:invalid|required)\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    expect(fields.size).toBeGreaterThan(5);
    for (const f of fields) expect(`field.${f}` in dicts.en, f).toBe(true);
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'sessionsN', { n: '1' })).toBe('1 session');
    expect(translate('en', 'sessionsN', { n: '2' })).toBe('2 sessions');
    expect(translate('de', 'sessionsN', { n: '1’234' })).toBe('1’234 Aufzeichnungen');
  });

  it('translates errors with field names and Swiss number formats', () => {
    expect(translateError('de', { code: 'required', message: '', params: { field: 'name' } }, 'de-CH')).toBe('Name ist erforderlich');
    expect(translateError('en', { code: 'invalid', message: 'overlay.opacity must be between 0.2 and 1', params: { field: 'overlay.opacity' } }, 'en-GB'))
      .toBe('Invalid value for Opacity: overlay.opacity must be between 0.2 and 1');
    const denied = parseError(new Error('{"code":"presentmon.denied","message":"m","params":{}}'));
    expect(denied.code).toBe('presentmon.denied');
    expect(translateError('de', denied, 'de-CH')).toContain('access denied');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(translateError('de', { code: 'too_large', message: '', params: {} }, 'de-CH')).toContain('512 MiB');
    expect(parseError('plain').code).toBe('other');
  });
});
