import type { LogEvent, Peer, Transfer } from './api';

export type Locale = 'de-CH' | 'en-GB';
export type View = 'all' | 'active' | 'requests' | 'done' | 'problems' | 'devices' | 'nearby' | 'log';

const nf = new Map<string, Intl.NumberFormat>();
function numberFormat(min: number, max: number) {
  const k = `${min}|${max}`;
  let f = nf.get(k);
  if (!f) {
    f = new Intl.NumberFormat('en-US', { minimumFractionDigits: min, maximumFractionDigits: max });
    nf.set(k, f);
  }
  return f;
}

export function fmtNumber(n: number, locale: Locale, min = 0, max = 0) {
  const s = numberFormat(min, max).format(n);
  return locale === 'de-CH' ? s.replace(/,/g, '’') : s;
}

export const fmtCount = (n: number, locale: Locale) => fmtNumber(n, locale);

const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
export function fmtBytes(b: number, locale: Locale) {
  let v = b;
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) { v /= 1024; i++; }
  if (i === 0) return `${fmtNumber(b, locale)} B`;
  return `${fmtNumber(v, locale, 1, 1)} ${UNITS[i]}`;
}

export const fmtRate = (bps: number, locale: Locale) => `${fmtBytes(bps, locale)}/s`;

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtStamp(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' }).format(new Date(ms));
}

export function fmtTime(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', second: '2-digit' }).format(new Date(ms));
}

export function fmtDuration(ms: number) {
  const s = Math.round(ms / 1000);
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min ${String(s % 60).padStart(2, '0')} s`;
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`;
}

export const ACTIVE = ['hashing', 'connecting', 'waiting', 'pending', 'running'];
export const PROBLEMS = ['failed', 'interrupted', 'cancelled', 'cancelled_by_peer', 'declined', 'refused'];

export function statusKind(status: string): 'ok' | 'warn' | 'error' | 'info' | 'muted' {
  if (status === 'completed') return 'ok';
  if (status === 'failed' || status === 'refused') return 'error';
  if (status === 'interrupted' || status === 'cancelled' || status === 'cancelled_by_peer' || status === 'declined') return 'warn';
  if (ACTIVE.includes(status)) return 'info';
  return 'muted';
}

export function progress(t: Pick<Transfer, 'done_bytes' | 'total_bytes' | 'status'>) {
  if (t.status === 'completed') return 1;
  if (t.total_bytes <= 0) return 0;
  return Math.max(0, Math.min(1, t.done_bytes / t.total_bytes));
}

export function merge(live: Transfer[], history: Transfer[]): Transfer[] {
  const ids = new Set(live.map((t) => t.id));
  return [...live, ...history.filter((t) => !ids.has(t.id))].sort((a, b) => b.started - a.started);
}

export function itemsLabel(t: Pick<Transfer, 'files' | 'file_count'>) {
  const tops = [...new Set(t.files.map((f) => f.path.split('/')[0]))];
  return { first: tops[0] ?? '', more: Math.max(0, tops.length - 1) };
}

export function filterTransfers(list: Transfer[], view: View, q: string, peer: string | null) {
  const s = q.trim().toLowerCase();
  return list.filter((t) => {
    if (view === 'active' && !ACTIVE.includes(t.status)) return false;
    if (view === 'requests' && t.status !== 'pending') return false;
    if (view === 'done' && t.status !== 'completed') return false;
    if (view === 'problems' && !PROBLEMS.includes(t.status)) return false;
    if (peer && t.peer_fp !== peer) return false;
    if (!s) return true;
    return t.peer_name.toLowerCase().includes(s) || t.files.some((f) => f.path.toLowerCase().includes(s)) || t.status.includes(s) || (t.checksum ?? '').startsWith(s);
  });
}

export function filterPeers(list: Peer[], q: string) {
  const s = q.trim().toLowerCase();
  if (!s) return list;
  return list.filter((p) => p.name.toLowerCase().includes(s) || p.address.includes(s) || p.fingerprint.startsWith(s.replace(/\s/g, '')));
}

export function filterEvents(list: LogEvent[], q: string, names: Map<string, string>) {
  const s = q.trim().toLowerCase();
  if (!s) return list;
  return list.filter((e) => e.kind.includes(s) || (e.peer && (names.get(e.peer) ?? e.peer).toLowerCase().includes(s)) || JSON.stringify(e.detail).toLowerCase().includes(s));
}

export const SECURITY_EVENTS = ['unpaired_refused', 'fingerprint_mismatch', 'pair_refused', 'pair_refused_by_peer', 'offer_refused'];

export function shortFp(fp: string) {
  return fp.slice(0, 16).toUpperCase().replace(/(.{4})(?=.)/g, '$1 ');
}

export function groupHash(h: string) {
  return h.replace(/(.{8})(?=.)/g, '$1 ');
}

export function linesToList(s: string) {
  return s.split(/\r?\n/).map((x) => x.trim()).filter(Boolean);
}

export const TEXT_MAX = 64 * 1024;

export function encodeText(s: string) {
  const b = new TextEncoder().encode(s);
  return { text: new TextDecoder('utf-8', { ignoreBOM: true }).decode(b), size: b.length };
}

export function textFileName(ms: number) {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, '0');
  return `Text ${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}-${p(d.getMinutes())}.txt`;
}

export function eta(t: Pick<Transfer, 'done_bytes' | 'total_bytes' | 'rate'>) {
  if (!t.rate || t.rate <= 0) return null;
  return ((t.total_bytes - t.done_bytes) / t.rate) * 1000;
}

export function fileState(t: Pick<Transfer, 'status'>, status: string) {
  if (ACTIVE.includes(t.status)) return status;
  if (status === 'queued') return 'notSent';
  if (status === 'sending' || status === 'receiving') return 'stopped';
  return status;
}
