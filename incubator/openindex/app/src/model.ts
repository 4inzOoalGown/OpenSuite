import type { Cite, Span } from './api';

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

const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
export function fmtBytes(b: number, locale: Locale) {
  let v = b;
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) { v /= 1024; i++; }
  if (i === 0) return `${fmtNumber(b, locale)} B`;
  return `${fmtNumber(v, locale, 1, 1)} ${UNITS[i]}`;
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtDay(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(new Date(ms));
}

export function dayStart(iso: string): number | null {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(iso)) return null;
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(y, m - 1, d).getTime();
}

export function dayEnd(iso: string): number | null {
  const s = dayStart(iso);
  return s == null ? null : s + 86_400_000;
}

export type CiteWords = { page: string; sheet: string; slide: string; line: string; row: string; paragraph: string; whole: string; chapter: string; notes: string; attachment: string };

export function citeText(c: Cite, w: CiteWords): string {
  const place = c.kind === 'page' ? `${w.page} ${c.label}` : c.kind === 'slide' ? `${w.slide} ${c.label}` : c.kind === 'sheet' && c.label ? `${w.sheet} ‘${c.label}’`
    : c.kind === 'chapter' ? `${w.chapter} ${c.label}` : c.kind === 'notes' ? `${w.notes} ${c.label}` : c.kind === 'attachment' ? `${w.attachment} ‘${c.label}’` : '';
  const unit = c.unit && c.line != null ? `${w[c.unit as 'line' | 'row' | 'paragraph'] ?? c.unit} ${c.line}` : '';
  if (place && unit) return `${place}, ${unit}`;
  return place || unit || w.whole;
}

export function segLabel(kind: string, label: string, n: number, base: number, w: CiteWords): string {
  if (kind === 'page') return `${w.page} ${label}`;
  if (kind === 'slide') return `${w.slide} ${label}`;
  if (kind === 'sheet') return label ? `${w.sheet} ‘${label}’${base > 1 ? ` (${w.row} ${base})` : ''}` : `${w.row} ${base}`;
  if (kind === 'chapter') return `${w.chapter} ${label}`;
  if (kind === 'notes') return `${w.notes} ${label}`;
  if (kind === 'attachment') return `${w.attachment} ‘${label}’`;
  return label ? `${w.line} ${label}` : `${n}`;
}

export function splitMark(text: string, mark: [number, number] | null): [string, string, string] {
  if (!mark) return [text, '', ''];
  const [a, b] = mark;
  return [text.slice(0, a), text.slice(a, b), text.slice(b)];
}

export function snippetText(s: Span[]) {
  return s.map((x) => x.text).join('');
}

export function lines(s: string): string[] {
  return s.replace(/\r\n/g, '\n').split('\n').map((x) => x.trim()).filter(Boolean);
}

export function pct(done: number, total: number) {
  return total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 0;
}
