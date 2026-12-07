// Welche Formate gelesen werden und wohin sie umgewandelt werden können.
import { isDesktop } from '../../../suite/platform';
import type { Cat } from './types';

/** DWG schreiben geht nur in der Desktop-App (LibreDWG) */
const withDwg = (t: string[]) => (isDesktop ? t.flatMap((x) => (x === 'dxf' ? ['dxf', 'dwg'] : [x])) : t);

export const CAT_NAMES: Record<Cat, string> = {
  bild: 'Bilder', media: 'Audio & Video', dok: 'Dokumente & PDF', daten: 'Daten & Tabellen', cad: 'CAD & Vektor', d3: '3D-Modelle',
};

export const IMG_IN = ['png', 'jpg', 'jpeg', 'jfif', 'webp', 'gif', 'bmp', 'ico', 'avif', 'tif', 'tiff', 'heic', 'heif'];
export const IMG_OUT = ['png', 'jpg', 'webp', 'gif', 'bmp', 'ico', 'tiff', 'pdf', 'svg', 'dxf'];
export const VIDEO_IN = ['mp4', 'mkv', 'webm', 'mov', 'avi', 'flv', 'wmv', 'm4v', 'mpg', 'mpeg', 'ts', 'mts', '3gp', 'ogv'];
export const VIDEO_OUT = ['mp4', 'webm', 'mkv', 'mov', 'avi', 'gif', 'mp3', 'wav', 'ogg', 'flac', 'm4a', 'opus'];
export const AUDIO_IN = ['mp3', 'wav', 'ogg', 'oga', 'flac', 'm4a', 'aac', 'opus', 'wma', 'aiff', 'aif', 'amr'];
export const AUDIO_OUT = ['mp3', 'wav', 'ogg', 'flac', 'm4a', 'opus', 'aac'];
export const DATA_IO = ['json', 'csv', 'tsv', 'xlsx', 'xls', 'ods', 'yaml', 'yml', 'xml', 'toml'];
export const DATA_OUT = ['xlsx', 'csv', 'json', 'ods', 'tsv', 'yaml', 'xml', 'toml', 'html', 'md'];
export const MODEL_IN = ['stl', 'obj', 'ply', 'glb', 'gltf', '3mf'];
export const MODEL_OUT = ['stl', 'obj', 'ply', 'glb'];

const DOC: Record<string, string[]> = {
  pdf: ['png', 'jpg', 'txt', 'dxf', 'svg', 'pdf'],
  docx: ['pdf', 'html', 'md', 'txt'],
  md: ['pdf', 'html', 'txt'], markdown: ['pdf', 'html', 'txt'],
  html: ['pdf', 'md', 'txt'], htm: ['pdf', 'md', 'txt'],
  txt: ['pdf', 'html', 'md'],
};

export function categoryOf(ext: string): Cat | null {
  if (ext === 'svg' || ext === 'dxf' || ext === 'dwg') return 'cad';
  if (IMG_IN.includes(ext)) return 'bild';
  if (VIDEO_IN.includes(ext) || AUDIO_IN.includes(ext)) return 'media';
  if (DOC[ext]) return 'dok';
  if (DATA_IO.includes(ext)) return 'daten';
  if (MODEL_IN.includes(ext)) return 'd3';
  return null;
}

/** Mögliche Zielformate für eine Eingabe-Endung (erstes = Vorschlag) */
export function targetsFor(ext: string): string[] {
  const norm = (e: string) => (e === 'jpeg' || e === 'jfif' ? 'jpg' : e === 'tif' ? 'tiff' : e === 'yml' ? 'yaml' : e === 'htm' ? 'html' : e);
  const me = norm(ext);
  let t: string[] = [];
  if (ext === 'svg') t = ['dxf', 'png', 'jpg', 'webp', 'pdf', 'ico', 'bmp', 'tiff', 'gif'];
  else if (ext === 'dxf') t = ['svg', 'pdf', 'png', 'jpg', ...(isDesktop ? ['dwg'] : [])];
  else if (ext === 'dwg') t = ['pdf', 'dxf', 'svg', 'png', 'jpg'];
  else if (ext === 'gif') t = [...IMG_OUT, 'mp4', 'webm'];
  else if (IMG_IN.includes(ext)) t = IMG_OUT;
  else if (VIDEO_IN.includes(ext)) t = VIDEO_OUT;
  else if (AUDIO_IN.includes(ext)) t = AUDIO_OUT;
  else if (DOC[ext]) t = DOC[ext];
  else if (DATA_IO.includes(ext)) t = DATA_OUT;
  else if (MODEL_IN.includes(ext)) t = MODEL_OUT;
  // pdf → pdf bleibt erlaubt (zusammenfügen), sonst nicht ins gleiche Format
  return withDwg(t).filter((x) => x !== me || (me === 'pdf'));
}

export const LABEL: Record<string, string> = {
  dxf: 'DXF (CAD)', dwg: 'DWG (AutoCAD)', svg: 'SVG (Vektor)', pdf: 'PDF', jpg: 'JPG', png: 'PNG', webp: 'WEBP', gif: 'GIF', bmp: 'BMP', ico: 'ICO (Symbol)',
  tiff: 'TIFF', heic: 'HEIC (iPhone)', mp4: 'MP4 (H.264)', webm: 'WEBM', mkv: 'MKV', mov: 'MOV', avi: 'AVI', mp3: 'MP3', wav: 'WAV', ogg: 'OGG',
  flac: 'FLAC', m4a: 'M4A (AAC)', opus: 'OPUS', aac: 'AAC', txt: 'Text (TXT)', md: 'Markdown', html: 'HTML', json: 'JSON',
  csv: 'CSV', tsv: 'TSV', xlsx: 'Excel (XLSX)', ods: 'Calc (ODS)', yaml: 'YAML', xml: 'XML', toml: 'TOML',
  stl: 'STL', obj: 'OBJ', ply: 'PLY', glb: 'GLB (glTF)',
};
export const label = (e: string) => LABEL[e] || e.toUpperCase();

export const ACCEPT = [...new Set([...IMG_IN, 'svg', 'dxf', 'dwg', ...VIDEO_IN, ...AUDIO_IN, ...Object.keys(DOC), ...DATA_IO, ...MODEL_IN])];
