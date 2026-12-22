export interface Searched { path: string; exists: boolean; source: 'configured' | 'path' | 'default_folder' }
export interface Engine {
  found: boolean; path: string | null; source: string | null; version: string | null; major: number | null;
  langs: string[]; osd: boolean; tessdata: string | null; searched: Searched[]; problem: string | null;
}
export interface Prep { rotate: number; auto_rotate: boolean; deskew: boolean; binarize: boolean; despeckle: boolean }
export interface DocOptions { langs: string[]; psm: number; dpi: number | null; prep: Prep }
export interface Settings {
  tesseract_path: string | null; langs: string[]; psm: number; default_dpi: number; low_conf: number; prep: Prep; page_timeout_s: number; jpeg_quality: number;
}
export interface ErrorJson { code: string; message: string; params: Record<string, unknown> }
export type DocStatus = 'new' | 'queued' | 'running' | 'done' | 'partial' | 'failed' | 'cancelled' | 'interrupted';
export interface Doc {
  id: number; name: string; path: string; kind: 'png' | 'jpeg' | 'tiff' | 'pdf'; size: number; mtime: number | null; page_count: number; added_at: number;
  status: DocStatus; error: ErrorJson | null; options: DocOptions; started_at: number | null; finished_at: number | null; duration_ms: number | null;
  engine: string | null; mean_conf: number | null; words: number; low_words: number; pages_done: number; edited_words: number; clipboard: boolean;
}
export interface PrepReport {
  rotation: number; osd_rotation: number | null; osd_confidence: number | null; osd_note: string | null; skew: number | null; threshold: number | null;
  specks_removed: number | null; width: number; height: number; to_original: number[] | null;
}
export interface PageRow {
  idx: number; width: number; height: number; dpi: number | null; dpi_source: 'file' | 'assumed' | null; unsupported: string | null; notes: string[];
  status: 'pending' | 'running' | 'done' | 'failed' | 'cancelled' | 'unsupported'; error: ErrorJson | null; prep: PrepReport | null;
  mean_conf: number | null; words: number; low_words: number; duration_ms: number | null; edited_at: number | null; edits: Record<string, string>;
}
export interface DocDetail { doc: Doc; pages: PageRow[] }
export interface Word { id: number; line: number; text: string; ocr_text: string; edited: boolean; conf: number; low: boolean; bbox: [number, number, number, number]; quad: [number, number][] }
export interface PageView { page: PageRow; words: Word[]; lines: { block: number; par: number; words: number[] }[]; text: string; ocr_text: string; low_conf: number }
export type ImageView = 'original' | 'aligned' | 'ocr';
export interface PageImage { data: string; width: number; height: number; view: ImageView }
export interface Progress { doc: number; name: string; page: number; pages: number; stage: string; started: number; pages_done: number }
export interface Jobs { current: Progress | null; queued: number[] }
export interface Info { version: string; data: string; db: string; os: 'linux' | 'windows' | 'macos'; background: boolean; extensions: string[]; env_tesseract: string | null }
export interface Imported { added: number[]; existing: number[]; rejected: { path: string; error: ErrorJson }[]; run: { background: boolean; finished?: { id: number; status: string }[] } | null }
export interface Exported { path: string; bytes: number; pages: number; recognised: number }
export interface Pasted { id: number; existing: boolean; run: { background: boolean } | null }
export interface LocalTime { year: number; month: number; day: number; hour: number; minute: number }
export interface DocText { text: string; pages: number; recognised: number }
export interface Removed { stored_copy: 'removed' | 'missing' | 'kept' | null; path: string }
export type ExportFormat = 'pdf' | 'docx' | 'txt' | 'json';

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
  if (!r.ok) throw new ApiError('unreachable', `OpenOCR service not reachable (${r.status})`, { status: r.status });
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

const pick = <T,>(cmd: string, args: Record<string, unknown> = {}) => raw<T>(cmd, args).catch((e) => { throw parseError(e); });

export const api = {
  info: () => call<Info>('info'),
  engine: (refresh = false) => call<Engine>('engine', { refresh }),
  settings: () => call<Settings>('settings'),
  saveSettings: (settings: Partial<Settings>) => call<Settings>('save_settings', { settings }),
  importFiles: (paths: string[], folder: string | null, queue: boolean, options?: Partial<DocOptions>) => call<Imported>('import', { paths, folder, queue, options }),
  importImage: (image: string, time: LocalTime, lang: string, queue: boolean) => call<Pasted>('import_image', { image, time, lang, queue }),
  documents: (q = '', status = '') => call<Doc[]>('documents', { q, status }),
  document: (id: number) => call<DocDetail>('document', { id }),
  page: (id: number, page: number) => call<PageView>('page', { id, page }),
  pageImage: (id: number, page: number, view: ImageView, max: number) => call<PageImage>('page_image', { id, page, view, max }),
  recognize: (id: number, options?: Partial<DocOptions>) => call<{ id: number; doc: Doc }>('recognize', { id, options }),
  cancel: (id: number) => call<{ result: string }>('cancel', { id }),
  jobs: () => call<Jobs>('jobs'),
  saveWord: (id: number, page: number, word: number, text: string | null) => call<PageView>('save_word', { id, page, word, text }),
  revertPage: (id: number, page: number) => call<PageView>('revert_page', { id, page }),
  exportDoc: (id: number, format: ExportFormat, dir: string) => call<Exported>('export', { id, format, dir }),
  text: (id: number) => call<DocText>('text', { id }),
  remove: (id: number) => call<Removed>('delete', { id }),
  pickFiles: () => pick<string[] | null>('pick_files'),
  pickFolder: () => pick<string | null>('pick_folder'),
  pickFile: () => pick<string | null>('pick_file'),
};
