import { describe, expect, it } from 'vitest';
import type { Change } from './api';
import { angleDeg, centredSection, changeLines, dist, exportName, fmtArea, fmtCount, fmtDate, fmtLen, fmtNumber, fmtValue, isNoop, parseMeshBuffer, parseNum, parseOverlay, sectionPlane, sectionRange, suggestedEdge, type SectionState } from './model';

const change = (p: Partial<Change> = {}): Change => ({
  op: 'weld', vertices_before: 8, vertices_after: 8, faces_before: 12, faces_after: 12, merged_vertices: 0, removed_vertices: 0, split_vertices: 0, removed_faces: 0, added_faces: 0,
  flipped_faces: 0, moved_vertices: 0, holes_filled: 0, unfilled: [], shells_removed: 0, conflicts: 0, notes: [], ...p,
});

function meshBuf(nv: number, nf: number, rev: number, origin: [number, number, number]) {
  const b = new ArrayBuffer(48 + nv * 12 + nf * 12);
  const dv = new DataView(b);
  'OM3D'.split('').forEach((c, i) => dv.setUint8(i, c.charCodeAt(0)));
  [1, nv, nf, rev, 0].forEach((x, i) => dv.setUint32(4 + i * 4, x, true));
  origin.forEach((x, i) => dv.setFloat64(24 + i * 8, x, true));
  const p = new Float32Array(b, 48, nv * 3);
  p.set([0, 0, 0, 1, 0, 0, 0, 1, 0].slice(0, nv * 3));
  new Uint32Array(b, 48 + nv * 12, nf * 3).set([0, 1, 2].slice(0, nf * 3));
  return b;
}

describe('formatting', () => {
  it('uses Swiss grouping and dot decimals for de-CH', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2)).toBe('1,234.50');
    expect(fmtCount(1234567, 'de-CH')).toBe('1’234’567');
    expect(fmtNumber(-0, 'en-GB')).toBe('0');
  });
  it('formats lengths, areas and small values with sensible decimals', () => {
    expect(fmtLen(10, 'millimeter', 'en-GB')).toBe('10.00 mm');
    expect(fmtArea(600, 'millimeter', 'de-CH')).toBe('600.00 mm²');
    expect(fmtValue(0.000123, 'en-GB')).toBe('0.000123');
    expect(fmtValue(Number.NaN, 'en-GB')).toBe('–');
  });
  it('formats dates as dd.mm.yyyy in de-CH', () => {
    const d = new Date(2026, 11, 3, 14, 5).getTime();
    expect(fmtDate(d, 'de-CH')).toMatch(/^03\.12\.2026/);
  });
  it('parses numbers typed in either locale', () => {
    expect(parseNum('1’234.5')).toBe(1234.5);
    expect(parseNum("1'234.5")).toBe(1234.5);
    expect(parseNum('0,5')).toBe(0.5);
    expect(parseNum('1,234.5')).toBe(1234.5);
    expect(parseNum('-2e-3')).toBe(-0.002);
    expect(parseNum('abc')).toBeNull();
    expect(parseNum('')).toBeNull();
  });
});

describe('binary buffers', () => {
  it('reads the mesh buffer header and arrays', () => {
    const m = parseMeshBuffer(meshBuf(3, 1, 7, [10, 20, 30]));
    expect(m.vertices).toBe(3);
    expect(m.faces).toBe(1);
    expect(m.rev).toBe(7);
    expect(m.origin).toEqual([10, 20, 30]);
    expect([...m.indices]).toEqual([0, 1, 2]);
    expect(m.positions[3]).toBe(1);
  });
  it('rejects truncated or foreign buffers', () => {
    expect(() => parseMeshBuffer(meshBuf(3, 1, 1, [0, 0, 0]).slice(0, 60))).toThrow(/truncated/);
    expect(() => parseMeshBuffer(new ArrayBuffer(10))).toThrow(/short/);
    const b = meshBuf(3, 1, 1, [0, 0, 0]);
    new DataView(b).setUint8(0, 88);
    expect(() => parseMeshBuffer(b)).toThrow(/not a mesh/);
  });
  it('reads overlays', () => {
    const b = new ArrayBuffer(16 + 8);
    const dv = new DataView(b);
    'OMOV'.split('').forEach((c, i) => dv.setUint8(i, c.charCodeAt(0)));
    dv.setUint32(4, 1, true); dv.setUint32(8, 2, true); dv.setUint32(12, 5, true); dv.setUint32(16, 3, true); dv.setUint32(20, 4, true);
    const o = parseOverlay(b);
    expect(o).toMatchObject({ edges: true, count: 2, rev: 5 });
    expect([...o.data]).toEqual([3, 4]);
    expect(() => parseOverlay(b.slice(0, 20))).toThrow(/truncated/);
  });
});

describe('geometry helpers', () => {
  it('measures distance and angle', () => {
    expect(dist([0, 0, 0], [3, 4, 0])).toBe(5);
    expect(angleDeg([1, 0, 0], [0, 0, 0], [0, 1, 0])).toBeCloseTo(90, 10);
    expect(angleDeg([1, 0, 0], [0, 0, 0], [0, 0, 0])).toBeNull();
  });
  it('suggests a remesh edge length from mean triangle size', () => {
    expect(suggestedEdge(17.3, 12, 600)).toBeCloseTo(11, 5);
    expect(suggestedEdge(50, 0, 0)).toBe(1);
  });
  it('builds safe export names', () => {
    expect(exportName('a/b:c', 'stl')).toBe('a_b_c.stl');
    expect(exportName('  ', '3mf')).toBe('mesh.3mf');
  });
});

describe('change reports', () => {
  it('lists only what changed', () => {
    expect(changeLines(change())).toEqual([]);
    expect(isNoop(change())).toBe(true);
    const c = change({ merged_vertices: 3, removed_faces: 2, faces_after: 10, unfilled: [{ edges: 9, reason: 'too_large', center: [0, 0, 0] }] });
    expect(changeLines(c)).toEqual([{ key: 'chg.merged', n: 3 }, { key: 'chg.removedFaces', n: 2 }, { key: 'chg.holesUnfilled', n: 1 }]);
    expect(isNoop(c)).toBe(false);
  });
});

describe('section plane', () => {
  const box = { min: [0, 10, -5] as [number, number, number], max: [20, 30, 5] as [number, number, number], size: [20, 20, 10] as [number, number, number] };
  const st = (p: Partial<SectionState>): SectionState => ({ on: true, axis: 'z', pos: 0, normal: [1, 0, 1], ...p });
  it('keeps axis planes on the typed coordinate', () => {
    expect(sectionRange(st({ axis: 'y' }), box)).toEqual([10, 30]);
    expect(sectionPlane(st({ axis: 'y', pos: 12 }), box)).toEqual({ origin: [10, 12, 0], normal: [0, 1, 0] });
  });
  it('places a free plane by its distance along the direction', () => {
    const s = centredSection(st({ axis: 'free', normal: [3, 4, 0] }), box);
    const [lo, hi] = sectionRange(s, box);
    expect([lo, hi, s.pos].map((x) => Math.round(x * 1e9) / 1e9)).toEqual([8, 36, 22]);
    const p = sectionPlane({ ...s, pos: 24 }, box)!;
    expect(p.normal).toEqual([0.6, 0.8, 0]);
    expect(p.origin[0] * 0.6 + p.origin[1] * 0.8).toBeCloseTo(24, 9);
    expect(sectionPlane(st({ axis: 'free', normal: [0, 0, 0] }), box)).toBeNull();
  });
});
