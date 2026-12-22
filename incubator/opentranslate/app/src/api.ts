export type EngineId = 'builtin' | 'libre' | 'command' | 'deepl' | 'google';
export const ENGINES: EngineId[] = ['builtin', 'libre', 'command', 'deepl', 'google'];
export type SegStatus = 'new' | 'draft' | 'translated' | 'approved';

export interface Seg {
  n: number; unit: number; lead: string; source: string; trail: string; target: string; status: SegStatus;
  engine: string; score: number | null; context: string; note: string; issues: string[]; missing: string[]; terms: number;
}
export interface TextResult { segments: Seg[]; target: string; engine: EngineId; history_id: number | null; translated: number; ms: number }
export interface EngineStatus { id: EngineId; kind: 'offline' | 'local' | 'cloud'; available: boolean; reason: string | null; detail: string; host: string | null; leaves_computer: boolean; key: 'keychain' | 'file' | null }
export interface CommandConfig { program: string; args: string[]; timeout_s: number }
export interface Settings {
  src: string; tgt: string; engine: EngineId; fuzzy_min: number; tm_first: boolean; quality_off: string[];
  engines: { libre_url: string; command: CommandConfig; deepl_enabled: boolean; google_enabled: boolean };
}
export interface FormatInfo { format: string; extensions: string[]; keeps: string[]; not: string[] }
export interface Info { version: string; data: string; db: string; counts: { history: number; tm: number; terms: number; dicts: number; docs: number }; test_cloud_base: boolean; plaintext_keys: boolean; formats: FormatInfo[]; langs: string[] }
export interface History { id: number; at: number; src: string; tgt: string; engine: string; source: string; target: string; segments: number; translated: number }
export interface TmEntry { id: number; src: string; tgt: string; source: string; target: string; origin: string; updated: number }
export interface TmMatch extends TmEntry { score: number }
export interface Term { id: number; src: string; tgt: string; source: string; target: string; note: string; case_sensitive: boolean; updated: number }
export interface TermHit { id: number; source: string; target: string; note: string; in_target: boolean }
export interface DictHit { dict: string; source: string; target: string }
export interface SegInfo { tm: TmMatch[]; terms: TermHit[]; missing: string[]; dict: DictHit[] }
export interface Dict { id: number; name: string; src: string; tgt: string; enabled: boolean; entries: number }
export interface DictEntry { id: number; dict: number; source: string; target: string }
export interface DocRow { id: number; name: string; path: string; format: string; src: string; tgt: string; created: number; updated: number; exported: string | null; segments: number; done: number; approved: number; bytes: number }
export interface DocFull { doc: DocRow; segments: Seg[]; suggested: string; suggested_exists: boolean; undo: { kind: 'split' | 'join'; n: number } | null }
export interface QualityCounts { errors: number; hints: number; ignored: number }
export interface Hint { key: string; n: number; rule: string; kind: string; error: boolean; ignored: boolean; params: Record<string, string | number> }
export interface Quality { counts: QualityCounts; hints: Hint[]; rules: { id: string; error: boolean; on: boolean }[] }
export interface BatchRow { path: string; ok: boolean; doc?: number; format?: string; segments?: number; translated?: number; untranslated?: number; output?: string; error?: { code: string; message: string; params: Record<string, unknown> } }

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
  if (!r.ok) throw new ApiError('unreachable', `OpenTranslate service not reachable (${r.status})`, { status: r.status });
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

export async function onProgress(fn: (p: { kind: string; done: number; total: number }) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<{ kind: string; done: number; total: number }>('opentranslate://progress', (e) => fn(e.payload));
}

const pick = <T>(cmd: string, args: Record<string, unknown>) => raw<T>(cmd, args).catch((e) => { throw parseError(e); });

export const api = {
  info: () => call<Info>('info'),
  settings: () => call<Settings>('settings'),
  saveSettings: (settings: Settings) => call<Settings>('save_settings', { settings }),
  engines: () => call<EngineStatus[]>('engines'),
  engineTest: (engine: EngineId, allow_cloud = false) => call<{ ok: boolean; languages?: string[]; sample?: string; ms: number }>('engine_test', { engine, allow_cloud }),
  setKey: (engine: EngineId, key: string, allow_plaintext: boolean) => call<{ stored: 'keychain' | 'file' }>('set_key', { engine, key, allow_plaintext }),
  deleteKey: (engine: EngineId) => call<null>('delete_key', { engine }),
  translate: (text: string, src: string, tgt: string, engine: EngineId, allow_cloud: boolean) => call<TextResult>('translate_text', { text, src, tgt, engine, allow_cloud }),
  updateHistory: (id: number, segments: { n: number; target: string; status: SegStatus }[]) => call<{ target: string; translated: number; segments: Seg[] }>('update_history', { id, segments }),
  segInfo: (src: string, tgt: string, source: string, target: string) => call<SegInfo>('segment_info', { src, tgt, source, target }),
  history: (q: string) => call<{ items: History[]; total: number }>('history', { q, limit: 1000 }),
  historyItem: (id: number) => call<{ item: History; segments: Seg[] }>('history_item', { id }),
  deleteHistory: (id: number | null) => call<{ deleted: number }>('delete_history', id == null ? { all: true } : { id }),
  tm: (src: string, tgt: string, q: string) => call<{ items: TmEntry[]; total: number }>('tm', { src, tgt, q, limit: 2000 }),
  tmAdd: (src: string, tgt: string, source: string, target: string) => call<null>('tm_add', { src, tgt, source, target }),
  tmDelete: (id: number) => call<null>('tm_delete', { id }),
  tmImport: (path: string, src: string, tgt: string) => call<{ units: number; added: number; skipped: number }>('tm_import', { path, src, tgt }),
  tmExport: (path: string, src: string, tgt: string, overwrite: boolean) => call<{ path: string; entries: number }>('tm_export', { path, src, tgt, overwrite }),
  terms: (src: string, tgt: string, q: string) => call<Term[]>('terms', { src, tgt, q }),
  termSave: (term: Partial<Term>) => call<{ id: number; created: boolean }>('term_save', { term }),
  termDelete: (id: number) => call<null>('term_delete', { id }),
  termsImport: (path: string, src: string, tgt: string) => call<{ added: number; updated: number; skipped: number }>('terms_import', { path, src, tgt }),
  termsExport: (path: string, src: string, tgt: string, format: 'csv' | 'tbx', overwrite: boolean) => call<{ path: string; terms: number }>('terms_export', { path, src, tgt, format, overwrite }),
  dicts: () => call<Dict[]>('dicts'),
  dictSave: (d: { id?: number; name: string; src?: string; tgt?: string; enabled?: boolean }) => call<{ id: number }>('dict_save', d),
  dictDelete: (id: number) => call<null>('dict_delete', { id }),
  dictEntries: (dict: number, q: string) => call<{ items: DictEntry[]; total: number }>('dict_entries', { dict, q, limit: 5000 }),
  dictEntrySave: (dict: number, source: string, target: string) => call<{ added: boolean }>('dict_entry_save', { dict, source, target }),
  dictEntryDelete: (id: number) => call<null>('dict_entry_delete', { id }),
  dictImport: (dict: number, path: string) => call<{ added: number; skipped: number; duplicates: number }>('dict_import', { dict, path }),
  openDocument: (path: string, src: string, tgt: string) => call<DocRow>('open_document', { path, src, tgt }),
  documents: () => call<DocRow[]>('documents'),
  document: (id: number) => call<DocFull>('document', { id }),
  deleteDocument: (id: number) => call<null>('delete_document', { id }),
  updateSegment: (doc: number, n: number, target: string, status: SegStatus, force = false) => call<Seg>('update_segment', { doc, n, target, status, force }),
  splitSegment: (doc: number, n: number, at: number, target_at: number | null) => call<{ n: number }>('split_segment', { doc, n, at, target_at }),
  joinSegments: (doc: number, n: number) => call<{ n: number }>('join_segments', { doc, n }),
  undoSegments: (doc: number, force: boolean) => call<{ kind: string; n: number }>('undo_segments', { doc, force }),
  quality: (doc: number) => call<Quality>('quality', { doc }),
  qualityIgnore: (doc: number, key: string, ignored: boolean) => call<null>('quality_ignore', { doc, key, ignored }),
  pretranslate: (doc: number, engine: EngineId, confirm: string | null, redo_drafts = false) => call<{ segments: number; translated: number; untranslated: number; engine: string; ms: number }>('pretranslate', { doc, engine, confirm, redo_drafts }),
  exportDocument: (doc: number, path: string, overwrite: boolean) => call<{ path: string; bytes: number; untranslated: number; quality: QualityCounts | null }>('export_document', { doc, path, overwrite }),
  batch: (a: { paths: string[]; src: string; tgt: string; engine: EngineId; out_dir: string; overwrite: boolean; confirm: string | null }) => call<{ results: BatchRow[] }>('batch', a),
  pickFiles: (kind: string, multiple = false) => pick<string[]>('pick_file', { kind, multiple }),
  pickSave: (suggested: string) => pick<string | null>('pick_save', { suggested }),
  pickFolder: () => pick<string | null>('pick_folder', {}),
};
