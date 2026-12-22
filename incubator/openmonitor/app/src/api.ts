export type Avail<T> = { state: 'available'; value: T } | { state: 'unavailable'; code: string; reason: string };

export interface Temp { label: string; celsius: number }

export interface DiskSample { name: string; mount: string; fs: string; total: number; available: number; read_bps: number; write_bps: number }

export interface NetSample { name: string; rx_bps: number; tx_bps: number; rx_total: number; tx_total: number }

export interface GpuReading {
  id: string;
  name: string;
  vendor: string;
  source: string;
  util: Avail<number>;
  temp_c: Avail<number>;
  vram_used: Avail<number>;
  vram_total: Avail<number>;
  clock_mhz: Avail<number>;
  power_w: Avail<number>;
  fan_pct: Avail<number>;
}

export interface Sample {
  at_ms: number;
  unix_ms: number;
  cpu: number;
  cores: number[];
  core_mhz: number[];
  cpu_mhz: Avail<number>;
  cpu_temp: Avail<Temp>;
  cpu_power_w: Avail<number>;
  mem_used: number;
  mem_total: number;
  mem_available: number;
  swap_used: number;
  swap_total: number;
  disk_read_bps: number;
  disk_write_bps: number;
  net_rx_bps: number;
  net_tx_bps: number;
  disks: DiskSample[];
  nets: NetSample[];
  temps: Avail<Temp[]>;
  gpu: Avail<GpuReading[]>;
  self_cpu: number;
  self_rss: number;
  sample_ms: number;
}

export interface CpuInfo { brand: string; vendor: string; arch: string; physical_cores: number | null; logical_cores: number; os: string; host: string }
export interface ProviderStatus { provider: string; adapters: Avail<number> }
export interface Info { cpu: CpuInfo; gpu_providers: ProviderStatus[]; data_dir: string | null; version: string }

export interface ProcRow { pid: number; name: string; cpu: number; rss: number; read_bps: number; write_bps: number; io: boolean }
export type ProcSort = 'cpu' | 'memory' | 'name' | 'pid' | 'read' | 'write';
export interface ProcSnapshot { enabled: boolean; interval_ms: number; unix_ms: number; refresh_ms: number; count: number; rows: ProcRow[]; unchanged?: boolean }

export interface Reason { code: string; reason: string }
export interface ProcDetails {
  pid: number;
  key: string;
  name: string;
  path: Avail<string>;
  command: Avail<string>;
  parent: Avail<{ pid: number; name: string | null }>;
  start_ms: Avail<number>;
  user: Avail<string>;
  threads: Avail<number>;
  rss: Avail<number>;
  cpu: Avail<number>;
  polite: boolean;
  blocked: Reason | null;
}
export interface EndResult { state: 'ended' | 'running' | 'refused' | 'denied' | 'gone' | 'failed'; reason: Reason | null }

export interface Stat { key: string; label: string; unit: string; min: number; max: number; avg: number; last: number; count: number }

export type Metric = 'cpu' | 'memory' | 'swap' | 'temperature' | 'cpu_temperature' | 'disk_free' | 'gpu_util' | 'gpu_temperature';
export interface Rule { id: number; metric: Metric; threshold: number; seconds: number; enabled: boolean }
export interface AlertEvent { seq: number; unix_ms: number; at_ms: number; rule: number; metric: Metric; subject: string; value: number; threshold: number; seconds: number }

export interface RecordStatus { active: boolean; path: string; file: string; part: number; rows: number; bytes: number; total_bytes: number; max_bytes: number; error: string | null }

export interface ThrottleStatus { background: boolean; hidden: string[]; base_ms: number; sample_ms: number; recording: boolean; processes_enabled: boolean; processes_active: boolean }
export interface HistoryInfo { cap: number; len: number; approx_bytes: number; bytes_per_sample: number }
export interface NotifyStatus { enabled: boolean; lang: string }
export interface TrayState { tray: boolean; close_to_tray: boolean; error: string | null }

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenMonitor service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

let procQueue: Promise<unknown> = Promise.resolve();
const inOrder = <T,>(f: () => Promise<T>): Promise<T> => {
  const p = procQueue.then(f);
  procQueue = p.catch(() => undefined);
  return p;
};

export const api = {
  start: (interval_ms: number, gpu = true) => call<number>('start', { interval_ms, gpu }),
  stop: () => call<void>('stop'),
  samples: (since: number) => call<Sample[]>('samples', { since }),
  info: () => call<Info>('info'),
  processes: (sort: ProcSort, desc: boolean, since?: number) => call<ProcSnapshot>('processes', { sort, desc, since }),
  setProcesses: (enabled: boolean, interval_ms?: number) => inOrder(() => call<ProcSnapshot>('set_processes', { enabled, interval_ms })),
  processDetails: (pid: number, key?: string) => call<ProcDetails | null>('process_details', { pid, key }),
  endProcess: (pid: number, key: string, force: boolean) => call<EndResult>('end_process', { pid, key, force }),
  stats: (window_ms?: number) => call<Stat[]>('stats', { window_ms }),
  setHidden: (hidden: boolean) => call<ThrottleStatus>('set_hidden', { hidden }),
  throttle: () => call<ThrottleStatus>('throttle'),
  setHistory: (samples: number) => call<HistoryInfo>('set_history', { samples }),
  historyInfo: () => call<HistoryInfo>('history_info'),
  setTray: (enabled: boolean, close_to_tray: boolean, labels: { show: string; hide: string; quit: string }) => call<TrayState>('set_tray', { enabled, close_to_tray, labels }),
  alertsGet: () => call<Rule[]>('alerts_get'),
  alertsSet: (rules: Rule[]) => call<Rule[]>('alerts_set', { rules }),
  alertEvents: (since: number) => call<AlertEvent[]>('alert_events', { since }),
  alertsClear: () => call<void>('alerts_clear'),
  setNotify: (enabled: boolean, lang: string) => call<NotifyStatus>('set_notify', { enabled, lang }),
  recordStart: (max_mb: number) => call<RecordStatus>('record_start', { max_mb }),
  recordStop: () => call<RecordStatus>('record_stop'),
  recordStatus: () => call<RecordStatus>('record_status'),
  exportCsv: () => call<string>('export_csv'),
  saveCsv: () => call<string | null>('save_csv'),
};
