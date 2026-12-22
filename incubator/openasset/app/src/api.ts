export type Kind = 'image' | 'audio' | 'model';
export type Status = 'ok' | 'error' | 'unreadable' | 'missing';

export interface Asset {
  id: number; library_id: number; path: string; rel: string; name: string; ext: string; kind: Kind; format: string;
  size: number; mtime: number; hash: string | null; status: Status; error: string | null;
  width: number | null; height: number | null; duration_ms: number | null; sample_rate: number | null; channels: number | null;
  vertices: number | null; triangles: number | null; rating: number; texture: boolean; texture_auto: boolean; texture_manual: boolean | null;
  tags: string[]; duplicates: number;
}

export interface Group { id: number; name: string; created_at: number; count: number }
export interface TextureRef { uri: string; exists: boolean | null; embedded?: boolean }
export interface AssetMeta {
  color?: string; content_format?: string; exif?: Record<string, string>;
  codec?: string; bits_per_sample?: number; frames?: number; tags?: Record<string, string>;
  bbox?: { min: number[]; max: number[]; size: number[] } | null; materials?: string[]; textures?: TextureRef[]; buffers?: TextureRef[];
  material_libraries?: string[]; missing_libraries?: TextureRef[]; faces?: number; objects?: number; meshes?: number; nodes?: number;
  binary?: boolean; generator?: string; encoding?: string; name?: string;
}
export interface Detail {
  asset: Asset; meta: AssetMeta | null; licence: string; source_url: string; attribution: string;
  collections: Group[]; projects: Group[]; duplicates: Asset[]; thumb_error: string | null; colors: Swatch[];
}
export interface Swatch { hex: string; share: number; name: string }
export interface SimilarGroup { count: number; items: Asset[] }
export interface SimilarResult { total: number; groups: SimilarGroup[] }
export interface LikeResult { asset: Asset; state: 'ok' | 'plain' | 'pending' | 'failed'; error: string | null; total: number; items: Asset[] }
export interface OpenMove { missing: Asset; reason: string; present: Asset[] }
export interface MoveRecord { asset_id: number; from: string; to: string; at: number; auto: boolean; known: boolean }
export interface Moved { total: number; open: OpenMove[]; recent: MoveRecord[] }
export interface Library { id: number; path: string; added_at: number; last_scan: number | null; assets: number; missing: number; errors: number; bytes: number; issues: number; available: boolean }
export interface Folder { name: string; path: string; count: number; children: Folder[] }
export interface Progress {
  running: boolean; state: string; scan_id: number | null; library_id: number | null; library: string; libraries_total: number; libraries_done: number;
  files_total: number; files_done: number; bytes_total: number; bytes_done: number; current: string;
  new: number; changed: number; unchanged: number; missing: number; moved: number; errors: number; started: number; finished: number | null; message: string | null;
}
export interface ScanRecord { id: number; library_id: number | null; started: number; finished: number | null; state: string; files: number; new: number; changed: number; unchanged: number; missing: number; errors: number; hashed_bytes: number }
export interface ScanStatus { progress: Progress; last: ScanRecord[] }
export interface Summary { assets: number; bytes: number; missing: number; problems: number; issues: number; images: number; audio: number; models: number; textures: number; moved: number; duplicate_groups: number; duplicate_files: number }
export interface Issue { library_id: number; path: string; code: string; message: string; at: number }
export interface DupGroup { hash: string; size: number; count: number; wasted: number; names: string[] }
export interface Verify { hash: string; files: { id: number; path: string; hash: string | null; same: boolean; error?: string }[]; verified: boolean; at: number }
export interface Settings { cache_mb: number; texture_folders: string[]; texture_suffixes: string[] }
export interface CacheStats { bytes: number; files: number; errors: number; limit: number; dir: string }
export interface Info { version: string; data: string; db: string; thumbs: string; log: string; os: string; fts5: boolean; threads: number }
export interface Thumb { data: string; error: string | null; cached: boolean }
export type Preview =
  | { kind: 'image'; mime: string; data: string; converted: boolean }
  | { kind: 'audio'; mime: string; data: string }
  | { kind: 'model'; format: string; base64: string };

export interface Query {
  q?: string; kind?: string | null; format?: string | null; library_id?: number | null; folder?: string | null; collection_id?: number | null;
  project_id?: number | null; tag?: string | null; status?: string | null; min_size?: number | null; max_size?: number | null;
  min_width?: number | null; min_height?: number | null; max_width?: number | null; max_height?: number | null; min_rating?: number | null;
  texture?: boolean | null; color?: string | null; duplicates?: boolean; sort?: string; desc?: boolean; limit?: number; offset?: number;
}
export interface Page { total: number; items: Asset[] }
export type GroupKind = 'collection' | 'project';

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
  if (!r.ok) throw new ApiError('unreachable', `OpenAsset service not reachable (${r.status})`, { status: r.status });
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
  summary: () => call<Summary>('summary'),
  libraries: () => call<Library[]>('libraries'),
  addLibrary: (path: string) => call<{ id: number; path: string }>('add_library', { path }),
  removeLibrary: (id: number) => call<null>('remove_library', { id }),
  scanStart: (library_id?: number) => call<ScanStatus>('scan_start', { library_id: library_id ?? null }),
  scanStatus: () => call<ScanStatus>('scan_status'),
  scanCancel: () => call<ScanStatus>('scan_cancel'),
  search: (query: Query) => call<Page>('search', { query }),
  asset: (id: number) => call<Detail>('asset', { id }),
  thumbs: (ids: number[]) => call<Record<string, Thumb>>('thumbs', { ids }),
  preview: (id: number) => call<Preview>('preview', { id }),
  setTags: (ids: number[], add: string[], remove: string[] = []) => call<null>('set_tags', { ids, add, remove }),
  setRating: (ids: number[], rating: number) => call<null>('set_rating', { ids, rating }),
  setLicence: (id: number, licence: string, source_url: string, attribution: string) => call<null>('set_licence', { id, licence, source_url, attribution }),
  setTexture: (ids: number[], value: boolean | null) => call<null>('set_texture', { ids, value }),
  tags: () => call<{ name: string; count: number }[]>('tags'),
  groups: (kind: GroupKind) => call<Group[]>('groups', { kind }),
  createGroup: (kind: GroupKind, name: string, ids: number[] = []) => call<{ id: number }>('create_group', { kind, name, ids }),
  renameGroup: (kind: GroupKind, id: number, name: string) => call<null>('rename_group', { kind, id, name }),
  deleteGroup: (kind: GroupKind, id: number) => call<null>('delete_group', { kind, id }),
  link: (kind: GroupKind, id: number, ids: number[], add: boolean) => call<{ changed: number }>('link', { kind, id, ids, add }),
  duplicates: () => call<DupGroup[]>('duplicates'),
  duplicateGroup: (hash: string) => call<Asset[]>('duplicate_group', { hash }),
  verifyDuplicates: (hash: string) => call<Verify>('verify_duplicates', { hash }),
  moved: () => call<Moved>('moved'),
  sameFile: (missing: number, present: number) => call<null>('same_file', { missing, present }),
  similarGroups: (level: string, limit: number) => call<SimilarResult>('similar_groups', { level, limit }),
  similarTo: (id: number, level: string) => call<LikeResult>('similar_to', { id, level }),
  folders: (library_id: number) => call<Folder>('folders', { library_id }),
  issues: (library_id?: number) => call<Issue[]>('issues', { library_id: library_id ?? null }),
  removeMissing: (ids?: number[]) => call<{ removed: number }>('remove_missing', { ids: ids ?? null }),
  settings: () => call<Settings>('settings'),
  saveSettings: (settings: Settings) => call<Settings>('save_settings', { settings }),
  cacheStats: () => call<CacheStats>('cache_stats'),
  clearCache: () => call<null>('clear_cache'),
  log: () => call<string[]>('log'),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
