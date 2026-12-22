export type Kind = 'moonraker' | 'octoprint' | 'prusalink';
export const KINDS: Kind[] = ['moonraker', 'octoprint', 'prusalink'];
export type AuthKind = 'none' | 'api_key' | 'digest';
export type PrinterState = 'unknown' | 'offline' | 'idle' | 'printing' | 'paused' | 'finished' | 'cancelled' | 'error' | 'busy';
export type Phase = PrinterState | 'starting';

export interface Heater { id: string; actual: number | null; target: number | null }
export interface Status {
  state: PrinterState; message: string | null; heaters: Heater[]; progress: number | null; file: string | null;
  elapsed_s: number | null; remaining_s: number | null; remaining_estimated: boolean; filament_used_mm: number | null; job_id: string | null;
}
export interface Spool {
  id: number; name: string; material: string; colour: string; vendor: string; diameter: number; density: number;
  total_g: number; remaining_g: number; created: number; notes: string; price: number | null;
}
export interface Problem { code: string; message: string; params: Record<string, unknown> }
export interface Printer {
  id: number; name: string; kind: Kind; url: string; profile_id: number; auth: AuthKind; user: string | null; secret_in: 'keychain' | 'file' | null;
  auto_start: boolean; spool_id: number | null; avg_w: number | null; wear_h: number | null; print_s: number; filament_mm: number; created: number; notes: string;
  host: string; encrypted: boolean; profile_name: string; status: Status | null; phase: Phase; problem: Problem | null; updated: number | null;
  spool: Spool | null; history_id: number | null;
}
export interface Profile {
  id: number; name: string; nozzle_max: number; bed_max: number; chamber_max: number | null; nozzle_confirm: number; bed_confirm: number;
  nozzle_diameter: number; notes: string;
}
export interface Limit { max: number; profile_max: number; firmware_max: number | null; confirm_above: number }
export interface Limits { nozzle: Limit; bed: Limit; chamber_max: number | null; firmware_source: string | null }
export interface Caps { set_temperature: boolean; emergency_stop: boolean; firmware_limits: boolean; camera_stream: boolean; heaters: string[] }
export interface Sample { at: number; heaters: Heater[] }
export interface Task {
  id: number; printer_id: number; name: string; kind: 'nozzle' | 'belts' | 'lubrication' | 'custom'; interval_h: number | null; interval_m: number | null;
  done_print_s: number; done_filament_mm: number; done_at: number; notes: string;
}
export interface TaskView extends Task { printer_name: string; used_h: number; used_m: number; fraction: number; status: 'ok' | 'soon' | 'due' }
export interface Detail { printer: Printer; caps: Caps; limits: Limits; limits_error: Problem | null; temps: Sample[]; tasks: TaskView[] }
export interface Camera { id: string; name: string; stream_url: string | null; snapshot_url: string | null }
export interface Snapshot { camera: Camera; mime: string; bytes: number; at: number; data: string }
export interface RemoteFile { path: string; name: string; size: number | null; modified: number | null; est_time_s: number | null; filament_mm: number | null }
export interface Meta {
  slicer: string | null; filament_mm: number | null; filament_g: number | null; est_time_s: number | null; material: string | null;
  nozzle_diameter: number | null; max_nozzle: number | null; max_bed: number | null; layer_height: number | null;
}
export interface Preview { mime: string; width: number; height: number; data: string }
export interface Cost {
  currency: string; grams: number | null; price_g: number | null; hours: number | null; avg_w: number | null; kwh_price: number | null; wear_h: number | null;
  filament: number | null; energy: number | null; wear: number | null; total: number | null; complete: boolean;
}
export interface Estimate {
  job_id: number | null; printer_id: number; spool_id: number | null; needed_g: number | null; remaining_g: number | null;
  supply: 'ok' | 'tight' | 'short' | null; printing: boolean; cost: Cost;
}
export type Period = '30d' | '1y' | 'all';
export interface Totals {
  prints: number; finished: number; cancelled: number; failed: number; success_rate: number | null; hours: number; grams: number; grams_unknown: number;
  costs: { currency: string; filament: number; energy: number; wear: number; total: number }[]; cost_incomplete: number;
}
export interface Stats {
  period: Period; unit: 'day' | 'month' | 'year'; total: Totals; printers: (Totals & { key: string; name: string })[]; buckets: (Totals & { date: string })[];
  materials: { material: string | null; grams: number; prints: number }[]; reasons: { reason: string | null; prints: number }[];
}
export interface Finding { line: number; code: string; rule: string; text: string; value: number | null; limit: number | null }
export interface Check { lines: number; bytes: number; sha256: string; findings: Finding[]; more_findings: number; meta: Meta; limits: { nozzle_max: number | null; bed_max: number | null; chamber_max: number | null } }
export interface FileCheck { name: string; path: string; blocked: boolean; check: Check; preview: Preview | null }
export interface Job {
  id: number; path: string; name: string; sha256: string; bytes: number; printer_id: number | null; state: 'queued' | 'uploading' | 'printing' | 'done' | 'failed' | 'cancelled';
  position: number; override_sha: string | null; override_findings: number; meta: Meta; created: number; started: number | null; history_id: number | null; error: string | null;
}
export interface History {
  id: number; printer_id: number; printer_name: string; file: string; job_id: number | null; source: 'app' | 'observed'; started: number; ended: number | null;
  state: 'printing' | 'finished' | 'cancelled' | 'error'; duration_s: number | null; filament_g: number | null; filament_source: 'reported' | 'estimated' | null;
  spool_id: number | null; overridden: boolean; message: string | null;
  sha256: string | null; meta: Meta | null; material: string | null; cost: Cost | null;
}
export interface Event { id: number; at: number; printer_id: number; printer_name: string; kind: 'started' | 'finished' | 'cancelled' | 'failed' | 'paused' | 'error'; file: string | null; history_id: number | null; read: boolean }
export interface Prompt { printer_id: number; printer_name: string; job_id: number; job_name: string }
export interface Poll { printers: Printer[]; events: Event[]; prompts: Prompt[]; at: number }
export interface Settings { poll_s: number; notify_finished: boolean; notify_failed: boolean; notify_paused: boolean; discovery: boolean; temp_minutes: number; currency: string; kwh_price: number | null }
export interface Info {
  version: string; data: string; db: string; plaintext_credentials: boolean; plaintext_path: string; settings: Settings; printers: number;
  unsupported: { kind: string; reason: string }[];
}
export interface Found { kind: Kind; name: string; url: string; host: string; added: boolean }
export interface PrinterInput { id?: number; name: string; kind: Kind; url: string; profile_id: number; auth: AuthKind; user: string | null; auto_start: boolean; notes: string; avg_w: number | null; wear_h: number | null }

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
  } catch { return new ApiError('other', text); }
  return new ApiError('other', text);
}

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function raw<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new ApiError('unreachable_service', `OpenPrint service not reachable (${r.status})`, { status: r.status });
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
  settings: () => call<Settings>('settings'),
  saveSettings: (settings: Settings) => call<Settings>('save_settings', { settings }),
  profiles: () => call<Profile[]>('profiles'),
  saveProfile: (profile: Profile) => call<Profile>('save_profile', { profile }),
  deleteProfile: (id: number) => call<null>('delete_profile', { id }),
  printers: () => call<Printer[]>('printers'),
  savePrinter: (printer: PrinterInput, secret: string | null, allow_plaintext: boolean) => call<Printer>('save_printer', { printer, secret, allow_plaintext }),
  deletePrinter: (id: number) => call<null>('delete_printer', { id }),
  testPrinter: (printer: PrinterInput, secret: string | null) => call<{ version: Record<string, unknown>; state: PrinterState; encrypted: boolean }>('test_printer', { printer, secret }),
  poll: () => call<Poll>('poll'),
  detail: (id: number) => call<Detail>('printer_detail', { id }),
  cameras: (id: number) => call<Camera[]>('cameras', { id }),
  snapshot: (id: number, camera?: string) => call<Snapshot>('snapshot', { id, camera }),
  files: (id: number) => call<RemoteFile[]>('files', { id }),
  setTemperature: (id: number, heater: string, target: number, confirm: boolean) => call<{ heater: string; target: number; limit: number }>('set_temperature', { id, heater, target, confirm }),
  pause: (id: number) => call<unknown>('pause', { id }),
  resume: (id: number) => call<unknown>('resume', { id }),
  cancel: (id: number) => call<unknown>('cancel', { id, confirm: true }),
  emergencyStop: (id: number) => call<unknown>('emergency_stop', { id, confirm: true }),
  setAutoStart: (id: number, auto_start: boolean) => call<Printer>('set_auto_start', { id, auto_start }),
  checkFile: (path: string, printer_id: number | null) => call<FileCheck>('check_file', { path, printer_id }),
  queue: () => call<Job[]>('queue'),
  queueAdd: (path: string, printer_id: number | null, override: boolean) => call<Job>('queue_add', { path, printer_id, override }),
  queueMove: (id: number, dir: number) => call<Job[]>('queue_move', { id, dir }),
  queueAssign: (id: number, printer_id: number | null) => call<Job>('queue_assign', { id, printer_id }),
  queueRemove: (id: number) => call<null>('queue_remove', { id }),
  queueStart: (id: number, printer_id: number) => call<Job>('queue_start', { id, printer_id, bed_clear: true }),
  startRemote: (id: number, path: string) => call<unknown>('start_remote', { id, path, bed_clear: true }),
  dismissPrompt: (printer_id: number, job_id: number) => call<null>('dismiss_prompt', { printer_id, job_id }),
  spools: () => call<Spool[]>('spools'),
  saveSpool: (spool: Partial<Spool>) => call<Spool>('save_spool', { spool }),
  deleteSpool: (id: number) => call<null>('delete_spool', { id }),
  loadSpool: (printer_id: number, spool_id: number | null) => call<Printer>('load_spool', { printer_id, spool_id }),
  history: () => call<History[]>('history', { limit: 1000 }),
  preview: (sha256: string) => call<Preview | null>('preview', { sha256 }),
  estimate: (a: { printer_id: number; job_id?: number; filament_mm?: number | null; est_time_s?: number | null }) => call<Estimate>('estimate', a),
  queueEstimates: () => call<Estimate[]>('queue_estimates'),
  stats: (period: Period, printer: string | null) => call<Stats>('stats', { period, printer }),
  statsExport: (period: Period, printer: string | null, folder: string, lang: string) => call<{ path: string; rows: number }>('stats_export', { period, printer, folder, lang }),
  maintenance: () => call<TaskView[]>('maintenance'),
  saveTask: (task: Partial<Task>) => call<Task>('save_task', { task }),
  deleteTask: (id: number) => call<null>('delete_task', { id }),
  taskDone: (id: number, note: string) => call<Task>('task_done', { id, note }),
  events: () => call<Event[]>('events', { limit: 300 }),
  markEventsRead: () => call<null>('mark_events_read'),
  discover: () => call<Found[]>('discover', { timeout_ms: 3000 }),
  notify: (title: string, body: string) => raw<boolean>('notify', { title, body }).catch(() => false),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
  pickFile: () => raw<string | null>('pick_file', {}).catch((e) => { throw parseError(e); }),
};
