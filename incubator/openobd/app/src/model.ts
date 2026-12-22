import type { Dtc, PidDef, Sample } from './api';

export type Locale = 'de-CH' | 'en-GB';
export type View = 'connection' | 'vehicle' | 'dtcs' | 'live' | 'graphs' | 'logs' | 'reports' | 'profiles' | 'coding' | 'faults';
export const VIEWS: View[] = ['connection', 'vehicle', 'dtcs', 'live', 'graphs', 'logs', 'reports', 'profiles', 'coding', 'faults'];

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

export function fmtNumber(n: number, locale: Locale, min = 0, max = min) {
  const s = numberFormat(min, max).format(n).replace(/^-/, '−');
  const z = s.replace(/^−(?=[0.,]*$)/, '');
  return locale === 'de-CH' ? z.replace(/,/g, '’') : z;
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtTime(ms: number, locale: Locale, seconds = false) {
  return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', ...(seconds ? { second: '2-digit' } : {}) }).format(new Date(ms));
}

export function fmtDuration(ms: number) {
  const s = Math.max(0, Math.round(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min ${String(s % 60).padStart(2, '0')} s`;
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`;
}

export const hex2 = (n: number) => n.toString(16).toUpperCase().padStart(2, '0');

export const FUEL_CHANNELS = ['fuel_lph', 'fuel_l100'] as const;

export function channelUnit(ch: string, defs: PidDef[]) {
  if (ch === 'fuel_lph') return 'L/h';
  if (ch === 'fuel_l100') return 'L/100 km';
  return defs.find((d) => hex2(d.pid) === ch)?.unit ?? '';
}

export function channelDecimals(ch: string, defs: PidDef[]) {
  if (ch === 'fuel_lph' || ch === 'fuel_l100') return 1;
  return defs.find((d) => hex2(d.pid) === ch)?.decimals ?? 1;
}

export function pidName(d: PidDef | undefined, lang: 'en' | 'de') {
  if (!d) return '';
  return lang === 'de' ? d.de : d.en;
}

export function niceRange(lo: number, hi: number): [number, number, number] {
  if (!Number.isFinite(lo) || !Number.isFinite(hi)) return [0, 1, 0.5];
  if (hi - lo < 1e-9) {
    const pad = Math.abs(hi) > 1 ? Math.abs(hi) * 0.1 : 1;
    lo -= pad;
    hi += pad;
  }
  const raw = (hi - lo) / 4;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? raw;
  return [Math.floor(lo / step) * step, Math.ceil(hi / step) * step, step];
}

export function series(samples: Sample[], ch: string, from: number): [number, number][] {
  const out: [number, number][] = [];
  for (const s of samples) {
    if (s.t < from) continue;
    const v = s.v[ch];
    if (typeof v === 'number' && Number.isFinite(v)) out.push([s.t, v]);
  }
  return out;
}

export function appendSamples(prev: Sample[], add: Sample[], cap = 1500) {
  if (!add.length) return prev;
  const last = prev.length ? prev[prev.length - 1].seq : -1;
  const next = prev.concat(add.filter((s) => s.seq > last));
  return next.length > cap ? next.slice(next.length - cap) : next;
}

export type DtcFilter = 'all' | 'stored' | 'pending' | 'permanent';
const KIND_ORDER = { stored: 0, pending: 1, permanent: 2 } as const;

export function filterDtcs(list: Dtc[], kind: DtcFilter, q: string) {
  const s = q.trim().toLowerCase();
  return list
    .filter((d) => kind === 'all' || d.kind === kind)
    .filter((d) => !s || [d.code, d.ecu, d.system, d.kind].some((x) => x.toLowerCase().includes(s)))
    .sort((a, b) => KIND_ORDER[a.kind] - KIND_ORDER[b.kind] || a.code.localeCompare(b.code) || a.ecu.localeCompare(b.ecu));
}

export const dtcKey = (d: Dtc) => `${d.kind}:${d.ecu}:${d.code}`;

export function parsePids(saved: string | null): string[] {
  if (!saved) return ['0C', '0D', '05', '10'];
  return saved.split(',').map((x) => x.trim().toUpperCase()).filter((x) => /^[0-9A-F]{2}$/.test(x)).slice(0, 16);
}
