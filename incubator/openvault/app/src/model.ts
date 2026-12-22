import type { Meta } from './api';

export type Locale = 'de-CH' | 'en-GB';
export type View = 'all' | 'favourites' | 'logins' | 'notes' | 'totp' | 'nofolder' | `folder:${string}` | `tag:${string}` | 'generator' | 'report';

const nf = new Map<string, Intl.NumberFormat>();
export function fmtNumber(n: number, locale: Locale, min = 0, max = 0) {
  const k = `${min}|${max}`;
  let f = nf.get(k);
  if (!f) {
    f = new Intl.NumberFormat('en-US', { minimumFractionDigits: min, maximumFractionDigits: max });
    nf.set(k, f);
  }
  const s = f.format(n);
  return locale === 'de-CH' ? s.replace(/,/g, '’') : s;
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtDay(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(new Date(ms));
}

export function fmtCountdown(ms: number) {
  const s = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

export function groupCode(code: string) {
  if (code.length === 6) return `${code.slice(0, 3)} ${code.slice(3)}`;
  if (code.length === 8) return `${code.slice(0, 4)} ${code.slice(4)}`;
  return code;
}

export function mib(kib: number) {
  return Math.round(kib / 1024);
}

export function hostOf(url: string) {
  const u = url.includes('://') ? url.split('://')[1] : url;
  return u.split(/[/?#]/)[0] ?? '';
}

export function matches(it: Meta, q: string) {
  const s = q.trim().toLowerCase();
  if (!s) return true;
  return [it.title, it.username, it.url, it.folder, ...it.tags].some((x) => x.toLowerCase().includes(s));
}

export function inView(it: Meta, view: View) {
  switch (view) {
    case 'favourites': return it.favourite;
    case 'logins': return it.kind === 'login';
    case 'notes': return it.kind === 'note';
    case 'totp': return it.has_totp;
    case 'nofolder': return it.folder === '';
    default:
      if (view.startsWith('folder:')) return it.folder === view.slice(7);
      if (view.startsWith('tag:')) {
        const t = view.slice(4).toLowerCase();
        return it.tags.some((x) => x.toLowerCase() === t);
      }
      return true;
  }
}

export type SortKey = 'title' | 'username' | 'url' | 'folder' | 'score' | 'updated';
export type Sort = { key: SortKey; dir: 1 | -1 };
const coll = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

export function sortItems(list: Meta[], s: Sort): Meta[] {
  const v = (it: Meta): string | number => {
    switch (s.key) {
      case 'score': return it.score ?? -1;
      case 'updated': return it.updated;
      case 'username': return it.username;
      case 'url': return hostOf(it.url);
      case 'folder': return it.folder;
      default: return it.title;
    }
  };
  return [...list].sort((a, b) => {
    const x = v(a);
    const y = v(b);
    const r = typeof x === 'number' && typeof y === 'number' ? x - y : coll.compare(String(x), String(y));
    return (r || coll.compare(a.title, b.title) || a.id.localeCompare(b.id)) * s.dir;
  });
}

export function nextSort(cur: Sort, key: SortKey): Sort {
  return cur.key === key ? { key, dir: cur.dir === 1 ? -1 : 1 } : { key, dir: key === 'updated' || key === 'score' ? -1 : 1 };
}

export function filterItems(list: Meta[], view: View, q: string) {
  return list.filter((it) => inView(it, view) && matches(it, q));
}

export function parseTags(s: string) {
  const out: string[] = [];
  for (const t of s.split(',').map((x) => x.trim()).filter(Boolean)) if (!out.some((x) => x.toLowerCase() === t.toLowerCase())) out.push(t);
  return out;
}

export function linesToList(s: string) {
  return s.split(/\r?\n/).map((x) => x.trim()).filter(Boolean);
}

export function isEditable(el: Element | null) {
  if (!el) return false;
  const tag = el.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || (el as HTMLElement).isContentEditable;
}

export function scoreClass(score: number | null) {
  if (score == null) return 'ov-s-none';
  return score <= 1 ? 'ov-s-bad' : score === 2 ? 'ov-s-weak' : score === 3 ? 'ov-s-ok' : 'ov-s-good';
}
