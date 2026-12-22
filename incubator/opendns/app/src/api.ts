export type UpstreamKind = 'udp' | 'tcp' | 'tls' | 'https';
export type Category = 'ads' | 'tracking' | 'malware' | 'other';
export const CATEGORIES: Category[] = ['ads', 'tracking', 'malware', 'other'];
export type Outcome = 'forwarded' | 'cached' | 'blocked' | 'local' | 'refused' | 'rate_limited' | 'failed' | 'rejected';
export const OUTCOMES: Outcome[] = ['forwarded', 'cached', 'blocked', 'local', 'refused', 'failed', 'rejected'];
export type LogMode = 'off' | 'anonymised' | 'full';
export type BlockMode = 'null_ip' | 'nxdomain' | 'refused';
export type Scope = 'loopback' | 'private' | 'unspecified' | 'public';

export interface Upstream { id: string; name: string; kind: UpstreamKind; address: string; server_name: string; url: string; bootstrap: string; enabled: boolean }
export interface FilterList { id: string; name: string; kind: 'block' | 'allow'; category: Category; source: 'url' | 'file'; url: string; path: string; enabled: boolean }
export interface LocalRecord { name: string; type: 'A' | 'AAAA' | 'CNAME'; value: string; ttl: number }
export interface Group { id: string; name: string; clients: string[]; blocking: boolean; categories: Category[] }

export interface Config {
  format: string; version: number; revision: number;
  listen: { address: string; port: number; tcp: boolean };
  exposure: { allowed_clients: string[]; confirm_public: boolean };
  upstreams: Upstream[];
  cache: { enabled: boolean; max_entries: number; min_ttl: number; max_ttl: number; negative_max_ttl: number };
  blocking: { enabled: boolean; mode: BlockMode; blocked_ttl: number; cname_inspection: boolean };
  lists: FilterList[];
  rules: { block: string[]; allow: string[] };
  records: LocalRecord[];
  groups: Group[];
  default_group: { blocking: boolean; categories: Category[] };
  privacy: { log_mode: LogMode; log_retention_days: number; max_log_rows: number; ipv4_prefix: number; ipv6_prefix: number; stats: boolean; stats_retention_days: number };
  limits: { rate_qps: number; rate_burst: number; udp_max_size: number; any: 'minimal' | 'refuse'; upstream_timeout_ms: number; max_tcp_clients: number };
  updates: { enabled: boolean; interval_hours: number; max_list_mib: number };
}

export interface Counters { total: number; forwarded: number; cached: number; blocked: number; local: number; refused: number; rate_limited: number; failed: number; rejected: number; malformed: number; truncated: number }
export interface Health { id: string; name: string; kind: UpstreamKind; target: string; ok: number; fail: number; last_rtt_ms: number | null; last_ok: number | null; last_fail: number | null; last_error: string | null }
export interface UpdateResult { id: string; outcome: 'updated' | 'not_modified' | 'failed'; entries: number | null; error: string | null; error_code: string | null; kept_previous: boolean }
export interface ServerStatus {
  pid: number; version: string; started: number; heartbeat: number; udp: string; tcp: string | null; config_revision: number;
  counters: Counters; cache: { entries: number; max: number; hits: number; misses: number }; upstreams: Health[];
  filters: { lists: number; entries: number; missing: { id: string; error: string }[] };
  restart_required: boolean; reload_error: string | null; last_reload: number | null;
  last_update: { at: number; results: UpdateResult[] } | null; updating: boolean; log: { written: number; dropped: number };
}
export interface ApiErrorJson { code: string; message: string; params: Record<string, unknown> }
export interface Exposure { ok: boolean; summary?: { bind: string; bind_scope: Scope; clients: { net: string; scope: Scope }[]; confirmed_public: boolean }; error?: ApiErrorJson }
export interface Status {
  mode: 'in_process' | 'external' | 'stale' | 'stopped';
  server: ServerStatus | null;
  config: { revision: number; listen: Config['listen']; lists: number; records: number; groups: number; upstreams: number; log_mode: LogMode; blocking: boolean; error?: ApiErrorJson };
  exposure: Exposure | null;
  pauses: PauseView[];
  log_rows: number | null; now: number; can_serve: boolean;
}
export interface Info { version: string; data: string; config_file: string; db_file: string; status_file: string; os: string; can_serve: boolean; roots: string }
export interface ListState { id: string; etag: string | null; last_modified: string | null; updated_at: number | null; checked_at: number | null; entries: number | null; exceptions: number | null; invalid: number | null; unsupported: number | null; bytes: number | null; error: string | null; error_code: string | null }
export interface ListRow { list: FilterList; state: ListState; stored: boolean }
export interface LogRow { id: number; ts: number; client: string | null; group: string; qname: string; qtype: string; outcome: Outcome; rcode: string; upstream: string | null; rule: string | null; list: string | null; category: string | null; elapsed_ms: number; proto: string }
export interface LogFilter { q?: string; outcome?: string; client?: string; group?: string; before_id?: number; limit?: number }
export interface Count { key: string; n: number }
export interface Stats { from_hour: number; to_hour: number; hours: { hour: number; total: number; blocked: number; cached: number }[]; outcomes: Count[]; groups: Count[]; categories: Count[]; domains: Count[]; blocked: Count[]; clients: Count[]; upstreams: Count[] }
export type Decision = { decision: 'none' } | { decision: 'allowed'; by: string; rule: string } | { decision: 'blocked'; by: string; rule: string; category: Category | null };
export interface RuleStep { step: 'rule'; name: string; stage: 'own_allow' | 'allow_list' | 'own_block' | 'block_list'; list: string; list_name: string; category: Category | null; found: 'match' | 'nothing' | 'exception' | 'category_off'; rule: string | null }
export type Step = { step: 'filter_off'; everywhere: boolean } | { step: 'paused'; left_ms: number } | RuleStep;
export interface Explain { name: string; client: string | null; allowed_client: boolean; group: string; blocking: boolean; categories: Category[]; local: LocalRecord[]; decision: Decision; steps: Step[]; targets: 'not_needed' | 'not_cached' | 'unavailable' | 'none' | 'known' }
export interface RulePreview { kind: 'block' | 'allow'; rule: string; exists: boolean; before: Explain; after: Explain; below: { count: number; examples: string[] } }
export interface BlockedRow { qname: string; group: string; ts: number; rule: string | null; list: string | null; n: number }
export interface PauseView { group: string; until: number; left_ms: number }
export type PauseLength = '5m' | '30m' | '1h' | 'tomorrow';
export const PAUSE_LENGTHS: PauseLength[] = ['5m', '30m', '1h', 'tomorrow'];
export interface Lookup { server: string; rcode: string; authoritative: boolean; truncated: boolean; elapsed_ms: number; answers: { name: string; type: string; ttl: number; data: string }[] }
export interface PresetList { id: string; name: string; category: Category; kind: 'block'; url: string; format: string; licence: string }
export interface Presets { lists: PresetList[]; upstreams: (Partial<Upstream> & { id: string; name: string; kind: UpstreamKind })[] }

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
  if (!r.ok) throw new ApiError('unreachable', `OpenDNS not reachable (${r.status})`, { status: r.status });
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

export const api = {
  info: () => call<Info>('info'),
  status: () => call<Status>('status'),
  config: () => call<Config>('config'),
  saveConfig: (config: Config) => call<Config>('save_config', { config, revision: config.revision }),
  validateConfig: (config: Config) => call<{ ok: boolean; error?: ApiErrorJson }>('validate_config', { config }),
  addRule: (kind: 'block' | 'allow', rule: string) => call<Config>('add_rule', { kind, rule }),
  removeRule: (kind: 'block' | 'allow', rule: string) => call<Config>('remove_rule', { kind, rule }),
  lists: () => call<{ lists: ListRow[] }>('lists'),
  updateLists: (id?: string) => call<{ results: UpdateResult[] }>('update_lists', { id: id ?? null }),
  querylog: (filter: LogFilter) => call<{ rows: LogRow[]; total: number }>('querylog', { filter }),
  stats: (hours: number) => call<Stats>('stats', { hours, top: 15 }),
  clearLog: (stats: boolean) => call<{ log_rows: number; stats_rows: number }>('clear_log', { stats }),
  explain: (name: string, client: string, group = '') => call<Explain>('explain', { name, client, group }),
  previewRule: (a: { kind: 'block' | 'allow'; name: string; client: string; group: string }) => call<RulePreview>('preview_rule', a),
  recentBlocked: (limit: number) => call<{ log: boolean; rows: BlockedRow[] }>('recent_blocked', { limit }),
  pause: (group: string, length: PauseLength) => call<{ pauses: PauseView[] }>('pause', { group, length }),
  resume: (group: string) => call<{ pauses: PauseView[] }>('resume', { group }),
  lookup: (name: string, type: string) => call<Lookup>('lookup', { name, type }),
  start: () => call<ServerStatus>('start'),
  stop: () => call<unknown>('stop'),
  presets: () => call<Presets>('presets'),
  pickFile: () => raw<string | null>('pick_file', {}).catch((e) => { throw parseError(e); }),
};
