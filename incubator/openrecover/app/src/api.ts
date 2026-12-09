export type Kind = 'jpeg' | 'png' | 'gif' | 'pdf' | 'zip' | 'bmp' | 'wav';
export const KINDS: Kind[] = ['jpeg', 'png', 'gif', 'pdf', 'zip', 'bmp', 'wav'];
export type Status = 'complete' | 'truncated';
export type End = 'footer' | 'length_field' | 'max_size' | 'end_of_image' | 'invalid_data' | 'next_header';
export type Outcome = 'completed' | 'cancelled' | 'no_space' | 'failed';

export interface Recovered {
  offset: number;
  length: number;
  type: Kind;
  ext: string;
  status: Status;
  end: End;
  sha256: string;
  file: string;
}

export interface Report {
  id: string;
  source: string;
  source_size: number;
  output: string;
  started: number;
  finished: number;
  duration_ms: number;
  scanned: number;
  outcome: Outcome;
  error: string | null;
  kinds: Kind[];
  caps: Partial<Record<Kind, number>>;
  files: Recovered[];
  history_error?: string;
}

export interface HistoryEntry {
  id: string;
  at: number;
  source: string;
  source_size: number;
  output: string;
  scanned: number;
  found: number;
  complete: number;
  truncated: number;
  outcome: Outcome;
  error: string | null;
  duration_ms: number;
}

export interface Progress {
  scanned: number;
  total: number;
  found: number;
  written: number;
  elapsed_ms: number;
  copying: number | null;
  done: boolean;
}

export interface Defaults {
  kinds: { id: Kind; cap: number }[];
  margin: number;
}

export interface SourceInfo { path: string; size: number }
export interface OutputInfo { path: string; free: number }
export interface Preview { offset: number; hex: string }

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenRecover service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

export const api = {
  defaults: () => call<Defaults>('defaults'),
  checkSource: (path: string) => call<SourceInfo>('check_source', { path }),
  checkOutput: (path: string, source?: string) => call<OutputInfo>('check_output', { path, source: source || null }),
  recover: (source: string, output: string, kinds: Kind[], caps: Partial<Record<Kind, number>>) => call<Report>('recover', { source, output, kinds, caps }),
  cancel: () => call<void>('cancel'),
  history: () => call<HistoryEntry[]>('history'),
  loadRun: (id: string) => call<Report>('load_run', { id }),
  preview: (id: string, offset: number) => call<Preview>('preview', { id, offset }),
  thumbnail: (id: string, offset: number) => call<string | null>('thumbnail', { id, offset }),
  pickImage: () => call<string | null>('pick_image'),
  pickFolder: () => call<string | null>('pick_folder'),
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
      await new Promise((r) => setTimeout(r, 120));
    }
  };
  void tick();
  return () => { live = false; };
}
