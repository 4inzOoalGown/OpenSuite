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
  mode?: 'carve' | 'filesystem';
  partition?: number;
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

export type FsType = 'fat12' | 'fat16' | 'fat32' | 'ntfs' | 'exfat' | 'ext' | 'bitlocker' | 'luks' | 'apfs' | 'hfs' | 'empty' | 'unknown';
export type Scheme = 'mbr' | 'gpt' | 'none';
export type Layout = 'runs' | 'resident' | 'contiguous_assumed' | 'empty' | 'unreadable';
export type Overwrite = 'none' | 'partial' | 'full';
export type Confidence = 'high' | 'medium' | 'low';
export type Note = 'contiguity_assumed' | 'first_char_unknown' | 'short_name_only' | 'in_deleted_folder' | 'path_unknown' | 'compressed' | 'encrypted' | 'sparse'
  | 'outside_volume' | 'record_damaged' | 'runs_incomplete' | 'named_streams' | 'folder_overwritten';

export interface Partition {
  index: number; scheme: Scheme; start: number; length: number; type_id: string; type_name: string; name: string | null;
  fs: FsType; label: string | null; cluster_size: number | null; supported: boolean; note: string | null; deleted: number | null;
}
export interface PartitionTable { scheme: Scheme; sector_size: number; disk_id: string | null; partitions: Partition[]; warnings: string[] }
export interface FsRun { vcn: number; lcn: number | null; clusters: number }
export interface FsEntry {
  id: number; partition: number; name: string; path: string | null; dir: boolean; size: number;
  created: number | null; modified: number | null; accessed: number | null; local_time: boolean;
  layout: Layout; runs: FsRun[]; run_offset: number; cluster_size: number; clusters: number; allocated: number;
  overwritten: Overwrite; confidence: Confidence; recoverable: boolean; notes: Note[];
}
export interface Volume {
  partition: number; fs: FsType; label: string | null; cluster_size: number; total_clusters: number; free_clusters: number | null;
  scanned_records: number; entries: FsEntry[]; truncated: boolean; error: string | null;
}
export interface Analysis { source: string; source_size: number; table: PartitionTable; volumes: Volume[]; duration_ms: number }
export interface FsRecovered {
  id: number; name: string; path: string | null; size: number; method: string; layout: Layout; confidence: Confidence; overwritten: Overwrite;
  clusters: number; allocated: number; notes: Note[]; runs: FsRun[]; sha256: string | null; file: string | null; error: string | null;
}
export interface FsReport {
  id: string; mode: 'filesystem'; source: string; source_size: number; output: string; partition: number; fs: FsType;
  started: number; finished: number; duration_ms: number; outcome: Outcome; error: string | null; files: FsRecovered[]; history_error?: string;
}
export interface FsProgress { stage: string; partition: number; done: number; total: number; found: number }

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
  fsAnalyze: (source: string) => call<Analysis>('fs_analyze', { source }),
  fsPreview: (source: string, partition: number, id: number) => call<{ hex: string; length: number }>('fs_preview', { source, partition, id }),
  fsRecover: (source: string, output: string, partition: number, ids: number[]) => call<FsReport>('fs_recover', { source, output, partition, ids }),
  loadFsRun: (id: string) => call<FsReport>('load_run', { id }),
  pickImage: () => call<string | null>('pick_image'),
  pickFolder: () => call<string | null>('pick_folder'),
};

export async function watchProgress(fn: (p: Progress) => void, event = 'progress'): Promise<() => void> {
  if (isDesktop()) {
    const { listen } = await import('@tauri-apps/api/event');
    return listen<Progress>(event, (e) => fn(e.payload));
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

export const watchFsProgress = (fn: (p: FsProgress) => void) => watchProgress(fn as unknown as (p: Progress) => void, 'fs_progress');
