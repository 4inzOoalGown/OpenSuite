export type TestId =
  | 'cpu.integer.single' | 'cpu.integer.multi' | 'cpu.float.single' | 'cpu.float.multi'
  | 'cpu.compress.single' | 'cpu.compress.multi' | 'cpu.decompress.single' | 'cpu.decompress.multi'
  | 'cpu.sha256.single' | 'cpu.sha256.multi' | 'cpu.blake3.single' | 'cpu.blake3.multi'
  | 'memory.read' | 'memory.write' | 'memory.copy' | 'memory.latency'
  | 'storage.seq_write' | 'storage.seq_read' | 'storage.rand_read' | 'storage.rand_write'
  | 'memory.read_mt' | 'memory.write_mt' | 'memory.copy_mt' | 'storage.rand_read_mt' | 'storage.rand_write_mt';
export type Category = 'cpu' | 'memory' | 'storage';
export type ProfileName = 'quick' | 'standard' | 'custom';
export type Outcome = 'completed' | 'cancelled' | 'thermal_stop' | 'failed';
export type TestStatus = 'completed' | 'cancelled' | 'stopped' | 'failed' | 'not_run';
export type Phase = 'prepare' | 'warmup' | 'measure' | 'cleanup' | 'done';
export type Verdict = 'better' | 'worse' | 'noise' | 'insufficient' | 'missing';
export type Basis = 'runs' | 'repetitions';

export interface Stats { n: number; mean: number; min: number; max: number; median: number; stdev: number; cv_percent: number }
export interface Bucket { le_us: number; count: number }
export interface Latency { count: number; mean_us: number; min_us: number; max_us: number; p50_us: number; p95_us: number; p99_us: number; histogram: Bucket[] }
export interface IoInfo { mode: 'direct' | 'cached'; method: string; note: string | null }
export interface Sample { value: number; seconds: number; mb_s?: number }
export type Spec = Record<string, number>;

export interface StorageConfig { folder: string; file_mib: number; random_seconds: number; direct: boolean }
export interface Config {
  profile: ProfileName;
  tests: TestId[];
  repetitions: number;
  warmup: boolean;
  threads: number;
  memory_mib: number;
  storage: StorageConfig | null;
  temp_limit_c: number;
  work_divisor?: number;
}

export interface TestResult {
  id: TestId;
  category: Category;
  unit: string;
  higher_is_better: boolean;
  threads: number;
  work: string;
  spec: Spec;
  status: TestStatus;
  error: string | null;
  warmup: boolean;
  samples: Sample[];
  stats: Stats | null;
  io: IoInfo | null;
  latency: Latency | null;
  checksum: string | null;
  duration_ms: number;
}

export interface StorageInfo {
  folder: string; mount_point: string | null; device: string | null; file_system: string | null;
  kind: string; total: number | null; available: number | null; removable: boolean | null;
}

export interface Inventory {
  cpu_model: string; cpu_vendor: string; physical_cores: number | null; logical_threads: number; cpu_mhz: number | null;
  ram_total: number; ram_available: number; os_name: string; os_version: string; kernel: string; arch: string;
  virtualized: boolean | null; cpu_temp_c: number | null; cpu_temp_sensor: string | null; cpu_temp_note: string | null;
  storage: StorageInfo | null;
}

export interface Thermal {
  available: boolean; note: string | null; sensor: string | null; limit_c: number;
  start_c: number | null; max_c: number | null; end_c: number | null; tripped: boolean; samples: [number, number][];
}

export interface StorageRun {
  folder: string; file: string; file_mib: number; random_seconds: number; io: IoInfo | null;
  removed: boolean; remove_error: string | null; target: StorageInfo | null;
}

export interface Facts { power_source: 'mains' | 'battery' | null; power_plan: string | null; cpu_load_percent: number | null }

export interface RunResult {
  id: string; label: string | null; started: number; finished: number; duration_ms: number; outcome: Outcome; error: string | null;
  methodology_version: string; app_version: string; build: string; target: string;
  system: Inventory; config: Config; threads: number; tests: TestResult[]; thermal: Thermal; storage: StorageRun | null;
  facts?: Facts;
  history_error?: string;
}

export interface Summary {
  id: string; label: string | null; started: number; duration_ms: number; profile: ProfileName; outcome: Outcome;
  cpu_model: string; threads: number; tests: number; repetitions: number; methodology_version: string; app_version: string; build: string; reference: boolean;
}

export interface Finished { id: TestId; status: TestStatus; mean: number | null; cv_percent: number | null }
export interface Progress {
  run: string; test: TestId | null; index: number; count: number; rep: number; reps: number; phase: Phase;
  fraction: number; elapsed_ms: number; temp_c: number | null; finished: Finished[]; done: boolean;
}

export interface CompareRow {
  id: TestId; unit: string; higher_is_better: boolean; basis: Basis | null; base_runs: number; other_runs: number;
  base: Stats | null; other: Stats | null; base_iqr: [number, number] | null; other_iqr: [number, number] | null;
  delta_percent: number | null; ci_percent: [number, number] | null; verdict: Verdict;
}
export interface Warning { code: string; base: string; other: string }
export interface Rule { version: number; min_samples: number; min_effect_percent: number; confidence_percent: number }
export interface Comparison { base: string[]; other: string[]; rule: Rule; rows: CompareRow[]; warnings: Warning[] }

export type NowStatus = 'no_reference' | 'is_reference' | 'older' | 'not_completed' | 'not_comparable' | 'compared';
export type Change = 'same' | 'faster' | 'slower' | 'partly_faster' | 'partly_slower' | 'mixed' | 'insufficient' | 'missing' | 'not_comparable';
export interface Area { category: Category | null; change: Change; tests: number; faster: number; slower: number; insufficient: number; blocked: Warning[] }
export interface Fact { code: string; state: 'differs' | 'alike' | 'not_recorded'; reference: number | string | null; run: number | string | null }
export interface TrendPoint { run: string; started: number; label: string | null; app_version: string; n: number; mean: number; min: number; max: number }
export interface Trend { id: TestId; unit: string; higher_is_better: boolean; points: TrendPoint[] }
export interface ThenNow {
  run: Summary; reference: Summary | null; status: NowStatus; blocked: Warning[]; overall: Area | null; areas: Area[];
  comparison: Comparison | null; facts: Fact[]; trend: Trend[]; trend_runs: number; trend_skipped: number;
}

export interface TestInfo { id: TestId; category: Category; unit: string; higher_is_better: boolean; multi: boolean; threads: number | null; in_quick: boolean; spec: Spec }
export interface Defaults {
  profiles: { quick: Config; standard: Config };
  storage: { quick: { file_mib: number; random_seconds: number }; standard: { file_mib: number; random_seconds: number } };
  tests: TestInfo[];
  limits: { repetitions: number; file_mib: [number, number]; random_seconds: [number, number]; memory_mib: [number, number]; temp_limit_c: [number, number] };
  methodology_version: string; app_version: string; build: string; direct_method: string; logical_threads: number;
}
export interface FolderInfo { path: string; free: number; info: StorageInfo; io: IoInfo }
export interface Exported { filename: string; content: string; path: string | null }

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenBench service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

export const api = {
  defaults: () => call<Defaults>('defaults'),
  methodology: () => call<string>('methodology'),
  systemInfo: (folder?: string) => call<Inventory>('system_info', { folder: folder || null }),
  checkFolder: (path: string, direct: boolean) => call<FolderInfo>('check_folder', { path, direct }),
  run: (config: Config, label?: string) => call<RunResult>('run', { config, label: label || null }),
  cancel: () => call<void>('cancel'),
  history: () => call<Summary[]>('history'),
  loadRun: (id: string) => call<RunResult>('load_run', { id }),
  deleteRun: (id: string) => call<null>('delete_run', { id }),
  setLabel: (id: string, label: string) => call<RunResult>('set_label', { id, label: label || null }),
  compare: (base: string[], other: string[]) => call<Comparison>('compare', { base, other }),
  thenNow: (id?: string) => call<ThenNow | null>('then_now', { id: id ?? null }),
  setReference: (id: string, on: boolean) => call<null>('set_reference', { id, on }),
  exportRuns: (ids: string[], format: 'json' | 'csv', path?: string) => call<Exported>('export', { ids, format, path: path ?? null }),
  pickFolder: () => call<string | null>('pick_folder'),
  pickSave: (name: string, format: string) => call<string | null>('pick_save', { name, format }),
};

export async function watchProgress(fn: (p: Progress) => void): Promise<() => void> {
  if (isDesktop()) {
    const { listen } = await import('@tauri-apps/api/event');
    return listen<Progress>('progress', (e) => fn(e.payload));
  }
  let live = true;
  const tick = async () => {
    while (live) {
      const p = await call<Progress | null>('progress').catch(() => null);
      if (live && p) fn(p);
      await new Promise((r) => setTimeout(r, 150));
    }
  };
  void tick();
  return () => { live = false; };
}
