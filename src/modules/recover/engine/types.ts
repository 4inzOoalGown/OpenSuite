export interface Source {
  size: number;
  read(off: number, len: number): Promise<Uint8Array>;
}

export type Status = 'intact' | 'partial' | 'corrupt' | 'unchecked';
export type Origin = 'ntfs' | 'fat' | 'exfat' | 'ext' | 'carve';
export type FsType = 'ntfs' | 'fat12' | 'fat16' | 'fat32' | 'exfat' | 'ext' | 'bitlocker' | 'luks' | 'refs' | 'apfs' | 'hfs' | 'unknown';

// Lauf: [Offset in der Quelle, Länge]; Offset -1 = Lücke (Nullen)
export type Run = [number, number];

export interface Found {
  id: number;
  name: string;
  dir: string;
  ext: string;
  size: number;
  runs: Run[];
  inline?: number[];
  origin: Origin;
  deleted: boolean;
  part: number;
  ref: string;
  created?: number;
  modified?: number;
  accessed?: number;
  status: Status;
  notes: string[];
  guessed?: boolean;
  overwritten?: number;
  group?: string;
}

export interface Part {
  index: number;
  start: number;
  size: number;
  scheme: 'gpt' | 'mbr' | 'none' | 'lost';
  type: string;
  name: string;
  fs: FsType | null;
  label: string;
  note?: string;
  boot?: number;
}

export interface Progress {
  phase: string;
  done: number;
  total: number;
  found: number;
  errors?: number;
}

export interface Hooks {
  signal?: AbortSignal;
  progress?: (p: Progress) => void;
  found?: (files: Found[]) => void;
}

export class Aborted extends Error {
  constructor() { super('Abgebrochen.'); this.name = 'Aborted'; }
}

export const checkAbort = (s?: AbortSignal) => { if (s?.aborted) throw new Aborted(); };

export interface Check {
  status: Status;
  size: number;
  notes: string[];
  ext?: string;
}
