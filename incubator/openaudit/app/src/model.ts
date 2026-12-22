import type { AcceptView, Category, Comparison, DepFinding, Finding, Op, Severity, Software, Status, Text } from './api';

export type Locale = 'de-CH' | 'en-GB';
export type View = 'overview' | 'findings' | 'software' | 'dependencies' | 'baselines' | 'history';
export const VIEWS: View[] = ['overview', 'findings', 'software', 'dependencies', 'baselines', 'history'];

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
export const fmtScore = (n: number, locale: Locale) => fmtNumber(n, locale, 1, 1);

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtDay(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(new Date(ms));
}

export function fmtIsoDay(day: string, locale: Locale) {
  const [y, m, d] = day.split('-');
  return locale === 'de-CH' ? `${d}.${m}.${y}` : `${d}/${m}/${y}`;
}

const isoDay = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

export function untilLimits(now: Date) {
  const max = new Date(now.getFullYear() + 1, now.getMonth(), now.getDate());
  if (max.getMonth() !== now.getMonth()) max.setDate(0);
  return { min: isoDay(now), max: isoDay(max), initial: isoDay(new Date(now.getFullYear(), now.getMonth(), now.getDate() + 90)) };
}

export const TODO_MAX = 5;

export const isAccepted = (f: Finding, acc: AcceptView | null) => f.status === 'fail' && !!acc?.items.some((i) => i.state === 'active' && i.rule === f.rule && i.check === f.check);

export function todoList(findings: Finding[], acc: AcceptView | null) {
  const fails = findings.filter((f) => f.status === 'fail' && !isAccepted(f, acc));
  const open = findings.filter((f) => f.status === 'unknown' || f.status === 'needs_admin');
  const items = [...fails, ...open.filter((f) => f.op !== 'info')].slice(0, TODO_MAX);
  return { items, moreFails: Math.max(0, fails.length - TODO_MAX), notChecked: open.length };
}

export function sinceCounts(cmp: Comparison) {
  const own = cmp.changes.filter((x) => !x.key.startsWith('dep:'));
  return {
    fixed: own.filter((x) => x.kind === 'fixed').length,
    new: own.filter((x) => x.kind === 'new').length,
    lost: own.filter((x) => x.before === 'fail' && (x.after === 'unknown' || x.after === 'needs_admin')).length,
  };
}

export function fmtMs(ms: number, locale: Locale) {
  if (ms < 1000) return `${fmtCount(ms, locale)} ms`;
  return `${fmtNumber(ms / 1000, locale, 1, 1)} s`;
}

export function txt(t: Text | undefined | null, lang: string) {
  if (!t) return '';
  return lang === 'de' && t.de ? t.de : t.en;
}

export function valueText(v: unknown, op?: Op, locale: Locale = 'en-GB'): string {
  if (v === null || v === undefined) return '–';
  if (op === 'max_age_days' && typeof v === 'number' && v > 1e11) return fmtDate(v, locale);
  if (typeof v === 'string') return v === '' ? '""' : v;
  if (typeof v === 'number') return Number.isInteger(v) ? String(v) : fmtNumber(v, locale, 0, 2);
  if (typeof v === 'boolean') return String(v);
  if (Array.isArray(v)) {
    if (!v.length) return '[]';
    return v.map((x) => {
      if (x && typeof x === 'object' && 'port' in x) {
        const o = x as { address?: string; port: number; process?: string };
        return `${o.address ?? ''}:${o.port}${o.process ? ` (${o.process})` : ''}`;
      }
      return typeof x === 'string' ? x : JSON.stringify(x);
    }).join(', ');
  }
  if (typeof v === 'object' && v && 'name' in v && typeof (v as { name: unknown }).name === 'string') return (v as { name: string }).name;
  return JSON.stringify(v);
}

export function expectedText(op: Op, v: unknown, locale: Locale) {
  if (op === 'info' || op === 'empty') return '';
  if (op === 'range' && Array.isArray(v) && v.length === 2) return `${valueText(v[0], undefined, locale)} … ${valueText(v[1], undefined, locale)}`;
  return valueText(v, undefined, locale);
}

export const STATUS_ORDER: Record<Status, number> = { fail: 0, needs_admin: 1, unknown: 2, info: 3, pass: 4, not_applicable: 5 };
export const SEV_ORDER: Record<Severity, number> = { critical: 0, high: 1, medium: 2, low: 3, info: 4 };

export interface FindingFilter { q: string; status: Status | '' | 'open'; severity: Severity | ''; category: Category | ''; lang: string }

export function filterFindings(list: Finding[], f: FindingFilter) {
  const q = f.q.trim().toLowerCase();
  return list.filter((x) => {
    if (f.status === 'open' && !(x.status === 'fail' || x.status === 'unknown' || x.status === 'needs_admin')) return false;
    if (f.status && f.status !== 'open' && x.status !== f.status) return false;
    if (f.severity && x.severity !== f.severity) return false;
    if (f.category && x.category !== f.category) return false;
    if (!q) return true;
    const hay = [x.rule, x.check, x.title.en, x.title.de ?? '', x.source, valueText(x.value), x.reason ?? '', txt(x.rationale, f.lang)].join('\n').toLowerCase();
    return q.split(/\s+/).every((w) => hay.includes(w));
  });
}

export type SortKey = 'priority' | 'severity' | 'status' | 'rule' | 'title' | 'category';
export type Sort = { key: SortKey; dir: 1 | -1 };

export function nextSort<K extends string>(s: { key: K; dir: 1 | -1 }, k: K): { key: K; dir: 1 | -1 } {
  return s.key === k ? { key: k, dir: (s.dir === 1 ? -1 : 1) as 1 | -1 } : { key: k, dir: 1 };
}

const prio = (f: Finding) => f.risk?.score ?? -1;

export function sortFindings(list: Finding[], s: Sort, lang: string) {
  const base = (a: Finding, b: Finding) => prio(b) - prio(a) || STATUS_ORDER[a.status] - STATUS_ORDER[b.status] || SEV_ORDER[a.severity] - SEV_ORDER[b.severity] || a.rule.localeCompare(b.rule);
  const cmp: Record<SortKey, (a: Finding, b: Finding) => number> = {
    priority: base,
    severity: (a, b) => SEV_ORDER[a.severity] - SEV_ORDER[b.severity],
    status: (a, b) => STATUS_ORDER[a.status] - STATUS_ORDER[b.status],
    rule: (a, b) => a.rule.localeCompare(b.rule),
    title: (a, b) => txt(a.title, lang).localeCompare(txt(b.title, lang), lang),
    category: (a, b) => a.category.localeCompare(b.category),
  };
  return [...list].sort((a, b) => s.dir * cmp[s.key](a, b) || base(a, b));
}

export function sortDeps(list: DepFinding[]) {
  return [...list].sort((a, b) => b.risk.score - a.risk.score || SEV_ORDER[a.severity] - SEV_ORDER[b.severity] || a.package.localeCompare(b.package) || a.advisory.localeCompare(b.advisory));
}

export type SwSortKey = 'name' | 'version' | 'publisher' | 'source';
export function filterSoftware(list: Software[], q: string, s: { key: SwSortKey; dir: 1 | -1 }) {
  const w = q.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const f = w.length ? list.filter((x) => { const h = `${x.name} ${x.version} ${x.publisher} ${x.arch}`.toLowerCase(); return w.every((y) => h.includes(y)); }) : list;
  return [...f].sort((a, b) => s.dir * (a[s.key] ?? '').localeCompare(b[s.key] ?? '', undefined, { numeric: true, sensitivity: 'base' }));
}

export function parseExpected(text: string): unknown {
  const t = text.trim();
  if (t === '') return null;
  try { return JSON.parse(t); } catch { return t; }
}

export function formatExpected(v: unknown) {
  if (v === null || v === undefined) return '';
  if (typeof v === 'string') return /^[\d[{"-]|^(true|false|null)$/.test(v) ? JSON.stringify(v) : v;
  return JSON.stringify(v);
}

export function categoryCounts(list: Finding[]) {
  const m = new Map<Category, Record<'fail' | 'pass' | 'open' | 'other', number>>();
  for (const f of list) {
    const c = m.get(f.category) ?? { fail: 0, pass: 0, open: 0, other: 0 };
    if (f.status === 'fail') c.fail++;
    else if (f.status === 'pass') c.pass++;
    else if (f.status === 'unknown' || f.status === 'needs_admin') c.open++;
    else c.other++;
    m.set(f.category, c);
  }
  return m;
}

export function isEditable(el: Element | null) {
  if (!el) return false;
  const tag = el.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || (el as HTMLElement).isContentEditable;
}
