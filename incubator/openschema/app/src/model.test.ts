import { describe, expect, it } from 'vitest';
import type { Project, SymbolDef } from './api';
import lib from '../../crates/openschema-core/data/symbols.json';
import {
  addCable, addDevice, addPage, addSymbol, addWire, arcPath, baseName, columnOf, deleteCable, deleteDevice, deleteSymbol, fmtDate, fmtNumber,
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
