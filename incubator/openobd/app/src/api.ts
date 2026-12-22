export type SourceKind = 'simulator' | 'serial' | 'tcp';

export interface Source { kind: SourceKind; target: string; baud: number | null; protocol: number; scenario: string | null; simulated: boolean }
export interface Adapter { id: string; device: string | null; stn: string | null; voltage: number | null; protocol: number; protocol_name: string; auto: boolean; ecus: string[] }
export interface VinInfo {
  vin: string; valid: boolean; problem: string | null; wmi: string | null; region: string | null; small_manufacturer: boolean; manufacturer: string | null;
  north_american: boolean; check_digit: 'valid' | 'invalid' | 'matches' | 'not_used' | 'not_checked'; check_expected: string | null; model_years: number[]; model_year_rule: string;
}
export interface Monitor { key: string; available: boolean; complete: boolean }
export interface Readiness { ecu: string; mil: boolean; dtc_count: number; compression: boolean; monitors: Monitor[] }
export interface EcuInfo { id: string; name: string | null; calibration_ids: string[]; cvns: string[]; pids: number }
export interface Vehicle {
  vin: string | null; vin_info: VinInfo | null; ecus: EcuInfo[]; obd_standard: number | null; obd_standard_name: string | null; fuel_type: number | null; fuel_type_key: string | null;
  fuel_system: string | null; readiness: Readiness[]; mil: boolean; distance_mil_km: number | null; distance_since_clear_km: number | null; warmups_since_clear: number | null;
  time_since_clear_min: number | null; odometer_km: number | null; mode9_supported: number[];
}
export interface Dtc { code: string; kind: 'stored' | 'pending' | 'permanent'; ecu: string; system: string; scope: string; group: string | null; description: string | null; raw: string }
export interface FreezeValue { pid: number; key: string; value: number; unit: string; raw: string }
export interface Freeze { ecu: string; dtc: string; values: FreezeValue[] }
export interface DtcScan { at: number; dtcs: Dtc[]; freeze: Freeze[]; unsupported: string[] }
export interface Settings { allow_clear_dtc: boolean; poll_interval_ms: number; log_interval_ms: number; timeout_ms: number; max_log_rows: number; garage: boolean }
export type Fuel = 'petrol' | 'diesel' | 'other';
export interface Params { fuel: Fuel; displacement_l: number | null; volumetric_efficiency: number }
export interface Profile { vin: string; name: string; notes: string; fuel: Fuel; displacement_l: number | null; volumetric_efficiency: number; created: number; updated: number; last_seen: number | null }
export interface ActiveLog { id: number; name: string; interval_ms: number; rows: number; max_rows: number; truncated: boolean }
export interface LiveState { running: boolean; pids: number[]; interval_ms: number; cycle_ms: number; log: ActiveLog | null; params: Params }
export interface Status {
  connected: boolean; settings: Settings; live: LiveState;
  source?: Source; adapter?: Adapter; supported?: number[]; vehicle?: Vehicle; dtcs?: DtcScan | null; connected_at?: number; requests?: number; timeouts?: number; profile?: Profile | null;
}
export interface PidDef { pid: number; key: string; en: string; de: string; unit: string; formula: string; min: number; max: number; decimals: number; supported: boolean | null }
export interface Latest { value: number; min: number; max: number; ecu: string; raw: string; t: number }
export interface Sample { seq: number; t: number; v: Record<string, number> }
export interface Estimate { available: boolean; method: string | null; l_per_h: number | null; l_per_100km: number | null; air_g_s: number | null; afr: number | null; reason: string | null }
export interface ErrorInfo { code: string; message: string; params: Record<string, unknown> }
export interface LiveRead {
  running: boolean; pids: number[]; interval_ms: number; cycle_ms: number; seq: number; samples: Sample[]; latest: Record<string, Latest>; errors: Record<string, ErrorInfo>;
  fuel: Estimate | null; params: Params; log: ActiveLog | null; stopped: ErrorInfo | null;
}
export interface LogInfo { id: number; vin: string | null; name: string; started: number; ended: number | null; interval_ms: number; channels: string[]; rows: number; source: string; simulated: boolean; truncated: boolean }
export interface ReportInfo { id: number; vin: string | null; created: number; source: string; simulated: boolean; dtcs: number; mil: boolean }
export interface CodingProgress { kind: 'coding' | 'faults' | ''; running: boolean; phase: 'units' | 'values' | 'faults' | ''; done: number; total: number; unit: string | null; units: number; values: number; result: number | null; complete: boolean; error: ErrorInfo | null }
export interface Fault { code: string; status: string; state: 'none' | 'stored' | 'pending' | 'active'; symptom: 'above' | 'below' | 'no_signal' | 'implausible' | null; tested: boolean; lamp: boolean }
export interface FaultUnit { addr: string; name: string | null; result: 'ok' | 'invalid' | 'refused' | 'silent'; detail: string | null; faults: Fault[] }
export interface FaultScan { created: number; vin: string | null; complete: boolean; simulated: boolean; units: FaultUnit[] }
export interface CodingInfo { id: number; vin: string | null; created: number; profile: string; complete: boolean; simulated: boolean; units: number; values: number }
export interface CodingItem { id: string; data: string }
export interface CodingUnit { addr: string; name: string | null; ident: CodingItem[]; coding: CodingItem[]; scanned: string | null; refused: string | null; gaps: number }
export interface CodingBody { id: number; units: CodingUnit[] }
export interface CodingDiff { same: number; same_vin: boolean; rows: { addr: string; id: string; name: string | null; a: string | null; b: string | null }[] }
export interface Trace { t: number; dir: 'tx' | 'rx'; text: string }
export interface Port { name: string; kind: string; detail: string | null }
export interface Info { version: string; data: string; db: string; os: string; protocols: { id: number; name: string }[]; scenarios: string[]; at_commands: string[] }
export interface ClearPrep { token: string; vin: string | null; stored: number; pending: number; engine: 'off' | 'unknown'; consequences: string[]; expires_in_s: number }
export interface ConnectArgs {
  kind: SourceKind; port?: string; baud?: number; address?: string; protocol: number; scenario?: string; engine_running?: boolean; timeout_ms?: number;
}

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
  if (!r.ok) throw new ApiError('unreachable', `OpenOBD service not reachable (${r.status})`, { status: r.status });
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
  status: () => call<Status>('status'),
  ports: () => call<Port[]>('ports'),
  pids: () => call<PidDef[]>('pids'),
  connect: (a: ConnectArgs) => call<Status>('connect', a as unknown as Record<string, unknown>),
  disconnect: () => call<Status>('disconnect'),
  trace: () => call<Trace[]>('trace'),
  vehicle: () => call<Vehicle>('vehicle'),
  dtcs: () => call<DtcScan>('dtcs'),
  clearPrepare: () => call<ClearPrep>('clear_prepare'),
  clearDtcs: (token: string) => call<{ result: { acknowledged_by: string[] }; dtcs: DtcScan }>('clear_dtcs', { token, acknowledged: true }),
  liveStart: (pids: string[], interval_ms: number) => call<LiveRead>('live_start', { pids, interval_ms }),
  liveStop: () => call<LiveRead>('live_stop'),
  liveRead: (since: number) => call<LiveRead>('live_read', { since }),
  logStart: (name: string) => call<ActiveLog>('log_start', { name }),
  logStop: () => call<ActiveLog | null>('log_stop'),
  logs: () => call<LogInfo[]>('logs'),
  logSamples: (id: number, max = 600) => call<{ log: LogInfo; total: number; samples: Sample[] }>('log_samples', { id, max }),
  logExport: (id: number, dir: string) => call<{ path: string; rows: number }>('log_export', { id, dir }),
  logDelete: (id: number) => call<null>('log_delete', { id }),
  profiles: () => call<Profile[]>('profiles'),
  profileSave: (profile: Partial<Profile> & { vin: string }) => call<Profile>('profile_save', { profile }),
  profileDelete: (vin: string) => call<null>('profile_delete', { vin }),
  reports: () => call<ReportInfo[]>('reports'),
  reportCreate: (notes: string) => call<{ id: number }>('report_create', { notes }),
  reportGet: (id: number) => call<Record<string, unknown>>('report_get', { id }),
  reportDelete: (id: number) => call<null>('report_delete', { id }),
  reportExport: (id: number, dir: string, formats: string[], lang: string) => call<{ paths: string[] }>('report_export', { id, dir, formats, lang }),
  garageExport: (id: number, dir: string) => call<{ path: string }>('garage_export', { id, dir }),
  codingStart: (profile: string, deep: boolean) => call<CodingProgress>('coding_start', { profile, deep }),
  faultsStart: () => call<CodingProgress>('faults_start', { profile: 'auto' }),
  faults: () => call<FaultScan | null>('faults'),
  faultsExport: (dir: string) => call<{ path: string }>('faults_export', { dir }),
  codingStop: () => call<CodingProgress>('coding_stop'),
  codingStatus: () => call<CodingProgress>('coding_status'),
  codings: () => call<CodingInfo[]>('codings'),
  codingGet: (id: number) => call<CodingBody>('coding_get', { id }),
  codingDelete: (id: number) => call<null>('coding_delete', { id }),
  codingDiff: (a: number, b: number) => call<CodingDiff>('coding_diff', { a, b }),
  codingExport: (id: number, dir: string) => call<{ path: string }>('coding_export', { id, dir }),
  settings: () => call<Settings>('settings'),
  saveSettings: (settings: Settings) => call<Settings>('save_settings', { settings }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
