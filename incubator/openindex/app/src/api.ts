export type Mode = 'hybrid' | 'keyword' | 'semantic';
export type Group = 'pdf' | 'word' | 'sheet' | 'slides' | 'mail' | 'text' | 'html';
export const GROUPS: Group[] = ['pdf', 'word', 'sheet', 'slides', 'mail', 'text', 'html'];

export interface Counts { docs: number; indexed: number; problems: number; chunks: number; chars: number; bytes: number }
export interface Info {
  version: string; data: string; index_file: string; index_bytes: number; counts: Counts; folders: number;
  embedding: { method: string; dims: number; neural: boolean };
  generation: { enabled: boolean; endpoint: string; model: string; loopback: boolean | null };
}
export interface Folder {
  id: number; path: string; include: string[]; exclude: string[]; max_mb: number; hidden: boolean;
  added_at: number; indexed_at: number | null; counts: Counts; available: boolean;
  watch: boolean; watch_state: 'active' | 'limit' | 'failed' | null; watch_error: string | null;
}
export interface FolderError { path: string; detail: string }
export interface Progress {
  running: boolean; auto: boolean; state: string; run: number | null; folder: string | null; total: number; done: number;
  added: number; updated: number; renamed: number; removed: number; unchanged: number; failed: number; excluded: number;
  current: string | null; started: number | null; finished: number | null; error: string | null; folder_errors: FolderError[];
}
export interface DocInfo {
  id: number; folder_id: number; path: string; rel: string; title: string | null; format: string; group: string;
  size: number; mtime: number; pages: number; empty_pages: number; lang: string | null; status: string; detail: string | null; indexed_at: number;
}
export interface Cite { seg: number; kind: string; label: string; unit: string | null; line: number | null }
export interface Span { text: string; hl: boolean }
export interface Passage {
  chunk: number; cite: Cite; cite_text: string; snippet: Span[]; text: string; score: number;
  keyword_rank: number | null; semantic_rank: number | null;
}
export interface Result { doc: DocInfo; score: number; passages: Passage[]; more: number }
export interface Results {
  query: string; mode: Mode; results: Result[]; total_docs: number; keyword_hits: number; semantic_hits: number; took_ms: number; method: string;
}
export interface SegInfo { n: number; kind: string; label: string; unit: string | null; base: number; chars: number }
export interface Preview { doc: DocInfo; segments: SegInfo[]; seg: number; text: string; mark: [number, number] | null; cite: Cite | null; truncated: boolean }
export interface Outgoing { n: number; doc: number; path: string; cite: string; chars: number; text: string }
export interface Numbered { n: number; doc: DocInfo; passage: Passage }
export interface Answer {
  question: string; passages: Numbered[]; extract: { text: string; n: number; score: number }[];
  generated: { text: string; model: string; endpoint: string; loopback: boolean; sent: Outgoing[]; sent_chars: number; took_ms: number } | null;
  took_ms: number;
}
export interface Generation { enabled: boolean; endpoint: string; model: string; max_passages: number; timeout_secs: number }
export interface Settings { exclude: string[]; generation: Generation }
export interface Filters { folders: number[]; groups: Group[]; from: number | null; to: number | null }
export interface FolderInput { path?: string; id?: number; include: string[]; exclude: string[]; max_mb: number; hidden: boolean; watch: boolean }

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
  if (!r.ok) throw new ApiError('unreachable', `OpenIndex service not reachable (${r.status})`, { status: r.status });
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

export const api = {
  info: () => call<Info>('info'),
  folders: () => call<Folder[]>('folders'),
  addFolder: (f: FolderInput) => call<Folder>('add_folder', { ...f }),
  updateFolder: (f: FolderInput) => call<Folder>('update_folder', { ...f }),
  removeFolder: (id: number) => call<{ id: number; documents: number }>('remove_folder', { id }),
  indexStart: (folder?: number) => call<Progress>('index_start', folder ? { folder } : {}),
  status: () => call<Progress>('index_status'),
  pause: () => call<Progress>('index_pause'),
  resume: () => call<Progress>('index_resume'),
  cancel: () => call<Progress>('index_cancel'),
  search: (q: string, mode: Mode, filters: Filters, limit = 50) => call<Results>('search', { q, mode, filters, limit }),
  preview: (doc: number, seg?: number | null, chunk?: number | null) => call<Preview>('preview', { doc, seg: seg ?? null, chunk: chunk ?? null }),
  problems: () => call<{ total: number; documents: DocInfo[] }>('documents', { problems: true, limit: 2000 }),
  ask: (question: string, filters: Filters, generate: boolean, confirm?: string) => call<Answer>('ask', { question, filters, generate, confirm: confirm ?? null }),
  settings: () => call<Settings>('settings'),
  saveSettings: (settings: Settings) => call<Settings>('save_settings', { settings }),
  checkEndpoint: () => call<{ endpoint: string; loopback: boolean; models: string[] }>('check_endpoint'),
  compact: () => call<{ bytes: number }>('compact'),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
  openDocument: (doc: number, reveal: boolean) => raw<null>('open_document', { doc, reveal }).catch((e) => { throw parseError(e); }),
};
