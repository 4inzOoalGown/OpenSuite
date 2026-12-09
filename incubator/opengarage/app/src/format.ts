import type { Currency } from './api';

export type Lang = 'en' | 'de';

const GROUP: Record<Lang, string> = { en: ',', de: '’' };

export function fmtNum(v: number | null | undefined, decimals: number, lang: Lang): string {
  if (v == null || !Number.isFinite(v)) return '–';
  const s = Math.abs(v).toFixed(decimals);
  const [int, frac] = s.split('.');
  const g = int.replace(/\B(?=(\d{3})+(?!\d))/g, GROUP[lang]);
  const neg = v < 0 && /[1-9]/.test(s);
  return `${neg ? '-' : ''}${g}${frac ? `.${frac}` : ''}`;
}

export const fmtInt = (v: number | null | undefined, lang: Lang) => fmtNum(v, 0, lang);
export const fmtKm = (v: number | null | undefined, lang: Lang) => (v == null ? '–' : `${fmtNum(v, 0, lang)} km`);

export function fmtMoney(minor: number | null | undefined, cur: Currency | null | undefined, lang: Lang): string {
  if (minor == null || !cur) return '–';
  return `${cur} ${fmtNum(minor / 100, 2, lang)}`;
}

export function fmtQty(milli: number | null | undefined, unit: string, lang: Lang): string {
  if (milli == null) return '–';
  return `${fmtNum(milli / 1000, 2, lang)} ${unit === 'kwh' ? 'kWh' : 'l'}`;
}

export function fmtDate(iso: string | null | undefined, lang: Lang): string {
  if (!iso) return '–';
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (!m) return iso;
  return lang === 'de' ? `${m[3]}.${m[2]}.${m[1]}` : `${m[3]}/${m[2]}/${m[1]}`;
}

export function fmtMonth(key: string, lang: Lang): string {
  const m = /^(\d{4})-(\d{2})$/.exec(key);
  if (!m) return key;
  return lang === 'de' ? `${m[2]}.${m[1]}` : `${m[2]}/${m[1]}`;
}

export function fmtBytes(n: number, lang: Lang): string {
  if (n < 1024) return `${n} B`;
  const u = ['KiB', 'MiB', 'GiB'];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
  return `${fmtNum(v, v >= 100 ? 0 : 1, lang)} ${u[i]}`;
}

export const datePlaceholder = (lang: Lang) => (lang === 'de' ? 'TT.MM.JJJJ' : 'DD/MM/YYYY');

const daysIn = (y: number, m: number) => new Date(Date.UTC(y, m, 0)).getUTCDate();

export function parseDate(s: string): string | null {
  const t = s.trim();
  let y: number, mo: number, d: number;
  let m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(t);
  if (m) { y = +m[1]; mo = +m[2]; d = +m[3]; } else {
    m = /^(\d{1,2})[./](\d{1,2})[./](\d{4})$/.exec(t);
    if (!m) return null;
    d = +m[1]; mo = +m[2]; y = +m[3];
  }
  if (y < 1800 || y > 9999 || mo < 1 || mo > 12 || d < 1 || d > daysIn(y, mo)) return null;
  return `${y}-${String(mo).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
}

function clean(s: string): string {
  return s.trim().replace(/['’\s_ ]/g, '');
}

function parseFixed(s: string, places: number): number | null {
  let t = clean(s);
  if (!t) return null;
  const neg = t.startsWith('-');
  if (neg) t = t.slice(1);
  t = t.replace(',', '.');
  const m = /^(\d*)(?:\.(\d*))?$/.exec(t);
  if (!m || (!m[1] && !m[2]) || (m[2] ?? '').length > places) return null;
  const v = Number(m[1] || '0') * 10 ** places + Number((m[2] ?? '').padEnd(places, '0') || '0');
  if (!Number.isSafeInteger(v)) return null;
  return neg ? -v : v;
}

export const parseAmount = (s: string) => parseFixed(s, 2);
export const parseMilli = (s: string) => parseFixed(s, 3);

export function parseIntStrict(s: string): number | null {
  const t = clean(s);
  if (!/^-?\d+$/.test(t)) return null;
  const v = Number(t);
  return Number.isSafeInteger(v) ? v : null;
}

export function amountInput(minor: number | null | undefined): string {
  if (minor == null) return '';
  const neg = minor < 0 ? '-' : '';
  const a = Math.abs(minor);
  return `${neg}${Math.floor(a / 100)}.${String(a % 100).padStart(2, '0')}`;
}

export function milliInput(milli: number | null | undefined): string {
  if (milli == null) return '';
  const s = (milli / 1000).toFixed(3);
  return s.replace(/\.?0+$/, '');
}

export function todayIso(now = new Date()): string {
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
}

export function shortHash(h: string): string {
  return h.length > 16 ? `${h.slice(0, 12)}…` : h;
}
