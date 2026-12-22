export type StoreId = 'steam' | 'epic' | 'gog' | 'heroic' | 'lutris' | 'manual';
export const STORES: StoreId[] = ['steam', 'epic', 'gog', 'heroic', 'lutris'];

export type Launch =
  | { kind: 'url'; url: string }
  | { kind: 'exec'; program: string; args: string[]; cwd: string | null }
  | { kind: 'none'; reason: string };

export interface SizeInfo { bytes: number; files: number; skipped: number; at: number; path: string }
export interface Entry { id: string; name: string; program: string; args: string; working_dir: string; added_at: number }

export interface Game {
  key: string;
  store: StoreId;
  id: string;
  name: string;
  install_dir: string | null;
  reported_size: number | null;
  launch: Launch;
  source: string | null;
  runner: string | null;
  platform: string | null;
  version: string | null;
  issues: string[];
  added_by_user: boolean;
  favourite: boolean;
  tags: string[];
  size: SizeInfo | null;
  last_played: number | null;
  play_ms: number;
  sessions: number;
  tracked_sessions: number;
  partial_sessions: number;
  entry: Entry | null;
  running: boolean;
}

export interface Searched { path: string; found: boolean; extra: boolean }
export interface StoreReport { store: StoreId; found: boolean; searched: Searched[]; games: number; problems: { path: string; message: string }[]; skipped: { path: string; reason: string; count: number }[]; note: string | null }
export interface Running { session: string; key: string; name: string; started: number; pid: number; tracked: boolean }
export interface Library { games: Game[]; stores: StoreReport[]; tags: { name: string; count: number }[]; running: Running[]; scanned_at: number; bad_log_lines: number }

export interface Plan {
  kind: 'url' | 'exec' | 'none';
  program: string;
  args: string[];
  cwd: string | null;
  display: string;
  url: string | null;
  tracked: boolean;
  needs_confirm: boolean;
  fingerprint: string;
  reason: string | null;
  warnings: string[];
}

export type EndReason = 'launcher_closed' | 'estimated';
export interface Session { session: string; key: string; start: number; end: number | null; duration_ms: number | null; tracked: boolean; exit: number | null; end_reason: EndReason | null; command: string }
export type Period = '7d' | '30d' | '12m' | 'all';
export const PERIODS: Period[] = ['7d', '30d', '12m', 'all'];
export type Unit = 'day' | 'month' | 'year';
export interface Offset { from: number; minutes: number }
export interface PlaySum { play_ms: number; sessions: number; tracked_sessions: number; partial_sessions: number }
export interface PlayStats extends PlaySum {
  period: Period; unit: Unit; from: number; to: number;
  buckets: { date: string; start: number; end: number; play_ms: number }[];
  games: ({ key: string } & PlaySum)[]; games_total: number;
}
export interface GameDetail { game: Game; plan: Plan; confirmed: boolean; sessions: Session[] }
export interface Info { version: string; data: string; library_file: string; plays_file: string; os: 'linux' | 'windows' | 'macos'; scan_root: string | null }
export interface Launched { session: string; tracked: boolean; command: string; finished: boolean; exit?: number | null; duration_ms?: number | null }
export interface ImportIssue { at: string; code: string; message: string; params: Record<string, unknown> }
export interface ImportPreview {
  file: string; exported_at: string; new_entries: string[]; changed_entries: string[]; same_entries: number;
  meta_changes: number; new_plays: number; known_plays: number; issues: ImportIssue[];
}
export interface Imported { entries_new: number; entries_changed: number; meta: number; plays: number }
export interface Exported { path: string; entries: number; meta: number; plays: number }
export interface Settings { extra_dirs: Partial<Record<StoreId, string[]>> }
export interface EntryInput { id?: string | null; name: string; program: string; args: string; working_dir: string; tags: string[] }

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
  if (!r.ok) throw new ApiError('unreachable', `OpenLauncher service not reachable (${r.status})`, { status: r.status });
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
  library: () => call<Library>('library'),
  game: (key: string) => call<GameDetail>('game', { key }),
  saveEntry: (entry: EntryInput) => call<{ key: string; entry: Entry }>('save_entry', { entry }),
  deleteEntry: (key: string) => call<null>('delete_entry', { key }),
  setFavourite: (key: string, favourite: boolean) => call<unknown>('set_favourite', { key, favourite }),
  setTags: (key: string, tags: string[]) => call<unknown>('set_tags', { key, tags }),
  computeSize: (key: string) => call<{ size: SizeInfo; dirs: number; ms: number }>('compute_size', { key }),
  plan: (key: string) => call<{ plan: Plan; confirmed: boolean; name: string }>('launch_plan', { key }),
  launch: (key: string, fingerprint: string, confirm: boolean) => call<Launched>('launch', { key, fingerprint, confirm }),
  running: () => call<Running[]>('running'),
  playStats: (period: Period, offsets: Offset[]) => call<PlayStats>('play_stats', { period, offsets }),
  settings: () => call<Settings>('settings'),
  saveSettings: (extra_dirs: Partial<Record<StoreId, string[]>>) => call<Settings>('save_settings', { extra_dirs }),
  exportTo: (dir: string) => call<Exported>('export', { dir }),
  importPreview: (path: string) => call<ImportPreview>('import_preview', { path }),
  importCommit: (path: string) => call<Imported>('import_commit', { path }),
  pickFile: (kind: 'json' | 'program') => raw<string | null>('pick_file', { kind }).catch((e) => { throw parseError(e); }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
