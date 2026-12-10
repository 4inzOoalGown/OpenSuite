import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError, CATEGORIES, OPS, SEVERITIES, STATUSES } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n').replace(/\r\n/g, '\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/openaudit-core/src/**/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');
const has = (k: string) => k in dicts.en;

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(dicts.en[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
    expect(Object.keys(dicts.de).length).toBe(Object.keys(dicts.en).length);
  });

  it('German uses Swiss spelling', () => {
    for (const v of Object.values(dicts.de)) expect(v.includes('ß'), v).toBe(false);
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(200);
    for (const k of used) expect(has(k), k).toBe(true);
  });

  it('every dynamic key family is complete', () => {
    for (const s of STATUSES) expect(has(`status.${s}`), s).toBe(true);
    for (const s of SEVERITIES) expect(has(`sev.${s}`), s).toBe(true);
    for (const c of CATEGORIES) expect(has(`cat.${c}`), c).toBe(true);
    for (const o of OPS) expect(has(`op.${o}`) && has(`opHint.${o}`), o).toBe(true);
    for (const b of ['urgent', 'high', 'medium', 'low', 'none']) expect(has(`band.${b}`), b).toBe(true);
    for (const k of ['new', 'fixed', 'changed', 'added', 'removed']) expect(has(`kind.${k}`), k).toBe(true);
    for (const f of ['html', 'md', 'json', 'csv', 'inventory-csv']) expect(has(`fmt.${f}`) && has(`fmtHint.${f}`), f).toBe(true);
    for (const v of ['overview', 'findings', 'software', 'dependencies', 'baselines', 'history']) expect(has(`view.${v}`), v).toBe(true);
    for (let i = 0; i < 7; i++) expect(has(`key.${i}`)).toBe(true);
  });

  it('every code of the core has a translation', () => {
    const errors = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    for (const c of ['required', 'invalid', 'not_found', 'io']) errors.add(c);
    expect(errors.size).toBeGreaterThan(20);
    for (const c of errors) expect(has(`err.${c}`), c).toBe(true);
    const reasons = new Set([...core.matchAll(/(?:unknown|not_applicable)\(\s*[^,()]+(?:\([^()]*\))?,\s*"([a-z_]+)"/g)].map((m) => m[1]));
    reasons.add('needs_admin');
    reasons.add('type_mismatch');
    expect(reasons.size).toBeGreaterThan(15);
    for (const r of reasons) expect(has(`reason.${r}`), r).toBe(true);
    const groups = new Set([...core.matchAll(/(?:timed|progress)\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    expect(groups.size).toBeGreaterThan(10);
    for (const g of groups) expect(has(`group.${g}`), g).toBe(true);
    const bases = new Set([...core.matchAll(/\(\d\.\d, "([a-z_]+)"/g)].map((m) => m[1]));
    expect(bases.size).toBe(6);
    for (const b of [...bases, 'dependency']) expect(has(`basis.${b}`), b).toBe(true);
    const enumBody = core.match(/pub enum Category \{([^}]+)\}/)![1];
    const cats = [...enumBody.matchAll(/(\w+),/g)].map((m) => m[1].toLowerCase());
    expect(cats).toEqual(CATEGORIES);
    const srcs = new Set([...core.matchAll(/"(cvss_v3|label|none)"\.into\(\)/g)].map((m) => m[1]));
    for (const s of srcs) expect(has(`sevsrc.${s}`), s).toBe(true);
  });

  it('translates errors with field names and Swiss number formats', () => {
    expect(translateError('de', { code: 'required', message: '', params: { field: 'name' } }, 'de-CH')).toBe('Name ist erforderlich');
    expect(translateError('en', { code: 'too_many_rules', message: '', params: { max: 2000 } }, 'en-GB')).toBe('At most 2,000 rules');
    expect(translateError('de', { code: 'too_many_rules', message: '', params: { max: 2000 } }, 'de-CH')).toBe('Höchstens 2’000 Regeln');
    expect(translateError('en', parseError(new Error('{"code":"not_absolute","message":"m","params":{"path":"x/y","field":"path"}}')), 'en-GB')).toBe('Not an absolute path: x/y');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(translateError('en', { code: 'duplicate_rule', message: 'rule id used twice', params: {} }, 'en-GB')).toBe('Rule is used twice (rule id used twice)');
    expect(parseError('plain').code).toBe('other');
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'historySub', { n: 1 })).toBe('1 stored run');
    expect(translate('de', 'historySub', { n: 3 })).toBe('3 gespeicherte Prüfungen');
    expect(translate('en', 'showAllFails', { n: 12 })).toBe('Show all 12 failed checks');
  });
});
