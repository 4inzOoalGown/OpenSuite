import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n').replace(/\r\n/g, '\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/openbim-core/src/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'sbModels', { n: 1 })).toBe('1 model');
    expect(translate('en', 'sbModels', { n: 3 })).toBe('3 models');
    expect(translate('de', 'issuesN', { n: '1’234' })).toBe('1’234 Pendenzen');
    expect(translate('de', 'planesN', { n: 1 })).toBe('1 Schnittebene');
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(250);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
  });

  it('template key families used in the UI are complete', () => {
    const fam = (prefix: string, values: string[]) => { for (const v of values) expect(`${prefix}.${v}` in dicts.en, `${prefix}.${v}`).toBe(true); };
    const consts = (name: string) => [...(new RegExp(`pub const ${name}: &\\[&str\\] = &\\[([^\\]]*)\\]`).exec(core)?.[1] ?? '').matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);
    expect(consts('DISCIPLINES').length).toBe(6);
    fam('disc', consts('DISCIPLINES'));
    expect(consts('STATUSES').length).toBe(5);
    fam('status', consts('STATUSES'));
    fam('gk', ['mesh', 'bbox', 'partial', 'none']);
    fam('gkHelp', ['bbox', 'partial', 'none']);
    fam('kind', ['hard', 'clearance']);
    fam('chg', ['added', 'removed', 'changed', ...consts('KINDS')]);
    expect(consts('KINDS').length).toBe(4);
    expect(consts('REASONS').length).toBe(8);
    fam('why', consts('REASONS'));
    fam('basis', ['axis', 'wall', 'side', 'base', 'surface', 'mesh']);
    fam('by', ['storey', 'category', 'type', 'material', 'discipline', 'model']);
    fam('m', ['length', 'area', 'volume']);
    fam('sp', ['space']);
    fam('format', ['csv', 'xlsx']);
    fam('section', ['x', 'y', 'z']);
    fam('field', ['tx', 'ty', 'tz', 'rz']);
    fam('stage', [...core.matchAll(/progress\("([a-z]+)"/g)].map((m) => m[1]));
    fam('iv', ['Open', 'In Progress', 'Resolved', 'Closed', 'Low', 'Normal', 'High', 'Critical', 'Issue', 'Clash', 'Request', 'Remark', 'Fault']);
  });

  it('every error code and geometry note of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    for (const c of ['required', 'invalid', 'io']) codes.add(c);
    expect(codes.size).toBeGreaterThan(15);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
    const notes = new Set([...core.matchAll(/notes\.push\("([a-z_0-9]+)"\.into\(\)\)/g)].map((m) => m[1]));
    expect(notes.size).toBeGreaterThan(10);
    for (const n of notes) expect(`note.${n}` in dicts.en, n).toBe(true);
    for (const op of ['difference', 'intersection']) expect(`note.boolean_${op}_ignored` in dicts.en, op).toBe(true);
  });

  it('translates errors with field names and keeps unknown codes as raw text', () => {
    expect(translateError('de', { code: 'required', message: 'title is required', params: { key: 'title' } }, 'de-CH')).toBe('Titel ist erforderlich');
    expect(translateError('en', parseError(new Error('{"code":"io","message":"x","params":{"path":"/a.ifc","error":"No such file"}}')), 'en-GB')).toBe('File error: /a.ifc: No such file');
    expect(translateError('de', { code: 'parse', message: 'p', params: { line: 1234, message: 'unexpected end' } }, 'de-CH')).toBe('Die Datei ist kein gültiges STEP/IFC (Zeile 1234): unexpected end');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
  });
});
