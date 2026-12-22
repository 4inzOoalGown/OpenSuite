export type Class = 'loopback' | 'private' | 'link_local' | 'shared' | 'unique_local' | 'public' | 'forbidden';

export interface IcmpStatus { available: boolean; mechanism: string | null; reason: string | null; detail: string | null; ipv6: boolean }
export interface TraceStatus { available: boolean; method: string | null; reason: string | null; ipv6: boolean }
export interface Limits { rate: number; concurrency: number; host_interval_ms: number; timeout_ms: number }
export interface Caps { rate: number; concurrency: number; host_interval_ms: number; timeout_ms: [number, number]; monitor_interval_s: number; ports: number; hops: number; walk: number; bandwidth_secs: number; latency_count: number }
export interface Info {
  version: string; data: string; db: string; os: 'linux' | 'windows' | 'macos'; icmp: IcmpStatus; trace: TraceStatus; limits: Limits; caps: Caps;
  scope_confirmed: boolean; scope_entries: number; monitor: boolean; issued: number; bw_server: string | null;
}
export interface ApiErrorJson { code: string; message: string; params: Record<string, unknown> }
export interface ScopeEntryView { net: string; label: string; public: boolean; class?: Class; addresses?: string; error?: ApiErrorJson }
export interface ScopeView { entries: ScopeEntryView[]; confirmed: boolean; confirmed_at: number | null; defaults: { net: string; label: string; public: boolean }[] }
export interface ScopeTest { target: string; via: string; confirmed: boolean; addresses: { ip: string; class: Class; allowed: boolean; reason: string | null }[] }

export interface Target { id: number; name: string; address: string; ports: number[]; monitor: boolean; interval_s: number; notes: string; created: number }
export interface Availability { checks: number; up: number; pct: number | null; avg_rtt_ms: number | null; last_at: number | null; last_up: boolean | null; last_rtt_ms: number | null }
export interface TargetRow { target: Target; day: Availability; next_check: number | null }
export interface Probe { at: number; ip: string; method: 'icmp' | 'tcp'; port: number | null; state: string; ok: boolean; reachable: boolean; rtt_ms: number | null; detail: string | null }
export interface Resolved { input: string; ip: string; all: string[]; via: string }
export interface CheckResult { check_id: number | null; target_id: number | null; address: string; resolved: Resolved | null; at: number; up: boolean; rtt_ms: number | null; method: string; probes: Probe[]; error: string | null }
export interface Check { id: number; at: number; target_id: number | null; address: string; ip: string | null; up: boolean; rtt_ms: number | null; method: string | null; error: string | null }
export interface History { target: Target; range: string; from: number; to: number; checks: Check[]; availability: Availability }
export interface Stats { sent: number; received: number; loss_pct: number; min_ms: number | null; avg_ms: number | null; max_ms: number | null; jitter_ms: number | null }
export interface Latency { target_id: number | null; address: string; ip: string; method: 'icmp' | 'tcp'; port: number | null; samples: Probe[]; stats: Stats; at: number; icmp: IcmpStatus }
export interface Hop { ttl: number; ip: string | null; rtt_ms: number | null; kind: string }
export interface Trace { at: number; target: string; ip: string; method: string | null; hops: Hop[]; reached: boolean; unavailable: string | null; detail: string | null; target_id?: number | null }
export interface Answer { name: string; rtype: string; ttl: number; data: string }
export interface DnsResult { at: number; server: string; name: string; rtype: string; rcode: string; transport: string; authoritative: boolean; recursion_available: boolean; truncated: boolean; answers: Answer[]; authority: Answer[]; rtt_ms: number }
export interface SystemLookup { at: number; name: string; addresses: string[]; rtt_ms: number; error: string | null }
export interface Listing<T> { items: T[]; source: string; unavailable: string | null; notes: string[] }
export interface Addr { ip: string; prefix: number; network: string }
export interface Iface {
  index: number; name: string; friendly: string | null; kind: string; mac: string | null; up: boolean; state: string; loopback: boolean; mtu: number | null; speed_bps: number | null;
  ipv4: Addr[]; ipv6: Addr[]; gateway: string[]; dns: string[]; default: boolean; rx_bytes: number | null; tx_bytes: number | null; dhcp4: boolean | null;
}
export interface Route { destination: string; gateway: string | null; interface: string; metric: number; family: 4 | 6; default: boolean }
export interface Device {
  ip: string; mac: string | null; interface: string | null; name: string; source: string; first_seen: number; last_seen: number; check_at: number | null; check_up: boolean | null;
  check_rtt: number | null; check_method: string | null; class: Class | null; in_scope: boolean; neighbour: string | null;
}
export interface Devices { devices: Device[]; source: string; unavailable: string | null; notes: string[] }
export interface Varbind { oid: string; name: string | null; kind: string; value: string }
export interface IfRow { index: number; descr: string; if_type: string; speed: number | null; oper: string; in_octets: number | null; out_octets: number | null }
export interface SnmpResult { at: number; target: string; version: string; op: string; root: string; varbinds: Varbind[]; requests: number; complete: boolean; note: string | null; interfaces: IfRow[] | null }
export interface SnmpCreds { version: '2c' | '3'; community: string; user: string; auth_protocol: string; auth_password: string; priv_protocol: string; priv_password: string }
export interface BwSession { at: number; peer: string; mode: string; bytes: number; ms: number; result: string }
export interface BwServer { running: boolean; server?: { addr: string; code: string; started: number; sessions: BwSession[]; bad_codes: number; locked: boolean } }
export interface BwResult { at: number; peer: string; mode: string; secs: number; bytes: number; ms: number; mbps: number; measured_by: string }
export interface TopoNode { id: string; kind: 'host' | 'interface' | 'gateway' | 'hop' | 'device' | 'target'; roles: string[]; label: string; ip: string | null; up: boolean | null; layer: number }
export interface TopoEdge { from: string; to: string; kind: 'local' | 'route' | 'neighbour' | 'trace' | 'inferred' }
export interface Topology { nodes: TopoNode[]; edges: TopoEdge[]; inferred: boolean }
export interface LogEntry<T = unknown> { id: number; at: number; kind: string; target: string; summary: string; data: T }
export interface Monitor { on: boolean; running: boolean; last_pass: number | null; last_error: string | null; min_interval_s: number }
export interface Activity { issued: number; recent: { at: number; ip: string; kind: string }[] }
export interface Connection { address: string | null; in_scope: boolean; suggested: string; dns_name: string; router_port: number; internet_port: number }
export interface ConnectionStep { id: 'adapter' | 'router' | 'dns' | 'internet'; status: 'ok' | 'problem' | 'unchecked'; code: string; method: string; address: string | null; detail: string | null; rtt_ms: number | null; took_ms: number }
export interface ConnectionResult { at: number; steps: ConnectionStep[]; hint: string }
export interface LogTotals { checks: number; missed: number; outages: number; internet_ms: number; router_ms: number; measured_ms: number; unmeasured_ms: number; pct: number | null; avg_ms: number | null; max_ms: number | null }
export interface LogSegment { from: number; to: number; kind: 'ok' | 'internet' | 'router' | 'unmeasured' }
export interface LogDay { date: string; from: number; to: number; totals: LogTotals; segments: LogSegment[] }
export interface LogOutage { from: number; to: number; kind: 'internet' | 'router'; router_known: boolean; start_open: boolean; end_open: boolean; ongoing: boolean }
export interface Netlog {
  gateway: string | null; gateway_in_scope: boolean; internet_address: string | null; internet_in_scope: boolean; router: Target | null; internet: Target | null; monitor: boolean; outages_total: number | null;
  rule: { fails: number; interval_s: number };
  log: { first: number | null; last: number | null; until: number; days: LogDay[]; week: LogTotals; month: LogTotals; outages: LogOutage[] } | null;
}
export interface Exported { markdown: string; json: string }
export interface TargetInput { id?: number; name: string; address: string; ports: number[]; monitor: boolean; interval_s: number; notes: string }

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
  if (!r.ok) throw new ApiError('unreachable', `OpenNet service not reachable (${r.status})`, { status: r.status });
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
  scope: () => call<ScopeView>('scope'),
  scopeSave: (entries: { net: string; label: string; public: boolean }[], confirm: boolean) => call<ScopeView>('scope_save', { entries, confirm }),
  scopeTest: (target: string) => call<ScopeTest>('scope_test', { target }),
  limits: () => call<{ limits: Limits; caps: Caps; defaults: Limits }>('limits'),
  limitsSave: (limits: Limits) => call<{ limits: Limits }>('limits_save', { limits }),
  targets: () => call<TargetRow[]>('targets'),
  targetSave: (target: TargetInput) => call<{ id: number; target: Target }>('target_save', { target }),
  targetDelete: (id: number) => call<unknown>('target_delete', { id }),
  check: (a: { id?: number; address?: string; ports?: number[] }) => call<CheckResult>('check', a),
  latency: (a: { id?: number; address?: string; count: number; port?: number | null; method: string }) => call<Latency>('latency', a),
  history: (id: number, range: string) => call<History>('history', { id, range }),
  checkDetail: (check_id: number) => call<Probe[]>('check_detail', { check_id }),
  trace: (a: { id?: number; address?: string; max_hops: number }) => call<Trace>('trace', a),
  dnsQuery: (server: string, name: string, rtype: string) => call<DnsResult>('dns_query', { server, name, rtype }),
  dnsSystem: (name: string) => call<SystemLookup>('dns_system', { name }),
  resolvers: () => call<Listing<string>>('resolvers'),
  interfaces: () => call<Iface[]>('interfaces'),
  routes: () => call<Listing<Route>>('routes'),
  devices: () => call<Devices>('devices'),
  deviceCheck: (ips: string[], ports: number[]) => call<CheckResult[]>('device_check', { ips, ports }),
  deviceName: (ip: string, name: string) => call<unknown>('device_name', { ip, name }),
  deviceDelete: (ip: string) => call<unknown>('device_delete', { ip }),
  snmp: (cmd: 'snmp_get' | 'snmp_walk' | 'snmp_if', a: { target: string; port: number; creds: SnmpCreds; root?: string; max?: number; oids?: string[] }) => call<SnmpResult>(cmd, a),
  bwStart: (bind: string, port: number) => call<BwServer>('bw_server_start', { bind, port }),
  bwStop: () => call<BwServer>('bw_server_stop'),
  bwStatus: () => call<BwServer>('bw_server'),
  bwRun: (a: { peer: string; port: number; code: string; mode: string; secs: number }) => call<BwResult>('bw_run', a),
  topology: () => call<Topology>('topology'),
  logs: <T = unknown>(kind: string, limit = 50) => call<LogEntry<T>[]>('logs', { kind, limit }),
  report: (range: string) => call<Record<string, unknown>>('report', { range }),
  reportExport: (dir: string, range: string) => call<Exported>('report_export', { dir, range }),
  monitor: () => call<Monitor>('monitor'),
  monitorSet: (on: boolean) => call<Monitor>('monitor_set', { on }),
  activity: () => call<Activity>('activity'),
  connection: () => call<Connection>('connection'),
  connectionAllow: (address: string) => call<ScopeView>('connection_allow', { address, confirm: true }),
  connectionCheck: () => call<ConnectionResult>('connection_check'),
  netlog: () => call<Netlog>('netlog'),
  netlogStart: () => call<Netlog>('netlog_start'),
  netlogExport: (dir: string, lang: string) => call<{ outages: string; days: string }>('netlog_export', { dir, lang }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
