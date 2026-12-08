import { connect, key, pinCurrents, segmentCurrents, type Conn, type Part, type Project } from './model.ts';
import type { AcResult, Analysis, OpResult, Result, TranResult } from './engine/types.ts';

export interface Sim { res: Result; conn: Conn; an: Analysis; ms: number; stamp: number; pr: Project }

export function netAt(conn: Conn, x: number, y: number): string | undefined {
  const n = conn.netOf.get(key(x, y));
  if (n) return n;
  for (const s of conn.segments) {
    const dx = s.bx - s.ax, dy = s.by - s.ay, l2 = dx * dx + dy * dy;
    if (!l2) continue;
    const t = ((x - s.ax) * dx + (y - s.ay) * dy) / l2;
    if (t < 0 || t > 1) continue;
    if (Math.hypot(s.ax + t * dx - x, s.ay + t * dy - y) < 0.5) return conn.netOf.get(s.a);
  }
  return undefined;
}

export const isOp = (r: Result | undefined): r is OpResult => !!r && r.ok && r.kind === 'op';
export const isTran = (r: Result | undefined): r is TranResult => !!r && r.ok && r.kind === 'tran';
export const isAc = (r: Result | undefined): r is AcResult => !!r && r.ok && r.kind === 'ac';

export function nodeV(sim: Sim | null, net: string | undefined, idx: number): number | undefined {
  if (!sim || net === undefined) return undefined;
  const r = sim.res;
  if (isOp(r)) return r.nodes[net];
  if (isTran(r)) return r.nodes[net]?.[Math.min(idx, r.t.length - 1)];
  if (isAc(r)) return r.op.nodes[net];
  return undefined;
}

export function nodeSeries(sim: Sim | null, net: string | undefined): Float64Array | undefined {
  if (!sim || net === undefined || !isTran(sim.res)) return undefined;
  return sim.res.nodes[net];
}

export function elCurrentsAt(sim: Sim, idx: number): (name: string) => number[] | undefined {
  const r = sim.res;
  if (isOp(r)) return (n) => r.els[n]?.i;
  if (isAc(r)) return (n) => r.op.els[n]?.i;
  if (isTran(r)) { const k = Math.min(idx, r.t.length - 1); return (n) => r.els[n]?.i.map((a) => a[k]); }
  return () => undefined;
}

export function wireFlow(sim: Sim | null, idx: number): Float64Array | null {
  if (!sim || !sim.res.ok) return null;
  return segmentCurrents(sim.pr, sim.conn, pinCurrents(sim.conn, elCurrentsAt(sim, idx)));
}

export interface PartReading { v?: number; i?: number; p?: number; extra: [string, string][] }

export function partSeries(sim: Sim, part: Part): { v?: Float64Array; i?: Float64Array; p?: Float64Array } {
  const r = sim.res;
  if (!isTran(r)) return {};
  const nets = sim.conn.pinNets.get(part.id);
  if (!nets) return {};
  const n = r.t.length;
  const v = new Float64Array(n), i = new Float64Array(n), p = new Float64Array(n);
  const a = r.nodes[nets[0]], b = nets[1] !== undefined ? r.nodes[nets[1]] : undefined;
  for (let k = 0; k < n; k++) v[k] = (a?.[k] ?? 0) - (b?.[k] ?? 0);
  for (const [el, own] of sim.conn.elOwner) {
    if (own.part !== part.id) continue;
    const e = r.els[el];
    if (!e) continue;
    own.pins.forEach((pi, t) => { if (pi === 0) for (let k = 0; k < n; k++) i[k] += e.i[t][k]; });
    for (let k = 0; k < n; k++) p[k] += e.p[k];
  }
  return { v, i, p };
}

export function partOp(sim: Sim, part: Part, idx: number): { v: number[]; i: number[]; p: number; state: Record<string, any> } | null {
  const nets = sim.conn.pinNets.get(part.id);
  if (!nets || !sim.res.ok) return null;
  const v = nets.map((n) => nodeV(sim, n, idx) ?? NaN);
  const cur = elCurrentsAt(sim, idx);
  const i = nets.map(() => 0);
  let p = 0;
  const state: Record<string, any> = {};
  const r = sim.res;
  for (const [el, own] of sim.conn.elOwner) {
    if (own.part !== part.id) continue;
    const ii = cur(el);
    if (!ii) continue;
    own.pins.forEach((pi, t) => { if (pi !== null) i[pi] += ii[t]; });
    if (isOp(r)) { p += r.els[el]?.p ?? 0; Object.assign(state, r.els[el]?.state || {}); }
    if (isAc(r)) { p += r.op.els[el]?.p ?? 0; Object.assign(state, r.op.els[el]?.state || {}); }
    if (isTran(r)) p += r.els[el]?.p[Math.min(idx, r.t.length - 1)] ?? 0;
  }
  return { v, i, p, state };
}

export function partPhasor(sim: Sim, part: Part, fi: number): { v: [number, number]; i: [number, number] } | null {
  const r = sim.res;
  if (!isAc(r)) return null;
  const nets = sim.conn.pinNets.get(part.id);
  if (!nets) return null;
  const a = r.nodes[nets[0]], b = nets[1] !== undefined ? r.nodes[nets[1]] : undefined;
  const v: [number, number] = [(a?.re[fi] ?? 0) - (b?.re[fi] ?? 0), (a?.im[fi] ?? 0) - (b?.im[fi] ?? 0)];
  const i: [number, number] = [0, 0];
  for (const [el, own] of sim.conn.elOwner) {
    if (own.part !== part.id) continue;
    const e = r.els[el];
    if (!e) continue;
    own.pins.forEach((pi, t) => { if (pi === 0) { i[0] += e.re[t][fi]; i[1] += e.im[t][fi]; } });
  }
  return { v, i };
}

export function ohmmeter(pr: Project, plus: string, minus: string) {
  const zeroed: Project = { ...pr, parts: pr.parts.map((p) => {
    if (['vdc', 'vac', 'fgen', 'psu', 'battery'].includes(p.type)) return { ...p, type: p.type === 'battery' ? 'R' : 'ammeter', p: p.type === 'battery' ? { r: p.p.ri } : {} };
    if (p.type === 'idc') return { ...p, type: 'voltmeter', p: { ri: 1e15 } };
    return p;
  }) };
  const nl = connect(zeroed).netlist;
  const hasGnd = nl.els.some((e) => e.n.includes('0'));
  const ren = (n: string) => (!hasGnd && n === minus ? '0' : n);
  const els = nl.els.map((e) => ({ ...e, n: e.n.map(ren) }) as typeof e);
  const nodes = new Set(els.flatMap((e) => e.n as string[]));
  nodes.add(ren(plus));
  for (const n of nodes) if (n !== '0') els.push({ t: 'R', name: `__leak_${n}`, n: [n, '0'], r: 1e12 });
  els.push({ t: 'I', name: '__Ohm', n: [ren(minus), ren(plus)], src: { dc: 1e-3 } });
  return { nl: { title: 'Ohmmeter', els }, plus: ren(plus), minus: ren(minus) };
}

export function partState(sim: Sim | null, part: Part, idx: number): { on?: boolean; blown?: boolean; cc?: boolean; rpm?: number; glow?: number } {
  const out: { on?: boolean; blown?: boolean; cc?: boolean; rpm?: number; glow?: number } = {};
  if (part.type === 'switch') out.on = !!part.p.on;
  if (!sim || !sim.res.ok) return out;
  const r = sim.res;
  const els = [...sim.conn.elOwner].filter(([, o]) => o.part === part.id).map(([n]) => n);
  if (isTran(r)) {
    const k = Math.min(idx, r.t.length - 1), t = r.t[k];
    for (const ev of r.events) if (ev.t <= t && ev.el && els.includes(ev.el) && ev.set) Object.assign(out, ev.set);
    for (const n of els) { const rpm = r.els[n]?.rpm; if (rpm) out.rpm = rpm[k]; }
  } else {
    const op = isOp(r) ? r : isAc(r) ? r.op : null;
    for (const n of els) Object.assign(out, op?.els[n]?.state || {});
  }
  if (part.type === 'switch') out.on = !!part.p.on;
  if (part.type === 'LED' || part.type === 'lamp') {
    const o = partOp(sim, part, idx);
    if (o) out.glow = part.type === 'LED' ? Math.max(0, o.i[0]) / Number(part.p.imax || 0.02) : Math.abs(o.p) / Number(part.p.pn || 1);
  }
  return out;
}

export function geomKey(pr: Project): string {
  return pr.parts.map((p) => `${p.id}:${p.type}:${p.x},${p.y},${p.rot},${p.flip ? 1 : 0}:${p.type === 'label' ? p.p.net : ''}`).join('|') + '#' + pr.wires.map((w) => `${w.x1},${w.y1},${w.x2},${w.y2}`).join('|');
}
