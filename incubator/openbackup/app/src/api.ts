export type Outcome = 'completed' | 'warnings' | 'damaged' | 'cancelled' | 'no_space' | 'failed';
export type Op = 'init' | 'backup' | 'restore' | 'verify' | 'forget' | 'prune';
export type Conflict = 'skip' | 'rename' | 'ask';
export type Decision = 'skip' | 'rename' | 'overwrite';
export type EntryType = 'file' | 'dir' | 'symlink';

export interface Stat { key: string; value: number; unit: 'count' | 'bytes' | 'ms' }
export interface Problem { kind: string; path: string; message: string }

export interface Report {
  id: string;
  op: Op;
  repo: string;
  repo_id: string;
  profile: string | null;
  snapshot: string | null;
  source: string | null;
  target: string | null;
  started: number;
  finished: number;
  duration_ms: number;
  outcome: Outcome;
  error: string | null;
  stats: Stat[];
  problems: Problem[];
  problems_total: number;
  details: Record<string, unknown> | null;
  history_error?: string;
}

export interface HistoryEntry {
  id: string;
  op: Op;
  at: number;
  repo: string;
  repo_id: string;
  profile: string | null;
  snapshot: string | null;
  outcome: Outcome;
  error: string | null;
  duration_ms: number;
  problems: number;
  stats: Stat[];
}

export type Every = 'hourly' | 'daily' | 'weekly' | 'custom';
export type VerifyMode = 'off' | 'sampled' | 'full';
export interface Schedule {
  enabled: boolean; every: Every; minutes: number; run_missed: boolean;
  verify: VerifyMode; verify_every: Every; verify_minutes: number; sample_percent: number;
  notify: { success: boolean; failure: boolean; missed: boolean };
}
export interface Destination { network: boolean; mount_point: string | null; fs_type: string | null; repo_id: string | null }
export interface DestStatus { available: boolean; code: string; message: string; checked: number; mount_point: string | null; fs_type: string | null; free: number | null }
export interface ScheduledRun { at: number; finished: number; reason: 'scheduled' | 'missed'; outcome: string; message: string | null; report: string | null; snapshot: string | null }
export interface ScheduleRow {
  id: string; name: string; repo: string; schedule: Schedule; destination: Destination;
  next_backup: number | null; next_verify: number | null; last_backup: ScheduledRun | null; last_verify: ScheduledRun | null;
  missed: number | null; status: DestStatus | null; encrypted: boolean | null; unlocked: boolean;
}
export type EventKind = 'success' | 'failure' | 'unavailable' | 'missed' | 'missed_run';
export interface ScheduleEvent { profile: string; name: string; kind: EventKind; job: 'backup' | 'verify'; at: number; slot: number; message: string; notify: boolean }
export type SchedulePush =
  | { phase: 'start'; profile: string; name: string; job: 'backup' | 'verify' }
  | { phase: 'end'; profile: string; job: 'backup' | 'verify'; outcome: string }
  | { phase: 'events'; events: ScheduleEvent[] }
  | { phase: 'error'; message: string };

export interface Profile { id: string; name: string; source: string; repo: string; excludes: string[]; keep_last: number | null; schedule?: Schedule; destination?: Destination; warn_days?: number | null }

export interface Lock { exclusive: boolean; host: string; pid: number; time: number; heartbeat: number; stale: boolean; file: string }

export interface RepoInfo {
  path: string;
  id: string;
  format: string;
  version: number;
  created: number;
  encrypted: boolean;
  encryption: { cipher: string; kdf: string; m_cost: number; t_cost: number; p_cost: number } | null;
  chunker: { algorithm: string; min: number; avg: number; max: number; seeded: boolean };
  hash: string;
  pack_target: number;
  packs: number;
  pack_bytes: number;
  index_files: number;
  index_bytes: number;
  snapshot_bytes: number;
  snapshots: number;
  verified: { snapshot: string; time: number; report: string }[];
  locks: Lock[];
  tmp_files: number;
  free: number | null;
}

export interface Summary {
  files: number; dirs: number; symlinks: number; bytes: number; files_read: number; files_unchanged: number; bytes_read: number;
  chunks: number; new_chunks: number; new_bytes: number; stored_bytes_added: number; packs_written: number; warnings: number;
  changed_during_backup: number; duration_ms: number;
}

export interface SnapshotRow {
  id: string;
  time?: number;
  finished?: number;
  host?: string;
  source?: string;
  profile?: string | null;
  parent?: string | null;
  mode?: 'full' | 'incremental';
  excludes?: string[];
  summary?: Summary;
  verified: number | null;
  protected: boolean;
  error: string | null;
}

export interface Child { name: string; path: string; type: EntryType; size: number; files: number; mtime_ns: number; target?: string; changed: boolean }
export interface Listing { snapshot: string; path: string; children: Child[] }
export interface Found { path: string; type: EntryType; size: number; mtime_ns: number; changed: boolean }

export interface Series { host: string; source: string; profile: string | null }
export interface SnapPoint { id: string; time: number }
export interface FoundVersion { type: EntryType; size: number; mtime_ns: number; target?: string; changed: boolean; first: SnapPoint; last: SnapPoint; snapshots: number }
export interface SearchResult {
  query: string; snapshots: number; unreadable: { id: string; message: string }[]; unreadable_total: number; skipped: number; truncated: boolean;
  series: (Series & { snapshots: number })[]; groups: { path: string; series: number; versions: FoundVersion[]; deleted_since: SnapPoint | null }[];
}

export type ChangeKind = 'added' | 'removed' | 'changed' | 'renamed';
export interface FileState { type: EntryType; size: number; mtime_ns: number }
export interface CompareRow { change: ChangeKind; path: string; from?: string; old: FileState | null; new: FileState | null }
export interface CompareSide extends Series { id: string; time: number; files: number; bytes: number }
export interface Comparison {
  older: CompareSide; newer: CompareSide; rows: CompareRow[]; rows_total: number; skipped: number;
  totals: Record<ChangeKind | 'unchanged' | 'attributes_only' | 'added_bytes' | 'removed_bytes' | 'dirs_added' | 'dirs_removed', number>;
}
export interface Exported { path: string; rows: number }

export interface Health {
  id: string; name: string; warn_days: number | null;
  backup: { at: number; outcome: Outcome } | null;
  verify: { at: number; outcome: Outcome; scope: 'metadata' | 'sample' | 'full' | null; snapshots: number | null } | null;
}

export interface ConflictItem { path: string; dest: string; existing: string; existing_size: number; existing_mtime_ns: number; type: EntryType; size: number; mtime_ns: number }
export interface Plan {
  snapshot: string; target: string; files: number; dirs: number; symlinks: number; bytes: number;
  conflicts: ConflictItem[]; conflicts_total: number; blocked: { path: string; reason: string }[]; leftovers: string[];
  free: number; needed: number; enough_space: boolean;
}

export interface Progress {
  op: string; phase: string; files_done: number; files_total: number; bytes_done: number; bytes_total: number;
  new_bytes: number; current: string; elapsed_ms: number; done: boolean;
}

export interface FolderCheck { path: string; exists: boolean; is_repo: boolean; encrypted: boolean; empty: boolean; free: number | null }
export interface Defaults { default_excludes: string[]; margin: number; kdf: { m_cost: number; t_cost: number; p_cost: number } }

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>('call', { cmd, args });
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenBackup service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

export async function cancel(): Promise<void> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('cancel');
    return;
  }
  await fetch('/__bridge/cancel', { method: 'POST', body: '{}' });
}

export async function pickFolder(): Promise<string | null> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<string | null>('pick_folder');
  }
  throw new Error('bridge:pick');
}

export async function watchProgress(fn: (p: Progress) => void): Promise<() => void> {
  if (isDesktop()) {
    const { listen } = await import('@tauri-apps/api/event');
    return listen<Progress>('progress', (e) => fn(e.payload));
  }
  let live = true;
  const tick = async () => {
    while (live) {
      const p = await call<Progress | null>('progress').catch(() => null);
      if (live && p) fn(p);
      await new Promise((r) => setTimeout(r, 120));
    }
  };
  void tick();
  return () => { live = false; };
}

export async function watchSchedule(fn: (p: SchedulePush) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<SchedulePush>('schedule', (e) => fn(e.payload));
}

export async function setLanguage(lang: string): Promise<void> {
  if (!isDesktop()) return;
  const { invoke } = await import('@tauri-apps/api/core');
  await invoke('set_language', { lang });
}
