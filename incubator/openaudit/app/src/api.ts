export type Os = 'linux' | 'windows' | 'macos';
export type Status = 'fail' | 'pass' | 'info' | 'unknown' | 'needs_admin' | 'not_applicable';
export type Severity = 'critical' | 'high' | 'medium' | 'low' | 'info';
export type Exposure = 'network' | 'local' | 'physical';
export type Band = 'urgent' | 'high' | 'medium' | 'low' | 'none';
export type Category = 'system' | 'updates' | 'firewall' | 'malware' | 'encryption' | 'accounts' | 'policy' | 'remote' | 'permissions' | 'kernel' | 'boot' | 'software' | 'dependencies';
export const CATEGORIES: Category[] = ['system', 'updates', 'firewall', 'malware', 'encryption', 'accounts', 'policy', 'remote', 'permissions', 'kernel', 'boot', 'software', 'dependencies'];
export const STATUSES: Status[] = ['fail', 'needs_admin', 'unknown', 'info', 'pass', 'not_applicable'];
export const SEVERITIES: Severity[] = ['critical', 'high', 'medium', 'low', 'info'];
export const EXPOSURES: Exposure[] = ['network', 'local', 'physical'];
export const OPS = ['eq', 'ne', 'in', 'not_in', 'gte', 'lte', 'range', 'subset_of', 'empty', 'max_count', 'max_age_days', 'mode_max', 'info'] as const;
export type Op = (typeof OPS)[number];

export interface Text { en: string; de?: string | null }
export interface Risk { score: number; weight: number; factor: number; basis: string; detail?: string | null; band: Band }
export interface Remediation { text: Text; command?: string | null; path?: string | null; risk: Text }
export interface Finding {
  rule: string; check: string; status: Status; severity: Severity; exposure: Exposure; category: Category; title: Text; op: Op;
  expected: unknown; value: unknown; raw: string; source: string; reason?: string | null; reason_code?: string | null; note?: string | null;
  unexpected: string[]; risk?: Risk | null; rationale: Text; remediation: Remediation; references: string[];
}
export interface Summary {
  score: number | null; coverage: number | null; fail: number; pass: number; info: number; unknown: number; needs_admin: number; not_applicable: number;
  fail_by_severity: Partial<Record<Severity, number>>; by_band: Partial<Record<Band, number>>;
}
export interface HostInfo { name: string; os: Os; os_name: string; admin: boolean | null; fixture?: string | null }
export interface BaselineRef { id: string; name: string; rules: number }
export interface Software { name: string; version: string; publisher: string; arch: string; source: string }
export interface Observation { id: string; state: string; value: unknown; raw: string; source: string; reason?: string | null; reason_code?: string | null; note?: string | null }
export interface DepFinding {
  advisory: string; advisory_file: string; aliases: string[]; ecosystem: string; package: string; version: string; fixed: string[]; lockfile: string; project: string;
  severity: Severity; severity_source: string; score?: number | null; vector?: string | null; summary: string; url?: string | null; risk: Risk; advisory_severity?: string | null; informational?: string | null;
}
export interface LockScan { path: string; kind: string; packages: number; error?: string | null; skipped?: string[] }
export interface ProjectScan { path: string; lockfiles: LockScan[]; unsupported: string[]; error?: string | null; truncated: boolean }
export interface DbInfo { advisories: number; by_ecosystem: Record<string, number>; imported_at: number; source: string }
export interface DepReport { db: DbInfo | null; projects: ProjectScan[]; packages: number; findings: DepFinding[]; undetermined: string[]; ms: number }
export interface Timing { group: string; ms: number }
export interface Run {
  format: string; id: string; started: number; finished: number; evaluated_at: number; duration_ms: number; tool_version: string;
  host: HostInfo; baseline: BaselineRef; summary: Summary; findings: Finding[]; observations: Observation[]; software: Software[]; dependencies: DepReport; timings: Timing[];
}
export interface RunMeta { id: string; started: number; duration_ms: number; host: HostInfo; baseline: BaselineRef; summary: Summary; software: number; dependency_findings: number }
export interface Change { key: string; kind: 'new' | 'fixed' | 'changed' | 'added' | 'removed'; severity: Severity; title: Text; before?: string | null; after?: string | null; before_value?: unknown; after_value?: unknown }
export interface Comparison {
  a: string; b: string; a_started: number; b_started: number; score_a: number | null; score_b: number | null; baseline_differs: boolean; host_differs: boolean;
  counts: { new: number; fixed: number; changed: number; unchanged: number; added: number; removed: number }; changes: Change[];
}
export interface Rule {
  id: string; check: string; enabled: boolean; op: Op; expected: unknown; severity: Severity; exposure: Exposure; port?: number | null;
  title?: Text; rationale: Text; remediation: Remediation; references: string[];
}
export interface Baseline { format: string; version: number; id: string; name: string; description: Text; builtin: boolean; updated: number; rules: Rule[] }
export interface BaselineMeta { id: string; name: string; builtin: boolean; rules: number; enabled: number; updated: number; description: Text }
export interface CatalogEntry { id: string; os: Os | 'any'; category: Category; kind: string; en: string; de: string }
export interface Settings { active_baseline: string; projects: string[]; hide_host: boolean; keep_runs: number }
export type AcceptState = 'active' | 'expired' | 'changed' | 'fixed' | 'not_checked' | 'not_in_run';
export interface AcceptItem { rule: string; check: string; title: Text; severity: Severity; value: unknown; reason: string; created: number; until: string; state: AcceptState }
export interface AcceptView { score: number | null; score_without: number | null; active: number; items: AcceptItem[] }
export interface Info { can_open_settings: boolean; version: string; data: string; hostname: string; os: Os; admin: boolean | null; fixture: string | null }
export interface AdvisoryInfo { source: string; advisories: number; files: number; withdrawn: number; by_ecosystem: Record<string, number>; problems: string[]; problem_count: number; imported_at: number }
export type ReportFormat = 'html' | 'md' | 'json' | 'csv' | 'inventory-csv';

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
  if (raw && typeof raw === 'object' && !(raw instanceof Error) && typeof (raw as ApiError).code === 'string') {
    const r = raw as ApiError;
    return new ApiError(r.code, String(r.message ?? ''), r.params ?? {});
  }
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
  if (!r.ok) throw new ApiError('unreachable', `OpenAudit service not reachable (${r.status})`, { status: r.status });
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

export async function onProgress(cb: (step: string) => void): Promise<() => void> {
  if (!isDesktop()) return () => {};
  const { listen } = await import('@tauri-apps/api/event');
  return listen<string>('audit-progress', (e) => cb(e.payload));
}

export const api = {
  info: () => call<Info>('info'),
  catalog: () => call<CatalogEntry[]>('catalog'),
  settings: () => call<Settings>('settings'),
  saveSettings: (s: Partial<Settings>) => call<Settings>('save_settings', s),
  runAudit: (baseline?: string) => call<Run>('run_audit', baseline ? { baseline } : {}),
  runs: () => call<RunMeta[]>('runs'),
  run: (id: string) => call<Run>('run', { id }),
  deleteRun: (id: string) => call<null>('delete_run', { id }),
  evaluate: (id: string, baseline: string) => call<{ findings: Finding[]; summary: Summary; baseline: { id: string; name: string } }>('evaluate', { id, baseline }),
  compare: (a: string, b: string) => call<Comparison>('compare', { a, b }),
  recheck: (id: string, rule: string) => call<{ finding: Finding; checked_at: number }>('recheck', { id, rule }),
  openSettingsPage: (page: string) => call<null>('open_settings_page', { page }),
  acceptances: (id: string) => call<AcceptView>('acceptances', { id }),
  accept: (a: { id: string; rule: string; reason: string; until: string; utc_offset_min: number }) => call<AcceptView>('accept', a),
  revokeAcceptance: (id: string, rule: string, check: string) => call<AcceptView>('revoke_acceptance', { id, rule, check }),
  baselines: () => call<BaselineMeta[]>('baselines'),
  baseline: (id: string) => call<Baseline>('baseline', { id }),
  saveBaseline: (baseline: Baseline) => call<{ baseline: Baseline; unknown_checks: string[] }>('save_baseline', { baseline }),
  duplicateBaseline: (id: string, name: string) => call<Baseline>('duplicate_baseline', { id, name }),
  deleteBaseline: (id: string) => call<null>('delete_baseline', { id }),
  importBaseline: (path: string) => call<{ baseline: Baseline; unknown_checks: string[] }>('import_baseline', { path }),
  exportBaseline: (id: string, path: string) => call<{ path: string }>('export_baseline', { id, path }),
  advisoryImport: (path: string) => call<AdvisoryInfo>('advisory_import', { path }),
  advisoryInfo: () => call<AdvisoryInfo | null>('advisory_info'),
  advisoryClear: () => call<null>('advisory_clear'),
  scanDependencies: () => call<DepReport>('scan_dependencies'),
  exportReport: (a: { id: string; format: ReportFormat; path: string; hide_host: boolean; lang: string; inventory: boolean }) => call<{ path: string; bytes: number }>('export_report', a),
  pickFile: (kind: 'json' | 'any') => raw<string | null>('pick_file', { kind }).catch((e) => { throw parseError(e); }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
