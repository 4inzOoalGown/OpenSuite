import { describe, expect, it } from 'vitest';
import { parseError } from './api';
import { dicts, translate, translateError, type Key } from './i18n';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n').replace(/\r\n/g, '\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/opencable-core/src/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+(?::\d+)?)\}/g)].map((m) => m[1]).sort().join(',');
const has = (k: string) => k in dicts.en;

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('Swiss German spelling without sharp s', () => {
    for (const v of Object.values(dicts.de)) expect(v.includes('ß'), v).toBe(false);
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'cablesN', { n: '1' })).toBe('1 cable');
    expect(translate('en', 'cablesN', { n: '2' })).toBe('2 cables');
    expect(translate('de', 'sb.over', { n: '1’234' })).toBe('1’234 Segmente überfüllt');
    expect(translate('de', 'sb.over', { n: 1 })).toBe('1 Segment überfüllt');
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(250);
    for (const k of used) expect(has(k), k).toBe(true);
    for (const v of ['plan', 'cables', 'types', 'equipment', 'network', 'pulling', 'materials', 'rules', 'issues', 'drums', 'progress', 'labels']) expect(has(`view.${v}`), v).toBe(true);
    for (const s of ['routed', 'locked', 'no_route', 'invalid', 'unconnected']) expect(has(`state.${s}`), s).toBe(true);
    for (const s of ['empty', 'ok', 'warn', 'over']) expect(has(`fill.${s}`), s).toBe(true);
    for (const s of ['tray', 'ladder', 'mesh', 'trunking', 'conduit']) expect(has(`kind.${s}`), s).toBe(true);
    for (const s of ['csv_cables', 'csv_pulling', 'csv_segments', 'csv_materials', 'csv_issues', 'xlsx', 'html', 'md', 'ifc', 'pdf_cutting', 'csv_cutting', 'xlsx_cutting', 'csv_progress', 'pdf_labels', 'csv_labels']) expect(has(`exp.${s}`), s).toBe(true);
    for (const s of ['csv', 'xlsx', 'html', 'md', 'ifc', 'pdf_cutting', 'xlsx_cutting', 'pdf_labels']) expect(has(`expHint.${s}`), s).toBe(true);
    for (const s of ['pulled', 'end_a', 'end_b', 'tested']) for (const k of ['step', 'stepShort', 'inst.todo']) expect(has(`${k}.${s}`), s).toBe(true);
    for (const s of ['cable', 'walk']) expect(has(`lab.order.${s}`), s).toBe(true);
  });

  it('every error code, issue, reason, fitting, skip reason and undo label of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    for (const c of ['required', 'invalid', 'not_found', 'io']) codes.add(c);
    expect(codes.size).toBeGreaterThan(30);
    for (const c of codes) expect(has(`err.${c}`), c).toBe(true);
    const issues = new Set([...core.matchAll(/issue\("([a-z_]+)"/g)].map((m) => m[1]));
    expect(issues.size).toBe(8);
    for (const i of issues) expect(has(`issue.${i}`), i).toBe(true);
    const reasons = new Set([...core.matchAll(/RouteState::\w+, "([a-z_]+)"\)/g), ...core.matchAll(/"(unknown_type|unknown_equipment|no_nodes|constraints|no_path)"/g)].map((m) => m[1]));
    expect(reasons.size).toBeGreaterThan(5);
    for (const r of reasons) expect(has(`reason.${r}`), r).toBe(true);
    const skips = new Set([...core.matchAll(/reason: "([a-z_]+)",?\s*\}/g)].map((m) => m[1]));
    expect(skips.size).toBe(3);
    for (const s of skips) expect(has(`skip.${s}`), s).toBe(true);
    const acts = new Set([...core.matchAll(/self\.(?:mutate|change)\(\s*"([^"]+)"/g)].map((m) => m[1]));
    expect(acts.size).toBeGreaterThan(15);
    for (const a of acts) expect(has(`act.${a.replace(/ /g, '_')}`), a).toBe(true);
    const fields = new Set([...core.matchAll(/\.with\("field", "([a-z_0-9]+)"\)/g), ...core.matchAll(/Error::invalid\("([a-z_0-9]+)"/g), ...core.matchAll(/\b(?:text|positive|non_negative|percent)\("([a-z_0-9]+)"/g)].map((m) => m[1]));
    expect(fields.size).toBeGreaterThan(25);
    for (const f of fields) expect(has(`ef.${f}`), f).toBe(true);
    for (const f of ['bend_horizontal', 'bend_vertical', 'tee', 'cross']) expect(has(`fit.${f}`), f).toBe(true);
  });

  it('translates errors with field names and Swiss number formats', () => {
    expect(translateError('de', { code: 'required', message: '', params: { field: 'path' } }, 'de-CH')).toBe('Dateipfad ist erforderlich');
    expect(translateError('en', { code: 'too_long', message: '', params: { field: 'tag', max: 1200 } }, 'en-GB')).toBe('Tag: at most 1,200 characters');
    expect(translateError('de', { code: 'too_long', message: '', params: { field: 'tag', max: 1200 } }, 'de-CH')).toBe('Kennzeichen: höchstens 1’200 Zeichen');
    expect(translateError('de', { code: 'not_found', message: '', params: { what: 'cable type', key: 'T9' } }, 'de-CH')).toBe('Kabeltyp T9 nicht gefunden');
    expect(translateError('en', { code: 'pattern_needs_n', message: '', params: { field: 'pattern' } }, 'en-GB')).toBe('The numbering pattern needs {n}');
    expect(translateError('en', parseError(new Error('{"code":"compartments_too_wide","message":"m","params":{"total":250,"width":200}}')), 'en-GB')).toBe('The compartments (250 mm) are wider than the segment (200 mm)');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
  });
});
