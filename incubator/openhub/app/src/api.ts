export type Channel = 'stable' | 'experimental';
export type Format = 'signed' | 'tuf';

export interface Versions {
  root: number;
  timestamp: number;
  snapshot: number;
  targets: number;
}

export interface RoleState {
  version: number;
  expires: string;
  keys: string[];
  threshold: number;
}

export interface TufState {
  source: string;
  root: RoleState;
  timestamp: RoleState;
  snapshot: RoleState;
  targets: RoleState;
  consistent_snapshot: boolean;
  root_sha256: string;
  catalog_sha256: string;
  catalog_length: number;
  signed_by: string[];
  verified_at: string;
  test_repository: boolean;
}

export interface ErrorInfo {
  code: string;
  message: string;
  retryable: boolean;
}

export interface SourceStatus {
  attempted: string;
  verified: string | null;
  error: string | null;
  code?: string | null;
  sequence: number | null;
  metadata: Versions | null;
}

export interface SourceView {
  source: string;
  name: string;
  enabled: boolean;
  status: SourceStatus | null;
}

export interface SourceConfig {
  name: string;
  url: string;
  enabled: boolean;
}

export type FreshState = 'current' | 'offline' | 'refresh_failed' | 'expired' | 'missing' | 'invalid';

export interface RefreshRecord {
  at: string;
  ok: boolean;
  error: ErrorInfo | null;
}

export interface Freshness {
  state: FreshState;
  verified_at: string | null;
  age_seconds: number | null;
  expires: string | null;
  last_refresh: RefreshRecord | null;
  error: ErrorInfo | null;
  can_install: boolean;
}

export type FilesState = 'intact' | 'changed' | 'unrecorded' | 'tampered' | 'missing';

export interface FileCheck {
  id: string;
  version: string;
  state: FilesState;
  full: boolean;
  files: number;
  missing: string[];
  modified: string[];
  added: string[];
  detail: string;
  at: string;
}

export type PublisherKeys =
  | { state: 'unrestricted' }
  | { state: 'allowed'; keys: string[]; rule: string }
  | { state: 'refused'; signers: string[]; allowed: string[]; rule: string };

export interface ExternalApp {
  id: string;
  display_name: string;
  version: string | null;
  publisher: string | null;
  location: string | null;
  scope: string;
}

export interface External {
  supported: boolean;
  reason: string | null;
  apps: ExternalApp[];
}

export type Stage = 'download' | 'verify' | 'extract' | 'commit';
export type ItemState = 'queued' | 'running' | 'done' | 'failed' | 'cancelled' | 'interrupted';

export interface QueueItem {
  item: number;
  app: string;
  name: string;
  version: string;
  size: number;
  kind: 'zip' | 'msi' | 'nsis';
  state: ItemState;
  stage: Stage | null;
  done: number;
  total: number;
  error: ErrorInfo | null;
  result: string | null;
  added: string;
  finished: string | null;
  metadata: string;
  cancel: boolean;
  pid: number | null;
}

export interface Queue {
  items: QueueItem[];
  next: number;
  paused: boolean;
}

export interface Restored {
  queue: Queue;
  kept: number;
  dropped: number;
  interrupted: number;
  reason: string | null;
}

export interface Ran {
  item: QueueItem | null;
  queue: Queue;
}

export interface Probe {
  url: string;
  ok: boolean;
  format: Format;
  detail: string;
  apps: number;
  millis: number;
  error: ErrorInfo | null;
}

export interface ReleaseView {
  version: string;
  channel: Channel;
  published: string;
  notes: string;
  size: number | null;
  kind: 'zip' | 'msi' | 'nsis' | null;
  sha256: string | null;
  publisher: string | null;
  available: boolean;
}

export interface InstalledArtifact {
  kind: 'zip' | 'msi' | 'nsis';
  platform: string;
  url: string;
  size: number;
  sha256: string;
  sequence: number;
  key_ids: string[];
  verified_at: string;
  metadata?: Versions | null;
  authenticode?: Signature | null;
  publisher?: Publisher | null;
  publisher_keys?: string[];
  manifest_sha256?: string | null;
  files?: number | null;
}

export interface Installed {
  name?: string | null;
  version: string;
  channel: Channel;
  installed_at: string;
  entry: string | null;
  previous: string[];
  artifacts: Record<string, InstalledArtifact>;
}

export interface AppView {
  id: string;
  name: string;
  category: string;
  summary: string;
  homepage: string;
  license: string;
  latest: ReleaseView | null;
  installed: Installed | null;
  update: boolean;
  can_rollback: boolean;
  can_launch: boolean;
  releases: ReleaseView[];
  in_catalog: boolean;
  files: FileCheck | null;
  publisher_keys: PublisherKeys;
}

export interface Overview {
  format: Format;
  tuf: TufState | null;
  source_status: SourceView[];
  platform: string;
  channel: Channel;
  sources: string[];
  key_ids: string[];
  sequence: number | null;
  issued: string | null;
  expires: string | null;
  error: string | null;
  signed_by: string[];
  threshold: number;
  keep_installers: number;
  proxy: string;
  proxy_in_use: string;
  roots: 'mozilla' | 'system';
  ca_file: string | null;
  start_menu: boolean;
  start_menu_supported: boolean;
  apps: AppView[];
  orphans: string[];
  source_configs: SourceConfig[];
  freshness: Freshness;
  publisher_keys: Record<string, string[]>;
  known_keys: string[];
  external: External;
}

export type Status = { state: 'setup'; root: string } | { state: 'ready'; root: string; overview: Overview };

export interface HistoryEntry {
  at: string;
  app: string;
  action: string;
  version: string | null;
  from: string | null;
  ok: boolean;
  detail: string;
}

export interface Progress {
  id: string;
  item?: number | null;
  stage: Stage;
  done: number;
  total: number;
}

export type Signature =
  | { state: 'valid'; signer: string | null }
  | { state: 'unsigned' }
  | { state: 'invalid'; reason: string }
  | { state: 'unavailable'; reason: string };

export type Publisher =
  | { state: 'trusted'; name: string }
  | { state: 'mismatch'; expected: string; reason: string }
  | { state: 'unchecked'; expected: string; reason: string }
  | { state: 'unconfigured' };

export type InstallResult =
  | { kind: 'installed'; id: string; version: string; path: string; notes: string[]; signature: Signature | null; publisher: Publisher }
  | { kind: 'installer'; id: string; version: string; path: string; signature: Signature; publisher: Publisher };

export interface Launched {
  path: string;
  pid: number;
  running: boolean;
}

export interface SetupArgs {
  source: string;
  keys: string[];
  root?: string | null;
  threshold: number;
  channel: Channel;
}

export interface UseTufArgs {
  source?: string | null;
  root?: string | null;
}

export interface Settings {
  channel?: Channel;
  keep_installers?: number;
  threshold?: number;
  add_key?: string;
  remove_key?: string;
  proxy?: string;
  roots?: 'mozilla' | 'system';
  ca_file?: string | null;
  start_menu?: boolean;
  sources?: SourceConfig[];
  publisher_keys?: Record<string, string[]>;
}

const isTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export class HubError extends Error {
  code: string | null;
  retryable: boolean;
  constructor(message: string, code: string | null = null, retryable = false) {
    super(message);
    this.code = code;
    this.retryable = retryable;
  }
}

export function toHubError(e: unknown): HubError {
  if (e instanceof HubError) return e;
  if (e && typeof e === 'object' && 'message' in e) {
    const o = e as { message: unknown; code?: unknown; retryable?: unknown };
    return new HubError(String(o.message), typeof o.code === 'string' ? o.code : null, o.retryable === true);
  }
  return new HubError(String(e));
}

export interface LocalApp { name: string; version: string | null; exe: string; folder: string; scope: string }
export interface LocalApps { supported: boolean; reason: string | null; test_data: boolean; apps: LocalApp[]; skipped: { name: string; reason: string }[] }

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isTauri()) {
    const { invoke } = await import('@tauri-apps/api/core');
    try { return await invoke<T>(cmd, args); } catch (e) { throw toHubError(e); }
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new HubError(`OpenHub service not reachable (${r.status})`, 'OH-IO', true);
  const j = await r.json();
  if ('err' in j) throw new HubError(j.err, j.code ?? null, j.retryable === true);
  return j.ok as T;
}

export const api = {
  status: () => call<Status>('get_status'),
  setup: (args: SetupArgs) => call<Status>('setup_hub', { args }),
  refresh: () => call<Status>('refresh'),
  install: (id: string, version?: string) => call<InstallResult>('install', { id, version: version ?? null }),
  cancel: () => call<void>('cancel'),
  rollback: (id: string) => call<string>('rollback', { id }),
  uninstall: (id: string) => call<void>('uninstall', { id }),
  launch: (id: string) => call<Launched>('launch', { id }),
  localApps: () => call<LocalApps>('local_apps'),
  launchLocal: (name: string) => call<Launched>('launch_local', { name }),
  history: () => call<HistoryEntry[]>('history'),
  configure: (settings: Settings) => call<Status>('configure', { settings }),
  useTuf: (args: UseTufArgs) => call<Status>('use_tuf', { args }),
  testSource: (url: string) => call<Probe>('test_source', { url }),
  verifyFiles: (id: string) => call<FileCheck>('verify_files', { id }),
  openFolder: (path: string) => call<string>('open_folder', { path }),
  queueList: () => call<Queue>('queue_list'),
  queueAdd: (id: string, version?: string) => call<Queue>('queue_add', { id, version: version ?? null }),
  queueCancel: (item: number) => call<Queue>('queue_cancel', { item }),
  queueRetry: (item: number) => call<Queue>('queue_retry', { item }),
  queueClear: () => call<Queue>('queue_clear'),
  queuePause: (paused: boolean) => call<Queue>('queue_pause', { paused }),
  queueRestore: () => call<Restored>('queue_restore'),
  queueRun: () => call<Ran>('queue_run'),
};

export async function onProgress(fn: (p: Progress) => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<Progress>('progress', (e) => fn(e.payload));
}

export function pollProgress(fn: (p: Progress) => void): () => void {
  if (isTauri()) return () => {};
  let last = '';
  const timer = setInterval(async () => {
    try {
      const j = await (await fetch('/__bridge/progress', { method: 'POST', body: '{}' })).json();
      const key = JSON.stringify(j.ok ?? null);
      if (j.ok && key !== last) { last = key; fn(j.ok as Progress); }
    } catch { last = ''; }
  }, 300);
  return () => clearInterval(timer);
}
