declare module 'utif' {
  const UTIF: any;
  export default UTIF;
}
declare module 'imagetracerjs' {
  const ImageTracer: { imagedataToSVG(img: ImageData, opts?: Record<string, unknown>): string };
  export default ImageTracer;
}
declare module 'gifenc' {
  export function GIFEncoder(): { writeFrame(index: Uint8Array, w: number, h: number, o?: Record<string, unknown>): void; finish(): void; bytes(): Uint8Array };
  export function quantize(rgba: Uint8ClampedArray | Uint8Array, max: number, o?: Record<string, unknown>): number[][];
  export function applyPalette(rgba: Uint8ClampedArray | Uint8Array, palette: number[][], format?: string): Uint8Array;
}
declare module 'dxf-parser' {
  export default class DxfParser { parseSync(s: string): any }
}
declare module 'occt-import-js' {
  const init: (o?: { locateFile?: () => string }) => Promise<any>;
  export default init;
}
