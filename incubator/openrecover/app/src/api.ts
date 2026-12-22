export type Kind = 'jpeg' | 'png' | 'gif' | 'pdf' | 'zip' | 'bmp' | 'wav' | 'mp4' | 'heic' | 'docx' | 'xlsx' | 'pptx' | 'odt' | 'epub' | 'mp3';
export const KINDS: Kind[] = ['jpeg', 'png', 'gif', 'pdf', 'zip', 'bmp', 'wav', 'mp4', 'heic', 'docx', 'xlsx', 'pptx', 'odt', 'epub', 'mp3'];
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
  integrity?: Integrity | null;
  error?: string;
}

export interface Item { offset: number; length: number; type: Kind }
export interface Selection { by_type: boolean; files: number; bytes: number; items?: Item[]; ids?: number[] }

export type Integrity = 'verified' | 'structure_valid' | 'unverified' | 'partial' | 'fragmented_unknown';
export const INTEGRITY: Integrity[] = ['verified', 'structure_valid', 'unverified', 'partial', 'fragmented_unknown'];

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
  selection?: Selection;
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
  fresh?: Recovered[];
}

export type FsType = 'fat12' | 'fat16' | 'fat32' | 'ntfs' | 'exfat' | 'ext' | 'bitlocker' | 'luks' | 'apfs' | 'hfs' | 'empty' | 'unknown';
export type Scheme = 'mbr' | 'gpt' | 'none';
export type Layout = 'runs' | 'resident' | 'contiguous_assumed' | 'empty' | 'unreadable' | 'chain_lost';
export type Overwrite = 'none' | 'partial' | 'full';
export type Confidence = 'high' | 'medium' | 'low';
export type Note = 'contiguity_assumed' | 'first_char_unknown' | 'short_name_only' | 'in_deleted_folder' | 'path_unknown' | 'compressed' | 'encrypted' | 'sparse'
  | 'outside_volume' | 'record_damaged' | 'runs_incomplete' | 'named_streams' | 'folder_overwritten' | 'chain_lost' | 'chain_from_freed_fat'
  | 'checksum_mismatch' | 'beyond_valid_length' | 'extents_cleared' | 'inode_reused' | 'uninitialized' | 'inline_data' | 'attribute_list' | 'attribute_list_unreadable';

export interface Partition {
  index: number; scheme: Scheme; start: number; length: number; type_id: string; type_name: string; name: string | null;
  fs: FsType; label: string | null; cluster_size: number | null; supported: boolean; note: string | null; deleted: number | null;
  declared_length?: number; found_by?: 'table' | 'signature';
}
export interface PartitionTable { scheme: Scheme; sector_size: number; disk_id: string | null; partitions: Partition[]; warnings: string[] }
export interface FsRun { vcn: number; lcn: number | null; clusters: number }
export interface FsEntry {
  id: number; partition: number; name: string; path: string | null; dir: boolean; size: number;
  created: number | null; modified: number | null; accessed: number | null; local_time: boolean;
  layout: Layout; runs: FsRun[]; run_offset: number; cluster_size: number; clusters: number; allocated: number;
  overwritten: Overwrite; confidence: Confidence; recoverable: boolean; notes: Note[]; live?: boolean; inode?: number | null;
  integrity?: Integrity | null;
}
export interface Volume {
  partition: number; fs: FsType; label: string | null; cluster_size: number; total_clusters: number; free_clusters: number | null;
  scanned_records: number; entries: FsEntry[]; truncated: boolean; error: string | null; warnings?: string[];
}
export interface Analysis { source: string; source_size: number; table: PartitionTable; volumes: Volume[]; duration_ms: number }
export interface FsRecovered {
  id: number; name: string; path: string | null; size: number; method: string; layout: Layout; confidence: Confidence; overwritten: Overwrite;
  clusters: number; allocated: number; notes: Note[]; runs: FsRun[]; sha256: string | null; file: string | null; error: string | null;
  live?: boolean; integrity?: Integrity | null; format?: { kind: Kind; complete: boolean; length: number } | null;
}
export interface FsReport {
  id: string; mode: 'filesystem'; source: string; source_size: number; output: string; partition: number; fs: FsType;
  started: number; finished: number; duration_ms: number; outcome: Outcome; error: string | null; selection?: Selection; files: FsRecovered[]; history_error?: string;
}
export interface FsProgress { stage: string; partition: number; done: number; total: number; found: number }

export interface Identity { path: string; size: number; device: number | null; inode: number | null; modified: number | null }
export interface BadRange { offset: number; length: number; error: string }
export interface ImagingReport {
  mode: 'imaging'; source: Identity; destination: string; size: number; copied: number; sha256: string | null; verified: boolean | null;
  source_unchanged: boolean | null; bad: BadRange[]; bad_bytes: number; resumed_from: number | null; outcome: Outcome; error: string | null;
  started: number; finished: number; duration_ms: number; part: string | null; log: string | null; report: string | null;
}
export interface ImagingStatus { source: Identity; destination: string; chunk: number; copied: number; bad: BadRange[]; started: number; updated: number }
export interface ImagingProgress { copied: number; total: number; bad: number; elapsed_ms: number; done: boolean }

export interface Defaults {
  kinds: { id: Kind; cap: number }[];
  margin: number;
}

export interface SourceInfo { path: string; size: number }
export interface OutputInfo { path: string; free: number }
export type Hint = 'empty' | 'zeros' | 'no_data' | 'too_many_pixels' | 'not_shown';
export const HINTS: Hint[] = ['empty', 'zeros', 'no_data', 'too_many_pixels', 'not_shown'];
export interface PreviewFacts {
  pixels?: [number, number]; version?: string; brand?: string; duration_ms?: number; recorded?: number; sample_rate?: number; channels?: number;
  entries?: number; names?: string[]; encoding?: string;
}
export interface FilePreview {
  length: number; hex: string; kind: Kind | null; image: string | null; text: string | null; cut: boolean; hint: Hint | null; facts: PreviewFacts; integrity: Integrity | null;
}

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
  scan: (source: string, kinds: Kind[], caps: Partial<Record<Kind, number>>) => call<Report>('scan', { source, kinds, caps }),
  recoverSelected: (source: string, output: string, kinds: Kind[], caps: Partial<Record<Kind, number>>, items: Item[], by_type: boolean) =>
    call<Report>('recover_selected', { source, output, kinds, caps, items, by_type }),
  previewFound: (source: string, offset: number, length: number) => call<FilePreview>('preview_file', { source, offset, length }),
  previewEntry: (source: string, partition: number, id: number) => call<FilePreview>('preview_file', { source, partition, id }),
  cancel: () => call<void>('cancel'),
  history: () => call<HistoryEntry[]>('history'),
  loadRun: (id: string) => call<Report>('load_run', { id }),
  thumbnail: (id: string, offset: number) => call<string | null>('thumbnail', { id, offset }),
  fsAnalyze: (source: string) => call<Analysis>('fs_analyze', { source }),
  fsRecover: (source: string, output: string, partition: number, ids: number[], by_type: boolean) => call<FsReport>('fs_recover', { source, output, partition, ids, by_type }),
  loadFsRun: (id: string) => call<FsReport>('load_run', { id }),
  imageSource: (source: string) => call<Identity>('image_source', { source }),
  imageStatus: (destination: string) => call<ImagingStatus | null>('image_status', { destination }),
  imageCreate: (source: string, destination: string, resume: boolean) => call<ImagingReport>('image_create', { source, destination, resume }),
  pickImage: () => call<string | null>('pick_image'),
  pickSave: () => call<string | null>('pick_save'),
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

export const watchImageProgress = (fn: (p: ImagingProgress) => void) => watchProgress(fn as unknown as (p: Progress) => void, 'image_progress');
export const watchFsProgress = (fn: (p: FsProgress) => void) => watchProgress(fn as unknown as (p: Progress) => void, 'fs_progress');
