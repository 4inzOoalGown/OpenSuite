import type { Heater, Limit, Phase, Printer, Sample } from './api';

export type Locale = 'de-CH' | 'en-GB';
export type View = 'printers' | 'queue' | 'files' | 'history' | 'filament' | 'maintenance' | 'profiles' | 'events' | 'stats';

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

export function fmtBytes(b: number, locale: Locale) {
  const U = ['B', 'KiB', 'MiB', 'GiB'];
  let v = b;
  let i = 0;
  while (v >= 1024 && i < U.length - 1) { v /= 1024; i++; }
  return i === 0 ? `${fmtNumber(b, locale)} B` : `${fmtNumber(v, locale, 1, 1)} ${U[i]}`;
}

export function fmtTemp(v: number | null | undefined, locale: Locale) {
  return v == null ? '–' : `${fmtNumber(v, locale, 0, 0)} °C`;
}

export function fmtGrams(g: number | null | undefined, locale: Locale) {
  if (g == null) return '–';
  return g >= 1000 ? `${fmtNumber(g / 1000, locale, 2, 2)} kg` : `${fmtNumber(g, locale, 1, 1)} g`;
}

function currencyDigits(currency: string) {
  try { return new Intl.NumberFormat('en-US', { style: 'currency', currency }).resolvedOptions().maximumFractionDigits ?? 2; } catch { return 2; }
}

export function fmtMoney(v: number, currency: string, locale: Locale) {
  const d = currencyDigits(currency);
  const least = 10 ** -d;
  return v > 0 && v < least / 2 ? `< ${currency} ${fmtNumber(least, locale, d, d)}` : `${currency} ${fmtNumber(v, locale, d, d)}`;
}

export function fmtPrice(v: number, currency: string, locale: Locale) {
  return `${currency} ${fmtNumber(v, locale, currencyDigits(currency), 4)}`;
}

export function niceMax(v: number, integer: boolean) {
  if (!(v > 0)) return 1;
  const p = 10 ** Math.floor(Math.log10(v));
  const m = [1, 2, 4, 6, 8, 10].find((k) => k * p >= v * (1 - 1e-9))! * p;
  return integer ? Math.max(1, Math.ceil(m)) : m;
}

export function fmtBucket(d: string, locale: Locale, long = false) {
  const [y, m, day] = d.split('-');
  if (day) return locale === 'de-CH' ? `${day}.${m}.${long ? y : ''}` : `${day}/${m}${long ? `/${y}` : ''}`;
  if (m) return locale === 'de-CH' ? `${m}.${long ? y : y.slice(2)}` : `${m}/${long ? y : y.slice(2)}`;
  return y;
}

export function fmtMetres(m: number, locale: Locale) {
  return `${fmtNumber(m, locale, 1, 1)} m`;
}

export function fmtPercent(p: number | null | undefined, locale: Locale) {
  return p == null ? '–' : `${fmtNumber(p * 100, locale, 0, 0)} %`;
}

export function fmtDuration(s: number | null | undefined) {
  if (s == null || !Number.isFinite(s)) return '–';
  const m = Math.round(s / 60);
  if (s > 0 && m === 0) return '< 1 min';
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`;
}

export function fmtHours(s: number, locale: Locale) {
  return `${fmtNumber(s / 3600, locale, 1, 1)} h`;
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtDay(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(new Date(ms));
}

export function fmtTime(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', second: '2-digit' }).format(new Date(ms));
}

export function parseNumber(s: string): number | null {
  const t = s.trim().replace(/[’'\s]/g, '').replace(',', '.');
  if (!t || !/^-?\d+(\.\d+)?$/.test(t)) return null;
  return Number(t);
}

export function stateTone(p: Phase): 'ok' | 'warn' | 'error' | 'info' | '' {
  switch (p) {
    case 'printing': case 'starting': return 'info';
    case 'paused': case 'busy': return 'warn';
    case 'error': case 'offline': return 'error';
    case 'idle': case 'finished': return 'ok';
    default: return '';
  }
}

export const startable = (p: Printer) => p.phase === 'idle' || p.phase === 'finished' || p.phase === 'cancelled';
export const active = (p: Printer) => p.phase === 'printing' || p.phase === 'paused' || p.phase === 'starting';

export function heater(hs: Heater[] | undefined | null, id: string) {
  return hs?.find((h) => h.id === id) ?? null;
}

export type TempCheck = { ok: true; confirm: boolean } | { ok: false; reason: 'invalid' | 'above'; limit?: number };
export function checkTarget(v: number | null, lim: Limit): TempCheck {
  if (v == null || !Number.isFinite(v) || v < 0) return { ok: false, reason: 'invalid' };
  if (v > lim.max) return { ok: false, reason: 'above', limit: lim.max };
  return { ok: true, confirm: v > lim.confirm_above };
}

export function clampTarget(v: number, lim: Limit) {
  return Math.max(0, Math.min(lim.max, Math.round(v)));
}

export interface Series { id: string; kind: 'actual' | 'target'; points: string }
export function chartSeries(samples: Sample[], w: number, h: number, yMax: number, ids: string[], now: number, minutes: number): Series[] {
  const t0 = now - minutes * 60_000;
  const x = (t: number) => ((t - t0) / (minutes * 60_000)) * w;
  const y = (v: number) => h - (Math.min(v, yMax) / yMax) * h;
  const out: Series[] = [];
  for (const id of ids) {
    for (const kind of ['actual', 'target'] as const) {
      const pts = samples
        .filter((s) => s.at >= t0)
        .map((s) => ({ at: s.at, v: heater(s.heaters, id)?.[kind] }))
        .filter((p): p is { at: number; v: number } => typeof p.v === 'number')
        .map((p) => `${x(p.at).toFixed(1)},${y(p.v).toFixed(1)}`);
      if (pts.length) out.push({ id, kind, points: pts.join(' ') });
    }
  }
  return out;
}

export function matchesMaterial(fileMaterial: string | null | undefined, spoolMaterial: string | null | undefined) {
  if (!fileMaterial || !spoolMaterial) return null;
  const norm = (s: string) => s.split(';')[0].trim().toUpperCase().replace(/[\s_-]+/g, '');
  return norm(fileMaterial) === norm(spoolMaterial);
}
