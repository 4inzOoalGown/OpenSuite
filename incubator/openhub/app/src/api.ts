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

export interface Installed {
  version: string;
  channel: Channel;
  installed_at: string;
  entry: string | null;
  previous: string[];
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
  setup: (source: string, publicKey: string, channel: Channel) => call<Status>('setup', { source, publicKey, channel }),
  refresh: () => call<Status>('refresh'),
  install: (id: string, version?: string) => call<string>('install', { id, version: version ?? null }),
  rollback: (id: string) => call<string>('rollback', { id }),
  uninstall: (id: string) => call<void>('uninstall', { id }),
  launch: (id: string) => call<string>('launch', { id }),
  history: () => call<HistoryEntry[]>('history'),
  setChannel: (channel: Channel) => call<Status>('set_channel', { channel }),
};

export async function onProgress(fn: (p: Progress) => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<Progress>('progress', (e) => fn(e.payload));
}
