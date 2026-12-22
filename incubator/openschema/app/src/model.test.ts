import { describe, expect, it } from 'vitest';
import type { Project, Revision, SymbolDef } from './api';
import lib from '../../crates/openschema-core/data/symbols.json';
import {
  addCable, addDevice, addGraphic, addPage, addRevision, allOf, deleteItems, existing, graphicBox, hasSel, inBox, joinSel, moveItems, nextIndex, restore, searchProject, selection, stateOf, toggleSel, toSel, updateGraphic, addSymbol, addWire, arcPath, baseName, columnOf, deleteCable, deleteDevice, deleteSymbol, fmtDate, fmtNumber,
  History, movePage, nextProduct, normRot, parseTag, pinPos, place, rotate, rotateSymbol, route, snap, symbolBox, tagFull, updateWire, wirePoints,
} from './model';

const base = { bridges: [], contacts: {}, label: null, default_name: null };
const defs = new Map((lib.symbols as unknown as SymbolDef[]).map((d) => [d.id, Object.assign({}, base, d) as SymbolDef]));
const blank = (): Project => ({
  format: 'openschema-project', version: 1, name: 'T', fields: [], seq: 1, devices: [], cables: [],
  numbering: { scheme: 'potential', prefix: '', start: 1, digits: 0, potential_names: true },
  pages: [{ id: 'p1', number: '1', type: 'circuit', title: '', function: '', location: '', strip: '', fields: {}, symbols: [], wires: [] }],
});

describe('geometry', () => {
  it('rotates like the core and snaps to the 5 mm grid', () => {
    expect(rotate(1, 2, 0)).toEqual([1, 2]);
    expect(rotate(1, 2, 90)).toEqual([-2, 1]);
    expect(rotate(1, 2, 180)).toEqual([-1, -2]);
    expect(rotate(1, 2, 270)).toEqual([2, -1]);
    expect(normRot(-90)).toBe(270);
    expect(normRot(450)).toBe(90);
    expect(snap(12.4)).toBe(10);
    expect(snap(12.6)).toBe(15);
    expect(place({ x: 100, y: 50, rot: 90 }, 0, -10)).toEqual([110, 50]);
  });
  it('maps x to the ten page columns', () => {
    expect(columnOf(0)).toBe(1);
    expect(columnOf(49.9)).toBe(1);
    expect(columnOf(50)).toBe(2);
    expect(columnOf(409)).toBe(10);
    expect(columnOf(999)).toBe(10);
  });
  it('routes wires orthogonally', () => {
    expect(route([0, 0], [0, 10])).toEqual([[0, 0], [0, 10]]);
    expect(route([0, 0], [10, 20])).toEqual([[0, 0], [0, 20], [10, 20]]);
    expect(route([0, 0], [10, 20], true)).toEqual([[0, 0], [10, 0], [10, 20]]);
  });
  it('finds pin positions and a box around a symbol', () => {
    const coil = defs.get('coil')!;
    const s = { id: 's', symbol: 'coil', x: 100, y: 100, rot: 0 };
    expect(pinPos(s, coil, 'A1')).toEqual([100, 90]);
    expect(pinPos(s, coil, 'nope')).toBeNull();
    const b = symbolBox(s, coil);
    expect(b[0]).toBeLessThan(95);
    expect(b[3]).toBeGreaterThan(110);
  });
  it('draws clockwise arcs on screen', () => {
    expect(arcPath(0, 0, 2, 0, 90)).toBe('M2 0A2 2 0 0 1 0 2');
    expect(arcPath(0, 0, 2, 0, 270)).toContain(' 0 1 1 ');
  });
});

describe('tags', () => {
  it('parses and prints reference designations', () => {
    expect(parseTag('=A1+C1-K1')).toEqual({ function: 'A1', location: 'C1', product: 'K1' });
    expect(parseTag('K3')).toEqual({ function: '', location: '', product: 'K3' });
    expect(parseTag(' +S2 -X1 ')).toEqual({ function: '', location: 'S2', product: 'X1' });
    expect(tagFull({ function: 'A1', location: '', product: 'Q1' })).toBe('=A1-Q1');
  });
});

describe('edits', () => {
  it('places, wires, rotates and deletes symbols without mutating the input', () => {
    const p0 = blank();
    const [p1, a] = addSymbol(p0, 'p1', defs.get('coil')!, 100, 100);
    const [p2, b] = addSymbol(p1, 'p1', defs.get('contact_no')!, 100, 60);
    expect(p0.pages[0].symbols).toHaveLength(0);
    const [p3, w] = addWire(p2, 'p1', { sym: b, pin: '14' }, { sym: a, pin: 'A1' });
    expect(w).toBeTruthy();
    expect(addWire(p3, 'p1', { sym: a, pin: 'A1' }, { sym: b, pin: '14' })[1]).toBeNull();
    expect(addWire(p3, 'p1', { sym: a, pin: 'A1' }, { sym: a, pin: 'A1' })[1]).toBeNull();
    const pts = wirePoints(p3.pages[0], p3.pages[0].wires[0], defs)!;
    expect(pts[pts.length - 1]).toEqual([100, 90]);
    const p4 = rotateSymbol(p3, 'p1', a);
    expect(p4.pages[0].symbols.find((s) => s.id === a)!.rot).toBe(90);
    const p5 = deleteSymbol(p4, 'p1', a, defs);
    expect(p5.pages[0].symbols).toHaveLength(1);
    expect(p5.pages[0].wires[0].b).toEqual({ x: 110, y: 100 });
    expect(p4.pages[0].wires[0].b).toEqual({ sym: a, pin: 'A1' });
  });
  it('sets and clears wire attributes', () => {
    const [p1, w] = addWire(blank(), 'p1', { x: 20, y: 20 }, { x: 40, y: 20 });
    const p2 = updateWire(p1, 'p1', w!, { number: '7', locked: true });
    expect(p2.pages[0].wires[0]).toMatchObject({ number: '7', locked: true });
    const p3 = updateWire(p2, 'p1', w!, { number: '', locked: undefined });
    expect('number' in p3.pages[0].wires[0]).toBe(false);
    expect('locked' in p3.pages[0].wires[0]).toBe(false);
  });
  it('removes device and cable references when those are deleted', () => {
    const [p1, d] = addDevice(blank(), { function: '', location: '', product: 'K1' }, 'gen-ct-3p-1no');
    const [p2, s] = addSymbol(p1, 'p1', defs.get('coil')!, 100, 100);
    const p3 = { ...p2, pages: p2.pages.map((pg) => ({ ...pg, symbols: pg.symbols.map((x) => (x.id === s ? { ...x, device: d } : x)) })) };
    expect(nextProduct(p3, 'K')).toBe('K2');
    expect(deleteDevice(p3, d).pages[0].symbols[0].device).toBeUndefined();
    const [p4, c] = addCable(p3, { function: '', location: '', product: 'W1' }, '', ['1', '2']);
    const [p5, w] = addWire(p4, 'p1', { x: 0, y: 0 }, { x: 10, y: 0 });
    const p6 = updateWire(p5, 'p1', w!, { core: { cable: c, core: '1' } });
    expect(deleteCable(p6, c).pages[0].wires[0].core).toBeUndefined();
  });
  it('adds and orders pages', () => {
    const [p1, id] = addPage(blank(), 'terminal');
    expect(p1.pages.map((p) => p.number)).toEqual(['1', '2']);
    expect(p1.pages[1]).toMatchObject({ id, type: 'terminal' });
    expect(movePage(p1, id, -1).pages[0].id).toBe(id);
    expect(movePage(p1, id, 1)).toBe(p1);
  });
  it('undoes and redoes', () => {
    const h = new History(2);
    const a = blank();
    const b = { ...a, name: 'B' };
    const c = { ...a, name: 'C' };
    h.push(a);
    h.push(b);
    expect(h.undo(c)).toBe(b);
    expect(h.canRedo).toBe(true);
    expect(h.redo(b)).toBe(c);
    h.push(c);
    expect(h.canRedo).toBe(false);
    h.undo(c); h.undo(c);
    expect(h.undo(c)).toBeNull();
  });
});

describe('formats', () => {
  it('uses Swiss separators in German', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2)).toBe('1,234.50');
    expect(fmtDate(new Date(2026, 11, 3), 'de-CH')).toBe('03.12.2026');
    expect(fmtDate(new Date(2026, 11, 3), 'en-GB')).toBe('03/12/2026');
    expect(baseName('C:\\x\\plan.oschema')).toBe('plan.oschema');
    expect(baseName('/x/plan.oschema')).toBe('plan.oschema');
  });
});

describe('selections, texts and frames', () => {
  const setup = () => {
    let [p, a] = addSymbol(blank(), 'p1', defs.get('coil')!, 100, 100);
    let b = '';
    let w: string | null = null;
    let g = '';
    let f = '';
    [p, b] = addSymbol(p, 'p1', defs.get('contact_no')!, 100, 60);
    [p, w] = addWire(p, 'p1', { sym: b, pin: '14' }, { x: 100, y: 80 });
    [p, g] = addGraphic(p, 'p1', { t: 'text', x: 150, y: 50, text: 'Türe\nlinks', size: 3.5, rot: 0 });
    [p, f] = addGraphic(p, 'p1', { t: 'frame', x: 80, y: 40, w: 50, h: 80, title: 'Feld 1' });
    return { p, a, b, w: w!, g, f };
  };
  it('toggles, joins and normalises selections', () => {
    const one = toggleSel(null, { k: 'sym', id: 'a' });
    expect(one).toEqual({ k: 'sym', id: 'a' });
    const two = toggleSel(one, { k: 'gfx', id: 'g' });
    expect(two).toEqual({ k: 'multi', symbols: ['a'], wires: [], graphics: ['g'] });
    expect(hasSel(two, { k: 'gfx', id: 'g' })).toBe(true);
    expect(toggleSel(two, { k: 'sym', id: 'a' })).toEqual({ k: 'gfx', id: 'g' });
    expect(joinSel(one, { symbols: ['a'], wires: ['w'], graphics: [] })).toEqual({ k: 'multi', symbols: ['a'], wires: ['w'], graphics: [] });
    expect(toSel(selection(null))).toBeNull();
  });
  it('selects an area, moves and deletes together', () => {
    const { p, a, b, w, g, f } = setup();
    const all = inBox(p.pages[0], [200, 130, 70, 30], defs);
    expect(all).toEqual({ symbols: [a, b], wires: [w], graphics: [g, f] });
    expect(inBox(p.pages[0], [75, 35, 140, 130], defs).graphics).toEqual([f]);
    expect(allOf(p.pages[0])).toEqual(all);
    const q = moveItems(p, 'p1', all, 10, -5).pages[0];
    expect(q.symbols.map((s) => [s.x, s.y])).toEqual([[110, 95], [110, 55]]);
    expect(q.wires[0].b).toEqual({ x: 110, y: 75 });
    expect(q.graphics?.map((x) => [x.x, x.y])).toEqual([[160, 45], [90, 35]]);
    const r = deleteItems(p, 'p1', { symbols: [b], wires: [], graphics: [g] }, defs).pages[0];
    expect(r.wires[0].a).toEqual({ x: 100, y: 70 });
    expect(r.graphics?.map((x) => x.id)).toEqual([f]);
    expect(existing(r, all)).toEqual({ symbols: [a], wires: [w], graphics: [f] });
  });
  it('turns the box of a text with its rotation', () => {
    const { p, g } = setup();
    const b0 = graphicBox(p.pages[0].graphics![0]);
    const b1 = graphicBox(updateGraphic(p, 'p1', g, { rot: 90 }).pages[0].graphics![0]);
    expect(b1[2] - b1[0]).toBeCloseTo(b0[3] - b0[1]);
    expect(b1[3] - b1[1]).toBeCloseTo(b0[2] - b0[0]);
  });
  it('finds devices, texts, frames, numbers and pages', () => {
    let { p } = setup();
    let id = '';
    [p, id] = addDevice(p, { function: 'A1', location: '', product: 'K1' }, '');
    p.pages[0].symbols[0].device = id;
    p.pages[0].wires[0].number = '17';
    p.pages[0].title = 'Türsteuerung';
    expect(searchProject(p, ' tür ').map((h) => h.kind)).toEqual(['page', 'text']);
    expect(searchProject(p, 'feld').map((h) => [h.kind, h.target])).toEqual([['frame', 'gfx']]);
    expect(searchProject(p, '-k1')[0]).toMatchObject({ kind: 'device', label: '=A1-K1', target: 'sym', id: p.pages[0].symbols[0].id });
    expect(searchProject(p, '17')[0].kind).toBe('wire');
    expect(searchProject(p, '  ')).toEqual([]);
  });
});

describe('revisions', () => {
  const rev = (index: string, state: Project): Revision => ({ id: `r${index}`, index, date: '2026-12-22', name: '', note: '', checksum: '', state });
  it('suggests the next index', () => {
    const p = { ...blank(), fields: [{ key: 'revision', label: 'Rev', value: 'A' }] };
    expect(nextIndex(p)).toBe('A');
    for (const [last, next] of [['A', 'B'], ['Z', 'AA'], ['AZ', 'BA'], ['b', 'c'], ['9', '10'], ['V1.09', 'V1.10'], ['x-y', 'x-y1']]) expect(nextIndex({ ...p, revisions: [rev(last, p)] }), last).toBe(next);
    expect(nextIndex({ ...p, revisions: [rev('B', p), rev('A', p)] })).toBe('C');
  });
  it('keeps frozen states through undo and redo', () => {
    const p = { ...blank(), fields: [{ key: 'revision', label: 'Rev', value: '' }] };
    const q = addRevision(p, rev('A', p));
    expect(q.fields[0].value).toBe('A');
    const back = restore(p, { ...q, seq: 9 });
    expect(back.revisions).toBe(q.revisions);
    expect(back.seq).toBe(9);
    expect('revisions' in restore(q, p)).toBe(false);
    expect(stateOf(addRevision(q, rev('B', q)), q.revisions![0])?.revisions?.map((r) => r.index)).toEqual(['A']);
  });
});
