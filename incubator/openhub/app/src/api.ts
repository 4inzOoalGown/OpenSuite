export type Channel = 'stable' | 'experimental';

export interface ReleaseView {
  version: string;
  channel: Channel;
  published: string;
  notes: string;
  size: number | null;
  kind: 'zip' | 'msi' | 'nsis' | null;
  sha256: string | null;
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
}

export interface Installed {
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
}

export interface Overview {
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
  done: number;
  total: number;
}

export type Signature =
  | { state: 'valid'; signer: string | null }
  | { state: 'unsigned' }
  | { state: 'invalid'; reason: string }
  | { state: 'unavailable'; reason: string };

export type InstallResult =
  | { kind: 'installed'; id: string; version: string; path: string; notes: string[] }
  | { kind: 'installer'; id: string; version: string; path: string; signature: Signature };

export interface Launched {
  path: string;
  pid: number;
  running: boolean;
}

export interface SetupArgs {
  source: string;
  keys: string[];
  threshold: number;
  channel: Channel;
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
}

const isTauri = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isTauri()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenHub service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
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
  history: () => call<HistoryEntry[]>('history'),
  configure: (settings: Settings) => call<Status>('configure', { settings }),
};

export async function onProgress(fn: (p: Progress) => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<Progress>('progress', (e) => fn(e.payload));
}
