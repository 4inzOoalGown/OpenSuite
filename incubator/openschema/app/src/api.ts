export type PageType = 'circuit' | 'single_line' | 'distribution' | 'principle' | 'terminal' | 'revisions';
export const PAGE_TYPES: PageType[] = ['circuit', 'single_line', 'distribution', 'principle', 'terminal', 'revisions'];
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
export type Graphic =
  | { t: 'text'; id: string; x: number; y: number; text: string; size: number; rot: number }
  | { t: 'line'; id: string; x: number; y: number; x2: number; y2: number; dashed?: boolean }
  | { t: 'frame'; id: string; x: number; y: number; w: number; h: number; title: string };
export interface Page {
  id: string; number: string; type: PageType; title: string; function: string; location: string; strip: string;
  fields: Record<string, string>; symbols: Sym[]; wires: Wire[]; graphics?: Graphic[];
}
export interface Field { key: string; label: string; value: string }
export interface Numbering { scheme: Scheme; prefix: string; start: number; digits: number; potential_names: boolean }
export interface Revision {
  id: string; index: string; date: string; name: string; note: string; checksum: string; stripped?: boolean; state?: Project | null;
}
export interface Project {
  format: string; version: number; name: string; fields: Field[]; numbering: Numbering;
  devices: Device[]; cables: Cable[]; pages: Page[]; seq: number; revisions?: Revision[];
}
export interface Selection { symbols: string[]; wires: string[]; graphics: string[] }
export interface Block {
  format: string; version: number; id: string; name: string; description: string; example: boolean; w: number; h: number;
  symbols: Sym[]; wires: Wire[]; graphics: Graphic[]; devices: Device[]; cables: Cable[];
}
export interface BlockList { blocks: Block[]; skipped: string[] }
export interface Inserted extends Selection { renamed: { from: string; to: string }[]; potentials: string[] }
export type ChangeKind = 'added' | 'removed' | 'changed';
export interface Mark { page: string; change: ChangeKind; pts: [number, number][] }
export interface Change {
  kind: string; kind_label: string; change: ChangeKind; change_label: string; id: string; label: string; page: string | null; at: string;
  target: 'sym' | 'wire' | 'gfx' | 'page'; x: number; y: number; details: { field: string; label: string; old: string; new: string }[]; marks: Mark[];
}
export interface Comparison { summary: Record<ChangeKind, number>; changes: Change[] }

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

export type Layer = 'frame' | 'title' | 'symbols' | 'wires' | 'text' | 'xref' | 'cables' | 'graphics' | 'mark_added' | 'mark_removed' | 'mark_changed';
export type Item =
  | { t: 'line'; x1: number; y1: number; x2: number; y2: number; layer: Layer; w: number }
  | { t: 'circle'; cx: number; cy: number; r: number; layer: Layer; fill: boolean }
  | { t: 'arc'; cx: number; cy: number; r: number; a0: number; a1: number; layer: Layer }
  | { t: 'text'; x: number; y: number; h: number; s: string; al: 'L' | 'C' | 'R'; layer: Layer; rot?: number };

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

const light = (p: Project): Project => (p.revisions?.length ? { ...p, revisions: p.revisions.map((r) => ({ ...r, state: null, stripped: true })) } : p);
const attach = (p: Project, from: Project): Project => (from.revisions?.length ? { ...p, revisions: from.revisions } : p);
const keep = (from: Project) => <T extends { project: Project }>(r: T): T => ({ ...r, project: attach(r.project, from) });

export const api = {
  info: () => call<Info>('info'),
  library: () => call<Library>('library'),
  newProject: (name: string) => call<Project>('new_project', { name }),
  sample: () => call<Project>('sample'),
  open: (path: string) => call<{ project: Project; path: string; ms: number; backup_exists: boolean; altered_revisions: string[] }>('open', { path }),
  save: (path: string, project: Project) => call<{ path: string; bytes: number; backup: string | null }>('save', { path, project }),
  analyze: (project: Project, page: string | null, lang: Lang) => call<Analysis>('analyze', { project: light(project), page, lang }),
  number: (project: Project, mode: 'all' | 'new', numbering: Numbering) => call<{ project: Project; outcome: Outcome; ms: number }>('number', { project: light(project), mode, numbering }).then(keep(project)),
  clearNumbers: (project: Project) => call<{ project: Project; cleared: number }>('clear_numbers', { project: light(project) }).then(keep(project)),
  report: (project: Project, kind: string, lang: Lang) => call<Table>('report', { project: light(project), kind, lang }),
  exportPdf: (project: Project, path: string, lang: Lang, overwrite: boolean, pages?: string[]) => call<{ path: string; pages: number; bytes: number }>('export_pdf', { project: light(project), path, lang, overwrite, pages }),
  exportDxf: (project: Project, dir: string, lang: Lang, overwrite: boolean, pages?: string[]) => call<{ files: string[]; bytes: number }>('export_dxf', { project: light(project), dir, lang, overwrite, pages }),
  exportCsv: (project: Project, kind: string, path: string, lang: Lang, overwrite: boolean) => call<{ path: string; rows: number }>('export_csv', { project: light(project), kind, path, lang, overwrite }),
  blocks: (lang: Lang) => call<BlockList>('blocks_list', { lang }),
  blockMake: (project: Project, page: string, selection: Selection) => call<Block>('block_make', { project: light(project), page, selection }),
  blockInsert: (project: Project, page: string, block: Block, x: number, y: number) => call<{ project: Project; inserted: Inserted }>('block_insert', { project: light(project), page, block, x, y }).then(keep(project)),
  blockPreview: (project: Project, page: string, block: Block) => call<{ inserted: Inserted }>('block_preview', { project: light(project), page, block }),
  blockSave: (block: Block, overwrite: boolean) => call<{ id: string; name: string }>('block_save', { block, overwrite }),
  blockDelete: (id: string) => call<{ id: string }>('block_delete', { id }),
  blockImport: (path: string, overwrite: boolean) => call<{ id: string; name: string }>('block_import', { path, overwrite }),
  blockExport: (block: Block, path: string, overwrite: boolean) => call<{ path: string }>('block_export', { block, path, overwrite }),
  freeze: (project: Project, r: Pick<Revision, 'index' | 'date' | 'name' | 'note'>) => call<{ revision: Revision }>('freeze', { ...r, project: light(project) }),
  compare: (project: Project, state: Project, lang: Lang) => call<Comparison>('compare', { project: light(project), state: light(state), lang }),
  exportChanges: (project: Project, state: Project, revision: Revision, path: string, lang: Lang, overwrite: boolean, marks: boolean) =>
    call<{ path: string; pages: number; bytes: number }>('export_changes', { project: light(project), state: light(state), revision: { ...revision, state: null, stripped: true }, path, lang, overwrite, marks }),
  pickFile: (kind: string, save: boolean) => raw<string | null>('pick_file', { kind, save }).catch((e) => { throw parseError(e); }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
