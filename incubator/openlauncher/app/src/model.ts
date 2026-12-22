import type { Game, Offset, StoreId, Unit } from './api';

export type Locale = 'de-CH' | 'en-GB';
export type View = 'all' | 'favourites' | 'recent' | 'manual' | `store:${StoreId}` | `tag:${string}` | 'stores' | 'stats';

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

export function fmtDuration(ms: number) {
  const m = Math.floor(ms / 60000);
  if (ms > 0 && m === 0) return '< 1 min';
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`;
}

export function fmtTick(ms: number) {
  if (ms === 0) return '0';
  return ms % 3_600_000 === 0 ? `${ms / 3_600_000} h` : fmtDuration(ms);
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtDay(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(new Date(ms));
}

export function fmtTime(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtBucket(date: string, unit: Unit, locale: Locale, long: boolean) {
  const [y, m, d] = date.split('-').map(Number);
  if (unit === 'year') return String(y);
  const f: Intl.DateTimeFormatOptions = unit === 'month' ? (long ? { month: 'long', year: 'numeric' } : { month: 'short', year: '2-digit' })
    : long ? { weekday: 'short', day: '2-digit', month: '2-digit', year: 'numeric' } : { day: '2-digit', month: '2-digit' };
  return new Intl.DateTimeFormat(locale, f).format(new Date(y, m - 1, d, 12));
}

const STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 180, 240, 360, 720];
export function barTicks(maxMs: number): { max: number; ticks: number[] } {
  const min = maxMs / 60000;
  let step = STEPS.find((x) => min / x <= 4);
  if (!step) { step = 1440; while (min / step > 4) step *= 2; }
  const n = Math.max(1, Math.ceil(min / step));
  return { max: n * step * 60000, ticks: Array.from({ length: n + 1 }, (_, i) => i * step * 60000) };
}

const DAY = 86_400_000;
const systemOffset = (ms: number) => -new Date(ms).getTimezoneOffset();
export function localOffsets(now: number, offset = systemOffset): Offset[] {
  let at = Date.UTC(2000, 0, 1);
  let minutes = Math.round(offset(at));
  const out: Offset[] = [{ from: at, minutes }];
  while (at < now + 2 * DAY) {
    const next = at + 7 * DAY;
    const m = Math.round(offset(next));
    if (m !== minutes) {
      let [lo, hi] = [at, next];
      while (hi - lo > 60000) {
        const mid = lo + Math.floor((hi - lo) / 120000) * 60000;
        if (Math.round(offset(mid)) === minutes) lo = mid; else hi = mid;
      }
      out.push({ from: hi, minutes: m });
      minutes = m;
    }
    at = next;
  }
  return out;
}

export function shownSize(g: Pick<Game, 'size' | 'reported_size'>): { bytes: number; source: 'computed' | 'reported' } | null {
  if (g.size) return { bytes: g.size.bytes, source: 'computed' };
  if (g.reported_size != null) return { bytes: g.reported_size, source: 'reported' };
  return null;
}

export type SortKey = 'name' | 'store' | 'size' | 'last_played' | 'play_ms';
export type Sort = { key: SortKey; dir: 1 | -1 };

const coll = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

export function matches(g: Game, q: string) {
  const s = q.trim().toLowerCase();
  if (!s) return true;
  return [g.name, g.id, g.store, g.install_dir ?? '', ...g.tags].some((x) => x.toLowerCase().includes(s));
}

export function inView(g: Game, view: View) {
  if (view === 'all' || view === 'stores' || view === 'stats') return true;
  if (view === 'favourites') return g.favourite;
  if (view === 'recent') return g.last_played != null;
  if (view === 'manual') return g.store === 'manual';
  if (view.startsWith('store:')) return g.store === view.slice(6);
  if (view.startsWith('tag:')) {
    const t = view.slice(4).toLowerCase();
    return g.tags.some((x) => x.toLowerCase() === t);
  }
  return true;
}

export interface Filter { q: string; view: View; store: StoreId | ''; tag: string }

export function filterGames(list: Game[], f: Filter) {
  const tag = f.tag.toLowerCase();
  return list.filter((g) => inView(g, f.view) && matches(g, f.q) && (!f.store || g.store === f.store) && (!tag || g.tags.some((x) => x.toLowerCase() === tag)));
}

export function sortGames(list: Game[], s: Sort): Game[] {
  const v = (g: Game): string | number => {
    switch (s.key) {
      case 'size': return shownSize(g)?.bytes ?? -1;
      case 'last_played': return g.last_played ?? -1;
      case 'play_ms': return g.play_ms;
      case 'store': return g.store;
      default: return g.name;
    }
  };
  return [...list].sort((a, b) => {
    const x = v(a);
    const y = v(b);
    const r = typeof x === 'number' && typeof y === 'number' ? x - y : coll.compare(String(x), String(y));
    return (r || coll.compare(a.name, b.name) || a.key.localeCompare(b.key)) * s.dir;
  });
}

export function nextSort(cur: Sort, key: SortKey): Sort {
  return cur.key === key ? { key, dir: cur.dir === 1 ? -1 : 1 } : { key, dir: key === 'name' || key === 'store' ? 1 : -1 };
}

export function parseTags(s: string) {
  const out: string[] = [];
  for (const t of s.split(',').map((x) => x.trim()).filter(Boolean)) if (!out.some((x) => x.toLowerCase() === t.toLowerCase())) out.push(t);
  return out;
}

export function isEditable(el: Element | null) {
  if (!el) return false;
  const tag = el.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || (el as HTMLElement).isContentEditable;
}

export function basename(p: string) {
  return p.split(/[\\/]/).filter(Boolean).pop() ?? p;
}

export function linesToList(s: string) {
  return s.split(/\r?\n/).map((x) => x.trim()).filter(Boolean);
}
