export interface Hsl { h: number; s: number; l: number }
export interface Crop { x: number; y: number; w: number; h: number }
export interface Edit {
  temperature: number; tint: number; exposure: number; contrast: number; highlights: number; shadows: number;
  whites: number; blacks: number; saturation: number; vibrance: number; curve: [number, number][]; hsl: Hsl[];
  crop: Crop; angle: number; rotate: number; flip: boolean;
  sharpen: { amount: number; radius: number; threshold: number };
  denoise: { luma: number; chroma: number };
  vignette: { amount: number; midpoint: number; feather: number };
  lens: { distortion: number; vignetting: number; ca_red: number; ca_blue: number };
}

export interface Photo {
  id: number; file_id: number; folder_id: number; path: string; name: string; ext: string; size: number; mtime: number;
  width: number; height: number; raw: boolean; bits: number; captured: string | null; make: string | null; model: string | null;
  lens: string | null; exposure: string | null; fnumber: number | null; iso: number | null; focal: number | null;
  gps_lat: number | null; gps_lon: number | null; artist: string | null; copyright: string | null; copy_name: string | null;
  rating: number; label: string; flag: number; title: string; caption: string; edited: boolean; edited_at: number | null;
  imported_at: number; keywords: string[];
}

export interface Step { seq: number; at: number; label: string }
export interface Detail {
  photo: Photo; exif: [string, string][]; edit: Edit; groups: string[]; history: Step[]; pos: number; collections: number[];
  copies: { id: number; copy_name: string | null }[]; exists: boolean; sidecar: boolean;
}
export interface Folder { id: number; path: string; recursive: boolean; added_at: number; photos: number; online: boolean }
export interface Collection { id: number; name: string; photos: number }
export interface Count { name: string; count: number }
export interface Library {
  folders: Folder[]; collections: Collection[]; keywords: Count[];
  counts: { all: number; picks: number; rejects: number; edited: number; raw: number; files: number };
}
export interface Info {
  version: string; data: string; catalog: string; raw_decoder: string | null; raster: string[]; raw: string[]; threads: number;
  gpu: null; os: 'linux' | 'windows' | 'macos';
}
export interface Histogram { r: number[]; g: number[]; b: number[]; l: number[]; clip_high: number; clip_low: number; pixels: number }
export interface Rendered {
  url: string; w: number; h: number; full_w: number; full_h: number; out_w: number; out_h: number; histogram: Histogram;
  decode_ms: number; render_ms: number;
}
export interface Failed { path: string; code: string; message: string; params: Record<string, unknown> }
export interface ImportReport { folder_id: number; found: number; added: number[]; known: number; unsupported: number; failed: Failed[]; sidecars: number; sidecar_issues: Failed[]; cancelled: boolean }
export interface XmpRead { applied: boolean; changes: { id: number; name: string; sidecar: string; fields: string[] }[]; unchanged: number; missing: number; skipped_copies: number[]; issues: Failed[] }
export interface Preset { id: number; name: string; groups: string[]; edit: Edit; created_at: number }
export interface Suggestion { temperature: number; tint: number; exposure: number; grey_world: number[]; median: number; p995: number; used: number; wb_found: boolean }
export interface ExportSettings {
  dir: string; format: 'jpeg' | 'png' | 'tiff'; quality: number; bits: 8 | 16; space: 'srgb' | 'display_p3';
  resize: 'none' | 'long_edge' | 'fit'; long_edge: number; max_w: number; max_h: number; sharpen: 'none' | 'low' | 'standard' | 'high';
  metadata: 'all' | 'copyright' | 'none'; strip_location: boolean; template: string; start: number;
}
export interface Target { id: number; path: string; conflict: 'exists' | 'duplicate' | 'original' | null }
export interface Written { id: number; path: string; width: number; height: number; bytes: number }
export interface ExportReport { written: Written[]; skipped: Target[]; failed: Failed[]; warnings: Failed[]; cancelled: boolean }
export interface Filter {
  folder?: number; collection?: number; q?: string; min_rating?: number; label?: string; flag?: number; keyword?: string;
  edited?: boolean; raw?: boolean; sort?: string; desc?: boolean;
}
export interface ProgressEvent { job: string; kind: 'import' | 'export'; done: number; total: number; item: string }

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
  if (!r.ok) throw new ApiError('unreachable', `OpenPhoto service not reachable (${r.status})`, { status: r.status });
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

export async function onProgress(f: (p: ProgressEvent) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<ProgressEvent>('progress', (e) => f(e.payload));
}

export const api = {
  info: () => call<Info>('info'),
  library: () => call<Library>('library'),
  photos: (filter: Filter) => call<Photo[]>('photos', { filter }),
  photo: (id: number) => call<Detail>('photo', { id }),
  thumbs: (ids: number[]) => call<Record<string, string | null>>('thumbs', { ids }),
  render: (id: number, edit: Edit | null, max: number, before = false) => call<Rendered>('render', { id, edit, max, before }),
  saveEdit: (id: number, edit: Edit, label: string) => call<Detail>('save_edit', { id, edit, label }),
  undo: (id: number) => call<Detail>('undo', { id }),
  redo: (id: number) => call<Detail>('redo', { id }),
  goto: (id: number, seq: number) => call<Detail>('history_goto', { id, seq }),
  importFolder: (path: string, recursive: boolean, read_xmp: boolean, job: string) => call<ImportReport>('import', { path, recursive, read_xmp, job }),
  cancel: (job: string) => call<{ cancelled: boolean }>('cancel', { job }),
  removeFolder: (id: number) => call<{ removed: number }>('remove_folder', { id }),
  setMeta: (ids: number[], v: Partial<Pick<Photo, 'rating' | 'label' | 'flag' | 'title' | 'caption'>>) => call<unknown>('set_meta', { ids, ...v }),
  keywords: (ids: number[], add: string[], remove: string[]) => call<unknown>('keywords', { ids, add, remove }),
  createCollection: (name: string, ids: number[]) => call<{ id: number }>('create_collection', { name, ids }),
  renameCollection: (id: number, name: string) => call<null>('rename_collection', { id, name }),
  deleteCollection: (id: number) => call<null>('delete_collection', { id }),
  collectionAdd: (id: number, ids: number[]) => call<null>('collection_add', { id, ids }),
  collectionRemove: (id: number, ids: number[]) => call<null>('collection_remove', { id, ids }),
  virtualCopy: (id: number) => call<{ id: number }>('virtual_copy', { id }),
  removePhotos: (ids: number[]) => call<unknown>('remove_photos', { ids }),
  presets: () => call<Preset[]>('presets'),
  savePreset: (name: string, groups: string[], edit: Edit) => call<{ id: number }>('save_preset', { name, groups, edit }),
  deletePreset: (id: number) => call<null>('delete_preset', { id }),
  applyPreset: (id: number, ids: number[]) => call<unknown>('apply_preset', { id, ids }),
  exportPreset: (id: number, dir: string) => call<{ path: string }>('export_preset', { id, dir }),
  importPreset: (path: string) => call<{ id: number; name: string }>('import_preset', { path }),
  paste: (ids: number[], edit: Edit, groups: string[]) => call<unknown>('paste_settings', { ids, edit, groups }),
  auto: (id: number, edit: Edit) => call<Suggestion>('auto', { id, edit }),
  pickWb: (id: number, edit: Edit, x: number, y: number) => call<{ temperature: number; tint: number }>('pick_wb', { id, edit, x, y }),
  writeXmp: (ids: number[], overwrite: boolean) => call<{ written: string[]; skipped_copies: number[] }>('write_xmp', { ids, overwrite }),
  readXmp: (ids: number[], apply: boolean) => call<XmpRead>('read_xmp', { ids, apply }),
  exportPlan: (ids: number[], settings: ExportSettings) => call<Target[]>('export_plan', { ids, settings }),
  exportRun: (ids: number[], settings: ExportSettings, on_conflict: string, job: string) => call<ExportReport>('export', { ids, settings, on_conflict, job }),
  pickFile: (kind: 'preset') => raw<string | null>('pick_file', { kind }).catch((e) => { throw parseError(e); }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
