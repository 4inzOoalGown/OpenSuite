import { PART, defaults, type PVal } from './parts.ts';
import type { Analysis, Diagnostic, El, Netlist } from './engine/types.ts';
import type { Breadboard } from './breadboard.ts';

export const GRID = 10;
export type Rot = 0 | 1 | 2 | 3;
export interface Part { id: string; type: string; name: string; x: number; y: number; rot: Rot; flip: boolean; p: Record<string, PVal> }
export interface Wire { id: string; x1: number; y1: number; x2: number; y2: number }
export interface AnalysisCfg { mode: 'op' | 'ac' | 'tran'; tran: { tstop: number; tstep: number; uic: boolean }; ac: { fstart: number; fstop: number; ppd: number } }
export interface Probe { id: string; x: number; y: number; ref?: { x: number; y: number }; color: string; label: string }
export interface Project { v: 1; name: string; parts: Part[]; wires: Wire[]; an: AnalysisCfg; probes: Probe[]; bb?: Breadboard }

export const DEFAULT_AN: AnalysisCfg = { mode: 'op', tran: { tstop: 10e-3, tstep: 10e-6, uic: false }, ac: { fstart: 10, fstop: 100e3, ppd: 50 } };
export const emptyProject = (name = 'Neue Schaltung'): Project => ({ v: 1, name, parts: [], wires: [], an: structuredClone(DEFAULT_AN), probes: [] });

let seq = 0;
export const uid = (p = 'x') => `${p}${Date.now().toString(36)}${(seq++).toString(36)}`;

export function newPart(type: string, x: number, y: number, existing: Part[]): Part {
  const d = PART[type];
  return { id: uid('p'), type, name: nextName(d.prefix, existing), x, y, rot: 0, flip: false, p: defaults(d) };
}

export function nextName(prefix: string, parts: Part[]): string {
  if (prefix === 'GND' || prefix === 'NL') return prefix;
  const used = new Set(parts.map((p) => p.name));
  let i = 1;
  while (used.has(prefix + i)) i++;
  return prefix + i;
}

export function xform(part: Pick<Part, 'x' | 'y' | 'rot' | 'flip'>, x: number, y: number): [number, number] {
  let px = part.flip ? -x : x, py = y;
  for (let r = 0; r < part.rot; r++) [px, py] = [-py, px];
  return [part.x + px, part.y + py];
}

export function pinPoints(part: Part): [number, number][] {
  const d = PART[part.type];
  return d ? d.pins.map((p) => xform(part, p.x, p.y)) : [];
}

export const key = (x: number, y: number) => `${Math.round(x)},${Math.round(y)}`;
export const snap = (v: number) => Math.round(v / GRID) * GRID;

function onSegment(w: Wire, x: number, y: number): number | null {
  const dx = w.x2 - w.x1, dy = w.y2 - w.y1, l2 = dx * dx + dy * dy;
  if (l2 === 0) return x === w.x1 && y === w.y1 ? 0 : null;
  const t = ((x - w.x1) * dx + (y - w.y1) * dy) / l2;
  if (t < -1e-9 || t > 1 + 1e-9) return null;
  const cx = w.x1 + t * dx, cy = w.y1 + t * dy;
  return Math.hypot(cx - x, cy - y) < 0.5 ? t : null;
}

export interface Segment { wire: string; a: string; b: string; ax: number; ay: number; bx: number; by: number }
export interface Conn {
  netOf: Map<string, string>;
  pinNets: Map<string, string[]>;
  segments: Segment[];
  netlist: Netlist;
  elOwner: Map<string, { part: string; pins: (number | null)[] }>;
  diags: Diagnostic[];
  hubs: Map<string, string[]>;
  junctions: [number, number][];
  netPoints: Map<string, string[]>;
}

class UF {
  p = new Map<string, string>();
  find(a: string): string { let r = this.p.get(a) ?? a; if (r !== a) { r = this.find(r); this.p.set(a, r); } return r; }
  union(a: string, b: string) { const x = this.find(a), y = this.find(b); if (x !== y) this.p.set(x, y); }
}

export function connect(pr: Project): Conn {
  const uf = new UF();
  const pts = new Map<string, [number, number]>();
  const degree = new Map<string, number>();
  const bump = (k: string) => degree.set(k, (degree.get(k) || 0) + 1);
  const pinPts = new Map<string, [number, number][]>();
  for (const p of pr.parts) {
    const pp = pinPoints(p);
    pinPts.set(p.id, pp);
    for (const [x, y] of pp) { const k = key(x, y); pts.set(k, [x, y]); uf.find(k); bump(k); }
  }
  for (const w of pr.wires) for (const [x, y] of [[w.x1, w.y1], [w.x2, w.y2]]) { const k = key(x, y); pts.set(k, [x, y]); uf.find(k); bump(k); }
  const segments: Segment[] = [];
  for (const w of pr.wires) {
    const on: { t: number; k: string; x: number; y: number }[] = [];
    for (const [k, [x, y]] of pts) { const t = onSegment(w, x, y); if (t !== null) on.push({ t, k, x, y }); }
    on.sort((a, b) => a.t - b.t);
    for (let i = 0; i + 1 < on.length; i++) {
      const a = on[i], b = on[i + 1];
      if (a.k === b.k) continue;
      uf.union(a.k, b.k);
      segments.push({ wire: w.id, a: a.k, b: b.k, ax: a.x, ay: a.y, bx: b.x, by: b.y });
      if (i > 0) bump(a.k);
    }
  }
  const hubs = new Map<string, string[]>();
  const hubOf = (name: string) => (/^(0|gnd)$/i.test(name.trim()) ? 'HUB:0' : 'HUB:' + name.trim());
  for (const p of pr.parts) {
    if (p.type !== 'gnd' && p.type !== 'label') continue;
    const [x, y] = pinPts.get(p.id)![0], k = key(x, y);
    const h = p.type === 'gnd' ? 'HUB:0' : hubOf(String(p.p.net || ''));
    uf.union(k, h);
    (hubs.get(h) || hubs.set(h, []).get(h)!).push(k);
  }
  const rootName = new Map<string, string>();
  if (hubs.has('HUB:0')) rootName.set(uf.find('HUB:0'), '0');
  for (const h of hubs.keys()) if (h !== 'HUB:0') { const r = uf.find(h); if (!rootName.has(r)) rootName.set(r, h.slice(4).replace(/\s+/g, '_')); }
  const roots = new Map<string, [number, number]>();
  for (const [k, [x, y]] of pts) {
    const r = uf.find(k);
    if (rootName.has(r)) continue;
    const cur = roots.get(r);
    if (!cur || x < cur[0] || (x === cur[0] && y < cur[1])) roots.set(r, [x, y]);
  }
  const ordered = [...roots.entries()].sort((a, b) => a[1][0] - b[1][0] || a[1][1] - b[1][1]);
  ordered.forEach(([r], i) => rootName.set(r, `N${i + 1}`));
  const netOf = new Map<string, string>(), netPoints = new Map<string, string[]>();
  for (const k of pts.keys()) { const n = rootName.get(uf.find(k))!; netOf.set(k, n); (netPoints.get(n) || netPoints.set(n, []).get(n)!).push(k); }

  const diags: Diagnostic[] = [];
  const els: El[] = [];
  const pinNets = new Map<string, string[]>();
  const elOwner = new Map<string, { part: string; pins: (number | null)[] }>();
  const names = new Set<string>();
  for (const p of pr.parts) {
    const d = PART[p.type];
    if (!d) { diags.push({ level: 'error', code: 'unknownpart', text: `Unbekanntes Bauteil „${p.type}“ (${p.name}).`, elements: [p.name] }); continue; }
    const nets = pinPts.get(p.id)!.map(([x, y]) => netOf.get(key(x, y))!);
    pinNets.set(p.id, nets);
    if (!d.build) continue;
    if (names.has(p.name)) diags.push({ level: 'error', code: 'dupname', text: `Bauteilname ${p.name} ist doppelt vergeben.`, elements: [p.name] });
    names.add(p.name);
    let built: El[];
    try { built = d.build(p.p, p.name, { live: p.p }); }
    catch (e: any) { diags.push({ level: 'error', code: 'model', text: `${p.name}: ${String(e?.message || e)}`, elements: [p.name] }); continue; }
    for (const el of built) {
      const pins: (number | null)[] = [];
      const n = el.n.map((t) => {
        if (t.startsWith('p') && /^p\d+$/.test(t)) { const i = +t.slice(1); pins.push(i); return nets[i]; }
        pins.push(null);
        return `${p.name}:${t.slice(2)}`;
      });
      els.push({ ...el, n } as El);
      elOwner.set(el.name, { part: p.id, pins });
    }
  }
  const junctions: [number, number][] = [];
  for (const [k, n] of degree) if (n >= 3) junctions.push(pts.get(k)!);
  return { netOf, pinNets, segments, netlist: { title: pr.name, els }, elOwner, diags, hubs, junctions, netPoints };
}

export function analysisOf(cfg: AnalysisCfg): Analysis {
  if (cfg.mode === 'ac') return { kind: 'ac', ...cfg.ac };
  if (cfg.mode === 'tran') return { kind: 'tran', ...cfg.tran };
  return { kind: 'op' };
}

export function pinCurrents(conn: Conn, elCurrents: (name: string) => number[] | undefined): Map<string, number[]> {
  const out = new Map<string, number[]>();
  for (const [el, own] of conn.elOwner) {
    const i = elCurrents(el);
    if (!i) continue;
    const arr = out.get(own.part) || out.set(own.part, new Array(conn.pinNets.get(own.part)!.length).fill(0)).get(own.part)!;
    own.pins.forEach((p, k) => { if (p !== null) arr[p] += i[k]; });
  }
  return out;
}

export function segmentCurrents(pr: Project, conn: Conn, pinI: Map<string, number[]>): Float64Array {
  const inj = new Map<string, number>();
  for (const p of pr.parts) {
    const i = pinI.get(p.id);
    if (!i) continue;
    pinPoints(p).forEach(([x, y], k) => { const kk = key(x, y); inj.set(kk, (inj.get(kk) || 0) - i[k]); });
  }
  const adj = new Map<string, { to: string; seg: number; dir: 1 | -1 }[]>();
  const link = (a: string, b: string, seg: number) => {
    (adj.get(a) || adj.set(a, []).get(a)!).push({ to: b, seg, dir: 1 });
    (adj.get(b) || adj.set(b, []).get(b)!).push({ to: a, seg, dir: -1 });
  };
  conn.segments.forEach((s, i) => link(s.a, s.b, i));
  for (const [h, ks] of conn.hubs) for (const k of ks) link(k, h, -1);
  const cur = new Float64Array(conn.segments.length);
  const seen = new Set<string>();
  const sub = (n: string): number => {
    seen.add(n);
    let s = inj.get(n) || 0;
    for (const e of adj.get(n) || []) {
      if (seen.has(e.to)) continue;
      const below = sub(e.to);
      if (e.seg >= 0) cur[e.seg] = -e.dir * below;
      s += below;
    }
    return s;
  };
  const starts = [...conn.hubs.keys(), ...adj.keys()];
  for (const s of starts) if (!seen.has(s)) sub(s);
  return cur;
}
