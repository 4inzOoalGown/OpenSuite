import type { ImageHit, Volume } from '../../../electron/recover/image.mjs';

export type ScanMode = 'quick' | 'deep' | 'volumes';
export type ExportMode = 'files' | 'image' | 'report';
export interface Disk { id: string; name: string; size: number; model: string; bus: string }
export interface OpenSource { name: string; size: number; raw: boolean; volumes: Volume[] }
export interface Hit extends ImageHit { id: number; inode?: string; path?: string; modified?: number }
export interface Output { name: string; bytes: number; sha256: string }
export interface Checkpoint { mode: ScanMode; index: number; offset: number }
export interface Status {
  checkpoint?: Checkpoint;
  phase?: ScanMode | ExportMode;
  busy: boolean;
  progress: number;
  complete: boolean;
  error?: string;
  total: number;
  hits: Hit[];
  volumes: Volume[];
  results: Output[];
}
export interface SmartInfo { passed: boolean | null; temperature: number | null; hours: number | null }
export interface RecoverApi {
  smart(): Promise<SmartInfo | null>;
  info(): Promise<{ disks: Disk[]; native: boolean; quick: boolean }>;
  open(disk: string | null): Promise<OpenSource | null>;
  scan(mode: ScanMode, volume: number, resume: boolean): Promise<void>;
  status(cursor: number): Promise<Status>;
  cancel(): Promise<void>;
  preview(id: number): Promise<Uint8Array<ArrayBuffer> | null>;
  export(mode: ExportMode, ids: number[]): Promise<boolean>;
}
export type WorkerRequest = { cancel: true } | { file: File; mode?: ScanMode; scope?: Volume; offset?: number; remaining?: number };
export interface WorkerUpdate {
  offset?: number;
  volumes?: Volume[];
  hits?: ImageHit[];
  progress?: number;
  done?: boolean;
  complete?: boolean;
  error?: string;
}
