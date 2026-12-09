export type Lang = 'en' | 'de';

export interface InputDef {
  key: string;
  sym: string;
  label: string;
  kind: 'number' | 'list' | 'choice';
  dim: string;
  units: string[];
  unit: string;
  default_unit: string;
  rule: 'positive' | 'non_negative' | 'any' | 'cos_phi' | 'temperature';
  modes: string[];
  when: { key: string; values: string[] } | null;
  options: { id: string; label: string }[];
  example: string;
}

export interface CalcDef {
  id: string;
  group: string;
  title: string;
  desc: string;
  modes: { id: string; label: string }[];
  inputs: InputDef[];
  outputs: { key: string; sym: string; label: string; final: boolean }[];
}

export interface Catalog {
  groups: { id: string; label: string; calcs: CalcDef[] }[];
  list: { min: number; max: number };
  not_available: string[];
  not_available_title: string;
  disclaimer: string;
}

export interface Given { key: string; sym: string; label: string; text: string; value: number | null; unit: string; note?: string }
export interface Step { key: string; sym: string; label: string; formula: string; substituted: string; result: string; value: number; unit: string; final: boolean }
export interface ResultValue { key: string; sym: string; label: string; value: number; unit: string; display_value: number; display_unit: string; sign: string; text: string; precision: string }
export interface FieldError { key: string; code: 'required' | 'invalid'; index?: number; message: string }

export interface Outcome {
  ok: boolean;
  calc: string;
  mode: string;
  title: string;
  mode_label: string;
  lang: Lang;
  digits: number;
  given: Given[];
  wanted: Given[];
  conversions: string[];
  steps: Step[];
  results: ResultValue[];
  assumptions: string[];
  errors: FieldError[];
  precision_note: string;
  disclaimer: string;
  labels: Record<string, string>;
}

export interface FieldVal { value: string; unit: string }
export type InputVal = FieldVal | FieldVal[] | string;

export interface Entry {
  id: string;
  name: string;
  calc: string;
  mode: string;
  inputs: Record<string, InputVal>;
  notes: string;
  created: number;
  modified: number;
}

export interface Project {
  format: number;
  id: string;
  name: string;
  notes: string;
  created: number;
  modified: number;
  entries: Entry[];
}

export interface ProjectSummary { id: string; name: string; entries: number; modified: number }
export interface ProjectList { projects: ProjectSummary[]; broken: { file: string; error: string }[] }
export interface ExportResult { path: string; bytes: number; pages: number }

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function invokeDesktop<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(cmd, args);
}

async function bridge<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenCalc service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return isDesktop() ? invokeDesktop<T>('call', { cmd, args }) : bridge<T>(cmd, args);
}

async function local<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return isDesktop() ? invokeDesktop<T>(cmd, args) : bridge<T>(cmd, args);
}

export interface EntryInput { id?: string | null; name: string; calc: string; mode: string; inputs: Record<string, InputVal>; notes: string }

export const api = {
  catalog: (lang: Lang) => call<Catalog>('catalog', { lang }),
  calculate: (calc: string, mode: string, inputs: Record<string, InputVal>, lang: Lang, digits: number) => call<Outcome>('calculate', { calc, mode, inputs, lang, digits }),
  projects: () => call<ProjectList>('projects'),
  createProject: (name: string) => call<Project>('project_create', { name }),
  getProject: (id: string) => call<Project>('project_get', { id }),
  updateProject: (id: string, patch: { name?: string; notes?: string }) => call<Project>('project_update', { id, ...patch }),
  duplicateProject: (id: string, name: string) => call<Project>('project_duplicate', { id, name }),
  deleteProject: (id: string) => call<null>('project_delete', { id }),
  saveEntry: (project: string, entry: EntryInput) => call<{ project: Project; id: string }>('entry_save', { project, entry }),
  duplicateEntry: (project: string, id: string, name: string) => call<{ project: Project; id: string }>('entry_duplicate', { project, id, name }),
  deleteEntry: (project: string, id: string) => call<Project>('entry_delete', { project, id }),
  exportPdf: (args: { project: string; entry?: string | null; path: string; lang: Lang; digits: number; overwrite?: boolean }) => call<ExportResult>('export_pdf', args),
  exportDir: () => local<string | null>('export_dir'),
  pickPdf: (name: string, dir: string | null) => local<string | null>('pick_pdf', { name, dir }),
};
