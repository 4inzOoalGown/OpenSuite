// Prüfungstrainer: Fragensammlung (ZIP mit fragen.json + Bildern) und Lernstand.
// Die Sammlung selbst ist privat und nicht Teil von OpenSuite; sie wird vom Benutzer geladen
// und lokal in der IndexedDB gespeichert.

export interface PItem {
  id: string; kind: 'schriftlich' | 'muendlich'; series: string; pos: string; nr: number;
  topic: string; lz: string; points: number; qText: string; aText: string; qImgs: string[]; aImgs: string[];
}
export interface PPos { id: string; name: string; minutes: number; points: number }
export interface Pack { version: number; title: string; created: string; source: string; positions: PPos[]; items: PItem[] }

/** Lernstand je Aufgabe: Leitner-Fach 0–5 und Verlauf (Anteil der Punkte 0–1) */
export interface Learn { box: number; seen: number; hist: { t: number; s: number }[] }
export type Progress = Record<string, Learn>;

// ---------- Speicher ----------
let dbp: Promise<IDBDatabase> | null = null;
const db = () => (dbp ??= new Promise((ok, no) => { const r = indexedDB.open('opensuite-trainer', 1); r.onupgradeneeded = () => r.result.createObjectStore('kv'); r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); }));
const tx = async <T,>(mode: IDBTransactionMode, f: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> => { const d = await db(); return new Promise((ok, no) => { const q = f(d.transaction('kv', mode).objectStore('kv')); q.onsuccess = () => ok(q.result); q.onerror = () => no(q.error); }); };
export const savePackBlob = (b: Blob) => tx('readwrite', (s) => s.put(b, 'pack'));
export const loadPackBlob = () => tx<Blob | undefined>('readonly', (s) => s.get('pack'));
export const dropPack = () => tx('readwrite', (s) => s.delete('pack'));

export interface OpenPack { pack: Pack; img: (path: string) => Promise<string> }
export async function openPack(b: Blob): Promise<OpenPack> {
  const { default: JSZip } = await import('jszip');
  const z = await JSZip.loadAsync(b);
  const j = z.file('fragen.json');
  if (!j) throw new Error('Keine Fragensammlung (fragen.json fehlt).');
  const pack = JSON.parse(await j.async('string')) as Pack;
  if (!Array.isArray(pack.items)) throw new Error('Fragensammlung ist beschädigt.');
  const cache = new Map<string, Promise<string>>();
  const img = (path: string) => {
    let p = cache.get(path);
    if (!p) { p = (async () => { const f = z.file(path); return f ? URL.createObjectURL(await f.async('blob')) : ''; })(); cache.set(path, p); }
    return p;
  };
  return { pack, img };
}

// ---------- Lernlogik ----------
export function grade(p: Progress, id: string, score: number): Progress {
  const l = p[id] || { box: 0, seen: 0, hist: [] };
  const box = score >= 0.9 ? Math.min(5, l.box + 1) : score >= 0.5 ? Math.max(1, l.box) : 0;
  return { ...p, [id]: { box, seen: l.seen + 1, hist: [...l.hist, { t: Date.now(), s: score }].slice(-30) } };
}
/** Durchschnitt der letzten Versuche (neuere zählen mehr) */
export function mastery(l?: Learn): number | null {
  if (!l?.hist.length) return null;
  let w = 0, s = 0;
  l.hist.slice(-5).forEach((h, i) => { const k = i + 1; w += k; s += h.s * k; });
  return s / w;
}
/** Nächste Aufgabe: nie gesehene und schwache Aufgaben sowie schwache Themen bevorzugen */
export function pick(items: PItem[], p: Progress, last: string[] = []): PItem | null {
  if (!items.length) return null;
  const topicScore = new Map<string, number[]>();
  for (const it of items) { const m = mastery(p[it.id]); if (m != null) { const k = it.pos + '|' + it.topic; (topicScore.get(k) || topicScore.set(k, []).get(k)!).push(m); } }
  const weights = items.map((it) => {
    if (last.includes(it.id)) return 0.0001;
    const l = p[it.id];
    const tk = topicScore.get(it.pos + '|' + it.topic), tw = tk ? 1.5 - tk.reduce((a, b) => a + b, 0) / tk.length : 1;
    const age = l?.hist.length ? (Date.now() - l.hist[l.hist.length - 1].t) / 864e5 : 30;
    const base = !l ? 4 : (6 - l.box) ** 2 / 4;
    return base * tw * Math.min(3, 0.5 + age / 3);
  });
  let r = Math.random() * weights.reduce((a, b) => a + b, 0);
  for (let i = 0; i < items.length; i++) { r -= weights[i]; if (r <= 0) return items[i]; }
  return items[items.length - 1];
}
/** Note nach QV-Skala: linear, auf halbe Noten gerundet */
export const note = (pts: number, max: number) => (max ? Math.round(((pts / max) * 5 + 1) * 2) / 2 : 0);

export interface TopicStat { key: string; pos: string; topic: string; lz: string; n: number; tries: number; avg: number | null; weak: PItem[] }
export function topicStats(items: PItem[], p: Progress): TopicStat[] {
  const m = new Map<string, TopicStat & { sum: number; cnt: number }>();
  for (const it of items) {
    const key = it.pos + '|' + it.topic;
    const t = m.get(key) || { key, pos: it.pos, topic: it.topic, lz: it.lz, n: 0, tries: 0, avg: null, weak: [], sum: 0, cnt: 0 };
    t.n++;
    const l = p[it.id], ms = mastery(l);
    if (l && ms != null) { t.tries += l.seen; t.sum += ms; t.cnt++; t.avg = t.sum / t.cnt; if (ms < 0.7) t.weak.push(it); }
    m.set(key, t);
  }
  return [...m.values()].sort((a, b) => (a.avg ?? 2) - (b.avg ?? 2));
}
