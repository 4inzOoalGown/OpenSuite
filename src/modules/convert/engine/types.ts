export type Cat = 'bild' | 'media' | 'dok' | 'daten' | 'cad' | 'd3';

export interface Opts {
  /** Bilder: Qualität 0.1–1 (JPG/WEBP) */
  quality: number;
  /** Bilder/Video: grösste Breite bzw. Höhe in Pixel, 0 = unverändert */
  maxW: number;
  maxH: number;
  /** Video: Qualitätsstufe */
  videoQ: 'hoch' | 'mittel' | 'klein';
  /** Audio: Bitrate kbit/s */
  audioKbps: number;
  /** GIF aus Video: Bilder pro Sekunde */
  gifFps: number;
  /** PDF → Bild: Auflösung dpi */
  pdfDpi: number;
  /** CAD: Massstab 1:x (Zeichnungseinheit mm × x) */
  cadScale: number;
  /** CAD: Text übernehmen */
  cadText: boolean;
  /** CAD: Flächen (Füllungen) übernehmen */
  cadFills: boolean;
  /** Bild nachzeichnen: Linien (Mittellinie, für Pläne/Skizzen) oder Umrisse (Logos, Flächen) */
  traceMode: 'linien' | 'umriss';
  /** Umriss-Nachzeichnen: Anzahl Farben (2 = schwarz/weiss) */
  traceColors: number;
  /** CSV: Trennzeichen */
  csvSep: ';' | ',' | '\t';
  /** mehrere PDFs/Bilder → eine PDF */
  merge: boolean;
}

export const DEFAULT_OPTS: Opts = {
  quality: 0.9, maxW: 0, maxH: 0, videoQ: 'mittel', audioKbps: 192, gifFps: 12, pdfDpi: 150,
  cadScale: 1, cadText: true, cadFills: false, traceMode: 'linien', traceColors: 2, csvSep: ';', merge: false,
};

export interface Ctx {
  progress(p: number): void;
  signal: AbortSignal;
  jobId: string;
}

export interface Out { name: string; blob: Blob }

export class UserError extends Error {}

export const base = (name: string) => name.replace(/\.[^.]+$/, '');
export const extOf = (name: string) => (name.match(/\.([^.]+)$/)?.[1] || '').toLowerCase();
export const bytes = async (f: Blob) => new Uint8Array(await f.arrayBuffer());
export const blob = (data: BlobPart | Uint8Array, type = 'application/octet-stream') => new Blob([data as BlobPart], { type });
