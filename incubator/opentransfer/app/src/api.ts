export interface Settings { device_name: string; download_dir: string; listen_addr: string; port: number; discovery: boolean }
export interface Info { version: string; data: string; db: string; key_file: string; os: 'linux' | 'windows' | 'macos'; name: string; fingerprint: string; short: string }
export interface Peer { fingerprint: string; name: string; address: string; paired_at: number; last_seen: number | null; short: string; sas: string }

export interface FileRec { path: string; size: number; hash: string; status: string; dest: string | null; offset: number; received_hash: string | null }
export interface Transfer {
  id: string; kind: 'files' | 'text'; direction: 'in' | 'out'; peer_fp: string; peer_name: string; status: string; files: FileRec[]; file_count: number;
  total_bytes: number; done_bytes: number; dest: string | null; started: number; finished: number | null; error: ErrorJson | null;
  rate: number | null; checksum: string | null;
}
export interface ErrorJson { code: string; message: string; params: Record<string, unknown> }
export interface OfferItem { path: string; size: number; dest: string; offset: number; already: boolean }
export interface Offer {
  id: string; kind: 'files' | 'text'; peer_fp: string; peer_name: string; sender_name: string; files: OfferItem[]; file_count: number; dirs: number;
  total: number; needed: number; dest_root: string; free_space: number | null; received: number;
}
export interface Pairing {
  id: string; role: 'inviter' | 'joiner'; status: string; peer_name: string; peer_fp: string; sas: string; address: string;
  local: boolean | null; remote: boolean | null; error: ErrorJson | null; started: number;
}
export interface InviteView { code: string; address: string; expires: number; qr_svg: string | null; attempts: number }
export interface Device { name: string; fingerprint: string; addresses: string[]; port: number; seen: number }
export interface State {
  receive: boolean; listening: string | null; server_error: ErrorJson | null; invite: InviteView | null; pairings: Pairing[];
  offers: Offer[]; transfers: Transfer[]; texts: string[];
  discovery: { enabled: boolean; announcing: number | null; devices: Device[]; error: string | null };
}
export interface LogEvent { id: number; ts: number; kind: string; peer: string | null; detail: Record<string, unknown> }
export interface Preview { files: number; dirs: number; total: number; skipped: string[]; items: { rel: string; size: number }[] }

export interface Link { url: string; host: string; idn: boolean }
export interface TextView { shown: string; clean: string; hidden: number; size: number; link: Link | null }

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
  if (!r.ok) throw new ApiError('unreachable', `OpenTransfer service not reachable (${r.status})`, { status: r.status });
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
  state: () => call<State>('state'),
  settings: () => call<Settings>('settings'),
  saveSettings: (settings: Settings) => call<Settings>('save_settings', { settings }),
  setReceive: (enabled: boolean) => call<State>('set_receive', { enabled }),
  inviteStart: (address: string | null) => call<InviteView>('invite_start', { address }),
  inviteCancel: () => call<null>('invite_cancel'),
  pair: (code: string) => call<{ id: string }>('pair', { code }),
  pairDecide: (id: string, accept: boolean) => call<null>('pair_decide', { id, accept }),
  pairDismiss: (id: string) => call<null>('pair_dismiss', { id }),
  peers: () => call<Peer[]>('peers'),
  peerUpdate: (fingerprint: string, v: { name?: string; address?: string }) => call<null>('peer_update', { fingerprint, ...v }),
  unpair: (fingerprint: string) => call<null>('unpair', { fingerprint }),
  preview: (paths: string[]) => call<Preview>('preview', { paths }),
  send: (fingerprints: string[], paths: string[]) => call<{ ids: string[] }>('send', { fingerprints, paths }),
  sendText: (fingerprints: string[], text: string) => call<{ ids: string[] }>('send_text', { fingerprints, text }),
  text: (id: string) => call<TextView>('text', { id }),
  textSave: (id: string, name: string) => call<{ path: string }>('text_save', { id, name }),
  openLink: (id: string) => raw<null>('open_link', { id }).catch((e) => { throw parseError(e); }),
  offerDecide: (id: string, accept: boolean) => call<null>('offer_decide', { id, accept }),
  cancel: (id: string) => call<null>('cancel', { id }),
  history: () => call<Transfer[]>('history', { limit: 1000 }),
  clearHistory: () => call<{ removed: number }>('clear_history'),
  events: () => call<LogEvent[]>('events', { limit: 500 }),
  addresses: () => call<string[]>('addresses'),
  pickFiles: () => raw<string[]>('pick_files', {}).catch((e) => { throw parseError(e); }),
  pickFolder: () => raw<string | null>('pick_folder', {}).catch((e) => { throw parseError(e); }),
};
