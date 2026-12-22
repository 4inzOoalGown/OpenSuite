export type Category = 'temp' | 'cache' | 'large' | 'duplicate';

export interface Options {
  temp: boolean;
  cache: boolean;
  temp_dirs: string[];
  cache_dirs: string[];
  temp_min_age_days: number;
  large_roots: string[];
  large_min: number;
  dupe_roots: string[];
  dupe_min: number;
  excludes: string[];
}

export interface Item {
  id: number;
  category: Category;
  path: string;
  folder: boolean;
  size: number;
  files: number;
  mtime: number;
  group: number | null;
  location: string;
  documents: number;
  kind?: Kind;
  recommended?: boolean;
  links?: number;
}

export type Kind = 'os-temp' | 'known-cache' | 'app-data' | 'user-files';

export interface Group {
  id: number;
  size: number;
  sha256: string;
  items: number[];
}

export interface Summary {
  category: Category;
  count: number;
  bytes: number;
  reclaimable: number;
}

export interface Volume {
  fs_type: string;
  class: 'local' | 'network' | 'userspace' | 'unknown';
  read_only: boolean;
}

export interface Root {
  path: string;
  real: string;
  id?: string | null;
  volume?: Volume | null;
}

export interface Analysis {
  roots?: Root[];
  id: string;
  created: number;
  options: Options;
  items: Item[];
  groups: Group[];
  summary: Summary[];
  unreadable: number;
  protected_skipped: number;
  duration_ms: number;
  links_skipped?: number;
  placeholders_skipped?: number;
}

export interface Entry {
  original: string;
  stored: string;
  size: number;
  folder: boolean;
  category: Category;
  restored: boolean;
  state?: 'pending' | 'copied' | 'moved' | 'restoring' | 'restored' | 'attention';
  method?: 'rename' | 'copy';
  links?: number;
  note?: string;
  tree?: string | null;
  meta?: string;
}

export const held = (e: Entry) => (e.state ? ['moved', 'attention', 'copied'].includes(e.state) : !e.restored);

export interface Batch {
  id: string;
  created: number;
  entries: Entry[];
  restore?: { started: number; targets: number[] };
}

export interface Interrupted {
  batch: string;
  started: number;
  restored: number;
  remaining: number;
}

export interface VerifyReport {
  checked: number;
  ok: number;
  damaged: { path: string; reason: string }[];
  unverifiable: { path: string; reason: string }[];
}

export interface HistoryEntry {
  at: number;
  action: 'clean' | 'restore' | 'purge' | 'recover' | 'rollback';
  batch: string;
  items: number;
  bytes: number;
  failed: number;
}

export interface Usage {
  path: string;
  batches: number;
  items: number;
  bytes: number;
  attention: number;
  free: number | null;
  limit: number | null;
  margin: number;
}

export interface Settings {
  quarantine_limit: number | null;
  free_margin: number;
}

export interface Status {
  data_dir: string;
  temp_dirs: string[];
  cache_dirs: string[];
  analysis: Analysis | null;
  batches: Batch[];
  history: HistoryEntry[];
  recovered?: { completed: number; rolled_back: number; attention: number; notes: string[] } | null;
  quarantine_free?: number | null;
  quarantine?: Usage;
  settings?: Settings;
  interrupted?: Interrupted[];
}

export interface CleanReport {
  batch: string | null;
  moved: number;
  bytes: number;
  selected?: number;
  selected_bytes?: number;
  same_volume_bytes?: number;
  other_volume_bytes?: number;
  reclaimable_after_purge?: number;
  failed: { path: string; reason: string }[];
  cancelled: boolean;
}

export interface PurgeReport {
  batch: string;
  items: number;
  bytes: number;
  reclaimable: number;
  free_before: number | null;
  free_after: number | null;
  verified?: number;
  unverifiable?: number;
  changed?: number;
}

export type FileType = 'pictures' | 'videos' | 'music' | 'documents' | 'archives' | 'programs' | 'other';

export interface DiskNote {
  kind: 'unreadable' | 'volume' | 'limit';
  path: string;
  reason: string;
}

export interface DiskScan {
  id: string;
  created: number;
  duration_ms: number;
  root: string;
  bytes: number;
  files: number;
  folders: number;
  modified: number;
  types: { kind: FileType; files: number; bytes: number }[];
  largest: { path: string; bytes: number; modified: number; system: boolean }[];
  unreadable: number;
  volumes: number;
  limited: number;
  notes: DiskNote[];
  links: number;
  special: number;
  placeholders: number;
  placeholder_bytes: number;
  hard_links: number;
  hard_link_bytes: number;
  hard_links_over: boolean;
}

export interface DiskRest {
  count: number;
  files: number;
  bytes: number;
  modified: number;
}

export interface DiskEntry {
  folder: number | null;
  name: string;
  path: string;
  bytes: number;
  files: number;
  modified: number;
  missed: number;
  system: boolean;
  linked: boolean;
}

export interface DiskLevel {
  scan: string;
  folder: number;
  path: string;
  crumbs: { folder: number; name: string }[];
  bytes: number;
  files: number;
  system: boolean;
  entries: DiskEntry[];
  more: DiskRest | null;
  folded: DiskRest | null;
  changed: boolean;
  problem: string | null;
}

export interface Progress {
  phase: string;
  count: number;
  bytes?: number;
  total?: number;
}

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenClean service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

export const api = {
  status: () => call<Status>('get_status'),
  analyze: (options: Options) => call<Analysis>('analyze', { options }),
  cancel: () => call<void>('cancel'),
  clean: (analysis: string, items: number[], network = false) => call<CleanReport>('clean', { analysis, items, confirm: { network } }),
  restore: (batch: string) => call<CleanReport>('restore', { batch }),
  rollback: (batch: string) => call<CleanReport>('rollback_restore', { batch }),
  purge: (batch: string, evenIfChanged = false) => call<PurgeReport>('purge', { batch, even_if_changed: evenIfChanged }),
  verify: (batch?: string) => call<VerifyReport>('verify', { batch: batch ?? null }),
  setSettings: (settings: Settings) => call<Usage>('set_settings', { settings }),
  diskScan: (root: string) => call<DiskScan>('disk_scan', { root }),
  diskStatus: () => call<DiskScan | null>('disk_status'),
  diskLevel: (scan: string, folder: number) => call<DiskLevel>('disk_level', { scan, folder }),
  reveal: (path: string) => call<void>('reveal_path', { path }),
  pickFolder: () => call<string | null>('pick_folder'),
};

export async function onProgress(fn: (p: Progress) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<Progress>('progress', (e) => fn(e.payload));
}
