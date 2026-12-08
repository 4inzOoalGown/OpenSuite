import type { Bitset } from './bytes.ts';
import type { FsType, Hooks, Run } from './types.ts';

export interface Entry {
  name: string;
  dir: string;
  size: number;
  runs: Run[];
  inline?: Uint8Array;
  deleted: boolean;
  ref: string;
  created?: number;
  modified?: number;
  accessed?: number;
  notes: string[];
  guessed?: boolean;
  unrecoverable?: boolean;
}

export interface Volume {
  fs: FsType;
  label: string;
  start: number;
  size: number;
  unit: number;
  unitBase: number;
  notes: string[];
  scan(h: Hooks, emit: (e: Entry) => void): Promise<void>;
  allocation(h?: Hooks): Promise<Bitset | null>;
}

// Anteil der Läufe, die heute belegt sind
export function overlap(v: Volume, map: Bitset | null, runs: Run[]): number {
  if (!map) return 0;
  let all = 0, used = 0;
  for (const [o, l] of runs) {
    if (o < 0) continue;
    const a = Math.floor((o - v.unitBase) / v.unit), b = Math.ceil((o + l - v.unitBase) / v.unit);
    for (let c = a; c < b; c++) { all++; if (map.get(c)) used++; }
  }
  return all ? used / all : 0;
}
