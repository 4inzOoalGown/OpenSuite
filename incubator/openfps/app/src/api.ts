export type SourceKind = 'presentmon' | 'mangohud' | 'synthetic';
export type Avail<T> = { state: 'available'; value: T } | { state: 'unavailable'; code: string; reason: string };

export interface Stats {
  frames: number; duration_ms: number; avg_fps: number; low1_fps: number; low01_fps: number;
  ft_avg: number; ft_min: number; ft_max: number; ft_p50: number; ft_p90: number; ft_p95: number; ft_p99: number; ft_p999: number; ft_stddev: number;
  stutters: number; stutter_ms: number; stutters_per_min: number; stutter_max_ms: number; stutter_share: number;
}
export interface Stutter { frame: number; t_ms: number; ms: number; median_ms: number }
export interface Bottleneck { verdict: string; reason: string; samples: number; gpu: number | null; core: number | null; steady: number | null }

export interface Sample {
  t_ms: number; cpu: number | null; cores?: number[]; ram_used: number | null; ram_total: number | null;
  gpu_util: number | null; vram_used: number | null; vram_total: number | null; cpu_temp: number | null; gpu_temp: number | null;
}

export interface Provider { provider: string; adapters: Avail<number> }
export interface Reading {
  sample: Sample; unavailable: Record<string, string>; gpu_name: string | null; gpu_source: string | null; cpu_temp_sensor: string | null; providers: Provider[];
}

export interface SystemInfo {
  os: string; kernel: string; cpu: string; cores_logical: number; cores_physical: number | null; ram_total: number | null;
  gpus: string[]; driver: string | null; origin: string; extra?: Record<string, string>;
}

export interface Summary {
  id: number; name: string; app: string; source: string; source_detail: string; started_ms: number; created_ms: number;
  frames: number; duration_ms: number; avg_fps: number; low1_fps: number; low01_fps: number; stutters: number; dropped: number;
  sampled: boolean; synthetic: boolean; notes: string;
}

export interface Session extends Summary {
  stats: Stats; system: SystemInfo | null; unavailable: Record<string, string>; telemetry_source: string; warnings: string[];
  frametimes: number[]; samples: Sample[]; stutters_unavailable: string | null; stutter_list: Stutter[]; bottleneck: Bottleneck;
}

export interface Saved { id: number; name: string; frames: number; reason: string }
export interface RecState { name: string; state: 'waiting' | 'recording' | 'saving'; elapsed_ms: number; frames: number; duration_ms: number | null; delay_left_ms: number | null }
export interface Live {
  status: 'idle' | 'running' | 'error';
  error: { code: string; message: string; params: Record<string, unknown> } | null;
  source: { kind: SourceKind; detail: string; app: string | null; started_ms: number } | null;
  fps: number | null; frametime: number | null; low1: number | null; window_avg: number | null;
  recent: number[]; total_frames: number; telemetry: Reading; recording: RecState | null; last_saved: Saved | null; synthetic_allowed: boolean;
}

export interface Info { version: string; data: string; db: string; os: 'linux' | 'windows' | 'macos'; synthetic: boolean; sessions: number }

export interface OverlayCfg {
  metrics: string[]; corner: string; offset_x: number; offset_y: number; opacity: number; font_size: number; custom_x: number | null; custom_y: number | null;
}
export interface Settings {
  presentmon: { program: string; process: string; extra_args: string };
  mangohud: { folder: string };
  record: { duration_s: number; timed: boolean; delay_s: number };
  overlay: OverlayCfg;
}

export interface Access { applies: boolean; elevated: boolean | null; perf_log_users: boolean | null; ok: boolean | null; note: string | null }
export interface Sources {
  presentmon: { os_supported: boolean; program: string; configured: boolean; exists: boolean; process: string; args: string[]; access: Access };
  mangohud: { os_supported: boolean; folder: string; configured: boolean; exists: boolean; latest: string | null };
  synthetic: { allowed: boolean };
}

export interface PmProcess { key: string; app: string; pid: number; frames: number; dropped: number; stats: Stats }
export type Preview =
  | { format: 'presentmon'; file: string; version: string; column: string; processes: PmProcess[]; bad_rows: number }
  | { format: 'mangohud'; file: string; app: string; frames: number; sampled: boolean; system: SystemInfo | null; unavailable: Record<string, string>; samples: number; warnings: string[]; stats: Stats };

export interface Delta { key: string; a: number; b: number; diff: number; pct: number | null; better: 'a' | 'b' | null }
export interface Agg { key: string; avg: number | null; max: number | null; reason: string | null }
export interface Spread { runs: number; mean: number; sd: number; cv: number | null; diff: number | null; limit: number | null; within: boolean | null }
export interface Spreads { avg_fps: Spread; low1_fps: Spread }
export interface GameRun { id: number; name: string; source: string; started_ms: number; duration_ms: number; avg_fps: number; low1_fps: number; sampled: boolean; synthetic: boolean }
export interface Game {
  key: string; app: string; name: string | null; best_avg: number; latest_avg: number; best_low1: number; latest_low1: number;
  runs: GameRun[]; hints: string[]; spread: Spreads | null;
}
export interface Comparison {
  a: Summary; b: Summary; stats_a: Stats; stats_b: Stats; deltas: Delta[];
  curve_a: [number, number][]; curve_b: [number, number][]; frametimes_a: number[]; frametimes_b: number[];
  telemetry_a: Agg[]; telemetry_b: Agg[]; stutters_unavailable: string | null; bottleneck_a: Bottleneck; bottleneck_b: Bottleneck; hints: string[]; spread: Spreads | null;
}

export interface OverlayState {
  open: boolean; visible?: boolean; always_on_top?: boolean | null; decorated?: boolean | null; click_through?: boolean; move_mode: boolean;
  x?: number | null; y?: number | null; width?: number | null; height?: number | null; scale?: number | null; config: OverlayCfg;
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
  if (!r.ok) throw new ApiError('unreachable', `OpenFPS service not reachable (${r.status})`, { status: r.status });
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

const direct = <T>(cmd: string, args: Record<string, unknown> = {}) => raw<T>(cmd, args).catch((e) => { throw parseError(e); });

export const api = {
  info: () => call<Info>('info'),
  settings: () => call<Settings>('settings'),
  saveSettings: (settings: Partial<{ [K in keyof Settings]: Partial<Settings[K]> }>) => call<Settings>('save_settings', { settings }),
  sources: () => call<Sources>('sources'),
  system: () => call<{ system: SystemInfo; reading: Reading }>('system'),
  live: (recent_ms = 5000) => call<Live>('live', { recent_ms }),
  captureStart: (source: SourceKind) => call<Live>('capture_start', { source }),
  captureStop: () => call<{ saved: Saved | null }>('capture_stop'),
  recordStart: (name: string, duration_s: number | null, delay_s: number | null) => call<Live>('record_start', { name, duration_s, delay_s }),
  recordStop: () => call<{ saved: Saved | null }>('record_stop'),
  recordCancel: () => call<{ cancelled: boolean }>('record_cancel'),
  sessions: () => call<Summary[]>('sessions'),
  session: (id: number) => call<Session>('session', { id }),
  updateSession: (id: number, patch: { name?: string; notes?: string }) => call<Summary>('update_session', { id, ...patch }),
  deleteSession: (id: number) => call<null>('delete_session', { id }),
  games: () => call<Game[]>('games'),
  renameGame: (key: string, name: string) => call<null>('rename_game', { key, name }),
  compare: (a: number, b: number) => call<Comparison>('compare', { a, b }),
  importPreview: (path: string) => call<Preview>('import_preview', { path }),
  importFile: (path: string, process: string | null, name: string) => call<{ id: number; summary: Summary }>('import', { path, process, name }),
  exportTo: (ids: number[], dir: string, formats: string[], lang: string) => call<{ files: string[] }>('export', { ids, dir, formats, lang }),
  pickFile: (kind: 'csv' | 'program') => direct<string | null>('pick_file', { kind }),
  pickFolder: () => direct<string | null>('pick_folder'),
  overlayShow: () => direct<OverlayState>('overlay_show'),
  overlayHide: () => direct<{ open: false }>('overlay_hide'),
  overlayState: () => direct<OverlayState>('overlay_state'),
  overlayMove: (on: boolean) => direct<OverlayState>('overlay_move', { on }),
};
