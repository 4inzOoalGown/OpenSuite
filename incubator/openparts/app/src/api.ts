export type Currency = 'CHF' | 'EUR';
export type MoveKind = 'receipt' | 'issue' | 'adjustment' | 'transfer';
export const MOVE_KINDS: MoveKind[] = ['receipt', 'issue', 'adjustment', 'transfer'];
export type ExportKind = 'articles' | 'stock' | 'movements';

export interface Article {
  id: number;
  number: string;
  name: string;
  category: string;
  manufacturer: string;
  manufacturer_number: string;
  supplier_id: number | null;
  supplier: string | null;
  supplier_number: string;
  unit: string;
  location_id: number | null;
  location: string | null;
  bin: string;
  min_stock: number;
  price: number | null;
  currency: Currency;
  barcode: string | null;
  notes: string;
  archived: boolean;
  created_at: number;
  updated_at: number;
  stock: number;
  low: boolean;
}

export interface Location { id: number; code: string; name: string; notes: string; articles: number; movements: number }
export interface Supplier { id: number; name: string; contact: string; email: string; phone: string; website: string; notes: string; articles: number }
export interface StockLine { location_id: number; code: string; name: string; qty: number }

export interface Movement {
  id: number;
  at: number;
  kind: MoveKind;
  article_id: number;
  number: string;
  name: string;
  unit: string;
  from_location_id: number | null;
  from: string | null;
  to_location_id: number | null;
  to: string | null;
  qty: number;
  delta: number;
  reason: string;
  reference: string;
  note: string;
  unit_price: number | null;
  currency: Currency | null;
  balance?: number;
}

export interface ArticleDetail { article: Article; stock: StockLine[]; history: Movement[] }

export interface Totals {
  articles: number;
  archived: number;
  low: number;
  locations: number;
  suppliers: number;
  movements: number;
  value: [Currency, number][];
  unpriced: number;
}

export interface Info { version: string; database: string; schema: number; totals: Totals; label_sizes: { id: string; w: number; h: number }[] }

export interface Verification {
  ok: boolean;
  integrity: string[];
  differences: { article_id: number; location_id: number; journal: number; stock: number }[];
  negative_steps: number;
  movements: number;
  checked_at: number;
}

export interface RowError { field: string; code: string; message: string; params: Record<string, unknown> }
export interface ImportRow { line: number; number: string; name: string; category: string; location: string; stock: number | null; action: 'create' | 'update'; errors: RowError[] }
export interface ImportPreview {
  file: string;
  delimiter: string;
  columns: string[];
  ignored_columns: string[];
  file_errors: RowError[];
  rows: ImportRow[];
  error_rows: number;
  create: number;
  update: number;
  opening_stock: number;
  new_locations: string[];
  new_suppliers: string[];
}
export interface Imported { created: number; updated: number; opening_stock: number; locations: number; suppliers: number }
export type LabelCode = 'qr' | 'qr_code128';
export interface Code128Info { text: string; values: number[]; check: number; modules: number; module_mm: number; narrow: boolean; png: string }
export interface Label { content: string; size: string; code: LabelCode; svg: string; png: string; code128: Code128Info | null; code128_error: Pick<ApiError, 'code' | 'message' | 'params'> | null }
export interface Written { path: string; rows?: number; bytes?: number }
export interface BackupSummary { path: string; bytes: number; articles: number; locations: number; movements: number }
export interface Restored { from: string; safety_copy: string; articles: number; locations: number; movements: number }

export interface ArticleFilter { q?: string; category?: string | null; location_id?: number | null; supplier_id?: number | null; low?: boolean; archived?: boolean }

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
  if (!r.ok) throw new ApiError('unreachable', `OpenParts service not reachable (${r.status})`, { status: r.status });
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

export interface MoveRequest {
  kind: MoveKind;
  article_id: number;
  qty?: string;
  counted?: string;
  delta?: string;
  from_location_id?: number | null;
  to_location_id?: number | null;
  location_id?: number | null;
  reason?: string;
  reference?: string;
  note?: string;
  unit_price?: string;
}

export const api = {
  info: () => call<Info>('info'),
  articles: (f: ArticleFilter = {}) => call<Article[]>('list_articles', { ...f }),
  article: (id: number) => call<ArticleDetail>('get_article', { id }),
  saveArticle: (article: Record<string, unknown>) => call<Article>('save_article', { article }),
  setArchived: (id: number, archived: boolean) => call<Article>('set_archived', { id, archived }),
  deleteArticle: (id: number) => call<null>('delete_article', { id }),
  locations: () => call<Location[]>('list_locations'),
  saveLocation: (location: Record<string, unknown>) => call<{ id: number }>('save_location', { location }),
  deleteLocation: (id: number) => call<null>('delete_location', { id }),
  suppliers: () => call<Supplier[]>('list_suppliers'),
  saveSupplier: (supplier: Record<string, unknown>) => call<{ id: number }>('save_supplier', { supplier }),
  deleteSupplier: (id: number) => call<null>('delete_supplier', { id }),
  categories: () => call<{ name: string; count: number }[]>('categories'),
  move: (m: MoveRequest) => call<{ movement: Movement; article: Article; stock: StockLine[] }>('move', { movement: m }),
  movements: (f: { article_id?: number; location_id?: number; kind?: MoveKind | null; limit?: number } = {}) => call<Movement[]>('movements', f),
  verify: () => call<Verification>('verify'),
  scan: (code: string) => call<Article | null>('scan', { code }),
  label: (id: number, size: string, code: LabelCode = 'qr') => call<Label>('label', { id, size, code }),
  saveLabel: (id: number, size: string, format: 'svg' | 'png' | 'code128_png', dir: string, code: LabelCode = 'qr') => call<Written>('save_label', { id, size, format, dir, code }),
  importPreview: (path: string) => call<ImportPreview>('import_preview', { path }),
  importCommit: (path: string) => call<Imported>('import_commit', { path }),
  exportCsv: (kind: ExportKind, dir: string, delimiter: string) => call<Written>('export_csv', { kind, dir, delimiter }),
  backup: (dir: string) => call<BackupSummary>('backup', { dir }),
  restore: (path: string) => call<Restored>('restore', { path }),
  pickFile: (kind: 'csv' | 'backup') => raw<string | null>('pick_file', { kind }).catch((e) => { throw parseError(e); }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
