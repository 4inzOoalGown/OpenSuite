import type { Doc, DocStatus, Word } from './api';

export type Locale = 'de-CH' | 'en-GB';

const nf = new Map<number, Intl.NumberFormat>();

export function fmtNumber(n: number, locale: Locale, digits = 0): string {
  let f = nf.get(digits);
  if (!f) {
    f = new Intl.NumberFormat('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
    nf.set(digits, f);
  }
  const s = f.format(n);
  return locale === 'de-CH' ? s.replace(/,/g, '’') : s;
}

export const fmtCount = (n: number, locale: Locale) => fmtNumber(n, locale);

export function fmtConf(c: number | null | undefined, locale: Locale): string {
  return c == null ? '–' : fmtNumber(c, locale, 1);
}

export function fmtDate(ms: number, locale: Locale): string {
  const d = new Date(ms);
  const day = new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(d);
  const time = new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', hour12: false }).format(d);
  return `${day} ${time}`;
}

export function fmtBytes(n: number, locale: Locale): string {
  const units = ['B', 'KiB', 'MiB', 'GiB'];
  let v = n;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return `${fmtNumber(v, locale, i === 0 ? 0 : 1)} ${units[i]}`;
}

export function fmtMs(ms: number | null | undefined, locale: Locale): string {
  if (ms == null) return '–';
  if (ms < 1000) return `${fmtNumber(ms, locale)} ms`;
  if (ms < 60_000) return `${fmtNumber(ms / 1000, locale, 1)} s`;
  const m = Math.floor(ms / 60_000);
  return `${m} min ${Math.round((ms % 60_000) / 1000)} s`;
}

export const ACTIVE: DocStatus[] = ['queued', 'running'];

export function filterDocs(docs: Doc[], q: string, status: string, textHits?: Set<number> | null): Doc[] {
  const s = q.trim().toLowerCase();
  return docs.filter((d) => (!status || d.status === status) && (!s || d.name.toLowerCase().includes(s) || d.path.toLowerCase().includes(s) || !!textHits?.has(d.id)));
}

export function confLevel(conf: number, threshold: number): 'low' | 'mid' | 'ok' {
  if (conf < threshold) return 'low';
  if (conf < Math.min(100, threshold + 20)) return 'mid';
  return 'ok';
}

export function nextLow(words: Word[], from: number | null, dir: 1 | -1): number | null {
  const low = words.filter((w) => w.low).map((w) => w.id);
  if (!low.length) return null;
  if (from == null) return dir === 1 ? low[0] : low[low.length - 1];
  const after = dir === 1 ? low.find((i) => i > from) : [...low].reverse().find((i) => i < from);
  return after ?? (dir === 1 ? low[0] : low[low.length - 1]);
}

export function wordBox(w: Word, view: 'original' | 'aligned' | 'ocr'): { points: string; x: number; y: number; w: number; h: number } {
  if (view === 'original') {
    const xs = w.quad.map((p) => p[0]);
    const ys = w.quad.map((p) => p[1]);
    const x = Math.min(...xs);
    const y = Math.min(...ys);
    return { points: w.quad.map((p) => p.join(',')).join(' '), x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y };
  }
  const [x0, y0, x1, y1] = w.bbox;
  return { points: `${x0},${y0} ${x1},${y0} ${x1},${y1} ${x0},${y1}`, x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

export function isEditable(el: Element | null): boolean {
  if (!el) return false;
  const t = el.tagName;
  return t === 'INPUT' || t === 'TEXTAREA' || t === 'SELECT' || (el as HTMLElement).isContentEditable;
}

export function splitPaths(s: string): string[] {
  return s.split(/\r?\n/).map((x) => x.trim().replace(/^"(.*)"$/, '$1')).filter(Boolean);
}

export function langLabel(code: string, lang: 'en' | 'de'): string {
  const names: Record<string, [string, string]> = {
    eng: ['English', 'Englisch'], deu: ['German', 'Deutsch'], fra: ['French', 'Französisch'], ita: ['Italian', 'Italienisch'],
    spa: ['Spanish', 'Spanisch'], nld: ['Dutch', 'Niederländisch'], por: ['Portuguese', 'Portugiesisch'], pol: ['Polish', 'Polnisch'],
    deu_frak: ['German Fraktur', 'Deutsch Fraktur'], deu_latf: ['German Fraktur', 'Deutsch Fraktur'], rus: ['Russian', 'Russisch'],
  };
  const n = names[code];
  return n ? `${n[lang === 'de' ? 1 : 0]} (${code})` : code;
}

export const PSM = [1, 3, 4, 5, 6, 7, 11, 12, 13] as const;
