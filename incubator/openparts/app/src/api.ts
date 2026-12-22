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
  gtin: string | null;
  on_order: number;
  attachments: number;
  notes: string;
  archived: boolean;
  created_at: number;
  updated_at: number;
  stock: number;
  low: boolean;
}

export interface Location { id: number; code: string; name: string; notes: string; articles: number; movements: number }
export interface Supplier { id: number; name: string; contact: string; email: string; phone: string; website: string; notes: string; articles: number; customer_number: string; orders: number }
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
  open_orders: number;
  open_picks: number;
  open_stocktakes: number;
  attachments: number;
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
export interface Code128Info { text: string; set: 'B' | 'C'; values: number[]; check: number; modules: number; module_mm: number; narrow: boolean; png: string }
export interface Label { content: string; size: string; code: LabelCode; svg: string; png: string; code128: Code128Info | null; code128_error: Pick<ApiError, 'code' | 'message' | 'params'> | null }
export interface Written { path: string; rows?: number; bytes?: number }
export interface BackupSummary { path: string; bytes: number; articles: number; locations: number; movements: number; schema: number; attachments: number; attachments_missing: number }
export interface Restored { from: string; safety_copy: string; articles: number; locations: number; movements: number; attachments: number; attachments_written: number; attachments_missing: number }

export interface SupplierArticle {
  id: number; article_id: number; number: string; name: string; supplier_id: number; supplier: string; supplier_number: string;
  price: number | null; currency: Currency; price_date: string | null; notes: string; main: boolean;
}
export type OrderStatus = 'draft' | 'ordered' | 'partial' | 'received' | 'cancelled';
export interface Order {
  id: number; number: string; supplier_id: number; supplier: string; customer_number: string; status: OrderStatus; currency: Currency;
  reference: string; notes: string; created_at: number; ordered_at: number | null; closed_at: number | null; updated_at: number;
  lines: number; open_qty: number; total: number; unpriced: number;
}
export interface OrderLine {
  id: number; order_id: number; article_id: number; number: string; name: string; unit: string; location_id: number | null;
  qty: number; received: number; open: number; unit_price: number | null; supplier_number: string;
}
export interface OrderEvent { id: number; at: number; kind: string; note: string }
export interface OrderDetail { order: Order; lines: OrderLine[]; events: OrderEvent[]; receipts: Movement[] }
export interface OrderFilter { status?: OrderStatus | null; article_id?: number | null; supplier_id?: number | null; open?: boolean }
export interface Received { order: Order; movements: number[]; over: string[] }
export interface ReceiveLine { line_id: number; qty: string; location_id: number }

export type AttachmentKind = 'datasheet' | 'image' | 'other';
export interface Attachment { id: number; article_id: number; number: string; kind: AttachmentKind; name: string; stored: string; size: number; sha256: string; added_at: number; note: string }
export interface AttachmentCheck { id: number; number: string; name: string; status: 'ok' | 'missing' | 'changed'; expected_sha256: string; actual_sha256: string | null }
export interface AttachmentReport { ok: boolean; checked: number; missing: number; changed: number; items: AttachmentCheck[] }

export type CodeKind = 'qr' | 'code128' | 'ean' | 'none';
export const LABEL_FIELDS = ['number', 'name', 'location', 'category', 'manufacturer', 'gtin', 'supplier_number', 'price'] as const;
export type LabelField = typeof LABEL_FIELDS[number];
export interface Template {
  id: number; name: string; width: number; height: number; code: CodeKind; fields: LabelField[]; sheet: 'single' | 'a4';
  cols: number; rows: number; margin_top: number; margin_left: number; gap_x: number; gap_y: number; dpi: number;
}
export interface Bars { kind: string; text: string; modules: number; module_mm: number; dots: number; min_mm: number; narrow: boolean; check: number | null }
export interface SheetProblem { number: string; code: string; message: string; params: Record<string, unknown> }
export interface Sheet { template: Template; page_mm: [number, number]; pages: string[]; labels: number; bars: Bars | null; narrowest: Bars | null; qr_module_mm: number | null; problems: SheetProblem[] }
export interface LabelItem { id: number; copies: number }

export type ReportKind = 'value_location' | 'value_category' | 'low' | 'movements' | 'slow';
export const REPORT_KINDS: ReportKind[] = ['value_location', 'value_category', 'low', 'movements', 'slow'];
export interface ValueRow { group: string; label: string; currency: Currency | null; value: number; articles: number; unpriced: number }
export interface LowRow { id: number; number: string; name: string; unit: string; supplier: string | null; stock: number; min_stock: number; on_order: number; shortfall: number; after_orders: number; covered: boolean }
export interface MoveRow { id: number; number: string; name: string; unit: string; receipts: number; issues: number; adjustments: number; transfers: number; net: number; count: number }
export interface MovementReport { from_ms: number; to_ms: number; count: number; by_kind: [MoveKind, number][]; rows: MoveRow[] }
export interface SlowRow { id: number; number: string; name: string; unit: string; stock: number; last_issue: number | null; last_movement: number | null; value: number | null; currency: Currency }
export interface ReportParams { from_ms?: number; to_ms?: number; days?: number; offset_min?: number; lang?: string }

export type PickStatus = 'open' | 'partial' | 'done' | 'closed';
export interface PickList {
  id: number; number: string; name: string; reference: string; notes: string; status: PickStatus; created_at: number; updated_at: number; closed_at: number | null;
  lines: number; open_lines: number; taken_lines: number;
}
export interface PickLine {
  id: number; article_id: number; number: string; name: string; unit: string; location: string; bin: string; supplier: string | null;
  qty: number; taken: number; returned: number; open: number; stock: number; reserved: number; missing: number; to_order: number;
}
export interface PickPlace { line_id: number; article_id: number; number: string; name: string; unit: string; location_id: number; location: string; bin: string; qty: number; stock: number }
export interface PickDetail { list: PickList; lines: PickLine[]; places: PickPlace[]; returns: PickPlace[]; movements: Movement[] }

export type CountState = 'uncounted' | 'recount' | 'conflict' | 'same' | 'moved' | 'difference' | 'booked' | 'skipped';
export interface Stocktake {
  id: number; number: string; name: string; location_id: number | null; location: string | null; category: string | null; blind: boolean; status: 'counting' | 'booked';
  created_at: number; updated_at: number; booked_at: number | null; counted: number;
}
export interface CountLine {
  line_id: number | null; article_id: number; location_id: number; number: string; name: string; unit: string; location: string; bin: string;
  expected: number; counted: number | null; difference: number | null; value: number | null; currency: Currency; counted_at: number | null;
  moved: number; moves: number; confirmed: boolean; state: CountState;
}
export interface StocktakeDetail { stocktake: Stocktake; lines: CountLine[] }
export interface OutputParams { format: 'csv' | 'pdf'; dir: string; delimiter: string; lang: string; offset_min: number }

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
  saveLabel: (id: number, size: string, format: 'svg' | 'png' | 'code128_png' | 'ean_png', dir: string, code: LabelCode = 'qr') => call<Written>('save_label', { id, size, format, dir, code }),
  importPreview: (path: string) => call<ImportPreview>('import_preview', { path }),
  importCommit: (path: string) => call<Imported>('import_commit', { path }),
  exportCsv: (kind: ExportKind, dir: string, delimiter: string) => call<Written>('export_csv', { kind, dir, delimiter }),
  backup: (dir: string) => call<BackupSummary>('backup', { dir }),
  restore: (path: string) => call<Restored>('restore', { path }),
  eanCheck: (code: string) => call<{ kind: 'ean8' | 'ean13'; code: string }>('ean_check', { code }),
  supplierArticles: (f: { article_id?: number; supplier_id?: number }) => call<SupplierArticle[]>('supplier_articles', f),
  saveSupplierArticle: (item: Record<string, unknown>) => call<SupplierArticle>('save_supplier_article', { item }),
  deleteSupplierArticle: (id: number) => call<null>('delete_supplier_article', { id }),
  orders: (f: OrderFilter = {}) => call<Order[]>('orders', { ...f }),
  order: (id: number) => call<OrderDetail>('order', { id }),
  saveOrder: (order: Record<string, unknown>) => call<Order>('save_order', { order }),
  saveOrderLine: (line: Record<string, unknown>) => call<OrderLine>('save_order_line', { line }),
  deleteOrderLine: (id: number) => call<null>('delete_order_line', { id }),
  orderStatus: (id: number, status: 'ordered' | 'cancelled', note = '') => call<Order>('order_status', { id, status, note }),
  receiveOrder: (order_id: number, lines: ReceiveLine[], confirm_over: boolean, reference: string, note: string) =>
    call<Received>('receive_order', { order_id, lines, confirm_over, reference, note }),
  attachments: (article_id?: number) => call<Attachment[]>('attachments', { article_id }),
  addAttachment: (article_id: number, path: string, kind: AttachmentKind | null, note: string) => call<Attachment>('add_attachment', { article_id, path, kind, note }),
  removeAttachment: (id: number) => call<Attachment>('remove_attachment', { id }),
  verifyAttachments: (article_id?: number) => call<AttachmentReport>('verify_attachments', { article_id }),
  attachmentData: (id: number) => call<{ data: string; mime: string }>('attachment_data', { id }),
  openAttachment: (id: number) => (isDesktop() ? raw<string>('open_attachment', { id }) : call<string>('attachment_path', { id })).catch((e) => { throw parseError(e); }),
  templates: () => call<Template[]>('label_templates'),
  saveTemplate: (template: Record<string, unknown>) => call<Template>('save_label_template', { template }),
  deleteTemplate: (id: number) => call<null>('delete_label_template', { id }),
  renderLabels: (template_id: number, items: LabelItem[], skip: number, lang: string) => call<Sheet>('render_labels', { template_id, items, skip, lang }),
  exportLabels: (template_id: number, items: LabelItem[], skip: number, lang: string, dir: string) =>
    call<{ path: string; bytes: number; labels: number; problems: SheetProblem[] }>('export_labels', { template_id, items, skip, lang, dir }),
  savePng: (dir: string, stem: string, data: string) => call<Written>('save_png', { dir, stem, data }),
  report: <T>(kind: ReportKind, p: ReportParams = {}) => call<T>('report', { kind, ...p }),
  exportReport: (format: 'csv' | 'pdf', kind: ReportKind, dir: string, delimiter: string, p: ReportParams = {}) =>
    call<Written>('export_report', { format, kind, dir, delimiter, ...p }),
  picks: () => call<PickList[]>('pick_lists'),
  pick: (id: number) => call<PickDetail>('pick_list', { id }),
  savePick: (list: Record<string, unknown>) => call<PickList>('save_pick_list', { list }),
  addPickLine: (list_id: number, article_id: number, qty: string) => call<PickDetail>('add_pick_line', { list_id, article_id, qty }),
  setPickLine: (id: number, qty: string) => call<PickDetail>('set_pick_line', { id, qty }),
  deletePickLine: (id: number) => call<PickDetail>('delete_pick_line', { id }),
  copyPick: (id: number, name: string) => call<PickList>('copy_pick_list', { id, name }),
  closePick: (id: number) => call<PickList>('close_pick_list', { id }),
  deletePick: (id: number) => call<null>('delete_pick_list', { id }),
  bookPick: (id: number, back: boolean, lines: ReceiveLine[], note: string, lang: string) => call<PickDetail>(back ? 'return_pick_list' : 'take_pick_list', { id, lines, note, lang }),
  orderPick: (id: number) => call<{ orders: Order[]; lines: number; without_supplier: string[] }>('order_pick_list', { id }),
  exportPick: (id: number, p: OutputParams) => call<Written>('export_pick_list', { id, ...p }),
  stocktakes: () => call<Stocktake[]>('stocktakes'),
  stocktake: (id: number) => call<StocktakeDetail>('stocktake', { id }),
  newStocktake: (stocktake: Record<string, unknown>) => call<StocktakeDetail>('new_stocktake', { stocktake }),
  setBlind: (id: number, blind: boolean) => call<Stocktake>('set_stocktake_blind', { id, blind }),
  count: (id: number, article_id: number, location_id: number, qty: string, add: boolean) => call<CountLine>('count_stocktake', { id, article_id, location_id, qty, add }),
  clearCount: (line_id: number) => call<StocktakeDetail>('clear_stocktake_count', { line_id }),
  recount: (line_id: number, recount: boolean) => call<StocktakeDetail>('recount_stocktake', { line_id, recount }),
  confirmCounts: (id: number, lines: number[], confirmed: boolean) => call<StocktakeDetail>('confirm_stocktake', { id, lines, confirmed }),
  bookStocktake: (id: number, lang: string) => call<StocktakeDetail>('book_stocktake', { id, lang }),
  deleteStocktake: (id: number) => call<null>('delete_stocktake', { id }),
  exportStocktake: (id: number, p: OutputParams) => call<Written>('export_stocktake', { id, ...p }),
  pickFile: (kind: 'csv' | 'backup' | 'attachment') => raw<string | null>('pick_file', { kind }).catch((e) => { throw parseError(e); }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
