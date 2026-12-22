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

export const fmtCount = (n: number, locale: Locale) => fmtNumber(n, locale);

const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
export function fmtBytes(b: number, locale: Locale) {
  let v = b;
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) { v /= 1024; i++; }
  if (i === 0) return `${fmtNumber(b, locale)} B`;
  return `${fmtNumber(v, locale, 1, 1)} ${UNITS[i]}`;
}

export const fmtRate = (bytesPerSec: number, locale: Locale) => `${fmtBytes(Math.round(bytesPerSec), locale)}/s`;

export function rate(bytes: number, ms: number) {
  return ms > 0 ? (bytes * 1000) / ms : 0;
}

export function fmtDuration(ms: number, locale: Locale) {
  if (ms < 1000) return `${fmtNumber(ms, locale)} ms`;
  const s = ms / 1000;
  if (s < 60) return `${fmtNumber(s, locale, 1, 1)} s`;
  const m = Math.floor(s / 60);
  return `${m} min ${String(Math.round(s % 60)).padStart(2, '0')} s`;
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtDateSec(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' }).format(new Date(ms));
}

export function fmtTime(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', second: '2-digit' }).format(new Date(ms));
}

export const shortId = (id: string) => id.slice(0, 7);

export function groupId(id: string) {
  return (id.replace(/[\s-]/g, '').toUpperCase().match(/.{1,4}/g) ?? []).join('-');
}

export function validId(s: string) {
  const c = s.replace(/[\s-]/g, '').toUpperCase();
  return /^[A-Z2-7]{52}$/.test(c);
}

export function lines(s: string) {
  return s.split('\n').map((x) => x.trim()).filter(Boolean);
}

export function isEditable(el: Element | null) {
  if (!el) return false;
  const tag = el.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || (el as HTMLElement).isContentEditable;
}

export type SortDir = 1 | -1;
export function sortBy<T>(rows: T[], key: (r: T) => string | number, dir: SortDir) {
  return [...rows].sort((a, b) => {
    const x = key(a);
    const y = key(b);
    const c = typeof x === 'number' && typeof y === 'number' ? x - y : String(x).localeCompare(String(y), undefined, { numeric: true, sensitivity: 'base' });
    return c * dir;
  });
}

export function splitPath(p: string) {
  const i = p.lastIndexOf('/');
  return i < 0 ? { dir: '', name: p } : { dir: p.slice(0, i), name: p.slice(i + 1) };
}
