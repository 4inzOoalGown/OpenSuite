import type { AppView, ErrorInfo, FileCheck, Freshness, ItemState, Overview, Publisher, Queue, QueueItem, ReleaseView, Signature, SourceConfig, Stage, TufState, Versions } from './api';
import type { Key } from './i18n';

type T = (k: Key, v?: Record<string, string | number>) => string;

export const CATEGORIES = ['system', 'security', 'engineering', 'network', 'professional', 'gaming', 'ai', 'automotive', 'infrastructure'] as const;

export type View = { kind: 'all' } | { kind: 'installed' } | { kind: 'updates' } | { kind: 'category'; category: string };

export type AppState = 'update' | 'installed' | 'available' | 'otherChannel' | 'unavailable';

export function appState(a: AppView): AppState {
  if (a.installed) return a.update ? 'update' : 'installed';
  if (a.latest) return 'available';
  return a.releases.some((r) => r.available) ? 'otherChannel' : 'unavailable';
}

export function matches(a: AppView, q: string): boolean {
  const s = q.trim().toLowerCase();
  if (!s) return true;
  return [a.name, a.id, a.summary, a.category].some((x) => x.toLowerCase().includes(s));
}

export function filterApps(apps: AppView[], view: View, q: string): AppView[] {
  return apps.filter((a) => {
    if (!matches(a, q)) return false;
    switch (view.kind) {
      case 'installed': return !!a.installed;
      case 'updates': return a.update;
      case 'category': return a.category === view.category;
      default: return true;
    }
  });
}

export function counts(apps: AppView[]) {
  const byCategory: Record<string, number> = {};
  for (const a of apps) byCategory[a.category] = (byCategory[a.category] ?? 0) + 1;
  return {
    all: apps.length,
    installed: apps.filter((a) => a.installed).length,
    updates: apps.filter((a) => a.update).length,
    byCategory,
  };
}

export function categoryOrder(cats: string[]): string[] {
  const rank = (c: string) => { const i = (CATEGORIES as readonly string[]).indexOf(c); return i < 0 ? 99 : i; };
  return [...cats].sort((a, b) => rank(a) - rank(b) || a.localeCompare(b));
}

export function formatSize(bytes: number | null | undefined, locale: string): string {
  if (bytes == null) return '–';
  const nf = (d: number) => new Intl.NumberFormat(locale, { maximumFractionDigits: d, minimumFractionDigits: d });
  if (bytes < 1000) return `${bytes} B`;
  if (bytes < 1e6) return `${nf(0).format(bytes / 1e3)} kB`;
  if (bytes < 1e9) return `${nf(1).format(bytes / 1e6)} MB`;
  return `${nf(2).format(bytes / 1e9)} GB`;
}

export function formatDate(iso: string | null | undefined, locale: string, withTime = false): string {
  if (!iso) return '–';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '–';
  return new Intl.DateTimeFormat(locale, withTime ? { dateStyle: 'medium', timeStyle: 'short' } : { dateStyle: 'medium' }).format(d);
}

export function daysUntil(iso: string | null | undefined, now = new Date()): number | null {
  if (!iso) return null;
  return Math.floor((new Date(iso).getTime() - now.getTime()) / 86_400_000);
}

export function stateVersions(s: TufState): Versions {
  return { root: s.root.version, timestamp: s.timestamp.version, snapshot: s.snapshot.version, targets: s.targets.version };
}

export function formatVersions(v: Versions): string {
  return `root ${v.root} · timestamp ${v.timestamp} · snapshot ${v.snapshot} · targets ${v.targets}`;
}

export function signatureText(t: T, s: Signature | null | undefined): string {
  if (!s) return t('exe.none');
  switch (s.state) {
    case 'valid': return s.signer ? t('sigS.valid', { who: s.signer }) : t('sigS.validAnon');
    case 'unsigned': return t('sigS.unsigned');
    case 'invalid': return t('sigS.invalid', { reason: s.reason });
    default: return t('sigS.unavailable', { reason: s.reason });
  }
}

export function publisherText(t: T, p: Publisher): string {
  switch (p.state) {
    case 'trusted': return t('pub.trusted', { name: p.name });
    case 'mismatch': return t('pub.mismatch', { expected: p.expected, reason: p.reason });
    case 'unchecked': return t('pub.unchecked', { expected: p.expected, reason: p.reason });
    default: return t('pub.unconfigured');
  }
}

export interface RootInfo {
  version: number;
  expires: string;
  sha256: string;
}

export async function inspectRoot(text: string): Promise<RootInfo> {
  const j = JSON.parse(text);
  const s = j?.signed;
  if (!s || s._type !== 'root' || typeof s.version !== 'number' || typeof s.expires !== 'string' || !Array.isArray(j.signatures))
    throw new Error('no signed root metadata');
  const d = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  const sha256 = [...new Uint8Array(d)].map((b) => b.toString(16).padStart(2, '0')).join('');
  return { version: s.version, expires: s.expires, sha256 };
}

export const ERROR_CODES = ['OH-INVALID', 'OH-SIGNATURE', 'OH-EXPIRED', 'OH-ROLLBACK', 'OH-METADATA', 'OH-INTEGRITY', 'OH-PUBLISHER', 'OH-NOT-FOUND',
  'OH-REFUSED', 'OH-BUSY', 'OH-CANCELLED', 'OH-LAUNCH', 'OH-NETWORK', 'OH-IO', 'OH-JSON', 'OH-ARCHIVE', 'OH-INTERRUPTED'] as const;

export function redact(text: string): string {
  return text
    .replace(/(:\/\/)[^\s/"'),]*@/g, '$1***@')
    .replace(/(^|[\s&?])(token|password|passwd|secret|key)=[^&\s]*/gi, '$1$2=***');
}

export function errorInfo(e: unknown): ErrorInfo {
  if (e && typeof e === 'object' && 'message' in e) {
    const o = e as { message: unknown; code?: unknown; retryable?: unknown };
    return { code: typeof o.code === 'string' ? o.code : '', message: redact(String(o.message)), retryable: o.retryable === true };
  }
  return { code: '', message: redact(String(e)), retryable: false };
}

export function errorExplanation(t: T, info: ErrorInfo): string {
  return (ERROR_CODES as readonly string[]).includes(info.code) ? t(`err.${info.code}` as Key) : t('err.unknown');
}

export function errorReport(t: T, info: ErrorInfo, action: string, at: Date, version: string): string {
  return [
    `OpenHub ${version}`,
    `${t('errAction')}: ${action}`,
    `${t('errCode')}: ${info.code || '–'}`,
    `${t('errMessage')}: ${redact(info.message)}`,
    `${t('errMeaning')}: ${errorExplanation(t, info)}`,
    `${t('errRetry')}: ${t(info.retryable ? 'yes' : 'no')}`,
    `${t('errTime')}: ${at.toISOString()}`,
  ].join('\n');
}

export function formatAge(seconds: number | null | undefined, t: T): string {
  if (seconds == null || seconds < 0) return '–';
  if (seconds < 60) return t('age.now');
  if (seconds < 3600) return t('age.min', { n: Math.floor(seconds / 60) });
  if (seconds < 172_800) return t('age.h', { n: Math.floor(seconds / 3600) });
  return t('age.d', { n: Math.floor(seconds / 86_400) });
}

export type Tone = 'ok' | 'warn' | 'error' | 'info';

export function freshnessTone(f: Freshness): Tone {
  switch (f.state) {
    case 'current': return 'ok';
    case 'offline': case 'refresh_failed': return 'warn';
    case 'missing': return 'info';
    default: return 'error';
  }
}

export function freshnessText(t: T, f: Freshness, locale: string): string {
  const age = formatAge(f.age_seconds, t);
  const until = formatDate(f.expires, locale, true);
  const code = f.error?.code ? ` [${f.error.code}]` : '';
  switch (f.state) {
    case 'current': return t('fresh.current', { age, d: until });
    case 'offline': return t('fresh.offline', { age, d: until });
    case 'refresh_failed': return t('fresh.failed', { age, d: until, code });
    case 'expired': return t('fresh.expired', { d: until });
    case 'missing': return t('fresh.missing');
    default: return t('fresh.invalid', { code });
  }
}

export function freshnessShort(t: T, f: Freshness): string {
  const age = formatAge(f.age_seconds, t);
  switch (f.state) {
    case 'current': return t('freshS.current', { age });
    case 'offline': return t('freshS.offline', { age });
    case 'refresh_failed': return t('freshS.failed', { age });
    case 'expired': return t('freshS.expired');
    case 'missing': return t('freshS.missing');
    default: return t('freshS.invalid');
  }
}

export function updateLabel(a: AppView): string | null {
  if (!a.update || !a.installed || !a.latest) return null;
  return `${a.installed.version} → ${a.latest.version}`;
}

export function releaseSigners(o: Overview): string[] {
  if (o.format === 'tuf' && o.tuf) return o.tuf.signed_by;
  return o.signed_by;
}

export interface ReleaseInfo {
  version: string;
  published: string;
  size: number | null;
  sha256: string | null;
  kind: string | null;
  signers: string[];
  notes: string;
  channel: string;
}

export function releaseInfo(r: ReleaseView, o: Overview): ReleaseInfo {
  return { version: r.version, published: r.published, size: r.size, sha256: r.sha256, kind: r.kind, signers: releaseSigners(o), notes: r.notes, channel: r.channel };
}

export const STAGES: Stage[] = ['download', 'verify', 'extract', 'commit'];

export function stageIndex(s: Stage | null | undefined): number {
  return s ? STAGES.indexOf(s) : -1;
}

export function stagePercent(stage: Stage | null | undefined, done: number, total: number): number | null {
  if (!stage || total <= 0) return null;
  return Math.max(0, Math.min(100, Math.round((done / total) * 100)));
}

export function queueCounts(q: Queue | null) {
  const n = (s: ItemState[]) => q?.items.filter((i) => s.includes(i.state)).length ?? 0;
  return { waiting: n(['queued']), running: n(['running']), failed: n(['failed', 'interrupted']), finished: n(['done', 'failed', 'cancelled', 'interrupted']) };
}

export function canCancel(i: QueueItem): boolean {
  return (i.state === 'queued' || i.state === 'running') && !i.cancel;
}

export function canRetry(i: QueueItem): boolean {
  return i.state === 'failed' || i.state === 'cancelled' || i.state === 'interrupted';
}

export function filesTone(f: FileCheck | null): Tone {
  if (!f) return 'info';
  return f.state === 'intact' ? 'ok' : f.state === 'unrecorded' ? 'info' : f.state === 'changed' ? 'warn' : 'error';
}

export function filesText(t: T, f: FileCheck | null, locale: string): string {
  if (!f) return t('files.none');
  const when = formatDate(f.at, locale, true);
  switch (f.state) {
    case 'intact': return t(f.full ? 'files.intactFull' : 'files.intactQuick', { n: f.files, d: when });
    case 'changed': return t('files.changed', { m: f.missing.length, c: f.modified.length, a: f.added.length, d: when });
    case 'tampered': return t('files.tampered', { d: when });
    case 'missing': return t('files.missing', { d: when });
    default: return t('files.unrecorded');
  }
}

export interface SourceProblem {
  index: number | null;
  key: Key;
  vars: Record<string, string>;
}

export function sourceProblems(list: SourceConfig[]): SourceProblem[] {
  const out: SourceProblem[] = [];
  if (!list.length) return [{ index: null, key: 'src.none', vars: {} }];
  const names = new Map<string, number>();
  const urls = new Map<string, number>();
  list.forEach((s, i) => {
    const name = s.name.trim();
    const url = s.url.trim();
    if (!name) out.push({ index: i, key: 'src.noName', vars: { n: String(i + 1) } });
    else if (name.length > 64) out.push({ index: i, key: 'src.longName', vars: { name } });
    if (!url) out.push({ index: i, key: 'src.noUrl', vars: { name: name || String(i + 1) } });
    else if (url.includes('://') && !url.startsWith('https://')) out.push({ index: i, key: 'src.scheme', vars: { name: name || String(i + 1) } });
    const nk = name.toLowerCase();
    if (name && names.has(nk)) out.push({ index: i, key: 'src.dupName', vars: { name } });
    else names.set(nk, i);
    const uk = url.replace(/\/+$/, '');
    if (url && urls.has(uk)) out.push({ index: i, key: 'src.dupUrl', vars: { name: name || String(i + 1) } });
    else urls.set(uk, i);
  });
  if (!list.some((s) => s.enabled)) out.push({ index: null, key: 'src.noneEnabled', vars: {} });
  return out;
}

export type TrustItemKind = 'package' | 'catalogue' | 'executable';

export interface TrustItem {
  kind: TrustItemKind;
  tone: Tone;
  status: string;
  proves: Key;
  notProves: Key;
}

export function trustItems(t: T, a: AppView, o: Overview, locale: string): TrustItem[] {
  const inst = a.installed;
  const rec = inst ? inst.artifacts?.[inst.version] : undefined;
  const avail = a.latest;
  let pkg: [Tone, string];
  if (rec) pkg = a.files && a.files.state !== 'intact' && a.files.state !== 'unrecorded'
    ? [filesTone(a.files), `${t('trust.pkg.okAt', { d: formatDate(rec.verified_at, locale, true) })} ${t('files')}: ${filesText(t, a.files, locale)}`]
    : ['ok', t('trust.pkg.okAt', { d: formatDate(rec.verified_at, locale, true) })];
  else if (inst) pkg = ['info', t('trust.pkg.noRecord')];
  else if (avail?.sha256) pkg = ['info', t('trust.pkg.pending', { size: formatSize(avail.size, locale) })];
  else pkg = ['info', t('trust.pkg.none')];

  const f = o.freshness;
  let cat: [Tone, string];
  if (a.publisher_keys.state === 'refused') cat = ['error', t('trust.cat.refused', { signers: a.publisher_keys.signers.join(', ') || '–', rule: a.publisher_keys.rule })];
  else if (f.state === 'current' || f.state === 'offline' || f.state === 'refresh_failed') {
    const what = o.format === 'tuf' && o.tuf ? t('trust.cat.tuf', { v: formatVersions(stateVersions(o.tuf)) }) : t('trust.cat.signed', { n: o.sequence ?? '–' });
    const pk = a.publisher_keys.state === 'allowed' ? ` ${t('trust.cat.allowed', { rule: a.publisher_keys.rule })}` : '';
    cat = [f.state === 'current' ? 'ok' : 'warn', `${what}, ${freshnessShort(t, f)}.${pk}`];
  } else cat = ['error', freshnessShort(t, f)];

  let exe: [Tone, string];
  const sig = rec?.authenticode;
  if (sig) exe = [sig.state === 'valid' ? 'ok' : sig.state === 'invalid' ? 'error' : 'warn', signatureText(t, sig)];
  else if (rec?.publisher && rec.publisher.state !== 'unconfigured') exe = [rec.publisher.state === 'trusted' ? 'ok' : 'warn', publisherText(t, rec.publisher)];
  else if (o.platform.startsWith('windows')) exe = ['info', inst ? t('trust.exe.notRecorded') : t('trust.exe.onDownload')];
  else exe = ['info', t('trust.exe.notChecked')];

  return [
    { kind: 'package', tone: pkg[0], status: pkg[1], proves: 'trust.pkg.proves', notProves: 'trust.pkg.not' },
    { kind: 'catalogue', tone: cat[0], status: cat[1], proves: 'trust.cat.proves', notProves: 'trust.cat.not' },
    { kind: 'executable', tone: exe[0], status: exe[1], proves: 'trust.exe.proves', notProves: 'trust.exe.not' },
  ];
}
