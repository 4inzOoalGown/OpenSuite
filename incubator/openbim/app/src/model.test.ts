import { describe, expect, it } from 'vitest';
import type { ClashRow, Diff, ModelSummary, Room } from './api';
import { applyM, changeRows, filterChanges, filterRooms, roomSums, rowWindow, sharedGuids, b64f32, b64u32, buildTree, catLabel, setCategoryLang, collectElements, farFromOrigin, fmtBytes, fmtDate, fmtLen, fmtMm, fmtNumber, groupClashes, parseNum, transformMatrix } from './model';

describe('formats', () => {
  it('uses the Swiss apostrophe and a point for decimals', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2)).toBe('1,234.50');
    expect(fmtNumber(-0, 'de-CH', 1)).toBe('0.0');
    expect(fmtLen(2600000, 'de-CH')).toBe('2’600’000.000 m');
    expect(fmtMm(0.3, 'de-CH')).toBe('300 mm');
    expect(fmtBytes(16534, 'de-CH')).toBe('16.1 KiB');
  });
  it('formats dates as dd.mm.yyyy in de-CH', () => {
    const d = Date.UTC(2026, 11, 3, 12, 0);
    expect(fmtDate(d, 'de-CH')).toMatch(/^03\.12\.2026/);
    expect(fmtDate('2026-12-03T12:00:00Z', 'en-GB')).toMatch(/^03\/12\/2026/);
    expect(fmtDate('not a date', 'en-GB')).toBe('not a date');
  });
  it('parses numbers typed with Swiss or English separators', () => {
    expect(parseNum('1’234.5')).toBe(1234.5);
    expect(parseNum("1'234")).toBe(1234);
    expect(parseNum('-0,25')).toBe(-0.25);
    expect(parseNum('1,234.5')).toBe(1234.5);
    expect(parseNum('1e-3')).toBe(0.001);
    expect(parseNum('abc')).toBeNull();
    expect(parseNum('')).toBeNull();
  });
  it('labels IFC categories', () => {
    expect(catLabel('IFCDUCTSEGMENT')).toBe('Duct segment');
    expect(catLabel('IFCSPECIALTHING')).toBe('Specialthing');
    setCategoryLang('de');
    expect(catLabel('IFCDUCTSEGMENT')).toBe('Luftkanal');
    expect(catLabel('IFCSPECIALTHING')).toBe('Specialthing');
    setCategoryLang('en');
  });
});

describe('geometry helpers', () => {
  it('decodes little-endian base64 buffers', () => {
    const f = new Float32Array([1.5, -2, 3]);
    const u = new Uint32Array([0, 7, 4294967295]);
    const enc = (a: ArrayBufferView) => btoa(String.fromCharCode(...new Uint8Array(a.buffer)));
    expect([...b64f32(enc(f))]).toEqual([1.5, -2, 3]);
    expect([...b64u32(enc(u))]).toEqual([0, 7, 4294967295]);
  });
  it('builds the same model transform as the core (rotate about pivot, then move)', () => {
    const m = transformMatrix({ tx: 10, ty: 0, tz: 1, rz_deg: 90, pivot: [5, 5, 0] });
    const p = applyM(m, [6, 5, 0]);
    expect(p[0]).toBeCloseTo(15);
    expect(p[1]).toBeCloseTo(6);
    expect(p[2]).toBeCloseTo(1);
    expect(applyM(transformMatrix({ tx: 0, ty: 0, tz: 0, rz_deg: 0, pivot: [1, 2, 3] }), [7, 8, 9])).toEqual([7, 8, 9]);
  });
  it('detects coordinates far from the origin', () => {
    expect(farFromOrigin({ min: [2600000, 1200000, 400], max: [2600010, 1200010, 410] })).toBe(true);
    expect(farFromOrigin({ min: [0, 0, 0], max: [10, 8, 6] })).toBe(false);
    expect(farFromOrigin(null)).toBe(false);
  });
});

describe('tree and clash grouping', () => {
  const s = {
    spatial: [
      { id: 1, guid: 'p', ty: 'IFCPROJECT', name: 'P', long_name: null, elevation: null, parent: null, children: [1], elements: [] },
      { id: 2, guid: 'b', ty: 'IFCBUILDING', name: 'B', long_name: null, elevation: null, parent: 0, children: [3, 2], elements: [] },
      { id: 3, guid: 'og', ty: 'IFCBUILDINGSTOREY', name: 'OG', long_name: null, elevation: 3, parent: 1, children: [], elements: [2] },
      { id: 4, guid: 'eg', ty: 'IFCBUILDINGSTOREY', name: 'EG', long_name: null, elevation: 0, parent: 1, children: [4], elements: [0, 1] },
      { id: 5, guid: 'r', ty: 'IFCSPACE', name: 'Room', long_name: null, elevation: null, parent: 3, children: [], elements: [] },
    ],
    elements: [
      ['g0', 'IFCWALL', 'W1', 3, 3, 'mesh', 'IFCWALL'], ['g1', 'IFCDOOR', 'D1', 3, 3, 'mesh', 'IFCDOOR'], ['g2', 'IFCWALL', 'W2', 2, 2, 'bbox', 'IFCWALL'], ['g3', 'IFCBEAM', 'X', -1, -1, 'mesh', 'IFCBEAM'],
    ],
  } as unknown as ModelSummary;
  it('orders storeys by elevation, hides spaces and groups by category', () => {
    const { roots, unplaced } = buildTree(s, 'm');
    expect(roots).toHaveLength(1);
    const b = roots[0].children[0];
    expect(b.children.map((c) => c.name)).toEqual(['EG', 'OG']);
    expect(b.children[0].children).toHaveLength(0);
    expect(b.children[0].groups.map((g) => g.category)).toEqual(['IFCDOOR', 'IFCWALL']);
    expect(roots[0].count).toBe(3);
    expect(collectElements(roots[0]).sort()).toEqual([0, 1, 2]);
    expect(unplaced.map((g) => g.elements)).toEqual([[3]]);
  });
  it('groups and filters clashes', () => {
    const row = (id: string, group: string, status: string, storey: string) => ({ id, group, status, storey, a: { name: 'Duct', guid: 'a' }, b: { name: 'Beam', guid: 'b' } }) as unknown as ClashRow;
    const rows = [row('1', 'A × B', 'new', 'EG'), row('2', 'A × B', 'resolved', 'OG'), row('3', 'A × C', 'approved', 'EG')];
    const g = groupClashes(rows, 'group', { status: '', q: '' });
    expect(g.map((x) => [x.key, x.rows.length, x.open])).toEqual([['A × B', 2, 1], ['A × C', 1, 0]]);
    expect(groupClashes(rows, 'storey', { status: 'new', q: '' }).map((x) => x.key)).toEqual(['EG']);
    expect(groupClashes(rows, 'status', { status: '', q: 'beam' })).toHaveLength(3);
    expect(groupClashes(rows, 'status', { status: '', q: 'nothing' })).toHaveLength(0);
  });
});

describe('changes and quantities', () => {
  const ref = (guid: string, index: number) => ({ guid, name: `N-${guid}`, category: 'IFCWALL', index, storey: 'EG' });
  const diff: Diff = {
    added: [ref('a', 4)], removed: [ref('r', 2)], unchanged: 7, duplicate_guids_old: [], duplicate_guids_new: [], not_comparable: 0, storeys: [], ms: 1,
    changed: [{
      guid: 'c', name: 'Wall', category: 'IFCWALL', old_index: 1, new_index: 3, geometry: true, moved: 0.5, changes: [{ field: 'Pset.Fire', old: 'EI 30', new: 'EI 60' }],
      kinds: ['position', 'properties'], rotated: false, storey: '1.OG', old_size: null, new_size: null, old_center: null, new_center: null,
    }],
  };
  it('lists every change with its place in both models', () => {
    const rows = changeRows(diff, 'O', 'N');
    expect(rows.map((r) => [r.k, r.old, r.neu])).toEqual([['added', null, { model: 'N', index: 4 }], ['removed', { model: 'O', index: 2 }, null], ['changed', { model: 'O', index: 1 }, { model: 'N', index: 3 }]]);
  });
  it('filters by kind and by old and new values', () => {
    const rows = changeRows(diff, 'O', 'N');
    const guids = (f: string, q = '') => filterChanges(rows, f, q).map((r) => r.guid).join();
    expect([guids(''), guids('changed'), guids('position'), guids('properties'), guids('geometry'), guids('removed')]).toEqual(['a,r,c', 'c', 'c', 'c', '', 'r']);
    expect([guids('', 'ei 60'), guids('', '1.og'), guids('added', 'ei 60')]).toEqual(['c', 'c', '']);
  });
  it('draws only the rows near the visible part', () => {
    expect(rowWindow(5, 0, 300, 28)).toEqual({ from: 0, to: 5, before: 0, after: 0 });
    const w = rowWindow(50000, 28000, 280, 28);
    expect(w).toEqual({ from: 990, to: 1020, before: 990 * 28, after: 48980 * 28 });
    expect(rowWindow(3, 100000, 280, 28).after).toBe(0);
  });
  it('filters rooms and sums file and calculated values apart', () => {
    const amount = (value: number | null, calculated = false) => ({ value, calculated, basis: '', missing: value === null ? 'shape' : null });
    const room = (number: string, name: string, storey: string, area: ReturnType<typeof amount>): Room => ({ model: 'A', index: 0, guid: number, number, name, usage: '', storey, area, height: amount(null), volume: amount(null), conflict: false, whole: false, elements: [] });
    const all = [room('1', 'Living room', 'EG', amount(20)), room('2', 'Bath room', 'EG', amount(5, true)), room('11', 'Living', '', amount(null))];
    const ids = (s: string | null, q: string) => filterRooms(all, s, q).map((r) => r.number).join();
    expect([ids(null, ''), ids('EG', ''), ids('', ''), ids(null, 'room living'), ids('EG', 'bath')]).toEqual(['1,2,11', '1,2', '11', '1', '2']);
    expect(roomSums(all, 'area')).toEqual({ file: 20, fileN: 1, calc: 5, calcN: 1, none: 1 });
  });
  it('counts elements that are in two models', () => {
    const m = (...g: string[]) => ({ elements: g.map((x) => [x, 'IFCWALL', '', 0, 0, 'mesh', ''] as ModelSummary['elements'][number]) });
    expect(sharedGuids([m('a', 'b')])).toBe(0);
    expect(sharedGuids([m('a', 'b', 'b'), m('b', 'c')])).toBe(1);
  });
});
