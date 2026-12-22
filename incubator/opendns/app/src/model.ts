export type Locale = 'de-CH' | 'en-GB';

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

export const fmtCount = (n: number | null | undefined, locale: Locale) => (n == null ? '–' : fmtNumber(n, locale));

export function fmtPct(part: number, total: number, locale: Locale) {
  if (!total) return '–';
  return `${fmtNumber((100 * part) / total, locale, 1, 1)} %`;
}

export function fmtMs(ms: number | null | undefined, locale: Locale) {
  if (ms == null) return '–';
  return `${fmtNumber(ms, locale, ms < 10 ? 2 : 1, ms < 10 ? 2 : 1)} ms`;
}

const UNITS = ['B', 'KiB', 'MiB', 'GiB'];
export function fmtBytes(b: number | null | undefined, locale: Locale) {
  if (b == null) return '–';
  let v = b;
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) { v /= 1024; i++; }
  if (i === 0) return `${fmtNumber(b, locale)} B`;
  return `${fmtNumber(v, locale, 1, 1)} ${UNITS[i]}`;
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtTime(ms: number, locale: Locale, seconds = false) {
  return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', ...(seconds ? { second: '2-digit' } : {}) }).format(new Date(ms));
}

export function fmtDay(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(new Date(ms));
}

export function fmtLogTime(ms: number, now: number, locale: Locale) {
  const same = new Date(ms).toDateString() === new Date(now).toDateString();
  return same ? fmtTime(ms, locale, true) : `${fmtDay(ms, locale)} ${fmtTime(ms, locale, true)}`;
}

export function fmtUptime(ms: number) {
  const m = Math.floor(ms / 60000);
  if (m < 1) return '< 1 min';
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  if (h < 48) return `${h} h ${String(m % 60).padStart(2, '0')} min`;
  return `${Math.floor(h / 24)} d ${h % 24} h`;
}

export function fmtLeft(ms: number) {
  const s = Math.max(0, Math.ceil(ms / 1000));
  const two = (n: number) => String(n).padStart(2, '0');
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

export function slug(s: string, taken: string[]) {
  const base = s.toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40) || 'item';
  let id = base;
  for (let i = 2; taken.includes(id); i++) id = `${base}-${i}`;
  return id;
}

export function linesToList(s: string) {
  return s.split(/[\r\n,]+/).map((x) => x.trim()).filter(Boolean);
}

export function move<T>(list: T[], i: number, d: number): T[] {
  const j = i + d;
  if (j < 0 || j >= list.length) return list;
  const out = [...list];
  [out[i], out[j]] = [out[j], out[i]];
  return out;
}

export function isEditable(el: Element | null) {
  if (!el) return false;
  const tag = el.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || (el as HTMLElement).isContentEditable;
}

export function cacheHitRate(hits: number, misses: number, locale: Locale) {
  return fmtPct(hits, hits + misses, locale);
}

export function chartTicks(n: number, max: number) {
  if (max <= 0) return [0];
  const raw = max / n;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = Math.max(1, [1, 2, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? raw);
  const out: number[] = [];
  for (let v = 0; v <= max + step * 0.001; v += step) out.push(Math.round(v));
  if (out[out.length - 1] < max) out.push(out[out.length - 1] + step);
  return out;
}

export function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}
