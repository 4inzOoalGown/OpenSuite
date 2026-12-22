export type V3 = [number, number, number];
export interface BoxInfo { min: V3; max: V3; size: V3 }
export interface Part { name: string; material: string | null }
export interface Warning { code: string; count: number }
export interface Change {
  op: string; vertices_before: number; vertices_after: number; faces_before: number; faces_after: number;
  merged_vertices: number; removed_vertices: number; split_vertices: number; removed_faces: number; added_faces: number; flipped_faces: number;
  moved_vertices: number; holes_filled: number; unfilled: { edges: number; reason: string; center: V3 }[]; shells_removed: number; conflicts: number; notes: string[];
}
export interface HistItem { label: string; change: Change; at: number; ms: number }
export interface ObjectSummary {
  id: number; name: string; source: string | null; format: string | null; unit: string; visible: boolean; vertices: number; faces: number;
  bbox: BoxInfo | null; parts: Part[]; mtllibs: string[]; rev: number; can_undo: string | null; can_redo: string | null; warnings: Warning[]; analyzed: boolean;
  history?: HistItem[];
}
export interface ShellInfo { faces: number; area: number; volume: number; closed: boolean; inward: boolean; bbox: BoxInfo }
export interface HoleInfo { edges: number; perimeter: number; complex: boolean; closed: boolean; center: V3 }
export interface Report {
  vertices: number; faces: number; edges: number; unused_vertices: number; bbox: BoxInfo | null; area: number; volume: number; closed: boolean; volume_reliable: boolean;
  shells: number; shell_list: ShellInfo[]; boundary_edges: number; holes: number; hole_list: HoleInfo[]; nonmanifold_edges: number; nonmanifold_vertices: number;
  inconsistent_edges: number; inward_shells: number; degenerate_faces: number; duplicate_faces: number;
  self_intersections: { faces: number; pairs: number; truncated: boolean } | null;
  thin_wall: { samples: number; hits: number; min: number | null; p5: number | null; median: number | null; below: number; threshold: number; reliable: boolean } | null;
  ms: Record<string, number>;
}
export interface PrintItem { check: string; status: 'ok' | 'warn' | 'fail' | 'unavailable'; value: number | null; limit: number | null; count: number | null; heuristic: boolean }
export interface PrintOpts { min_wall_mm: number; overhang_deg: number; min_feature_mm: number; build_mm: V3; max_overhang_percent: number }
export interface PrintReport { unit_mm: number; items: PrintItem[]; verdict: 'ok' | 'warn' | 'fail'; overhang_faces: number; thin_faces: number }
export interface MaterialOpts { kind: string; density: number; infill_percent: number; wall_mm: number }
export interface MaterialItem { id: number; name: string; rev: number; estimate: { volume_cm3: number | null; solid_g: number | null; printed_g: number | null } }
export interface MaterialResult { items: MaterialItem[]; density: number }
export interface PinOpts { count: number; diameter_mm: number; length_mm: number; clearance_mm: number }
export interface SplitPlan { cuts: { axis: 0 | 1 | 2; at: number }[]; parts: V3; build_mm: V3; size_mm: V3; rev: number }
export interface SplitResult { objects: ObjectSummary[]; created: number[]; volume: number; parts_volume: number; tolerance: number; pins: { wanted: number; placed: number; joints: number; joints_without: number } | null; ms: number }
export interface ArrangeResult { objects: ObjectSummary[]; placed: number; wanted: number; left_out: { id: number; name: string; missing: number; copies: number; reason: 'no_room' | 'too_large' }[]; build_mm: V3; ms: number }
export interface Settings { print: PrintOpts; weld_tolerance: number; default_unit: string; material: MaterialOpts }
export interface Info { version: string; data: string; formats: string[]; units: string[]; overlays: string[]; limits: { max_file_bytes: number; max_triangles: number }; os: string; boolean_engine: string }
export interface Pick { face: number; point: V3; normal: V3; distance: number; edge: [number, number]; edge_points: [V3, V3]; edge_length: number; vertex: number; vertex_point: V3 }
export interface SectionLoop { points: V3[]; closed: boolean; area: number; length: number }
export interface Section { origin: V3; normal: V3; loops: SectionLoop[]; area: number; perimeter: number; open_chains: number; segments: number }
export interface Overhang { angle_deg: number; faces: number; area: number; total_area: number; bed_faces: number }
export interface IcpResult { iterations: number; rms_before: number; rms_after: number; samples: number; matrix: number[][]; converged: boolean }
export interface Thickness { thickness: number | null; from: V3; to: V3 | null; face: number | null }
export type Edit = { change: Change; object: ObjectSummary; steps?: Change[]; max_error?: number; matrix?: number[][] };

export class ApiError extends Error {
  code: string;
  params: Record<string, unknown>;
  constructor(code: string, message: string, params: Record<string, unknown> = {}) {
    super(message);
    this.code = code;
    this.params = params;
  }
}

export function parseError(raw: unknown): ApiError {
  if (raw instanceof ApiError) return raw;
  const text = String((raw as Error)?.message ?? raw);
  try {
    const j = JSON.parse(text);
    if (j && typeof j.code === 'string') return new ApiError(j.code, String(j.message ?? ''), j.params ?? {});
  } catch { /* plain text */ }
  return new ApiError('other', text);
}

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function raw<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new ApiError('unreachable', `OpenMesh3D service not reachable (${r.status})`, { status: r.status });
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  try {
    return await raw<T>('call', { cmd, args });
  } catch (e) {
    throw parseError(e);
  }
}

async function binary(cmd: string, args: Record<string, unknown>): Promise<ArrayBuffer> {
  try {
    if (isDesktop()) {
      const { invoke } = await import('@tauri-apps/api/core');
      return await invoke<ArrayBuffer>('binary', { cmd, args });
    }
    const r = await fetch(`/__bridge/binary/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
    if (r.headers.get('content-type')?.includes('json')) {
      const j = await r.json();
      throw new Error(j.err ?? 'bridge error');
    }
    if (!r.ok) throw new ApiError('unreachable', `OpenMesh3D service not reachable (${r.status})`, { status: r.status });
    return await r.arrayBuffer();
  } catch (e) {
    throw parseError(e);
  }
}

export const api = {
  info: () => call<Info>('info'),
  settings: () => call<Settings>('settings'),
  saveSettings: (s: Partial<Settings>) => call<Settings>('save_settings', s),
  objects: () => call<ObjectSummary[]>('objects'),
  object: (id: number) => call<ObjectSummary>('object', { id }),
  open: (path: string, unit?: string) => call<{ objects: ObjectSummary[]; ms: number }>('open', { path, unit }),
  addPrimitive: (kind: string, size: number) => call<ObjectSummary>('add_primitive', { kind, size }),
  remove: (id: number) => call<unknown>('remove', { id }),
  rename: (id: number, name: string) => call<ObjectSummary>('rename', { id, name }),
  setUnit: (id: number, unit: string) => call<ObjectSummary>('set_unit', { id, unit }),
  setVisible: (id: number, visible: boolean) => call<ObjectSummary>('set_visible', { id, visible }),
  duplicate: (id: number) => call<ObjectSummary>('duplicate', { id }),
  analyze: (id: number, options?: Record<string, unknown>) => call<{ report: Report; unit: string; rev: number }>('analyze', { id, options }),
  repair: (id: number, op: string, params: Record<string, unknown> = {}) => call<Edit>('repair', { id, op, params }),
  simplify: (id: number, a: { target_faces?: number; ratio?: number; max_error?: number }) => call<Edit>('simplify', { id, ...a }),
  remesh: (id: number, edge_length: number, iterations: number, feature_angle: number) => call<Edit>('remesh', { id, edge_length, iterations, feature_angle }),
  smooth: (id: number, iterations: number, lambda: number, mu: number) => call<Edit>('smooth', { id, iterations, lambda, mu }),
  transform: (id: number, t: { translate?: V3; rotate_deg?: V3; scale?: V3 }) => call<Edit>('transform', { id, ...t }),
  placeOnBed: (id: number) => call<Edit>('place_on_bed', { id }),
  center: (id: number) => call<Edit>('center', { id }),
  faceToBed: (id: number, face: number) => call<Edit>('face_to_bed', { id, face }),
  icp: (source: number, target: number, iterations: number) => call<{ result: IcpResult; change: Change; object: ObjectSummary }>('icp', { source, target, iterations }),
  boolean: (a: number, b: number, op: string) => call<{ object: ObjectSummary; ms: number }>('boolean', { a, b, op }),
  pick: (origin: V3, dir: V3, id?: number) => call<{ id: number; hit: Pick } | null>('pick', { origin, dir, id }),
  thickness: (id: number, face: number, point: V3) => call<Thickness>('thickness', { id, face, point }),
  section: (id: number, origin: V3, normal: V3) => call<Section>('section', { id, origin, normal }),
  overhang: (id: number, angle: number) => call<Overhang>('overhang', { id, angle }),
  printability: (id: number, options?: PrintOpts) => call<{ report: PrintReport; options: PrintOpts }>('printability', { id, options }),
  exportFile: (ids: number[], path: string, format: string, ascii: boolean, unit: string) => call<{ path: string; bytes: number; format: string; unit: string }>('export', { ids, path, format, ascii, unit }),
  splitPlan: (id: number, build_mm: V3, pins: PinOpts | null) => call<SplitPlan>('split_plan', { id, build_mm, pins }),
  split: (id: number, plane: { origin: V3; normal: V3 }, pins: PinOpts | null) => call<SplitResult>('split', { id, ...plane, pins }),
  splitFit: (id: number, build_mm: V3, pins: PinOpts | null) => call<SplitResult>('split', { id, fit: true, build_mm, pins }),
  arrange: (items: { id: number; copies: number }[], gap_mm: number, turn: boolean, build_mm: V3) => call<ArrangeResult>('arrange', { items, gap_mm, turn, build_mm }),
  material: (ids: number[], options: MaterialOpts) => call<MaterialResult>('material', { ids, options }),
  undo: (id: number) => call<{ label: string; object: ObjectSummary; objects?: ObjectSummary[] }>('undo', { id }),
  redo: (id: number) => call<{ label: string; object: ObjectSummary; objects?: ObjectSummary[] }>('redo', { id }),
  meshBuffer: (id: number) => binary('mesh_buffer', { id }),
  overlay: (id: number, kind: string) => binary('overlay', { id, kind }),
  pickFile: (save: boolean, name?: string) => raw<string | null>('pick_file', { save, name }).catch((e) => { throw parseError(e); }),
};
