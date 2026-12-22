import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError, type Hint } from './api';
import { hintText } from './quality';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/opentranslate-core/src/*.rs', '../../crates/opentranslate-core/src/**/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('German texts use Swiss spelling', () => {
    for (const k of Object.keys(dicts.de) as Key[]) expect(dicts.de[k].includes('ß'), k).toBe(false);
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'someUntranslated', { n: 1 })).toBe('1 segment stays untranslated');
    expect(translate('en', 'someUntranslated', { n: 3 })).toBe('3 segments stay untranslated');
    expect(translate('de', 'termsN', { n: '1’234' })).toBe('1’234 Termini');
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(250);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
    for (const e of ['builtin', 'libre', 'command', 'deepl', 'google']) expect(`engine.${e}` in dicts.en && `engineHelp.${e}` in dicts.en, e).toBe(true);
    for (const v of ['translate', 'documents', 'batch', 'history', 'terms', 'dicts', 'engines', 'settings']) expect(`nav.${v}` in dicts.en, v).toBe(true);
    for (const s of ['new', 'draft', 'translated', 'approved']) expect(`status.${s}` in dicts.en, s).toBe(true);
    for (const f of ['all', 'open', 'draft', 'translated', 'approved', 'issues']) expect(`filter.${f}` in dicts.en, f).toBe(true);
  });

  it('every error code, reason, origin, format and kept feature of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    for (const c of ['required', 'invalid', 'not_found', 'io', 'bad_file', 'engine_auth', 'engine_quota', 'engine_status']) codes.add(c);
    expect(codes.size).toBeGreaterThan(35);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
    const reasons = new Set([...core.matchAll(/s\.reason = Some\("([a-z_]+)"\)/g)].map((m) => m[1]));
    expect(reasons.size).toBe(3);
    for (const r of reasons) expect(`reason.${r}` in dicts.en, r).toBe(true);
    for (const c of ['not_configured', 'not_absolute', 'not_installed', 'invalid', 'not_loopback', 'bad_url']) expect(`reason.${c}` in dicts.en, c).toBe(true);
    const origins = new Set([...core.matchAll(/origin: "([a-z_]+)"\.into\(\)/g), ...core.matchAll(/tm_add\([^;]*"([a-z_]+)",?\s*\)\?/g)].map((m) => m[1]));
    expect(origins.size).toBeGreaterThan(4);
    for (const o of origins) expect(`origin.${o}` in dicts.en, o).toBe(true);
    const table = core.slice(core.indexOf('pub fn table()'), core.indexOf('pub fn detect('));
    const fmts = [...table.matchAll(/Format::(\w+),\s*&\[/g)].map((m) => m[1].toLowerCase());
    expect(fmts.length).toBe(12);
    for (const f of fmts) expect(`fmt.${f}` in dicts.en, f).toBe(true);
    const keeps = [...table.matchAll(/"([a-z_]+)"/g)].map((m) => m[1]).filter((k) => !['txt', 'md', 'markdown', 'html', 'htm', 'xhtml', 'srt', 'vtt', 'po', 'pot', 'xlf', 'xliff', 'docx', 'xlsx', 'pptx', 'odt', 'format', 'extensions', 'keeps', 'not'].includes(k));
    expect(keeps.length).toBeGreaterThan(40);
    for (const k of keeps) expect(`keep.${k}` in dicts.en, k).toBe(true);
  });

  it('every quality rule and message has a translation', () => {
    const rules = core.slice(core.indexOf('pub const RULES'), core.indexOf('const MAX_ITEMS'));
    const ids = [...rules.matchAll(/\("([a-z_]+)", (?:true|false)\)/g)].map((m) => m[1]);
    expect(ids.length).toBe(10);
    for (const r of ids) expect(`rule.${r}` in dicts.en, r).toBe(true);
    for (const k of ['missing', 'extra', 'doubled', 'differ']) expect(`qa.punct.${k}` in dicts.en, k).toBe(true);
    for (const k of ['split', 'join']) expect(`undo.${k}` in dicts.en, k).toBe(true);
    const hint = (rule: string, kind: string, params: Hint['params']): Hint => ({ key: '', n: 1, rule, kind, error: true, ignored: false, params });
    const de = (h: Hint) => hintText((k, v) => translate('de', k, v), h, 'de-CH');
    expect(de(hint('numbers', 'differ', { missing: '5', extra: '6' }))).toBe('fehlt: 5 · nur in der Übersetzung: 6');
    expect(de(hint('punctuation', 'missing', { missing: '.', extra: '' }))).toBe('«.» fehlt am Ende');
    expect(de(hint('length', 'long', { source: 4, target: 1200 }))).toBe('1’200 Zeichen statt 4');
    expect(de(hint('terms', 'missing', { term: 'printer', target: 'Drucker' }))).toBe('printer → Drucker fehlt');
  });

  it('translates errors with field and engine names and Swiss number formats', () => {
    expect(translateError('de', { code: 'required', message: '', params: { field: 'out_dir' } }, 'de-CH')).toBe('Ausgabeordner ist erforderlich');
    expect(translateError('en', { code: 'too_long', message: '', params: { field: 'text', max: 200000 } }, 'en-GB')).toBe('Text: at most 200,000 characters');
    expect(translateError('de', { code: 'too_long', message: '', params: { field: 'text', max: 200000 } }, 'de-CH')).toBe('Text: höchstens 200’000 Zeichen');
    expect(translateError('en', parseError(new Error('{"code":"engine_auth","message":"m","params":{"engine":"deepl","host":"127.0.0.1","status":403}}')), 'en-GB')).toBe('DeepL API refused the API key (HTTP 403)');
    expect(translateError('en', { code: 'engine_unavailable', message: '', params: { engine: 'libre', reason: 'not_loopback' } }, 'en-GB')).toBe('LibreTranslate (local) is not ready: Not a local address (only 127.0.0.1, ::1 or localhost)');
    expect(translateError('en', { code: 'tags_mismatch', message: '', params: { segments: [2, 5] } }, 'en-GB')).toBe('Tags ⟦n⟧ differ from the source in segments 2, 5');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
  });
});
