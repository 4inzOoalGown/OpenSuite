export type Platform = 'windows' | 'linux';
export type Status = 'problem' | 'no_driver' | 'not_present' | 'ok' | 'unknown';
export type Flag = 'problem' | 'unsigned' | 'no_driver' | 'not_present' | 'tainted';

export interface Problem { code: number; meaning: string }
export interface Device {
  id: string; name: string; class: string | null; class_reported?: string | null; bus: string | null; manufacturer: string | null; driver: string | null; provider: string | null;
  version: string | null; date: string | null; inf: string | null; signer: string | null; signed: boolean | null; status: Status | null;
  status_text: string | null; problem: Problem | null; module: string | null; builtin: boolean | null; modalias: string | null;
  hardware_ids: string[]; path: string | null; taint: string | null; flags: Flag[];
}
export interface Module {
  name: string; size: number | null; refcount: number | null; used_by: string[]; state: string | null; version: string | null;
  srcversion: string | null; taint: string | null; taint_meaning: string[]; devices: number;
}
export interface Inventory {
  app: string; version: string; lang: string; host_os: string; platform: Platform | null; origin: 'live' | 'fixture'; fixture: string | null;
  source: string; collected_at: number; read_only: string; notice: string | null; errors: string[]; devices: Device[]; modules: Module[];
  auto_snapshot?: { state: 'saved' | 'unchanged' | 'incomplete' | 'full' | 'failed'; error: string | null };
}
export interface Defaults { data: string; exports: string; host_os: string; version: string }
export interface ExportResult { path: string; bytes: number; format: string; devices: number }
export type Unreadable = 'damaged' | 'newer' | 'too_large' | 'other_source' | 'io';
export interface SnapshotEntry {
  id: string; kind: 'auto' | 'manual'; created_at: number; devices: number | null; errors: number; unreadable: { reason: Unreadable; detail: string } | null;
}
export interface SnapshotList { folder: string; limit: number; items: SnapshotEntry[] }
export type What = 'added' | 'removed' | 'moved' | 'driver' | 'status' | 'signature';
export type Field = 'location' | 'status' | 'problem_code' | 'driver' | 'provider' | 'version' | 'date' | 'inf' | 'signed' | 'signer';
export interface FieldChange { what: What; field: Field; old: string | null; new: string | null }
export interface Change { key: string; id: string; previous_id: string | null; name: string; class: string | null; what: What[]; fields: FieldChange[] }
export interface Side { id: string; at: number; devices: number; errors: string[] }
export interface Comparison { from: Side; to: Side; changes: Change[] }
export interface ComputerRow { label: string; value: string | null; missing: string | null }
export interface Computer {
  platform: Platform | null; origin: 'live' | 'fixture'; fixture: string | null; notice: string | null; errors: string[]; source: string;
  collected_at: number; left_out: string; sections: { id: string; title: string; rows: ComputerRow[] }[]; text: string;
}
export type Source = { example: boolean; fixture: string | null };
export type Format = 'csv' | 'json';

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function invoke<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenDriver service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

const driver = <T>(cmd: string, args: Record<string, unknown> = {}) =>
  isDesktop() ? invoke<T>('driver', { cmd, args }) : invoke<T>(cmd, args);

export const api = {
  defaults: () => driver<Defaults>('defaults'),
  inventory: (lang: string, src: Source, auto = false) => driver<Inventory>('inventory', { lang, ...src, auto_snapshot: auto }),
  exportReport: (lang: string, src: Source, format: Format, path: string | null, overwrite: boolean) =>
    driver<ExportResult>('export', { lang, example: src.example, fixture: src.fixture, format, path, overwrite }),
  exportChanges: (lang: string, src: Source, from: string, to: string, path: string | null, overwrite: boolean) =>
    driver<ExportResult>('export', { lang, ...src, what: 'changes', format: 'csv', from, to, path, overwrite }),
  computer: (lang: string, src: Source) => driver<Computer>('computer', { lang, ...src }),
  snapshots: (src: Source) => driver<SnapshotList>('snapshots', { ...src }),
  saveSnapshot: (lang: string, src: Source) => driver<SnapshotEntry>('snapshot_create', { lang, ...src }),
  discardSnapshot: (src: Source, id: string) => driver<object>('snapshot_discard', { ...src, id, confirmed: true }),
  compare: (lang: string, src: Source, from: string, to: string) => driver<Comparison>('compare', { lang, ...src, from, to }),
  pickSave: (name: string, ext: string) => invoke<string | null>('pick_save', { name, ext }),
  pickFixture: () => invoke<string | null>('pick_fixture', {}),
};
