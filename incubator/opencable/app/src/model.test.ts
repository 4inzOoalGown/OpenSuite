import { describe, expect, it } from 'vitest';
import type { Analysis, Cable, Project } from './api';
import { cableRows, fitView, fmtDate, fmtDay, fmtNumber, gridStep, index, losesRecords, naturalCmp, nextSort, parseDay, parseNumber, snap, stepsOf, toScreen, toWorld, windowRows, zoomAt } from './model';
import { loadSheet, matchesShow } from './site';

const settings = { max_fill_percent: 40, warn_fill_percent: 30, reserve_per_end_m: 1, area_method: 'circle' as const, capacity_routing: true, numbering: { pattern: 'W{n}', start: 1 }, tray_piece_length_m: 3, support_spacing_m: 1.5, merge_tolerance_m: 0.05 };
const cable = (id: string, tag: string, status: Cable['status'] = 'planned'): Cable => ({ id, tag, type_id: 'T1', from: 'E1', to: 'E2', system: 'P', status, extra_reserve_m: 0, waypoints: [], drum: '', notes: '' });
const project: Project = {
  format: 'opencable-project', version: 1, name: 'x', settings, categories: [], rules: [],
  cable_types: [{ id: 'T1', name: 'Sample 3x1.5', conductors: '3G1.5', cross_section_mm2: 1.5, outer_diameter_mm: 8, weight_kg_per_m: 0.1, min_bend_factor: 4, voltage: '', category: 'power', sample: true }],
  equipment: [{ id: 'E1', tag: '=A', name: '', location: '', x: 0, y: 0, z: 0, node: null }, { id: 'E2', tag: '=B', name: '', location: '', x: 10, y: 0, z: 0, node: null }],
  nodes: [], segments: [], cables: [cable('C1', 'W10'), cable('C2', 'W2', 'pulled'), cable('C3', 'W1')], next_id: 4,
};
const route = (c: string, state: 'routed' | 'no_route', len: number) => ({ cable: c, state, nodes: [], steps: [], path_m: len, drop_from_m: 0, drop_to_m: 0, reserve_m: 0, length_m: len, over_capacity: false, reason: state === 'no_route' ? 'no_path' : null });
const analysis = { routes: [route('C1', 'routed', 12), route('C2', 'routed', 5), route('C3', 'no_route', 0)], segments: [], issues: [], totals: {}, ms: 0 } as unknown as Analysis;

describe('formats', () => {
  it('formats numbers with Swiss and British separators', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2)).toBe('1,234.50');
    expect(fmtNumber(-0.25, 'de-CH', 1)).toBe('-0.3');
    expect(fmtNumber(1234567, 'de-CH')).toBe('1’234’567');
  });
  it('formats dates', () => {
    const d = new Date(2026, 11, 3, 14, 5).getTime();
    expect(fmtDate(d, 'de-CH')).toMatch(/^03\.12\.2026/);
    expect(fmtDate(d, 'en-GB')).toMatch(/^03\/12\/2026/);
  });
  it('parses numbers in both formats and rejects text', () => {
    expect(parseNumber('1’234.5')).toBe(1234.5);
    expect(parseNumber("1'234.5")).toBe(1234.5);
    expect(parseNumber('12,5')).toBe(12.5);
    expect(parseNumber('1,234')).toBe(1234);
    expect(parseNumber(' -3 ')).toBe(-3);
    expect(parseNumber('abc')).toBeNull();
    expect(parseNumber('')).toBeNull();
    expect(parseNumber('1e3')).toBe(1000);
  });
});

describe('cable rows', () => {
  const ix = index(project, analysis);
  it('sorts tags naturally and by length', () => {
    expect(cableRows(project, ix, { q: '', status: '', state: '' }, { key: 'tag', dir: 1 }).map((r) => r.c.tag)).toEqual(['W1', 'W2', 'W10']);
    expect(cableRows(project, ix, { q: '', status: '', state: '' }, { key: 'length', dir: -1 }).map((r) => r.c.tag)).toEqual(['W10', 'W2', 'W1']);
    expect(naturalCmp('S9', 'S11')).toBeLessThan(0);
  });
  it('filters by text, status and problems; unrouted cables have no length', () => {
    const rows = cableRows(project, ix, { q: '', status: '', state: 'problems' }, { key: 'tag', dir: 1 });
    expect(rows.map((r) => r.c.tag)).toEqual(['W1']);
    expect(rows[0].length).toBeNull();
    expect(cableRows(project, ix, { q: '', status: 'pulled', state: '' }, { key: 'tag', dir: 1 }).map((r) => r.c.tag)).toEqual(['W2']);
    expect(cableRows(project, ix, { q: '=b', status: '', state: '' }, { key: 'tag', dir: 1 })).toHaveLength(3);
    expect(cableRows(project, ix, { q: 'w10', status: '', state: '' }, { key: 'tag', dir: 1 })).toHaveLength(1);
  });
  it('toggles sort direction', () => {
    expect(nextSort({ key: 'tag', dir: 1 }, 'tag')).toEqual({ key: 'tag', dir: -1 });
    expect(nextSort({ key: 'tag', dir: -1 }, 'length')).toEqual({ key: 'length', dir: 1 });
  });
});

describe('virtual rows and plan geometry', () => {
  it('renders only the visible window of 20k rows', () => {
    const w = windowRows(28 * 10_000, 700, 28, 20_000);
    expect(w.end - w.start).toBeLessThan(60);
    expect(w.top + (w.end - w.start) * 28 + w.bottom).toBe(20_000 * 28);
  });
  it('fits, converts and zooms around the cursor', () => {
    const v = fitView([{ x: 0, y: 0 }, { x: 100, y: 50 }], 1000, 600, 50);
    const a = toScreen(v, 0, 0);
    const b = toScreen(v, 100, 50);
    expect(a.x).toBeCloseTo(50);
    expect(b.x).toBeCloseTo(950);
    expect(b.y).toBeLessThan(a.y);
    const w = toWorld(v, b.x, b.y);
    expect(w.x).toBeCloseTo(100);
    expect(w.y).toBeCloseTo(50);
    const z = zoomAt(v, 300, 200, 2);
    const p0 = toWorld(v, 300, 200);
    const p1 = toWorld(z, 300, 200);
    expect(p1.x).toBeCloseTo(p0.x);
    expect(p1.y).toBeCloseTo(p0.y);
    expect(gridStep(10)).toBe(5);
    expect(snap(1.26)).toBe(1.5);
    expect(snap(-0.2)).toBeCloseTo(0);
  });
});

describe('installation and labels', () => {
  it('reads and writes days', () => {
    expect(parseDay('3.12.2026')).toBe('2026-12-03');
    expect(parseDay('03/12/2026')).toBe('2026-12-03');
    expect(parseDay('2028-02-29')).toBe('2028-02-29');
    expect(parseDay(' ')).toBe('');
    for (const x of ['31.02.2026', '2026-13-01', '1.1.26', 'today']) expect(parseDay(x), x).toBeNull();
    expect(fmtDay('2026-12-03', 'de-CH')).toBe('03.12.2026');
    expect(fmtDay('2026-12-03', 'en-GB')).toBe('03/12/2026');
  });
  it('shows the steps that follow from the status', () => {
    const done = (s: Cable['status'], install?: Cable['install']) => stepsOf({ ...cable('C1', 'W1', s), install }).map(Boolean);
    expect(done('planned')).toEqual([false, false, false, false]);
    expect(done('pulled', { end_a: {} })).toEqual([true, true, false, false]);
    expect(done('connected')).toEqual([true, true, true, false]);
  });
  it('asks only when entered steps would be lost', () => {
    const c = { ...cable('C1', 'W1', 'connected'), install: { end_a: { by: 'x' } } };
    expect(losesRecords(c, 'planned')).toBe(true);
    expect(losesRecords(c, 'pulled')).toBe(true);
    expect(losesRecords(c, 'connected')).toBe(false);
    expect(losesRecords(cable('C1', 'W1', 'connected'), 'planned')).toBe(false);
  });
  it('filters open work', () => {
    const r = { steps: [{}, {}, null, null], diff_m: 0.001 };
    expect(['', 'todo', 'pulled', 'end_b', 'diff'].map((x) => matchesShow(r, x))).toEqual([true, true, false, true, false]);
    expect(matchesShow({ ...r, diff_m: -1 }, 'diff')).toBe(true);
  });
  it('repairs stored sheet settings', () => {
    expect(loadSheet('nonsense').cols).toBe(3);
    expect(loadSheet('null').rows).toBe(10);
    expect(loadSheet('{"cols":4,"rows":"x","order":"zz","system":"P"}')).toMatchObject({ cols: 4, rows: 10, order: 'cable', system: null });
  });
});
