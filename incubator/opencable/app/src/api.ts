export type Status = 'planned' | 'pulled' | 'connected';
export type SegmentKind = 'tray' | 'ladder' | 'mesh' | 'trunking' | 'conduit';
export type RouteState = 'routed' | 'locked' | 'no_route' | 'invalid' | 'unconnected';
export type FillState = 'empty' | 'ok' | 'warn' | 'over';
export type RuleKind = 'separate_compartment' | 'separate_segment';

export const STATUSES: Status[] = ['planned', 'pulled', 'connected'];
export const KINDS: SegmentKind[] = ['tray', 'ladder', 'mesh', 'trunking', 'conduit'];

export type StepKind = 'pulled' | 'end_a' | 'end_b' | 'tested';
export const STEPS: StepKind[] = ['pulled', 'end_a', 'end_b', 'tested'];

export interface Numbering { pattern: string; start: number }
export interface Settings {
  max_fill_percent: number; warn_fill_percent: number; reserve_per_end_m: number; area_method: 'circle' | 'square';
  capacity_routing: boolean; numbering: Numbering; tray_piece_length_m: number; support_spacing_m: number; merge_tolerance_m: number;
}
export interface Category { id: string; name: string; color: string }
export interface Rule { id: string; a: string; b: string; kind: RuleKind; note: string }
export interface CableType {
  id: string; name: string; conductors: string; cross_section_mm2: number; outer_diameter_mm: number; weight_kg_per_m: number;
  min_bend_factor: number; voltage: string; category: string; sample: boolean;
}
export interface Equipment { id: string; tag: string; name: string; location: string; x: number; y: number; z: number; node: string | null; ifc_guid?: string }
export interface Node { id: string; name: string; x: number; y: number; z: number; source?: string }
export interface Compartment { name: string; width_mm: number; allowed: string[] }
export interface Segment {
  id: string; name: string; from: string; to: string; kind: SegmentKind; width_mm: number; height_mm: number;
  max_fill_percent: number | null; allowed: string[]; compartments: Compartment[]; ifc_guid?: string;
}
export interface Step { segment: string; compartment: number }
export interface StoredRoute { nodes: string[]; steps: Step[]; length_m: number; invalid?: boolean }
export interface Done { date?: string; by?: string }
export interface Install { pulled?: Done; end_a?: Done; end_b?: Done; tested?: Done; length_m?: number }
export interface Drum { id: string; name: string; type_id: string; length_m: number; count: number }
export interface Cable {
  id: string; tag: string; type_id: string; from: string; to: string; system: string; status: Status; extra_reserve_m: number;
  waypoints: string[]; drum: string; notes: string; route?: StoredRoute | null; drum_auto?: boolean; install?: Install;
}
export interface Project {
  format: string; version: number; name: string; settings: Settings; categories: Category[]; rules: Rule[]; cable_types: CableType[];
  equipment: Equipment[]; nodes: Node[]; segments: Segment[]; cables: Cable[]; drums?: Drum[]; next_id: number;
}
export interface CableRoute {
  cable: string; state: RouteState; nodes: string[]; steps: Step[]; path_m: number; drop_from_m: number; drop_to_m: number;
  reserve_m: number; length_m: number; over_capacity: boolean; reason: string | null;
}
export interface CompLoad { name: string; area_mm2: number; used_mm2: number; fill_percent: number; reserve_mm2: number; cables: number; categories: string[] }
export interface SegmentLoad {
  segment: string; length_m: number; area_mm2: number; used_mm2: number; fill_percent: number; max_percent: number; reserve_mm2: number;
  cables: number; compartments: CompLoad[]; state: FillState; conflict: boolean;
}
export interface Issue { kind: string; severity: 'error' | 'warning'; segment: string | null; cables: string[]; params: Record<string, unknown> }
export interface Totals {
  cables: number; routed: number; locked: number; no_route: number; invalid: number; unconnected: number; over_capacity: number;
  segments: number; segments_over: number; segments_warn: number; separation: number; cable_length_m: number; tray_length_m: number;
}
export interface Analysis { routes: CableRoute[]; segments: SegmentLoad[]; issues: Issue[]; totals: Totals; ms: number }
export interface Snapshot {
  revision: number; path: string | null; dirty: boolean; undo: string | null; redo: string | null; affected: string[];
  project: Project; analysis: Analysis;
}
export interface Change<T = unknown> { revision: number; affected: string[]; result: T }
export interface Info { version: string; data: string; path: string | null; recent: string[] }
export interface PullItem {
  cable: string; tag: string; drum: string; type_name: string; from: string; to: string; length_m: number; route: string[];
  segments: string[]; bend_radius_mm: number | null; weight_kg: number; status: Status;
}
export interface Materials {
  trays: { kind: SegmentKind; width_mm: number; height_mm: number; length_m: number; pieces_est: number; supports_est: number }[];
  fittings: { kind: string; width_mm: number; count: number }[];
  cables: { type_id: string; name: string; cables: number; length_m: number; weight_kg: number }[];
  drums: { drum: string; type_id: string; name: string; cables: number; length_m: number }[];
  unrouted_cables: number;
}
export interface IfcData {
  schema: string; unit_m: number; unit_assumed: boolean; entities: number;
  segments: { guid: string; name: string; kind: SegmentKind; width_mm: number; height_mm: number }[];
  fittings: unknown[]; equipment: { tag: string; name: string; ifc_type: string }[]; cable_segments: number;
  skipped: { entity: number; ifc_type: string; reason: string }[];
}
export interface Applied {
  nodes_added: number; segments_added: number; segments_replaced: number; segments_split: number; equipment_added: number; equipment_updated: number; skipped: number;
}
export interface Cut {
  cable: string; tag: string; type_name: string; from: string; to: string; length_m: number | null; rest_m: number | null; status: Status;
  fixed: boolean; measured: boolean; wrong_type: boolean;
}
export interface DrumUse {
  drum: string; known: boolean; type_id: string; type_name: string; length_m: number | null; used_m: number; rest_m: number | null; over: boolean; cuts: Cut[];
}
export interface DrumOrder {
  type_id: string; type_name: string; cables: number; length_m: number; longest_m: number; drum_length_m: number | null; drums: number; too_long: number;
}
export interface DrumPlan { drums: DrumUse[]; unassigned: Cut[]; order: DrumOrder[]; pending: number; unrouted: number; pulled_without_drum: number }
export interface ProgressRow {
  cable: string; tag: string; type_name: string; category: string; system: string; from: string; to: string; status: Status; steps: (Done | null)[];
  planned_m: number | null; actual_m: number | null; diff_m: number | null;
}
export interface ProgressGroup { key: string; cables: number; done: number[]; finished: number; planned_m: number; measured: number; diff_m: number }
export interface Progress { total: ProgressGroup; systems: ProgressGroup[]; categories: ProgressGroup[]; rows: ProgressRow[] }
export interface Sheet {
  page_width_mm: number; page_height_mm: number; cols: number; rows: number; top_mm: number; right_mm: number; bottom_mm: number; left_mm: number;
  gap_x_mm: number; gap_y_mm: number; start: number; order: 'cable' | 'walk'; qr: boolean; frame: boolean; system: string | null; status: Status | null;
}
export interface LabelPreview {
  labels: number; pages: number; width_mm: number; height_mm: number; qr_mm: number; tag_pt: number; small_pt: number;
  first: { tag: string; end: string; lines: { text: string; bold: boolean }[] }[];
}
export type ExportKind = 'csv_cables' | 'csv_pulling' | 'csv_segments' | 'csv_materials' | 'csv_issues' | 'xlsx' | 'html' | 'md' | 'ifc'
  | 'pdf_cutting' | 'csv_cutting' | 'xlsx_cutting' | 'csv_progress' | 'pdf_labels' | 'csv_labels';
export interface Exported { path: string; bytes: number; kind: string; shortened: number; replaced: number }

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
  if (!r.ok) throw new ApiError('unreachable', `OpenCable service not reachable (${r.status})`, { status: r.status });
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
  snapshot: () => call<Snapshot>('snapshot'),
  newProject: (name: string, sample: boolean, force: boolean) => call<Snapshot>('new', { name, sample, force }),
  open: (path: string, force: boolean) => call<Snapshot>('open', { path, force }),
  save: (path?: string) => call<{ path: string; backup: string | null }>('save', { path }),
  undo: () => call<{ revision: number; label: string }>('undo'),
  redo: () => call<{ revision: number; label: string }>('redo'),
  setName: (name: string) => call<Change>('set_name', { name }),
  setSettings: (settings: Settings) => call<Change>('set_settings', { settings }),
  setCategories: (categories: Category[], rules: Rule[]) => call<Change>('set_categories', { categories, rules }),
  upsertType: (type: CableType) => call<Change<string>>('upsert_type', { type }),
  deleteType: (id: string) => call<Change>('delete_type', { id }),
  upsertEquipment: (equipment: Equipment) => call<Change<string>>('upsert_equipment', { equipment }),
  deleteEquipment: (id: string) => call<Change>('delete_equipment', { id }),
  upsertNode: (node: Node) => call<Change<string>>('upsert_node', { node }),
  deleteNode: (id: string, cascade: boolean) => call<Change<number>>('delete_node', { id, cascade }),
  upsertSegment: (segment: Segment) => call<Change<string>>('upsert_segment', { segment }),
  deleteSegment: (id: string) => call<Change>('delete_segment', { id }),
  upsertCable: (cable: Cable) => call<Change<{ id: string; tag: string }>>('upsert_cable', { cable }),
  duplicateCable: (id: string) => call<Change<{ id: string; tag: string }>>('duplicate_cable', { id }),
  deleteCables: (ids: string[]) => call<Change<number>>('delete_cables', { ids }),
  setCableField: (ids: string[], field: string, value: unknown) => call<Change<number>>('set_cable_field', { ids, field, value }),
  renumber: (ids?: string[]) => call<Change<{ id: string; from: string; to: string }[]>>('renumber', { ids }),
  previewTag: (pattern: string) => call<string>('preview_tag', { pattern }),
  pulling: () => call<PullItem[]>('pulling'),
  materials: () => call<Materials>('materials'),
  exportTo: (kind: ExportKind, path: string, lang: string, delimiter: string, extra: { sheet?: Sheet; exact?: boolean } = {}) => call<Exported>('export', { kind, path, lang, delimiter, ...extra }),
  progress: () => call<Progress>('progress'),
  setStep: (ids: string[], step: StepKind, done: boolean, date = '', by = '') => call<Change<number>>('set_step', { ids, step, done, date, by }),
  setActual: (id: string, length_m: number | null) => call<Change>('set_actual', { id, length_m }),
  drumPlan: () => call<DrumPlan>('drum_plan'),
  upsertDrum: (drum: Drum) => call<Change<string>>('upsert_drum', { drum }),
  deleteDrum: (id: string) => call<Change>('delete_drum', { id }),
  assignDrums: () => call<Change<{ assigned: number; missing: number; changed: number }>>('assign_drums'),
  clearDrums: () => call<Change<{ changed: number }>>('assign_drums', { clear: true }),
  fixDrum: (ids: string[], fixed: boolean) => call<Change>('fix_drum', { ids, fixed }),
  labels: (sheet: Sheet, lang: string) => call<LabelPreview>('labels', { sheet, lang }),
  ifcPreview: (path: string) => call<IfcData>('ifc_preview', { path }),
  ifcImport: (path: string, tolerance: number) => call<Change<Applied>>('ifc_import', { path, tolerance }),
  pickFile: (kind: string) => raw<string | null>('pick_file', { kind }).catch((e) => { throw parseError(e); }),
  pickSave: (kind: string, name: string) => raw<string | null>('pick_save', { kind, name }).catch((e) => { throw parseError(e); }),
};
