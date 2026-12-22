import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n').replace(/\r\n/g, '\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/openvault-core/src/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');
const has = (k: string) => k in dicts.en;

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('uses Swiss German spelling without sharp s', () => {
    for (const v of Object.values(dicts.de)) expect(v.includes('ß'), v).toBe(false);
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'sbItems', { n: '1' })).toBe('1 item');
    expect(translate('en', 'sbItems', { n: '2' })).toBe('2 items');
    expect(translate('de', 'countOf', { n: '1’234' })).toBe('1’234 Einträge');
    expect(translate('de', 'importNow', { n: 1 })).toBe('1 Eintrag importieren');
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(200);
    for (const k of used) expect(has(k), k).toBe(true);
    for (const v of ['all', 'favourites', 'logins', 'notes', 'totp', 'nofolder', 'generator', 'report']) expect(has(`view.${v}`), v).toBe(true);
    for (const s of [0, 1, 2, 3, 4, 'none']) expect(has(`score.${s}`), String(s)).toBe(true);
    for (const k of ['login', 'note']) expect(has(`kind.${k}`), k).toBe(true);
    for (const k of ['lower', 'upper', 'digits', 'symbols', 'avoid_ambiguous', 'capitalize', 'add_digit', 'mode.chars', 'mode.words']) expect(has(`gen.${k}`), k).toBe(true);
    for (const k of ['password', 'username', 'totp_code', 'notes', 'url']) expect(has(`copied.${k}`), k).toBe(true);
    for (const k of ['auto', 'generic', 'bitwarden', 'keepassxc', 'keepass2', 'chromium', 'firefox', 'apple']) expect(has(`fmt.${k}`), k).toBe(true);
    for (const k of ['system', 'light', 'dark']) expect(has(`theme.${k}`), k).toBe(true);
    for (const k of ['idle', 'sleep', 'exit']) expect(has(`lockReason.${k}`), k).toBe(true);
  });

  it('every error code, reason, hint and import problem of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    for (const c of ['required', 'invalid', 'not_found', 'io', 'locked']) codes.add(c);
    expect(codes.size).toBeGreaterThan(40);
    for (const c of codes) expect(has(`err.${c}`), c).toBe(true);
    const reasons = new Set([...core.matchAll(/\b(?:bad|damaged)\("([a-z_]+)"\)/g)].map((m) => m[1]));
    expect(reasons.size).toBeGreaterThan(15);
    for (const r of reasons) expect(has(`reason.${r}`), r).toBe(true);
    const hints = new Set([...core.matchAll(/hints\.push\("([a-z_]+)"\)/g)].map((m) => m[1]));
    expect(hints.size).toBe(4);
    for (const h of hints) expect(has(`hint.${h}`), h).toBe(true);
    const problems = new Set([...core.matchAll(/code: "([a-z_]+)"/g)].map((m) => m[1]));
    expect(problems.size).toBe(5);
    for (const p of [...problems, 'required', 'too_long', 'control_chars', 'too_many_urls', 'too_many_tags', 'totp_invalid']) expect(has(`imp.${p}`), p).toBe(true);
  });

  it('translates errors with field names, reasons and Swiss number formats', () => {
    expect(translateError('de', { code: 'required', message: '', params: { field: 'title' } }, 'de-CH')).toBe('Titel ist erforderlich');
    expect(translateError('en', { code: 'too_long', message: '', params: { field: 'notes', max: 65536 } }, 'en-GB')).toBe('Notes: at most 65,536 characters');
    expect(translateError('de', { code: 'too_long', message: '', params: { field: 'notes', max: 65536 } }, 'de-CH')).toBe('Notizen: höchstens 65’536 Zeichen');
    expect(translateError('en', parseError(new Error('{"code":"totp_invalid","message":"m","params":{"reason":"secret_not_base32"}}')), 'en-GB')).toBe('Not a valid TOTP secret: the secret is not base32');
    expect(translateError('de', { code: 'unsupported_version', message: '', params: { version: 1200 } }, 'de-CH')).toContain('Formatversion 1200 ');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
  });

  it('never puts a secret placeholder into an error text', () => {
    for (const k of Object.keys(dicts.en).filter((x) => x.startsWith('err.'))) expect(/\{(password|value|secret|current|new)\}/.test(dicts.en[k as Key]), k).toBe(false);
  });
});
