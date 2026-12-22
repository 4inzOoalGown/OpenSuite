import type { Seg, SegStatus } from './api';

export type Locale = 'de-CH' | 'en-GB';
export type View = 'translate' | 'documents' | 'batch' | 'history' | 'terms' | 'dicts' | 'engines' | 'settings';
export const VIEWS: View[] = ['translate', 'documents', 'batch', 'history', 'terms', 'dicts', 'engines', 'settings'];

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

const UNITS = ['B', 'KiB', 'MiB', 'GiB'];
export function fmtBytes(b: number, locale: Locale) {
  let v = b;
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) { v /= 1024; i++; }
  return i === 0 ? `${fmtNumber(b, locale)} B` : `${fmtNumber(v, locale, 1, 1)} ${UNITS[i]}`;
}

export function fmtDate(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function fmtDay(ms: number, locale: Locale) {
  return new Intl.DateTimeFormat(locale, { day: '2-digit', month: '2-digit', year: 'numeric' }).format(new Date(ms));
}

export function fmtPercent(done: number, total: number, locale: Locale) {
  if (!total) return '–';
  return `${fmtNumber(Math.floor((done * 100) / total), locale)} %`;
}

export type Part = { text: string; kind: 'fixed' | 'target' | 'untranslated'; n?: number };

export function renderParts(source: string, segs: Seg[]): Part[] {
  const src = source.replace(/\r\n/g, '\n');
  const out: Part[] = [];
  let pos = 0;
  let i = 0;
  while (i < segs.length) {
    const unit = segs[i].unit;
    let j = i;
    let unitText = '';
    while (j < segs.length && segs[j].unit === unit) { unitText += segs[j].lead + segs[j].source + segs[j].trail; j++; }
    const at = src.indexOf(unitText, pos);
    if (at > pos) out.push({ text: src.slice(pos, at), kind: 'fixed' });
    if (at >= 0) pos = at + unitText.length;
    for (const s of segs.slice(i, j)) {
      if (s.lead) out.push({ text: s.lead, kind: 'fixed' });
      const done = s.status !== 'new' && s.target !== '';
      out.push({ text: done ? s.target : s.source, kind: done ? 'target' : 'untranslated', n: s.n });
      if (s.trail) out.push({ text: s.trail, kind: 'fixed' });
    }
    i = j;
  }
  if (pos < src.length) out.push({ text: src.slice(pos), kind: 'fixed' });
  return out;
}

export type SegFilter = 'all' | 'open' | 'draft' | 'translated' | 'approved' | 'issues';
export const SEG_FILTERS: SegFilter[] = ['all', 'open', 'draft', 'translated', 'approved', 'issues'];

export function filterSegs(segs: Seg[], f: SegFilter, q: string): Seg[] {
  const needle = q.trim().toLowerCase();
  return segs.filter((s) => {
    if (f === 'open' && s.status !== 'new') return false;
    if (f === 'draft' && s.status !== 'draft') return false;
    if (f === 'translated' && s.status !== 'translated') return false;
    if (f === 'approved' && s.status !== 'approved') return false;
    if (f === 'issues' && s.issues.length === 0) return false;
    return !needle || s.source.toLowerCase().includes(needle) || s.target.toLowerCase().includes(needle);
  });
}

export function counts(segs: Seg[]) {
  const c: Record<SegStatus, number> = { new: 0, draft: 0, translated: 0, approved: 0 };
  for (const s of segs) c[s.status]++;
  return { ...c, total: segs.length, issues: segs.filter((s) => s.issues.length > 0).length };
}

export function tagsOf(s: string): string[] {
  return [...s.matchAll(/⟦\d+⟧/g)].map((m) => m[0]);
}

export type Mark = { text: string; term?: { target: string; note: string; ok: boolean }; tag?: boolean };

export function markSource(source: string, hits: { source: string; target: string; note: string; in_target: boolean }[]): Mark[] {
  const ranges: { s: number; e: number; h?: (typeof hits)[number] }[] = [];
  const low = source.toLowerCase();
  for (const h of [...hits].sort((a, b) => b.source.length - a.source.length)) {
    const term = h.source.toLowerCase();
    if (!term) continue;
    let at = low.indexOf(term);
    while (at >= 0) {
      const e = at + term.length;
      if (!ranges.some((r) => at < r.e && e > r.s)) ranges.push({ s: at, e, h });
      at = low.indexOf(term, e);
    }
  }
  for (const m of source.matchAll(/⟦\d+⟧/g)) {
    const s = m.index ?? 0;
    const e = s + m[0].length;
    if (!ranges.some((r) => s < r.e && e > r.s)) ranges.push({ s, e });
  }
  ranges.sort((a, b) => a.s - b.s);
  const out: Mark[] = [];
  let pos = 0;
  for (const r of ranges) {
    if (r.s > pos) out.push({ text: source.slice(pos, r.s) });
    const text = source.slice(r.s, r.e);
    out.push(r.h ? { text, term: { target: r.h.target, note: r.h.note, ok: r.h.in_target } } : { text, tag: true });
    pos = r.e;
  }
  if (pos < source.length) out.push({ text: source.slice(pos) });
  return out;
}

export function baseName(p: string) {
  const parts = p.split(/[\\/]/);
  return parts[parts.length - 1] || p;
}

export function linesToPaths(s: string): string[] {
  return [...new Set(s.split(/\r?\n/).map((x) => x.trim()).filter(Boolean))];
}

const CJK = /[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]/;

export function splitPoints(s: string): number[] {
  const out: number[] = [];
  const tags = [...s.matchAll(/⟦\d+⟧/g)].map((m) => [m.index ?? 0, (m.index ?? 0) + m[0].length]);
  const first = s.length - s.trimStart().length;
  const last = s.trimEnd().length;
  for (let i = first + 1; i < last; i++) {
    if (/\s/.test(s[i]) || tags.some(([a, b]) => i > a && i < b)) continue;
    if (/\s/.test(s[i - 1]) || (CJK.test(s[i]) && CJK.test(s[i - 1]))) out.push(i);
  }
  return out;
}

export function nearestSplit(s: string, points: number[], ratio: number): number {
  const at = s.length * ratio;
  const score = (p: number) => Math.abs(p - at) + (/[.!?;:。！？]$/.test(s.slice(0, p).trimEnd().replace(/⟦\d+⟧$/, '')) ? 0 : s.length / 2);
  return points.reduce((a, b) => (score(b) < score(a) ? b : a), points[0] ?? 0);
}

export const codePoints = (s: string, at: number) => [...s.slice(0, at)].length;

export function canJoin(segs: Seg[], n: number): boolean {
  const i = segs.findIndex((s) => s.n === n);
  return i >= 0 && i + 1 < segs.length && segs[i].unit === segs[i + 1].unit;
}
