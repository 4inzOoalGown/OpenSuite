export type V3 = [number, number, number];
export interface Aabb { min: V3; max: V3 }
export interface Transform { tx: number; ty: number; tz: number; rz_deg: number; pivot: V3 }
export interface ModelEntry { id: string; path: string; name: string; discipline: string; visible: boolean; transform: Transform; added_at: number }
export interface ModelState { ok: boolean; schema?: string; elements?: number; has_map_conversion?: boolean; error?: ApiErrorShape }
export interface ApiErrorShape { code: string; message: string; params: Record<string, unknown> }
export interface SetSpec { models: string[]; categories: string[] }
export interface ERef { model: string; index: number; guid: string; name: string; category: string }
export interface ClashRow {
  id: string; kind: 'hard' | 'clearance'; value: number; point: V3; region: Aabb; contained: boolean;
  a: ERef; b: ERef; status: string; group: string; storey: string; issue: string | null; first_seen: number;
}
export interface ClashStats { items_a: number; items_b: number; candidates: number; narrow_tests: number; below_tolerance: number; broad_ms: number; narrow_ms: number }
export interface RunResult { at: number; ms: number; stats: ClashStats; clashes: ClashRow[]; suppressed_openings: number; skipped_hosted: number; missing_models: string[] }
export interface ClashTest { id: string; name: string; a: SetSpec; b: SetSpec; tolerance: number; clearance: number; last?: RunResult | null }
export interface ProjectState { name: string; author: string; models: { entry: ModelEntry; state: ModelState }[]; clash_tests: ClashTest[]; issues: number }

export interface SpatialNode { id: number; guid: string; ty: string; name: string; long_name: string | null; elevation: number | null; parent: number | null; children: number[]; elements: number[] }
export type ElementRow = [guid: string, category: string, name: string, storey: number, spatial: number, kind: string, ty: string];
export interface MapConversion { eastings: number; northings: number; orthogonal_height: number; x_axis_abscissa: number | null; x_axis_ordinate: number | null; scale: number | null; rotation_deg: number }
export interface ProjectedCrs { name: string; description: string | null; geodetic_datum: string | null; vertical_datum: string | null; map_projection: string | null; map_zone: string | null; map_unit: string | null; map_unit_scale: number | null }
export interface Crs {
  map_conversion: MapConversion | null; projected_crs: ProjectedCrs | null; site_ref_latitude: number | null; site_ref_longitude: number | null; site_ref_elevation: number | null;
  site_placement: V3 | null; true_north_deg: number | null; world_origin: V3 | null; context_precision: number | null; notes: string[];
}
export interface ModelSummary {
  id: string; schema: string; schema_supported: boolean;
  header: { name: string; time_stamp: string; author: string[]; organization: string[]; preprocessor: string; originating_system: string; description: string[] };
  unit: { name: string; scale: number; source: string }; crs: Crs; spatial: SpatialNode[]; elements: ElementRow[]; entities: number; bytes: number; parse_ms: number; mesh_ms: number;
  bbox: Aabb | null; geometry: { kinds: Record<string, number>; unsupported: Record<string, number>; notes: Record<string, number> };
  categories: Record<string, number>; disciplines: Record<string, number>; openings: number; warnings: string[];
}
export interface MeshData { origin: V3; elements: number; vertices: number; triangles: number; positions: string; indices: string; ranges: string; boxes: string }
export interface GeomInfo { kind: string; items: string[]; unsupported: string[]; notes: string[]; triangles: number }
export interface Prop { set: string; name: string; value: string; kind: string }
export interface ElementDetail {
  model: string; index: number; express_id: number;
  element: { id: number; guid: string; ty: string; category: string; discipline: string; name: string; object_type: string | null; tag: string | null; predefined: string | null; type_name: string | null; geom: GeomInfo };
  props: Prop[]; materials: string[]; path: { ty: string; name: string; index: number }[]; placement: V3 | null; world_bbox: Aabb | null; host: { index: number; name: string; guid: string } | null;
}
export interface Camera { position: V3; direction: V3; up: V3; fov: number; aspect?: number | null }
export interface Plane { location: V3; direction: V3 }
export interface Viewpoint { guid: string; camera: Camera | null; selection: string[]; default_visibility: boolean; exceptions: string[]; coloring: [string, string[]][]; clipping: Plane[]; snapshot: string | null }
export interface Comment { guid: string; date: string; author: string; text: string; viewpoint: string | null }
export interface Issue {
  guid: string; title: string; description: string; topic_type: string; status: string; priority: string; labels: string[]; assigned_to: string; due_date: string | null; stage: string;
  creation_date: string; creation_author: string; modified_date: string | null; modified_author: string | null; reference_links: string[]; comments: Comment[]; viewpoints: Viewpoint[];
  ifc_files: string[]; clash: string | null;
}
export type ChangeKind = 'added' | 'removed' | 'geometry' | 'position' | 'storey' | 'properties';
export interface FieldChange { field: string; old: string; new: string }
export interface DiffRef { guid: string; name: string; category: string; index: number; storey: string }
export interface Changed {
  guid: string; name: string; category: string; old_index: number; new_index: number; geometry: boolean; moved: number | null; changes: FieldChange[];
  kinds: ChangeKind[]; rotated: boolean; storey: string; old_size: V3 | null; new_size: V3 | null; old_center: V3 | null; new_center: V3 | null;
}
export interface Diff { added: DiffRef[]; removed: DiffRef[]; changed: Changed[]; unchanged: number; duplicate_guids_old: string[]; duplicate_guids_new: string[]; not_comparable: number; storeys: FieldChange[]; ms: number }
export interface Tolerance { length: number; number: number }
export type QtyKey = { k: 'storey' | 'category' | 'type' | 'material' | 'discipline' | 'model' } | { k: 'property'; set: string; name: string };
export interface QtySum { n: number; sum: number; openings: number; basis: Record<string, { n: number; sum: number }> }
export interface QtyRow { key: (string | null)[]; count: number; conflicts: number; measures: { file: QtySum; calculated: QtySum; missing: Record<string, number> }[]; items: Record<string, number[]> }
export interface Quantities { rows: QtyRow[]; total: QtyRow; assemblies: number; ms: number }
export interface Amount { value: number | null; calculated: boolean; basis: string; missing: string | null }
export interface Room {
  model: string; index: number; guid: string; number: string; name: string; usage: string; storey: string;
  area: Amount; height: Amount; volume: Amount; conflict: boolean; whole: boolean; elements: number[];
}
export interface Rooms { rooms: Room[]; twice: number }
export interface PropName { set: string; name: string; n: number }
export interface Info { version: string; data: string; project_file: string; os: string; schemas: string[]; disciplines: string[]; statuses: string[] }
export interface BcfImport { added: number; updated: number; report: { version: string; topics: number; viewpoints: number; comments: number; snapshots: number; warnings: string[] } }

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
  if (raw && typeof raw === 'object' && !(raw instanceof Error) && typeof (raw as ApiError).code === 'string') {
    const r = raw as ApiError;
    return new ApiError(r.code, String(r.message ?? ''), r.params ?? {});
  }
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
  if (!r.ok) throw new ApiError('unreachable', `OpenBIM service not reachable (${r.status})`, { status: r.status });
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

export const api = {
  info: () => call<Info>('info'),
  project: () => call<ProjectState>('project'),
  setProject: (name?: string, author?: string) => call<{ name: string; author: string }>('set_project', { name, author }),
  addModel: (path: string, discipline?: string) => call<{ entry: ModelEntry; summary: ModelSummary }>('add_model', { path, discipline }),
  removeModel: (id: string) => call<unknown>('remove_model', { id }),
  updateModel: (id: string, patch: { visible?: boolean; discipline?: string; name?: string; transform?: Omit<Transform, 'pivot'> & { pivot?: V3 } }) => call<ModelEntry>('update_model', { id, ...patch }),
  model: (id: string) => call<ModelSummary>('model', { id }),
  mesh: (id: string) => call<MeshData>('mesh', { id }),
  element: (id: string, index: number) => call<ElementDetail>('element', { id, index }),
  alignGeoref: (id: string, reference: string) => call<{ transform: Transform; notes: string[] }>('align_georef', { id, reference }),
  saveClashTest: (test: ClashTest) => call<ClashTest>('save_clash_test', { test }),
  deleteClashTest: (id: string) => call<unknown>('delete_clash_test', { id }),
  runClash: (id: string) => call<ClashTest>('run_clash', { id }),
  clashStatus: (test: string, clashes: string[], status: string) => call<{ updated: number }>('clash_status', { test, clashes, status }),
  compare: (old: string, neu: string, tolerance?: Tolerance) => call<Diff>('compare', { old, new: neu, tolerance }),
  exportCompare: (old: string, neu: string, tolerance: Tolerance, guids: string[] | null, path: string, lang: string) => call<{ path: string; rows: number }>('export_compare', { old, new: neu, tolerance, guids, path, lang }),
  quantities: (models: string[], by: QtyKey[]) => call<Quantities>('quantities', { models, by }),
  rooms: (models: string[]) => call<Rooms>('rooms', { models }),
  roomMesh: (id: string, index: number) => call<{ pos: V3[] }>('room_mesh', { id, index }),
  exportRooms: (models: string[], only: [string, number][] | null, path: string, format: string, lang: string) => call<{ path: string; rows: number }>('export_rooms', { models, only, path, format, lang }),
  quantityProps: (models: string[]) => call<PropName[]>('quantity_props', { models }),
  exportQuantities: (models: string[], by: QtyKey[], path: string, format: string, lang: string) => call<{ path: string; rows: number }>('export_quantities', { models, by, path, format, lang }),
  issues: () => call<Issue[]>('issues'),
  saveIssue: (issue: Issue) => call<Issue>('save_issue', { issue }),
  deleteIssue: (guid: string) => call<unknown>('delete_issue', { guid }),
  addComment: (guid: string, text: string, viewpoint?: string) => call<Comment>('add_comment', { guid, text, viewpoint }),
  saveSnapshot: (png: string) => call<{ snapshot: string; bytes: number }>('save_snapshot', { png }),
  snapshot: (name: string) => call<string>('snapshot', { name }),
  issueFromClash: (test: string, clash: string, viewpoint?: Viewpoint) => call<Issue>('issue_from_clash', { test, clash, viewpoint }),
  bcfExport: (path: string, version: string, guids?: string[]) => call<{ path: string; topics: number; version: string; bytes: number }>('bcf_export', { path, version, guids }),
  bcfImport: (path: string) => call<BcfImport>('bcf_import', { path }),
  report: (dir: string, lang: string, old?: string, neu?: string) => call<{ files: string[]; models: number; clashes: number; issues: number }>('report', { dir, lang, old, new: neu }),
  exportCopy: (id: string, path: string) => call<{ path: string; placements: number; bytes: number }>('export_copy', { id, path }),
  pickFile: (kind: 'ifc' | 'bcf' | 'csv' | 'xlsx', save = false) => raw<string | null>('pick_file', { kind, save }).catch((e) => { throw parseError(e); }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
