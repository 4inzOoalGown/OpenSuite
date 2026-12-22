export interface Limits { up_kib: number; down_kib: number }
export interface Info {
  version: string; id: string; id_grouped: string; name: string; listen: string; listening: string | null; interval_secs: number; watch: boolean; discovery: boolean;
  limits: Limits; data: string; mode: 'service' | 'oneshot'; os: 'linux' | 'windows' | 'macos';
}
export type DeviceState = 'paused' | 'syncing' | 'error' | 'ok' | 'never';
export interface Device {
  id: string; id_grouped: string; name: string; address: string; paused: boolean; added_at: number; last_seen: number | null;
  last_address: string | null; folders: string[]; state: DeviceState; error: string | null; error_code: string | null; last_sync: number | null; found: string[];
}
export interface Share { device: string; include: string[] }
export interface Versioning { keep: number; days: number }
export interface Guard { max_percent: number; max_count: number; min_files: number }
export interface Pause { reason: 'user' | 'mass_deletion' | 'local_mass_deletion'; device: string | null; deletes: number; total: number; at: number; paths: { path: string }[] }
export interface Counts { files: number; bytes: number; deleted: number; conflicts: number }
export interface Failure { path: string; code: string; message: string }
export interface FolderReport {
  folder: string; state: string; files_in: number; deleted: number; conflicts: number; meta: number; bytes_in: number; reused: number; resumed: number;
  remote_files: number; needed: number; skipped_deletes: number; failed: Failure[]; scan_ms: number; ms: number;
}
export type FolderState = 'missing' | 'marker_missing' | 'needs_decision' | 'paused' | 'unshared' | 'syncing' | 'synced' | 'incomplete' | 'error' | 'remote_unavailable' | 'waiting';
export interface Folder {
  id: string; label: string; path: string; shares: Share[]; ignore: string[]; include: string[]; versioning: Versioning; guard: Guard;
  paused: Pause | null; pause_paths: number | null; approved: unknown; added_at: number; state: FolderState; counts: Counts | null;
  last_sync: number | null; last_device: string | null; last_report: FolderReport | null; watch: 'active' | 'limit' | 'failed' | null; watch_error: string | null;
}
export interface PendingDevice { id: string; first: number; last: number; attempts: number; address: string | null }
export interface PendingFolder { id: string; label: string; device: string; at: number }
export interface Live { id: string; device: string; outgoing: boolean; started: number; folder: string; file: string; bytes_in: number; bytes_out: number; done_files: number; total_files: number }
export interface FoundDevice { id: string; name: string; addresses: string[]; paired: boolean }
export interface Discovery { status: { running: boolean; announcing: boolean; error: string | null }; devices: FoundDevice[] }
export interface Overview { info: Info; discovery: Discovery; devices: Device[]; folders: Folder[]; pending_devices: PendingDevice[]; pending_folders: PendingFolder[]; live: Live[]; now: number }
export interface FileRow { path: string; size: number; mtime: number; hash: string; by: string; deleted: boolean; version: string; blocks: number; conflict: boolean }
export interface Conflict { path: string; original: string; size: number; mtime: number; device: string; original_exists: boolean; original_size: number | null; original_mtime: number | null; same: boolean }
export interface VersionRow { id: string; path: string; at: number; size: number; mtime: number }
export interface Session {
  id: string; device: string; device_name: string; address: string; outgoing: boolean; start: number; end: number; ok: boolean; error: string | null; error_code: string | null;
  bytes_in: number; bytes_out: number; blocks_out: number; files_in: number; folders: FolderReport[];
}
export interface ScanReport { files: number; bytes: number; added: number; changed: number; deleted: number; hashed_bytes: number; skipped: { path: string; reason: string }[]; blocked_deletes: number; ms: number }
export interface Verify { ok: number; bytes: number; mismatch: { path: string; modified?: boolean; error?: string }[]; missing: string[]; ms: number }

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
  if (!r.ok) throw new ApiError('unreachable', `OpenSync service not reachable (${r.status})`, { status: r.status });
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
  overview: () => call<Overview>('overview'),
  saveSettings: (s: Partial<{ device_name: string; listen: string; interval_secs: number; up_kib: number; down_kib: number; watch: boolean; discovery: boolean }>) => call<Info>('settings_save', s),
  addDevice: (id: string, name: string, address: string) => call<{ id: string }>('device_add', { id, name, address }),
  updateDevice: (id: string, p: Partial<{ name: string; address: string; paused: boolean }>) => call<null>('device_update', { id, ...p }),
  removeDevice: (id: string) => call<null>('device_remove', { id }),
  dismissDevice: (id: string) => call<null>('pending_dismiss', { id }),
  addFolder: (path: string, label: string, id: string, devices: string[], create: boolean) => call<{ id: string; path: string }>('folder_add', { path, label, id: id || null, devices, create }),
  acceptFolder: (id: string, device: string, path: string, label: string, create: boolean) => call<{ id: string }>('folder_accept', { id, device, path, label, create }),
  dismissFolder: (id: string, device: string) => call<null>('folder_pending_dismiss', { id, device }),
  updateFolder: (id: string, p: Partial<{ label: string; ignore: string[]; include: string[]; versioning: Versioning; guard: Guard; shares: Share[] }>) => call<null>('folder_update', { id, ...p }),
  removeFolder: (id: string) => call<null>('folder_remove', { id }),
  pauseFolder: (id: string, pause: boolean) => call<null>(pause ? 'folder_pause' : 'folder_resume', { id }),
  approveDeletions: (folder: string) => call<{ deletes: number }>('deletions_approve', { folder }),
  rejectDeletions: (folder: string) => call<{ kept: number }>('deletions_reject', { folder }),
  scan: (folder: string) => call<ScanReport>('scan', { folder }),
  files: (folder: string, show: 'live' | 'deleted' | 'all', q = '') => call<{ total: number; files: FileRow[] }>('files', { folder, show, q, limit: 5000 }),
  conflicts: (folder: string) => call<Conflict[]>('conflicts', { folder }),
  resolve: (folder: string, path: string, keep: 'original' | 'conflict') => call<{ kept: string }>('conflict_resolve', { folder, path, keep }),
  versions: (folder: string) => call<VersionRow[]>('versions', { folder }),
  restore: (folder: string, id: string) => call<{ path: string }>('version_restore', { folder, id }),
  verify: (folder: string) => call<Verify>('verify', { folder }),
  sync: (device?: string, folder?: string) => call<Session[]>('sync', { device: device ?? null, folder: folder ?? null }),
  log: (limit = 300) => call<Session[]>('log', { limit }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
