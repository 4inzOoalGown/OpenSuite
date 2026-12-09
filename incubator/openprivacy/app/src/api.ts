export type State = 'on' | 'off' | 'limited' | 'not_set' | 'info' | 'unavailable';
export type Category = 'diagnostics' | 'advertising' | 'permissions' | 'activity' | 'startup' | 'tasks' | 'defaults';
export type ReadStatus = 'read' | 'missing' | 'denied' | 'error';
export type EntryState = 'allow' | 'deny' | 'enabled' | 'disabled' | 'unknown' | 'listed';
export type Platform = 'windows' | 'linux';

export interface SourceRead { location: string; name: string; status: ReadStatus; raw: string | null; detail: string | null }
export interface Entry { name: string; value: string; state: EntryState; location: string; detail: string | null; last_used: number | null }
export interface Item {
  id: string; category: Category; platform: Platform; title: string; state: State; value: string; meaning: string; change: string;
  note: string | null; sources: SourceRead[]; entries: Entry[];
}
export interface Inventory {
  app: string; version: string; lang: string; host_os: string; platform: Platform | null; origin: 'live' | 'fixture'; fixture: string | null;
  collected_at: number; read_only: string; notice: string | null; items: Item[];
}
export interface Defaults { data: string; exports: string; host_os: string; version: string }
export interface ExportResult { path: string; bytes: number; format: string; items: number }
export type Source = { example: boolean; fixture: string | null };

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function invoke<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenPrivacy service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

const privacy = <T>(cmd: string, args: Record<string, unknown> = {}) =>
  isDesktop() ? invoke<T>('privacy', { cmd, args }) : invoke<T>(cmd, args);

export const api = {
  defaults: () => privacy<Defaults>('defaults'),
  inventory: (lang: string, src: Source) => privacy<Inventory>('inventory', { lang, example: src.example, fixture: src.fixture }),
  exportReport: (lang: string, src: Source, format: 'json' | 'html', path: string | null, overwrite: boolean) =>
    privacy<ExportResult>('export', { lang, example: src.example, fixture: src.fixture, format, path, overwrite }),
  pickSave: (name: string, ext: string) => invoke<string | null>('pick_save', { name, ext }),
  pickFixture: () => invoke<string | null>('pick_fixture', {}),
};
