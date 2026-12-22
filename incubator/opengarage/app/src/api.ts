export type Currency = 'CHF' | 'EUR';
export type RecordKind = 'odometer' | 'fuel' | 'service' | 'cost' | 'part' | 'item' | 'document';

export interface Vehicle {
  id?: number;
  kind: 'car' | 'motorcycle';
  name: string;
  make: string;
  model: string;
  year: number | null;
  id_kind: 'vin' | 'frame';
  vin: string | null;
  plate: string;
  fuel: string;
  currency: Currency;
  purchase_date: string | null;
  purchase_price: number | null;
  purchase_km: number | null;
  notes: string;
  archived: boolean;
}

export interface Rate { km_per_day: number; from: string; to: string; km: number; days: number }
export interface Postponed { event_id: number; date: string; until_date: string | null; until_km: number | null; reason: string; original_due_date: string | null; original_due_km: number | null }

export interface Reminder {
  source: 'item' | 'document';
  document_id: number | null;
  category: string | null;
  vehicle_id: number;
  vehicle: string;
  item_id: number;
  item: string;
  interval_km: number | null;
  interval_months: number | null;
  last_date: string | null;
  last_km: number | null;
  last_from: 'service' | 'base' | 'purchase' | null;
  last_service_id: number | null;
  due_date: string | null;
  due_km: number | null;
  current_km: number | null;
  current_date: string | null;
  km_per_day: number | null;
  projected_date: string | null;
  km_left: number | null;
  days_left: number | null;
  next_date: string | null;
  due_by: 'date' | 'km' | null;
  status: 'overdue' | 'due' | 'soon' | 'ok' | 'unknown';
  estimated: boolean;
  reasons: string[];
  lead_days: number;
  lead_km: number | null;
  rate: Rate | null;
  postponed: Postponed | null;
}

export interface VehicleSummary {
  vehicle: Vehicle;
  current_km: number | null;
  current_date: string | null;
  overdue: number;
  due: number;
  soon: number;
  next: Reminder | null;
}

export interface Odometer { id: number; vehicle_id: number; date: string; km: number; replaced: boolean; old_final_km: number | null; note: string }
export interface Fuel { id: number; vehicle_id: number; date: string; km: number; quantity: number; unit: 'l' | 'kwh'; amount: number | null; currency: Currency; full: boolean; missed: boolean; station: string; note: string }
export interface Service { id: number; vehicle_id: number; kind: 'service' | 'repair' | 'inspection'; date: string; km: number | null; title: string; workshop: string; amount: number | null; currency: Currency; items: number[]; note: string }
export interface Cost { id: number; vehicle_id: number; date: string; category: string; amount: number; currency: Currency; period_from: string | null; period_to: string | null; note: string }
export interface Part { id: number; vehicle_id: number; date: string; name: string; part_number: string; brand: string; quantity: number; amount: number | null; currency: Currency; km: number | null; service_id: number | null; warranty_until: string | null; note: string }
export interface Item { id: number; vehicle_id: number; name: string; interval_km: number | null; interval_months: number | null; base_date: string | null; base_km: number | null; lead_days: number | null; lead_km: number | null; template: string | null; note: string }
export interface Doc { id: number; vehicle_id: number; name: string; original_name: string; stored: string; size: number; sha256: string; added: string; category: string; service_id: number | null; cost_id: number | null; part_id: number | null; expires: string | null; note: string }
export type AnyRecord = Odometer | Fuel | Service | Cost | Part | Item | Doc;

export interface Reading { date: string; km: number; src: 'purchase' | 'odometer' | 'fuel' | 'service' | 'part'; id: number; replaced: boolean; old_final: number | null; segment: number; effective: number }
export interface Readings { readings: Reading[]; rate: { km_per_day: number; from: string; to: string } | null }

export interface Fill {
  id: number; date: string; km: number; effective_km: number; unit: 'l' | 'kwh'; quantity: number; amount: number | null; currency: Currency | null;
  full: boolean; missed: boolean; price_per_unit: number | null; distance: number | null; segment_quantity: number | null; consumption: number | null; reason: string | null;
}
export interface UnitSummary { unit: 'l' | 'kwh'; fills: number; quantity: number; segments: number; distance: number; segment_quantity: number; average: number | null; min: number | null; max: number | null; last: number | null }
export interface Consumption { fills: Fill[]; units: UnitSummary[]; mixed: boolean }

export type Totals = Partial<Record<Currency, number>>;
export interface Period { key: string; from: string | null; to: string | null; totals: Totals; by_category: Record<string, Totals>; distance: number | null; distance_complete: boolean; per_km: Partial<Record<Currency, number>> }
export interface CostEntry { date: string; category: string; amount: number; currency: Currency; source: 'fuel' | 'service' | 'cost' | 'part'; id: number; label: string }
export interface TrendPoint { month: string; currency: Currency; from: string; to: string; cost: number; distance: number | null; per_km: number | null; complete: boolean }
export interface CostData { report: { currencies: Currency[]; years: Period[]; months: Period[]; all: Period; trend_months: number; trend: TrendPoint[] }; entries: CostEntry[]; purchase: { amount: number | null; currency: Currency } }

export interface TimelineRow { when: string; km: number | null; type: string; title: string; detail: string | null; items: string[]; amount: number | null; currency: Currency | null; id: number; future: boolean; count?: number; status?: Reminder['status']; estimated?: boolean }
export interface Diagnostic {
  id: number; vehicle_id: number | null; kind: 'obd' | 'bmw' | 'coding'; date: string; read_at: string; vin: string | null; name: string | null;
  km: number | null; km_state: 'none' | 'added' | 'known' | 'refused'; body: DiagBody;
}
export interface DiagBody {
  dtcs?: { code: string; kind: string; ecu: string }[];
  units?: number | { addr: string; name: string | null; result: string; faults: { code: string; state: string }[] }[];
  complete?: boolean; reading?: number; values?: number;
}
export interface ObdSync { added: number; claimed: number; failed: number; open: Diagnostic[] }
export interface DocCheck { id: number; ok: boolean; problem: 'missing' | 'changed' | null }
export interface VinCheck { normalized: string; id_kind: string; region: string | null; check_digit: 'valid' | 'invalid' | 'not_applicable'; check_required: boolean; warning: string | null }
export interface Options { fuels: string[]; cost_categories: string[]; service_kinds: string[]; doc_categories: string[]; exports: string[]; trend_months: number; soon_days: number; soon_km: number }
export interface Info { data: string; database: string; schema_version: number; version: string; today: string; counts: Record<string, number> }
export interface ExportResult { path: string; bytes: number; sha256: string; kind: string }
export interface Manifest { format: string; version: number; created: number; app_version: string; schema_version: number; files: { path: string; size: number; sha256: string }[]; counts: Record<string, number> }
export interface Step { key: 'archive' | 'manifest' | 'entries' | 'files' | 'database' | 'counts' | 'documents'; status: 'ok' | 'failed' | 'skipped'; detail: string }
export interface Inspection {
  path: string; ok: boolean; manifest: Manifest | null; problems: string[]; attachments: number; bytes: number;
  archive_size: number; archive_sha256: string; db_counts: Record<string, number> | null; documents_checked: number; checks: Step[];
}
export interface BackupResult { path: string; size: number; manifest: Manifest; warnings: string[]; verification?: Inspection }
export interface Lead { days: number; km: number }
export interface VerifiedBackup { path: string; sha256: string; size: number; verified_at: number; created: number | null }
export interface Settings { lead: Lead; last_verified_backup: VerifiedBackup | null }
export interface Template { key: string; name: string; interval_km: number | null; interval_months: number | null; exists: boolean }
export interface NewItem { template: string | null; name: string; interval_km: number | null; interval_months: number | null; base_date?: string | null; base_km?: number | null }
export interface ItemEvent { id: number; item_id: number; kind: 'done' | 'postponed'; date: string; until_date: string | null; until_km: number | null; reason: string; service_id: number | null; ended: string | null }
export type HistoryEntry =
  | { type: 'done'; date: string; km: number | null; service_id: number; kind: Service['kind']; title: string; workshop: string; amount: number | null; currency: Currency; days_since: number | null; km_since: number | null; from_reminder: boolean }
  | { type: 'postponed'; date: string; event_id: number; until_date: string | null; until_km: number | null; reason: string; ended: string | null }
  | { type: 'base'; date: string | null; km: number | null };
export interface ItemHistory { item: Item; reminder: Reminder; entries: HistoryEntry[] }
export interface Verified { id: number; vehicle_id: number; name: string; stored: string; expected_sha256: string; actual_sha256: string | null; expected_size: number; actual_size: number | null; ok: boolean; problem: 'missing' | 'changed' | null }
export interface VerifyReport { checked: number; ok: number; missing: number; changed: number; files: number; bytes: number; documents: Verified[] }
export interface DocUpdate { id: number; name: string; category: string; note: string; expires: string | null; service_id: number | null; cost_id: number | null; part_id: number | null }
export interface DocLinks { service_id?: number | null; cost_id?: number | null; part_id?: number | null; expires?: string | null }
export interface Restored { data: string; kept: string | null; counts: Record<string, number> }

export interface AppError { code: string; msg: string; params: Record<string, unknown> }

export function parseError(e: unknown): AppError {
  const raw = typeof e === 'string' ? e : String((e as Error)?.message ?? e);
  try {
    const j = JSON.parse(raw);
    if (j && typeof j.code === 'string') return { code: j.code, msg: String(j.msg ?? ''), params: j.params ?? {} };
  } catch {}
  return { code: 'other', msg: raw, params: {} };
}

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function desktop<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(cmd, args);
}

async function bridge<T>(cmd: string, args: unknown): Promise<T> {
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args ?? {}) });
  if (!r.ok) throw new Error(JSON.stringify({ code: 'unreachable', msg: `OpenGarage service not reachable (${r.status})`, params: {} }));
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

export function garage<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return isDesktop() ? desktop<T>('garage', { cmd, args }) : bridge<T>(cmd, args);
}

function desktopOnly<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (!isDesktop()) return Promise.reject(new Error(JSON.stringify({ code: 'desktop_only', msg: 'Only available in the desktop app', params: {} })));
  return desktop<T>(cmd, args);
}

export const api = {
  info: () => garage<Info>('info'),
  options: () => garage<Options>('options'),
  vehicles: (today: string) => garage<VehicleSummary[]>('vehicles', { today }),
  saveVehicle: (vehicle: Vehicle) => garage<{ vehicle: Vehicle; vin: VinCheck | null }>('save_vehicle', { vehicle }),
  deleteVehicle: (id: number) => garage<{ removed_files: number }>('delete_vehicle', { id }),
  checkVin: (vin: string, id_kind: string) => garage<VinCheck>('check_vin', { vin, id_kind }),
  list: <T>(kind: RecordKind, vehicle_id: number) => garage<T[]>('list', { kind, vehicle_id }),
  save: <T>(kind: RecordKind, record: Record<string, unknown>) => garage<T>('save', { kind, record }),
  remove: (kind: RecordKind, id: number) => garage<null>('delete', { kind, id }),
  readings: (vehicle_id: number) => garage<Readings>('readings', { vehicle_id }),
  consumption: (vehicle_id: number) => garage<Consumption>('consumption', { vehicle_id }),
  reminders: (today: string, vehicle_id?: number) => garage<Reminder[]>('reminders', { today, vehicle_id: vehicle_id ?? null }),
  costs: (vehicle_id: number) => garage<CostData>('costs', { vehicle_id }),
  timeline: (vehicle_id: number, today: string) => garage<TimelineRow[]>('timeline', { vehicle_id, today }),
  addDocument: (args: { vehicle_id: number; path: string; name?: string; category?: string; note?: string; today: string } & DocLinks) => garage<Doc>('add_document', { ...args }),
  updateDocument: (u: DocUpdate) => garage<Doc>('update_document', { ...u }),
  verifyDocuments: (vehicle_id: number | null) => garage<VerifyReport>('verify_documents', { vehicle_id }),
  diagnostics: (vehicle_id: number | null) => garage<Diagnostic[]>('diagnostics', { vehicle_id }),
  obdSync: () => garage<ObdSync>('obd_sync', { offset_min: -new Date().getTimezoneOffset() }),
  obdImport: (path: string) => garage<{ added: boolean; diagnostic: Diagnostic }>('obd_import', { path, offset_min: -new Date().getTimezoneOffset() }),
  assignDiagnostic: (id: number, vehicle_id: number) => garage<Diagnostic>('assign_diagnostic', { id, vehicle_id }),
  deleteDiagnostic: (id: number) => garage<null>('delete_diagnostic', { id }),
  settings: () => garage<Settings>('settings'),
  setLead: (lead: Lead) => garage<Lead>('set_lead', { lead }),
  templates: (vehicle_id: number, lang: string) => garage<Template[]>('templates', { vehicle_id, lang }),
  applyTemplates: (vehicle_id: number, items: NewItem[]) => garage<{ created: number[]; skipped: string[] }>('apply_templates', { vehicle_id, items }),
  completeItem: (args: { item_id: number; date: string; km: number | null; title?: string; workshop?: string; amount?: number | null; currency?: Currency; note?: string }) => garage<{ service: Service; event_id: number }>('complete_item', args),
  postponeItem: (args: { item_id: number; date: string; until_date: string | null; until_km: number | null; reason: string }) => garage<ItemEvent>('postpone_item', args),
  cancelPostponement: (id: number, today: string) => garage<null>('cancel_postponement', { id, today }),
  itemHistory: (item_id: number, today: string) => garage<ItemHistory>('item_history', { item_id, today }),
  deleteDocument: (id: number) => garage<null>('delete_document', { id }),
  checkDocuments: (vehicle_id: number) => garage<DocCheck[]>('check_documents', { vehicle_id }),
  exportData: (vehicle_id: number, kind: string, lang: string, today: string, path?: string | null, period?: { from: string | null; to: string | null }) =>
    garage<ExportResult>('export', { vehicle_id, kind, lang, today, path: path ?? null, from: period?.from ?? null, to: period?.to ?? null }),
  backup: (path: string, verify = false) => garage<BackupResult>('backup', { path, verify }),
  verifyBackup: (path: string) => garage<Inspection>('verify_backup', { path }),
  inspectBackup: (path: string) => garage<Inspection>('inspect_backup', { path }),
  restore: (path: string, mode: 'new' | 'replace', target: string | null, confirm: boolean) => garage<Restored>('restore', { path, mode, target, confirm }),
  openDocument: (id: number) => desktopOnly<string>('open_document', { id }),
  openExport: (path: string) => desktopOnly<string>('open_export', { path }),
  dataFolder: () => (isDesktop() ? desktop<string>('data_folder', {}) : garage<Info>('info').then((i) => i.data)),
  pickFile: () => desktopOnly<string | null>('pick_file'),
  pickBackup: () => desktopOnly<string | null>('pick_backup'),
  pickFolder: () => desktopOnly<string | null>('pick_folder'),
  pickSave: (name: string, ext: string) => desktopOnly<string | null>('pick_save', { name, ext }),
};
