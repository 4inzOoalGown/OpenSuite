import type { Article, Currency, Movement } from './api';

export type Locale = 'de-CH' | 'en-GB';

const nf = new Map<string, Intl.NumberFormat>();
function numberFormat(min: number, max: number, sign = false) {
  const k = `${min}|${max}|${sign}`;
  let f = nf.get(k);
  if (!f) {
    f = new Intl.NumberFormat('en-US', { minimumFractionDigits: min, maximumFractionDigits: max, signDisplay: sign ? 'exceptZero' : 'auto' });
    nf.set(k, f);
  }
  return { format: (n: number) => f.format(n) };
}

export function fmtNumber(n: number, locale: Locale, min: number, max: number, sign = false) {
  const s = numberFormat(min, max, sign).format(n);
  return locale === 'de-CH' ? s.replace(/,/g, '’') : s;
}

export const fmtQty = (n: number, locale: Locale) => fmtNumber(n, locale, 0, 3);
export const fmtDelta = (n: number, locale: Locale) => fmtNumber(n, locale, 0, 3, true).replace('-', '−');
export const fmtMoney = (n: number, cur: Currency | string, locale: Locale) => `${cur} ${fmtNumber(n, locale, 2, 2)}`;
export const fmtCount = (n: number, locale: Locale) => fmtNumber(n, locale, 0, 0);

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtDay(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(new Date(ms));
}

export function isQty(s: string, allowNegative = false) {
  const t = s.trim().replace(/['’\s]/g, '');
  const re = allowNegative ? /^[-+]?(\d+([.,]\d{1,3})?|[.,]\d{1,3})$/ : /^\+?(\d+([.,]\d{1,3})?|[.,]\d{1,3})$/;
  return re.test(t);
}

export function parseQty(s: string): number {
  return Number(s.trim().replace(/['’\s]/g, '').replace(',', '.'));
}

export function isMoney(s: string) {
  return s.trim() === '' || /^(\d+([.,]\d{1,2})?|[.,]\d{1,2})$/.test(s.trim().replace(/['’\s]/g, ''));
}

export const shortfall = (a: Pick<Article, 'min_stock' | 'stock'>) => Math.max(0, Math.round((a.min_stock - a.stock) * 1000) / 1000);

export type SortKey = 'number' | 'name' | 'category' | 'location' | 'stock' | 'min_stock' | 'price' | 'supplier' | 'shortfall';
export type Sort = { key: SortKey; dir: 1 | -1 };

const coll = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

export function sortArticles(list: Article[], s: Sort): Article[] {
  const v = (a: Article): string | number => {
    switch (s.key) {
      case 'stock': return a.stock;
      case 'min_stock': return a.min_stock;
      case 'price': return a.price ?? -1;
      case 'shortfall': return shortfall(a);
      case 'location': return `${a.location ?? ''} ${a.bin}`;
      case 'supplier': return a.supplier ?? '';
      default: return a[s.key];
    }
  };
  return [...list].sort((a, b) => {
    const x = v(a);
    const y = v(b);
    const r = typeof x === 'number' && typeof y === 'number' ? x - y : coll.compare(String(x), String(y));
    return (r || coll.compare(a.number, b.number)) * s.dir;
  });
}

export function nextSort(cur: Sort, key: SortKey): Sort {
  return cur.key === key ? { key, dir: cur.dir === 1 ? -1 : 1 } : { key, dir: key === 'shortfall' ? -1 : 1 };
}

export function place(a: Pick<Article, 'location' | 'bin'>) {
  return [a.location, a.bin].filter(Boolean).join(' / ');
}

export function stockValue(a: Pick<Article, 'stock' | 'price'>) {
  return a.price == null ? null : Math.round(a.stock * a.price * 100) / 100;
}

export function moveSides(m: Pick<Movement, 'from' | 'to'>) {
  return { from: m.from ?? '', to: m.to ?? '' };
}

export class ScanBuffer {
  private buf = '';
  private last = 0;
  constructor(private maxGap = 60, private minLength = 3) {}
  key(k: string, at: number): string | null {
    if (k === 'Enter') {
      const code = this.buf;
      this.buf = '';
      return code.length >= this.minLength ? code : null;
    }
    if (k.length !== 1) {
      if (k !== 'Shift') this.buf = '';
      return null;
    }
    if (at - this.last > this.maxGap) this.buf = '';
    this.last = at;
    this.buf += k;
    return null;
  }
  reset() { this.buf = ''; }
}

export function isEditable(el: Element | null) {
  if (!el) return false;
  const tag = el.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || (el as HTMLElement).isContentEditable;
}

export function svgDataUrl(svg: string) {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

export function basename(p: string) {
  const s = p.replace(/[\\/]+$/, '');
  return s.slice(Math.max(s.lastIndexOf('/'), s.lastIndexOf('\\')) + 1) || p;
}
