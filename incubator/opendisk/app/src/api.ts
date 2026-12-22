export type Avail<T> = { state: 'available'; value: T } | { state: 'unavailable'; reason: string; code?: string };

export interface Volume {
  mount: string;
  name: string;
  file_system: string;
  total: number;
  available: number;
  used: number;
  kind: string;
  removable: boolean;
  read_only: boolean;
}

export interface Partition {
  name: string;
  number: Avail<number>;
  start: number;
  size: number;
  type_id: Avail<string>;
  kind: Avail<string>;
  label: Avail<string>;
  file_system: Avail<string>;
  mount: Avail<string>;
  used: Avail<number>;
  free: Avail<number>;
}

export interface SmartAttribute {
  id: number;
  name: string;
  flags: number;
  prefailure: boolean;
  current: number;
  worst: number;
  threshold: Avail<number>;
  raw: number;
}

export interface NvmeHealth {
  critical_warning: Avail<number>;
  warning_temp_minutes: Avail<number>;
  critical_temp_minutes: Avail<number>;
  available_spare: Avail<number>;
  available_spare_threshold: Avail<number>;
  percentage_used: Avail<number>;
  media_errors: Avail<number>;
  data_read_bytes: Avail<number>;
  data_written_bytes: Avail<number>;
  unsafe_shutdowns: Avail<number>;
  error_log_entries: Avail<number>;
}

export interface TempSensor {
  label: string;
  current_c: number;
  origin: string;
  location: string;
}

export interface ReportedStatus {
  status: string;
  detail?: string;
  origin: string;
}

export interface ErrorCounters {
  read_total: Avail<number>;
  read_corrected: Avail<number>;
  read_uncorrected: Avail<number>;
  write_total: Avail<number>;
  write_corrected: Avail<number>;
  write_uncorrected: Avail<number>;
  logged_errors: Avail<number>;
  kernel_io_errors: Avail<number>;
}

export interface SourceRead {
  id: string;
  location: string;
  result: Avail<string>;
}

export interface Health {
  temperature_c: Avail<number>;
  warning_temperature_c: Avail<number>;
  critical_temperature_c: Avail<number>;
  max_temperature_c: Avail<number>;
  sensors: TempSensor[];
  power_on_hours: Avail<number>;
  power_cycles: Avail<number>;
  wear_percent: Avail<number>;
  reported_status: Avail<ReportedStatus>;
  errors: ErrorCounters;
  nvme: NvmeHealth;
  smart: Avail<SmartAttribute[]>;
  origins: Record<string, string>;
}

export interface Device {
  name: string;
  size: number;
  model: Avail<string>;
  vendor: Avail<string>;
  serial: Avail<string>;
  firmware: Avail<string>;
  transport: Avail<string>;
  rotational: Avail<boolean>;
  removable: boolean;
  read_only: boolean;
  sector_size: Avail<number>;
  partition_style: Avail<string>;
  partitions: Partition[];
  mounts: string[];
  state: Avail<string>;
  health: Health;
  sources: SourceRead[];
  assessment?: Assessment;
}

export type Level = 'good' | 'watch' | 'act' | 'not_assessable';
export type Action = 'replace' | 'cool' | 'observe' | 'keep_backup';

export interface Finding {
  rule: string;
  level: Level;
  value: number | null;
  limit: number | null;
  from: number | null;
  since: number | null;
  trend: 'rising' | 'steady' | 'no_history' | null;
  attribute: { id: number; name: string } | null;
  text: string;
}

export interface Unread {
  subject: string;
  needed: boolean;
  code: string;
  reason: string;
}

export interface Assessment {
  level: Level;
  findings: Finding[];
  actions: Action[];
  unread: Unread[];
}

export interface Inventory {
  collected: number;
  platform: string;
  source: string;
  fixture: boolean;
  volumes: Volume[];
  devices: Avail<Device[]>;
  history_error?: string;
  history_skipped?: number;
  history_truncated?: boolean;
}

export interface DeviceSnapshot {
  key: string;
  name: string;
  temperature_c: number | null;
  power_on_hours: number | null;
  power_cycles: number | null;
  percentage_used: number | null;
  available_spare: number | null;
  media_errors: number | null;
  data_written_bytes: number | null;
  data_read_bytes: number | null;
  reallocated_sectors?: number | null;
  pending_sectors?: number | null;
  offline_uncorrectable?: number | null;
  uncorrected_errors?: number | null;
}

export interface Snapshot {
  at: number;
  source: string;
  devices: DeviceSnapshot[];
}

export type ReportFormat = 'json' | 'csv' | 'text' | 'html';

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenDisk service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

export const api = {
  inventory: () => call<Inventory>('get_inventory'),
  history: (source: string) => call<Snapshot[]>('history', { source }),
  exportReport: (format: ReportFormat) => call<string | null>('export_report', { format }),
  report: (format: ReportFormat) => call<string>('report', { format }),
};
