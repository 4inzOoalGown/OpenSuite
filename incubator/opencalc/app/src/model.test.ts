import { describe, expect, it } from 'vitest';
import type { CalcDef, Catalog, Comparison, InputDef, Outcome } from './api';
import {
  activeInputs, cmpSnapshot, emptyValues, exampleValues, fieldErrors, filterCatalog, formatBytes, formatDate, formatDateTime, isEmpty, joinPath, mergeValues, nextFileName, openedComparison,
  plain, runs, safeFileName, segments, shortcut, snapshot, ticks, tickText, variantName, varyOptions, type Form,
} from './model';

const num = (key: string, sym: string, extra: Partial<InputDef> = {}): InputDef => ({
  key, sym, label: key, kind: 'number', dim: 'x', units: ['V', 'kV'], unit: 'V', default_unit: 'V', rule: 'positive', modes: [], when: null, options: [], example: '230', ...extra,
});

const ohm: CalcDef = {
  id: 'ohm', group: 'basics', title: "Ohm's law", desc: 'U = R · I',
  modes: [{ id: 'I', label: 'I' }, { id: 'U', label: 'U' }],
  inputs: [num('U', 'U', { modes: ['I'] }), num('I', 'I', { modes: ['U'], example: '2' }), num('R', 'R', { units: ['Ω', 'kΩ'], unit: 'Ω', default_unit: 'kΩ', example: '4.7' })],
  outputs: [{ key: 'I', sym: 'I', label: 'Current', final: true }],
};

const cond: CalcDef = {
  id: 'conductor', group: 'installation', title: 'Conductor resistance', desc: 'ρ · ℓ / A',
  modes: [{ id: 'R', label: 'R' }],
  inputs: [
    { ...num('material', ''), kind: 'choice', options: [{ id: 'cu', label: 'Copper' }, { id: 'custom', label: 'Other' }], units: [] },
    num('rho', 'ρ', { when: { key: 'material', values: ['custom'] } }),
    { ...num('R', 'R'), kind: 'list' },
  ],
  outputs: [],
};

const cat: Catalog = {
  groups: [{ id: 'basics', label: 'Basics', calcs: [ohm] }, { id: 'installation', label: 'Installation', calcs: [cond] }],
  list: { min: 2, max: 20 }, variants: { min: 2, max: 6 }, points: { min: 2, max: 201, default: 21 }, not_available: [], not_available_title: '', disclaimer: '',
};

describe('form values', () => {
  it('shows only the inputs of the mode and of the chosen option', () => {
    expect(activeInputs(ohm, 'I', emptyValues(ohm)).map((i) => i.key)).toEqual(['U', 'R']);
    expect(activeInputs(ohm, 'U', emptyValues(ohm)).map((i) => i.key)).toEqual(['I', 'R']);
    const v = emptyValues(cond);
    expect(activeInputs(cond, 'R', v).map((i) => i.key)).toEqual(['material', 'R']);
    expect(activeInputs(cond, 'R', { ...v, material: 'custom' }).map((i) => i.key)).toEqual(['material', 'rho', 'R']);
  });

  it('starts empty with default units and two list rows', () => {
    const v = emptyValues(ohm);
    expect(v.R).toEqual({ value: '', unit: 'kΩ' });
    expect(isEmpty(ohm, 'I', v)).toBe(true);
    expect(emptyValues(cond).R).toHaveLength(2);
    expect(emptyValues(cond).material).toBe('cu');
  });

  it('fills example values and keeps the chosen option', () => {
    const v = exampleValues(ohm);
    expect(v.U).toEqual({ value: '230', unit: 'V' });
    expect(v.R).toEqual({ value: '4.7', unit: 'kΩ' });
    expect(isEmpty(ohm, 'I', v)).toBe(false);
    const c = exampleValues(cond, { ...emptyValues(cond), material: 'custom' });
    expect(c.material).toBe('custom');
    expect((c.R as { value: string }[]).map((x) => x.value)).toEqual(['100', '220', '330']);
  });

  it('merges stored inputs and ignores unknown or malformed ones', () => {
    const v = mergeValues(cond, { material: 'gold', R: [{ value: '1', unit: '' }, { value: '2', unit: 'kΩ' }, { value: '3', unit: 'V' }], extra: { value: '1', unit: 'V' } } as never);
    expect(v.material).toBe('cu');
    expect(v.R).toEqual([{ value: '1', unit: 'V' }, { value: '2', unit: 'kΩ' }, { value: '3', unit: 'V' }]);
    expect('extra' in v).toBe(false);
    expect(mergeValues(ohm, { R: 'x' } as never).R).toEqual({ value: '', unit: 'kΩ' });
  });

  it('detects changes through the snapshot', () => {
    const f: Form = { calc: 'ohm', mode: 'I', values: exampleValues(ohm), name: 'A', notes: '', entryId: 'e1' };
    const s = snapshot(f, ohm);
    expect(snapshot({ ...f, name: ' A ' }, ohm)).toBe(s);
    expect(snapshot({ ...f, values: { ...f.values, U: { value: '231', unit: 'V' } } }, ohm)).not.toBe(s);
    expect(snapshot({ ...f, mode: 'U' }, ohm)).not.toBe(s);
  });
});

describe('catalogue search', () => {
  it('matches title, symbols and group, ignoring case and accents', () => {
    expect(filterCatalog(cat, '').length).toBe(2);
    expect(filterCatalog(cat, 'OHM').flatMap((g) => g.calcs.map((c) => c.id))).toEqual(['ohm']);
    expect(filterCatalog(cat, 'ρ').flatMap((g) => g.calcs.map((c) => c.id))).toEqual(['conductor']);
    expect(filterCatalog(cat, 'installation conductor').length).toBe(1);
    expect(filterCatalog({ ...cat, groups: [{ ...cat.groups[0], calcs: [{ ...ohm, title: 'Ohmsches Gesetz für Rückwärts' }] }] }, 'ruckwarts').length).toBe(1);
    expect(filterCatalog(cat, 'nothing here')).toEqual([]);
  });
});

describe('markup and formatting', () => {
  it('splits subscripts', () => {
    expect(segments('U_0 = I_k · Z_loop')).toEqual([
      { text: 'U', sub: false }, { text: '0', sub: true }, { text: ' = I', sub: false }, { text: 'k', sub: true }, { text: ' · Z', sub: false }, { text: 'loop', sub: true },
    ]);
    expect(segments('a_ b')).toEqual([{ text: 'a_ b', sub: false }]);
    expect(plain('R_eq = 1 / G')).toBe('Req = 1 / G');
  });

  it('formats dates for de-CH and en-GB', () => {
    const t = new Date(2026, 11, 3, 15, 4).getTime() / 1000;
    expect(formatDate(t, 'de')).toBe('03.12.2026');
    expect(formatDate(t, 'en')).toBe('03/12/2026');
    expect(formatDateTime(t, 'de')).toBe('03.12.2026 15:04');
  });

  it('formats sizes with the right grouping', () => {
    expect(formatBytes(512, 'en')).toBe('512 B');
    expect(formatBytes(48 * 1024 + 512, 'en')).toBe('48.5 KiB');
    expect(formatBytes(1234 * 1024, 'de')).toBe('1’234.0 KiB');
    expect(formatBytes(1234 * 1024, 'en')).toBe('1,234.0 KiB');
  });

  it('builds safe file names and paths', () => {
    expect(safeFileName('Panel 1/2: "A"?')).toBe('Panel 1-2- -A--');
    expect(safeFileName('...')).toBe('OpenCalc');
    expect(joinPath('/tmp/x', 'a.pdf')).toBe('/tmp/x/a.pdf');
    expect(joinPath('/tmp/x/', 'a.pdf')).toBe('/tmp/x/a.pdf');
    expect(joinPath('C:\\Users\\me\\Documents', 'a.pdf')).toBe('C:\\Users\\me\\Documents\\a.pdf');
    expect(joinPath('', 'a.pdf')).toBe('a.pdf');
  });
});

describe('field errors', () => {
  it('separates missing values from invalid fields and list items', () => {
    const o = { errors: [
      { key: 'U', code: 'required', message: 'Enter U' },
      { key: 'R', code: 'invalid', message: 'R must be greater than 0.' },
      { key: 'L', code: 'invalid', index: 1, message: 'R2 is not a number.' },
    ] } as unknown as Outcome;
    const e = fieldErrors(o);
    expect(e.missing).toEqual(['Enter U']);
    expect(e.field).toEqual({ R: 'R must be greater than 0.' });
    expect(e.items).toEqual({ L: { 1: 'R2 is not a number.' } });
    expect(e.invalid).toHaveLength(2);
    expect(fieldErrors(null).invalid).toEqual([]);
  });
});

describe('shortcuts', () => {
  const k = (key: string, m: Partial<{ ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean }> = {}, typing = false) =>
    shortcut({ key, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...m }, typing);
  it('maps keys to actions', () => {
    expect(k('s', { ctrlKey: true })).toBe('save');
    expect(k('S', { ctrlKey: true, shiftKey: true })).toBe('saveAs');
    expect(k('e', { metaKey: true })).toBe('export');
    expect(k('E', { ctrlKey: true, shiftKey: true })).toBe('example');
    expect(k('k', { ctrlKey: true })).toBe('search');
    expect(k('n', { ctrlKey: true, altKey: true })).toBe('newProject');
    expect(k('ArrowDown', { altKey: true })).toBe('next');
    expect(k('ArrowUp', { altKey: true })).toBe('prev');
    expect(k('F1')).toBe('help');
    expect(k('B', { ctrlKey: true, shiftKey: true })).toBe('toggleProject');
  });
  it('lets "/" through while typing', () => {
    expect(k('/')).toBe('search');
    expect(k('/', {}, true)).toBeNull();
    expect(k('s')).toBeNull();
  });
});

describe('what if and compare', () => {
  it('offers numbers and list values, not choices', () => {
    const v = { material: 'cu', rho: { value: '1', unit: 'V' }, R: [{ value: '1', unit: 'V' }, { value: '2', unit: 'kV' }] };
    expect(varyOptions(cond, 'R', v).map((o) => [o.key, o.sym, o.unit])).toEqual([['R.0', 'R_1', 'V'], ['R.1', 'R_2', 'kV']]);
    expect(varyOptions(cond, 'R', { ...v, material: 'custom' })[0].key).toBe('rho');
    expect(varyOptions(ohm, 'I', emptyValues(ohm)).map((o) => o.key)).toEqual(['U', 'R']);
  });

  it('makes round ticks that cover the range', () => {
    expect(ticks(0, 10, 5)).toEqual([0, 2, 4, 6, 8, 10]);
    expect(ticks(0.13, 0.47, 5)).toEqual([0.1, 0.2, 0.3, 0.4, 0.5]);
    for (const [a, b] of [[5, 5], [0, 0], [-3, 7], [1e-9, 3e-9], [1e9, 1e12], [999.9, 1000.1]]) {
      const x = ticks(a, b, 5);
      expect(x.length).toBeGreaterThan(1);
      expect(x.length).toBeLessThan(14);
      expect(x[0]).toBeLessThanOrEqual(a);
      expect(x[x.length - 1]).toBeGreaterThanOrEqual(b);
    }
    expect(ticks(NaN, 1, 5)).toEqual([]);
  });

  it('writes tick labels in both number formats', () => {
    expect(tickText(12000, 2000, 'de')).toBe('12’000');
    expect(tickText(12000, 2000, 'en')).toBe('12,000');
    expect(tickText(-0.5, 0.05, 'de')).toBe('−0.50');
    expect(tickText(0.3, 0.1, 'en')).toBe('0.3');
    expect(tickText(2e9, 1e9, 'en')).toBe('2e9');
  });

  it('splits the line at gaps', () => {
    expect(runs([1, 1, 0, 0, 1], (x) => x === 1)).toEqual([{ ok: true, from: 0, to: 1 }, { ok: false, from: 2, to: 3 }, { ok: true, from: 4, to: 4 }]);
    expect(runs([], () => true)).toEqual([]);
  });

  it('suggests a free file name', () => {
    expect(nextFileName('/a b/Ohm - U.csv')).toBe('/a b/Ohm - U (2).csv');
    expect(nextFileName('C:\\x\\Ohm (2).csv')).toBe('C:\\x\\Ohm (3).csv');
    expect(nextFileName('none')).toBe('none (2)');
  });

  it('opens a stored comparison without marking it as changed', () => {
    const c: Comparison = { id: 'c1', name: 'n', calc: 'ohm', mode: 'gone', notes: '', created: 0, modified: 0, variants: [{ name: 'A', inputs: { U: { value: '1', unit: 'kV' } } }, { name: 'B', inputs: {} }] };
    const d = openedComparison(ohm, c);
    expect(d.mode).toBe('I');
    expect(d.variants[0].values.U).toEqual({ value: '1', unit: 'kV' });
    expect(cmpSnapshot(d)).toBe(d.saved);
    expect(cmpSnapshot({ ...d, name: 'x' })).not.toBe(d.saved);
    expect(variantName(['V1', 'V3'], (n) => `V${n}`)).toBe('V2');
  });

  it('treats a form with only choices as empty until one is changed', () => {
    const only: CalcDef = { ...cond, inputs: [cond.inputs[0]] };
    expect(isEmpty(only, 'R', emptyValues(only))).toBe(true);
    expect(isEmpty(only, 'R', { material: 'custom' })).toBe(false);
  });
});
