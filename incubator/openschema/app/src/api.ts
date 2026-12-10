export type PageType = 'circuit' | 'single_line' | 'distribution' | 'principle' | 'terminal';
export const PAGE_TYPES: PageType[] = ['circuit', 'single_line', 'distribution', 'principle', 'terminal'];
export type Role = 'main' | 'secondary' | 'terminal' | 'junction' | 'link' | 'potential' | 'overview';
export type Scheme = 'potential' | 'page_column' | 'wire';

export interface Tag { function: string; location: string; product: string }
export interface Device { id: string; tag: Tag; component: string; description: string }
export interface Cable { id: string; tag: Tag; component: string; cores: string[]; length_m: number | null }
export type End = { sym: string; pin: string } | { x: number; y: number };
export interface CoreRef { cable: string; core: string }
export interface Wire {
  id: string; a: End; b: End; number?: string; locked?: boolean; core?: CoreRef;
  cross_section?: string; colour?: string; bend_h?: boolean;
}
export interface Sym { id: string; symbol: string; x: number; y: number; rot: number; device?: string; name?: string; pin_labels?: string[] }
export interface Page {
  id: string; number: string; type: PageType; title: string; function: string; location: string; strip: string;
  fields: Record<string, string>; symbols: Sym[]; wires: Wire[];
}
export interface Field { key: string; label: string; value: string }
export interface Numbering { scheme: Scheme; prefix: string; start: number; digits: number; potential_names: boolean }
export interface Project {
  format: string; version: number; name: string; fields: Field[]; numbering: Numbering;
  devices: Device[]; cables: Cable[]; pages: Page[]; seq: number;
}

export interface Prim { t: string; p: number[]; s?: string; h?: number; al?: string; d?: boolean; f?: boolean; w?: number }
export interface Pin { n: string; x: number; y: number }
export interface SymbolDef {
  id: string; cat: string; role: Role; name: Record<string, string>; pins: Pin[]; bridges: string[][];
  contacts: Record<string, number>; g: Prim[]; label: [number, number] | null; default_name: string | null;
}
export interface Component {
  id: string; kind: string; part: string; contacts: Record<string, number>; cores: string[];
  description: Record<string, string>; attrs: Record<string, string>;
}
export interface Library { symbols: SymbolDef[]; components: Component[]; symbol_note: string; component_note: string }

export type Layer = 'frame' | 'title' | 'symbols' | 'wires' | 'text' | 'xref' | 'cables';
export type Item =
  | { t: 'line'; x1: number; y1: number; x2: number; y2: number; layer: Layer; w: number }
  | { t: 'circle'; cx: number; cy: number; r: number; layer: Layer; fill: boolean }
  | { t: 'arc'; cx: number; cy: number; r: number; a0: number; a1: number; layer: Layer }
  | { t: 'text'; x: number; y: number; h: number; s: string; al: 'L' | 'C' | 'R'; layer: Layer };

export interface Issue {
  code: string; severity: 'error' | 'warning' | 'info'; page: string | null; target: 'sym' | 'wire' | 'device' | 'cable';
  id: string; x: number; y: number; params: Record<string, unknown>;
}
export interface Ref { page: string; sym: string; text: string }
export interface SymInfo { tag: string; full: string; refs: Ref[]; mirror: (Ref & { kind: string; pins: string })[] }
export interface Stats {
  pages: number; symbols: number; wires: number; devices: number; cables: number; nets: number;
  errors: number; warnings: number; infos: number; numbered: number; electrical_wires: number;
}
export interface Analysis {
  stats: Stats; symbols: Record<string, SymInfo>; wire_net: Record<string, number>;
  net_meta: [string, string, boolean][]; checks: Issue[]; ms: number; items?: Item[]; page?: string;
}
export interface Table { kind: string; columns: string[]; rows: string[][]; targets?: ([string, string] | null)[] }
export interface Outcome { numbered: number; changed: number; locked: number; kept: number; skipped_overview: number }
export interface Info { version: string; format: string; format_version: number; extension: string; symbols: number; components: number }

export class ApiError extends Error {
  code: string;
  params: Record<string, unknown>;
  constructor(code: string, message: string, params: Record<string, unknown> = {}) {
    super(message);
    this.code = code;
    this.params = params;
  }
}

export function parseError(raw: unknown): ApiError {
  if (raw instanceof ApiError) return raw;
  const text = String((raw as Error)?.message ?? raw);
  try {
    const j = JSON.parse(text);
    if (j && typeof j.code === 'string') return new ApiError(j.code, String(j.message ?? ''), j.params ?? {});
  } catch { /* plain text */ }
  return new ApiError('other', text);
}

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function raw<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new ApiError('unreachable', `OpenSchema service not reachable (${r.status})`, { status: r.status });
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  try {
    return await raw<T>('call', { cmd, args });
  } catch (e) {
    throw parseError(e);
  }
}

export type Lang = 'en' | 'de';

export const api = {
  info: () => call<Info>('info'),
  library: () => call<Library>('library'),
  newProject: (name: string) => call<Project>('new_project', { name }),
  sample: () => call<Project>('sample'),
  open: (path: string) => call<{ project: Project; path: string; ms: number; backup_exists: boolean }>('open', { path }),
  save: (path: string, project: Project) => call<{ path: string; bytes: number; backup: string | null }>('save', { path, project }),
  analyze: (project: Project, page: string | null, lang: Lang) => call<Analysis>('analyze', { project, page, lang }),
  number: (project: Project, mode: 'all' | 'new', numbering: Numbering) => call<{ project: Project; outcome: Outcome; ms: number }>('number', { project, mode, numbering }),
  clearNumbers: (project: Project) => call<{ project: Project; cleared: number }>('clear_numbers', { project }),
  report: (project: Project, kind: string, lang: Lang) => call<Table>('report', { project, kind, lang }),
  exportPdf: (project: Project, path: string, lang: Lang, overwrite: boolean, pages?: string[]) => call<{ path: string; pages: number; bytes: number }>('export_pdf', { project, path, lang, overwrite, pages }),
  exportDxf: (project: Project, dir: string, lang: Lang, overwrite: boolean, pages?: string[]) => call<{ files: string[]; bytes: number }>('export_dxf', { project, dir, lang, overwrite, pages }),
  exportCsv: (project: Project, kind: string, path: string, lang: Lang, overwrite: boolean) => call<{ path: string; rows: number }>('export_csv', { project, kind, path, lang, overwrite }),
  pickFile: (kind: string, save: boolean) => raw<string | null>('pick_file', { kind, save }).catch((e) => { throw parseError(e); }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
