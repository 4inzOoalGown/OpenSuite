import { describe, expect, it } from 'vitest';
import { checkText, dicts, translate, translateError, type Key } from './i18n';
import { parseError } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n').replace(/\r\n/g, '\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/openschema-core/src/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
    expect(Object.keys(dicts.de).length).toBe(Object.keys(dicts.en).length);
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(150);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
  });

  it('every dynamic key family is complete', () => {
    const fam: Record<string, string[]> = {
      pt: ['circuit', 'single_line', 'distribution', 'principle', 'terminal', 'revisions'],
      ptShort: ['circuit', 'single_line', 'distribution', 'principle', 'terminal', 'revisions'],
      menu: ['file', 'edit', 'page', 'project', 'view'],
      left: ['pages', 'devices', 'cables'],
      tab: ['checks', 'wires', 'terminals', 'cables', 'bom', 'nets', 'find', 'changes'],
      lib: ['symbols', 'blocks'],
      tool: ['select', 'wire', 'text', 'line', 'frame'],
      gfx: ['text', 'line', 'frame'],
      hit: ['page', 'device', 'cable', 'wire', 'symbol', 'text', 'frame'],
      sev: ['error', 'warning', 'info'],
      cat: ['control', 'power', 'loads', 'connections', 'overview'],
      contact: ['no', 'nc', 'power_no'],
      kind: ['no', 'nc', 'power_no'],
      path: ['open', 'save', 'pdf', 'dxf', 'csv', 'changes', 'state', 'block_import', 'block_export'],
      pathAction: ['open', 'save', 'pdf', 'dxf', 'csv', 'changes', 'state', 'block_import', 'block_export'],
      pathHint: ['open', 'save', 'pdf', 'dxf', 'csv', 'changes', 'state', 'block_import', 'block_export'],
      scheme: ['potential', 'page_column', 'wire'],
    };
    for (const [f, list] of Object.entries(fam)) for (const k of list) expect(`${f}.${k}` in dicts.en, `${f}.${k}`).toBe(true);
    const lib = raw(import.meta.glob(['../../crates/openschema-core/data/symbols.json'], { query: '?raw', import: 'default', eager: true }));
    for (const c of new Set([...lib.matchAll(/"cat": "([a-z_]+)"/g)].map((m) => m[1]))) expect(`cat.${c}` in dicts.en, c).toBe(true);
  });

  it('every report column of the core has a label', () => {
    const rep = core.slice(core.indexOf('pub const KINDS'));
    const cols = new Set([...rep.matchAll(/cols\(&\[([^\]]+)\]/g)].flatMap((m) => [...m[1].matchAll(/"([a-z_]+)"/g)].map((x) => x[1])));
    expect(cols.size).toBeGreaterThan(15);
    for (const c of cols) expect(`col.${c}` in dicts.en, c).toBe(true);
  });

  it('every error and check code of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    for (const c of ['desktop_only', 'unreachable']) codes.add(c);
    expect(codes.size).toBeGreaterThan(14);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
    const checks = new Set([...core.matchAll(/(?:push!|issue|mk)\(\s*"([a-z_]+)",\s*"(?:error|warning|info)"/g), ...core.matchAll(/code: "([a-z_]+)"/g)].map((m) => m[1]));
    expect(checks.size).toBeGreaterThan(20);
    for (const c of checks) expect(`chk.${c}` in dicts.en, c).toBe(true);
  });

  it('fills check messages and plurals', () => {
    expect(checkText('en', { code: 'too_many_contacts', params: { tag: '-K1', kind: 'no', used: 2, allowed: 1 } })).toBe('-K1: 2 NO contacts used, component has 1');
    expect(checkText('de', { code: 'too_many_contacts', params: { tag: '-K1', kind: 'nc', used: 2, allowed: 1 } })).toBe('-K1: 2 Ö-Kontakte verwendet, Bauteil hat 1');
    expect(checkText('de', { code: 'short_circuit', params: { names: 'L1, N' } })).toBe('Kurzschluss zwischen L1, N');
    expect(checkText('en', { code: 'unconnected_pin', params: { tag: '', pin: 'A1' } })).toBe('Connection point ?:A1 is not connected');
    expect(checkText('en', { code: 'something_new', params: {} })).toBe('something_new');
    expect(translate('en', 'pagesCount', { n: 1 })).toBe('1 page');
    expect(translate('de', 'pagesCount', { n: '1’234' })).toBe('1’234 Seiten');
  });

  it('translates core errors and keeps unknown messages', () => {
    const e = parseError(JSON.stringify({ code: 'not_absolute', message: 'path must be absolute', params: { path: 'a.oschema' } }));
    expect(translateError('de', e)).toBe('Kein absoluter Pfad: a.oschema');
    expect(translateError('en', { code: 'zzz', message: 'raw text', params: {} })).toBe('raw text');
  });
});
