export type Kind = 'file' | 'dir' | 'link';
export type SortKey = 'name' | 'path' | 'size' | 'modified' | 'ext';

export interface Root {
  id: number;
  path: string;
  added: number;
  scanned: number | null;
  duration_ms: number | null;
  errors: number;
  complete: boolean;
  files: number;
  dirs: number;
  bytes: number;
  content: boolean;
  content_max: number;
  content_files: number;
}

export interface Query {
  text: string;
  regex: boolean;
  match_path: boolean;
  exts: string[];
  kind: Kind | null;
  min_size: number | null;
  max_size: number | null;
  after: number | null;
  before: number | null;
  root: number | null;
  sort: SortKey;
  desc: boolean;
  offset: number;
  limit: number;
  content: boolean;
  cursor?: Cursor | null;
}

export interface Cursor {
  key: string | number;
  path: string;
}

export interface Hit {
  path: string;
  dir: string;
  name: string;
  ext: string;
  kind: Kind;
  size: number;
  mtime: number;
  snippet?: string;
}

export type Plan = 'scan' | 'trigram' | 'content';

export interface Results {
  total: number;
  offset: number;
  hits: Hit[];
  ms: number;
  next: Cursor | null;
  plan: Plan;
}

export interface Settings {
  watch: boolean;
}

export interface BatchReport {
  at: number;
  events: number;
  added: number;
  updated: number;
  removed: number;
  renamed: number;
  content: number;
  skipped: number;
  errors: number;
  rescans: number;
  ms: number;
}

export type RootWatchState = 'watching' | 'reconciling' | 'waiting' | 'unavailable';

export interface WatchStatus {
  running: boolean;
  backend: 'native' | 'poll' | 'manual' | null;
  debounce_ms: number;
  roots: { id: number; path: string; state: RootWatchState; error: string | null }[];
  pending: number;
  busy: boolean;
  last_update: number | null;
  last_batch: BatchReport | null;
  totals: BatchReport;
  batches: number;
  errors: number;
  error_samples: string[];
  generation: number;
}

export interface ContentReport {
  indexed: number;
  binary: number;
  no_text: number;
  skipped: number;
  cloud: number;
  removed: number;
  errors: number;
  bytes: number;
  error_samples: string[];
  skipped_samples: string[];
  cancelled: boolean;
}

export interface Status {
  data_dir: string;
  roots: Root[];
  excludes: string[];
  stats: { files: number; dirs: number; bytes: number; index_bytes: number };
  saved: { name: string; query: Query }[];
  recent: string[];
  settings: Settings;
}

export interface ScanReport {
  root: string;
  seen: number;
  added: number;
  updated: number;
  removed: number;
  errors: number;
  error_samples: string[];
  cancelled: boolean;
  duration_ms: number;
  content?: ContentReport;
}

export interface ScanProgress {
  root: string;
  seen: number;
  errors: number;
  current: string;
}

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenSearch service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

export const api = {
  status: () => call<Status>('get_status'),
  addRoot: (path: string) => call<Status>('add_root', { path }),
  pickFolder: () => call<string | null>('pick_folder'),
  removeRoot: (id: number) => call<Status>('remove_root', { id }),
  addExclude: (pattern: string) => call<Status>('add_exclude', { pattern }),
  removeExclude: (pattern: string) => call<Status>('remove_exclude', { pattern }),
  index: (root: number | null) => call<ScanReport[]>('index', { root }),
  cancelIndex: () => call<void>('cancel_index'),
  search: (query: Query, remember: boolean, exclusive = false, request: number | null = null) => call<Results>('search', { query, remember, exclusive, request }),
  setRootOptions: (id: number, content: boolean, content_max: number) => call<Status>('set_root_options', { id, content, content_max }),
  setSettings: (settings: Settings) => call<Status>('set_settings', { settings }),
  watchStart: () => call<WatchStatus>('watch_start'),
  watchStop: () => call<WatchStatus>('watch_stop'),
  watchStatus: () => call<WatchStatus>('watch_status'),
  open: (path: string) => call<void>('open_path', { path }),
  reveal: (path: string) => call<void>('reveal_path', { path }),
  saveSearch: (name: string, query: Query) => call<Status>('save_search', { name, query }),
  deleteSaved: (name: string) => call<Status>('delete_saved', { name }),
  clearRecent: () => call<Status>('clear_recent'),
};

export async function onIndexProgress(fn: (p: ScanProgress) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<ScanProgress>('index-progress', (e) => fn(e.payload));
}
