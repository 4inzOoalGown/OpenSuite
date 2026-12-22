export type State = 'on' | 'off' | 'limited' | 'not_set' | 'info' | 'unavailable';
export type Category = 'diagnostics' | 'advertising' | 'permissions' | 'activity' | 'startup' | 'tasks' | 'defaults' | 'general';
export type Origin = 'live' | 'fixture' | 'simulated';
export type ReadStatus = 'read' | 'missing' | 'denied' | 'error';
export type EntryState = 'allow' | 'deny' | 'enabled' | 'disabled' | 'unknown' | 'listed';
export type Platform = 'windows' | 'linux';

export interface SourceRead { location: string; name: string; status: ReadStatus; raw: string | null; detail: string | null }
export interface Entry { name: string; value: string; state: EntryState; location: string; detail: string | null; last_used: number | null }
export interface Item {
  id: string; category: Category; platform: Platform; title: string; state: State; value: string; meaning: string; change: string;
  note: string | null; sources: SourceRead[]; entries: Entry[]; setting: string | null;
}
export interface Changes { available: boolean; simulated: boolean; reason: string | null }
export interface Inventory {
  app: string; version: string; lang: string; host_os: string; platform: Platform | null; origin: Origin; fixture: string | null;
  collected_at: number; read_only: string; notice: string | null; changes: Changes; items: Item[];
}
export interface Defaults { data: string; exports: string; host_os: string; version: string; journal: string }

export type Effect = 'none' | 'user_choice' | 'managed' | 'unknown' | 'noted';
export interface Recorded { existed: boolean; type: number | null; type_name: string | null; data: string | null; display: string }
export interface PolicyCheck { location: string; name: string; raw: string | null; detail: string | null; effect: Effect; text: string }
export interface Plan {
  plan_id: string; setting: string; title: string; meaning: string; change: string; doc: string; key: string; name: string;
  current: Recorded | null; current_display: string; current_state: string; proposed: Recorded; proposed_state: string; preview: string;
  policies: PolicyCheck[]; policy_note: string | null; managed: boolean; can_apply: boolean; blocked: { code: string; message: string } | null;
}
export type JournalState = 'pending' | 'applied' | 'write_failed' | 'verify_failed' | 'restore_pending' | 'restored' | 'restore_failed';
export interface RestoreRecord { at: number; forced: boolean; found: Recorded; wrote: string; verified: boolean | null; readback: Recorded | null; error: string | null }
export interface JournalEntry {
  id: string; setting: string; key: string; name: string; plan_id: string; recorded_at: number; original: Recorded; written: Recorded;
  state: JournalState; verified: boolean | null; readback: Recorded | null; error: string | null; restore: RestoreRecord | null;
}
export interface Outcome { ok: boolean; code: string; message: string; entry: JournalEntry | null; plan: Plan | null; snapshot_error?: string }
export interface JournalView { journal: string; entries: JournalEntry[] }
export interface SnapshotCheck { state: 'unavailable' | 'first' | 'unchanged' | 'changed'; from: string | null; from_at: number | null; to: string | null; changes: number }
export type BadSnapshot = 'io' | 'damaged' | 'too_large' | 'newer' | 'other_source';
export interface SnapshotEntry { id: string; created_at: number; unreadable: { reason: BadSnapshot; detail: string } | null }
export interface SnapshotList { folder: string; limit: number; items: SnapshotEntry[] }
export interface ValueChange { location: string; name: string; before: string; after: string; journal: { id: string; at: number } | null }
export interface SnapshotChange {
  id: string; item: string; title: string; entry: string | null; location: string; before: string; after: string; by_app: boolean | null; values: ValueChange[];
}
export interface SnapshotSide { id: string; at: number }
export interface Comparison { from: SnapshotSide; to: SnapshotSide; changes: SnapshotChange[]; skipped: number; journal_error: string | null }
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
  changePlan: (lang: string, setting: string) => privacy<Plan>('change_plan', { lang, setting }),
  changeApply: (lang: string, setting: string, approve: string) => privacy<Outcome>('change_apply', { lang, setting, approve }),
  changeRestore: (lang: string, entry: string, force: boolean) => privacy<Outcome>('change_restore', { lang, entry, force }),
  changeJournal: (lang: string) => privacy<JournalView>('change_journal', { lang }),
  snapshotCheck: (lang: string) => privacy<SnapshotCheck>('snapshot_check', { lang }),
  snapshotList: () => privacy<SnapshotList>('snapshot_list'),
  snapshotCompare: (lang: string, from: string, to: string) => privacy<Comparison>('snapshot_compare', { lang, from, to }),
  pickSave: (name: string, ext: string) => invoke<string | null>('pick_save', { name, ext }),
  pickFixture: () => invoke<string | null>('pick_fixture', {}),
};
