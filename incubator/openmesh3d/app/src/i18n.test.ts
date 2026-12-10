import { describe, expect, it } from 'vitest';
import { parseError } from './api';
import { dicts, translate, translateError, type Key } from './i18n';
import { changeLines } from './model';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n').replace(/\r\n/g, '\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/openmesh3d-core/src/**/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    expect(Object.keys(dicts.de).sort()).toEqual(Object.keys(dicts.en).sort());
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'sbObjects', { n: 1 })).toBe('1 object');
    expect(translate('en', 'sbObjects', { n: 3 })).toBe('3 objects');
    expect(translate('en', 'chg.merged', { n: 1 })).toBe('1 vertex merged');
    expect(translate('de', 'chg.removedFaces', { n: '1’234' })).toBe('1’234 Dreiecke entfernt');
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(150);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
  });

  it('template key families are complete', () => {
    const fam = (prefix: string, values: string[]) => { for (const v of values) expect(`${prefix}.${v}` in dicts.en, `${prefix}.${v}`).toBe(true); };
    const overlays = [...(/pub const OVERLAYS: \[&str; \d+\] = \[([^\]]*)\]/.exec(core)?.[1] ?? '').matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);
    expect(overlays.length).toBe(10);
    fam('chk', overlays.filter((k) => k !== 'overhang'));
    fam('unit', ['micron', 'millimeter', 'centimeter', 'meter', 'inch', 'foot']);
    fam('op', ['weld', 'remove_degenerate', 'remove_duplicates', 'unify_winding', 'orient_outward', 'fill_holes', 'remove_small_shells', 'make_manifold', 'recompute_normals', 'auto', 'simplify', 'remesh', 'smooth', 'transform', 'place_on_bed', 'center', 'face_to_bed', 'icp']);
    fam('opHint', ['weld', 'remove_degenerate', 'remove_duplicates', 'unify_winding', 'orient_outward', 'fill_holes', 'remove_small_shells', 'make_manifold', 'recompute_normals']);
    fam('pc', ['watertight', 'orientation', 'self_intersections', 'degenerate', 'min_wall', 'min_feature', 'overhang', 'build_volume', 'on_bed']);
    fam('status', ['ok', 'warn', 'fail', 'unavailable']);
    fam('verdict', ['ok', 'warn', 'fail']);
    fam('stage', [...core.matchAll(/progress\("([a-z]+)"/g)].map((m) => m[1]));
    fam('reason', [...core.matchAll(/reason: "([a-z_]+)"/g)].map((m) => m[1]));
    fam('warn', [...core.matchAll(/\.add\("([a-z_0-9]+)"/g)].map((m) => m[1]));
    fam('tool', ['select', 'distance', 'angle', 'edge', 'thickness', 'faceToBed']);
    fam('mode', ['shaded', 'wireframe', 'xray']);
    fam('bool', ['union', 'difference', 'intersection']);
    fam('m', ['distance', 'angle', 'edge', 'thickness']);
    fam('tab', ['object', 'analysis', 'repair', 'modify', 'measure', 'print']);
    const lines = changeLines({ op: 'x', vertices_before: 0, vertices_after: 0, faces_before: 0, faces_after: 0, merged_vertices: 1, removed_vertices: 1, split_vertices: 1, removed_faces: 1, added_faces: 1, flipped_faces: 1, moved_vertices: 1, holes_filled: 1, unfilled: [{ edges: 1, reason: 'x', center: [0, 0, 0] }], shells_removed: 1, conflicts: 1, notes: [] });
    for (const l of lines) { expect(l.key in dicts.en, l.key).toBe(true); expect(`${l.key}.one` in dicts.en, l.key).toBe(true); }
  });

  it('every error code and note of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    codes.add('parse');
    expect(codes.size).toBeGreaterThan(15);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
    const notes = new Set([...core.matchAll(/notes\.push\((?:"([a-z_0-9]+)"|format!\("([a-z_]+):)/g)].map((m) => m[1] ?? m[2]));
    expect(notes.size).toBeGreaterThan(10);
    for (const n of notes) expect(`note.${n}` in dicts.en, n).toBe(true);
  });

  it('translates errors and keeps unknown codes as raw text', () => {
    expect(translateError('en', parseError(new Error('{"code":"too_many_triangles","message":"x","params":{"limit":50000000}}')), 'en-GB')).toBe('Too many triangles (limit 50,000,000)');
    expect(translateError('de', { code: 'too_many_triangles', message: 'x', params: { limit: 50000000 } }, 'de-CH')).toContain('50’000’000');
    expect(translateError('en', { code: 'parse', message: 'bad header', params: { format: 'ply' } }, 'en-GB')).toBe('Could not read the PLY file: bad header');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
  });
});
