export interface Source {
  size: number;
  sectorSize?: number;
  read(offset: number, length: number): Promise<Uint8Array>;
}
export interface Volume {
  offset: number;
  size: number;
  type: string;
  filesystem: string;
}
export type Integrity = 'verified' | 'bounded' | 'partial' | 'corrupt' | 'unknown';
export interface ImageHit {
  name: string;
  offset: number;
  size: number;
  extension: string;
  integrity: Integrity;
  dimensions?: [number, number];
}
export const CHUNK: number;
export function partitions(source: Source): Promise<Volume[]>;
export function scan(source: Source, settings: {
  cancelled(): boolean;
  update(event: { hit?: ImageHit; volume?: Volume; offset?: number }): void;
  scope?: Volume;
  start?: number;
  deep?: boolean;
}): Promise<{ offset: number; complete: boolean }>;
