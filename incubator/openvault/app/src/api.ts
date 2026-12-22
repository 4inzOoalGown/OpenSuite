export type Kind = 'login' | 'note';
export interface Kdf { m_kib: number; t: number; p: number; weak?: boolean }
export interface VaultSettings { lock_minutes: number; clipboard_seconds: number; lock_on_sleep: boolean }
export interface ApiErr { code: string; message: string; params: Record<string, unknown> }

export interface Status {
  version: string; path: string; exists: boolean; backup_exists: boolean; unlocked: boolean; vault_id: string | null;
  kdf: Kdf | null; header_error: ApiErr | null; items: number | null; settings: VaultSettings | null;
  lock_reason: string | null; lock_in_ms: number | null; clipboard_in_ms: number | null; default_kdf: Kdf; os: 'linux' | 'windows' | 'macos';
}

export interface Meta {
  id: string; kind: Kind; title: string; username: string; url: string; folder: string; tags: string[]; favourite: boolean;
  created: number; updated: number; password_changed: number; has_password: boolean; has_totp: boolean; has_notes: boolean; score: number | null;
}
export interface TotpInfo { issuer: string; account: string; algorithm: string; digits: number; period: number }
export interface Detail extends Meta { urls: string[]; history: number; totp_info: TotpInfo | null; password_len: number }
export interface Named { name: string; count: number }
export interface List { items: Meta[]; folders: Named[]; tags: Named[] }
export interface Code { code: string; period: number; remaining: number; digits: number }
export interface TotpRow extends Code { id: string; title: string; username: string; issuer: string; account: string }
export interface Estimate { score: number; guesses_log10: number; charset_bits: number; length: number; hints: string[] }
export interface GenOptions {
  mode: 'chars' | 'words'; length: number; lower: boolean; upper: boolean; digits: boolean; symbols: boolean; avoid_ambiguous: boolean;
  words: number; separator: string; capitalize: boolean; add_digit: boolean;
}
export interface Generated { password: string; entropy_bits: number; pool: number }
export interface ReportEntry { id: string; title: string; username: string; score: number | null; password_changed: number }
export interface Report { logins: number; with_password: number; weak: ReportEntry[]; reused: ReportEntry[][]; old: ReportEntry[]; insecure_url: ReportEntry[]; with_totp: number; checked_at: number }
export interface ItemInput {
  kind?: Kind; title?: string; username?: string; password?: string; urls?: string[]; notes?: string; totp?: string; folder?: string; tags?: string[]; favourite?: boolean;
}
export type ImportFormat = 'auto' | 'generic' | 'bitwarden' | 'keepassxc' | 'keepass2' | 'chromium' | 'firefox' | 'apple';
export interface ImportProblem { row: number; code: string; field: string | null }
export interface ImportSummary {
  format: ImportFormat; columns: string[]; items: number; logins: number; notes: number; with_totp: number; duplicates: number;
  folders: string[]; problems: ImportProblem[]; titles: { title: string; username: string; folder: string; kind: Kind }[]; imported?: number;
}
export type Field = 'password' | 'username' | 'notes' | 'totp' | 'totp_code' | 'history';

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
  if (!r.ok) throw new ApiError('unreachable', `OpenVault service not reachable (${r.status})`, { status: r.status });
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

const MAX_IMAGE_MB = 10;

function base64(b: Blob): Promise<string> {
  if (b.size > MAX_IMAGE_MB * 1024 * 1024) return Promise.reject(new ApiError('too_large', 'the file is too large', { max: MAX_IMAGE_MB }));
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result).split(',')[1] ?? '');
    r.onerror = () => reject(new ApiError('image_unreadable', 'the image cannot be read'));
    r.readAsDataURL(b);
  });
}

export const api = {
  status: () => call<Status>('status'),
  touch: () => call<null>('touch'),
  create: (password: string, kdf: Kdf, allow_weak: boolean) => call<{ kdf_ms: number }>('create', { password, kdf: { m_kib: kdf.m_kib, t: kdf.t, p: kdf.p }, allow_weak }),
  unlock: (password: string) => call<{ open_ms: number }>('unlock', { password }),
  lock: () => call<null>('lock'),
  list: () => call<List>('list'),
  get: (id: string) => call<Detail>('get', { id }),
  reveal: (id: string, field: Exclude<Field, 'totp_code' | 'history'>) => call<{ value: string }>('reveal', { id, field }),
  history: (id: string) => call<{ value: { password: string; until: number }[] }>('reveal', { id, field: 'history' }),
  copy: (id: string, field: 'password' | 'username' | 'notes' | 'totp_code') => call<{ clear_in_ms: number }>('copy', { id, field }),
  copyValue: (value: string) => call<{ clear_in_ms: number }>('copy_value', { value }),
  add: (item: ItemInput) => call<{ id: string }>('add', { item }),
  update: (id: string, item: ItemInput) => call<Detail>('update', { id, item }),
  remove: (ids: string[]) => call<{ deleted: number }>('delete', { ids }),
  setFavourite: (id: string, favourite: boolean) => call<null>('set_favourite', { id, favourite }),
  move: (ids: string[], folder: string) => call<{ moved: number }>('move', { ids, folder }),
  addFolder: (name: string) => call<null>('add_folder', { name }),
  renameFolder: (from: string, to: string) => call<null>('rename_folder', { from, to }),
  deleteFolder: (name: string) => call<null>('delete_folder', { name }),
  totpCodes: () => call<{ codes: TotpRow[]; now: number }>('totp_codes'),
  parseOtpauth: (uri: string) => call<TotpInfo>('parse_otpauth', { uri }),
  readTotpQr: (path: string) => call<{ value: string }>('read_totp_qr', { path }),
  readTotpQrImage: async (image: Blob) => call<{ value: string }>('read_totp_qr', { image: await base64(image) }),
  generate: (options: Partial<GenOptions>) => call<Generated>('generate', { options }),
  strength: (password: string, inputs: string[] = []) => call<Estimate>('strength', { password, inputs }),
  report: () => call<Report>('report'),
  settings: () => call<{ settings: VaultSettings; kdf: Kdf }>('settings'),
  saveSettings: (settings: VaultSettings) => call<VaultSettings>('save_settings', { settings }),
  changePassword: (current: string, next: string, kdf: Kdf | null, allow_weak: boolean) =>
    call<{ kdf: Kdf; ms: number }>('change_password', { current, new: next, kdf: kdf ? { m_kib: kdf.m_kib, t: kdf.t, p: kdf.p } : null, allow_weak }),
  calibrate: (m_kib: number, target_ms: number) => call<{ kdf: Kdf; pass_ms: number; estimated_ms: number }>('calibrate', { m_kib, target_ms }),
  backup: (path: string) => call<{ path: string; bytes: number; items: number }>('backup', { path }),
  exportCsv: (path: string) => call<{ path: string; items: number }>('export_csv', { path, confirm_plaintext: true }),
  importPreview: (path: string, format: ImportFormat, skip_duplicates: boolean, folder: string) => call<ImportSummary>('import_preview', { path, format, skip_duplicates, folder }),
  importCommit: (path: string, format: ImportFormat, skip_duplicates: boolean, folder: string) => call<ImportSummary>('import_commit', { path, format, skip_duplicates, folder }),
  pickFile: (kind: 'csv' | 'vault' | 'image') => raw<string | null>('pick_file', { kind }).catch((e) => { throw parseError(e); }),
  saveFile: (kind: 'csv' | 'vault', name: string) => raw<string | null>('save_file', { kind, name }).catch((e) => { throw parseError(e); }),
};
