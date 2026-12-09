import type { AppView, Publisher, Signature, TufState, Versions } from './api';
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
