import type { Article, CountLine, Currency, Movement } from './api';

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

export function gtinCheckDigit(body: string): number {
  let sum = 0;
  for (let i = 0; i < body.length; i++) {
    const d = body.charCodeAt(body.length - 1 - i) - 48;
    sum += i % 2 === 0 ? d * 3 : d;
  }
  return (10 - (sum % 10)) % 10;
}

export type GtinState = { state: 'empty' } | { state: 'ok'; code: string } | { state: 'format'; length: number } | { state: 'check'; got: number; expected: number };

export function checkGtin(input: string): GtinState {
  const s = input.replace(/[\s-]/g, '');
  if (!s) return { state: 'empty' };
  if (!/^\d+$/.test(s) || (s.length !== 8 && s.length !== 13)) return { state: 'format', length: s.length };
  const expected = gtinCheckDigit(s.slice(0, -1));
  const got = Number(s[s.length - 1]);
  return got === expected ? { state: 'ok', code: s } : { state: 'check', got, expected };
}

export type OrderStatus = 'draft' | 'ordered' | 'partial' | 'received' | 'cancelled';
export const ORDER_STATUSES: OrderStatus[] = ['draft', 'ordered', 'partial', 'received', 'cancelled'];
export type OrderAction = 'edit' | 'order' | 'receive' | 'cancel';

export function orderAllows(s: OrderStatus, a: OrderAction): boolean {
  if (s === 'draft') return a === 'edit' || a === 'order' || a === 'cancel';
  if (s === 'ordered' || s === 'partial') return a === 'receive' || a === 'cancel';
  return false;
}

export const isOpenOrder = (s: OrderStatus) => s === 'ordered' || s === 'partial';

export function overReceipt(line: { qty: number; received: number }, add: number) {
  return Math.max(0, Math.round((line.received + add - line.qty) * 1000) / 1000);
}

export function dayInput(ms: number) {
  const d = new Date(ms);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

export function dayStart(s: string): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(s);
  if (!m) return null;
  const d = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  return d.getFullYear() === Number(m[1]) && d.getMonth() === Number(m[2]) - 1 && d.getDate() === Number(m[3]) ? d.getTime() : null;
}

export function dayEnd(s: string): number | null {
  const start = dayStart(s);
  if (start == null) return null;
  const d = new Date(start);
  d.setDate(d.getDate() + 1);
  return d.getTime();
}

export type Preset = 'month' | 'lastMonth' | 'd30' | 'year';
export function presetRange(p: Preset, now: number): { from: string; to: string } {
  const d = new Date(now);
  const y = d.getFullYear();
  const m = d.getMonth();
  if (p === 'month') return { from: dayInput(new Date(y, m, 1).getTime()), to: dayInput(now) };
  if (p === 'lastMonth') return { from: dayInput(new Date(y, m - 1, 1).getTime()), to: dayInput(new Date(y, m, 0).getTime()) };
  if (p === 'year') return { from: dayInput(new Date(y, 0, 1).getTime()), to: dayInput(now) };
  const f = new Date(y, m, d.getDate() - 29);
  return { from: dayInput(f.getTime()), to: dayInput(now) };
}

export const fmtMm = (n: number, locale: Locale) => `${fmtNumber(n, locale, 0, 2)} mm`;

export function sheetCount(perPage: number, labels: number, skip: number) {
  if (labels <= 0) return 0;
  return Math.ceil((labels + Math.min(skip, Math.max(0, perPage - 1))) / Math.max(1, perPage));
}

export function fmtBytes(n: number, locale: Locale) {
  if (n < 1024) return `${fmtCount(n, locale)} B`;
  if (n < 1024 * 1024) return `${fmtNumber(n / 1024, locale, 0, 1)} KB`;
  return `${fmtNumber(n / 1048576, locale, 0, 1)} MB`;
}

type Counted = Pick<CountLine, 'counted' | 'difference' | 'value' | 'currency' | 'confirmed' | 'state'>;
export function countSummary(lines: Counted[]) {
  const s = { uncounted: 0, differences: 0, confirmed: 0, value: {} as Record<string, number>, confirmedValue: {} as Record<string, number> };
  const add = (m: Record<string, number>, l: Counted) => { if (l.value != null) m[l.currency] = Math.round(((m[l.currency] ?? 0) + l.value) * 100) / 100; };
  for (const l of lines) {
    if (l.counted == null) s.uncounted++;
    if (!l.difference) continue;
    s.differences++;
    add(s.value, l);
    if (l.confirmed || l.state === 'booked') { s.confirmed++; add(s.confirmedValue, l); }
  }
  return s;
}

export function countPlace(lines: Pick<CountLine, 'article_id' | 'location_id'>[], a: Pick<Article, 'id' | 'location_id'>, chosen: number | null): number | null {
  if (chosen != null) return chosen;
  const at = lines.filter((l) => l.article_id === a.id);
  return at.length === 1 ? at[0].location_id : at.length ? null : a.location_id;
}
