import { emptyProject, newPart, pinPoints, uid, type Part, type Project, type Rot } from './model.ts';
import type { PVal } from './parts.ts';
import { isAc, isOp, isTran, partOp, partPhasor, type Sim } from './readings.ts';
import { interp, mean, minMax, rms } from './engine/measure.ts';
import { fmtNum, fmtSI } from './units.ts';

export interface Row { label: string; unit: string; expect: number; steps: string[]; measure: (s: Sim) => number | undefined; tol?: number }
export interface Experiment {
  id: string; title: string; group: 'Gleichstrom' | 'Zeitverhalten' | 'Wechselstrom' | 'Drehstrom' | 'Halbleiter' | 'Steuerung' | 'Beispiel';
  goal: string; theory: string[]; tasks?: string[]; build: () => Project; rows: (pr: Project) => Row[];
}

class B {
  pr: Project;
  constructor(name: string) { this.pr = emptyProject(name); }
  add(type: string, x: number, y: number, p: Record<string, PVal> = {}, rot: Rot = 0, name?: string): Part {
    const part = newPart(type, x, y, this.pr.parts);
    part.rot = rot; part.p = { ...part.p, ...p };
    if (name) part.name = name;
    this.pr.parts.push(part);
    return part;
  }
  pin(part: Part, i: number): [number, number] { return pinPoints(part)[i]; }
  w(...pts: [number, number][]) { for (let i = 0; i + 1 < pts.length; i++) { const [a, b] = [pts[i], pts[i + 1]]; if (a[0] !== b[0] || a[1] !== b[1]) this.pr.wires.push({ id: uid('w'), x1: a[0], y1: a[1], x2: b[0], y2: b[1] }); } }
  gnd(x: number, y: number) { return this.add('gnd', x, y); }
}

const P = (pr: Project, name: string) => pr.parts.find((p) => p.name === name);
const num = (pr: Project, name: string, k: string, def = NaN) => { const p = P(pr, name); return p ? Number(p.p[k]) : def; };
const f = (v: number, u: string) => fmtSI(v, u, 4);
const pv = (s: Sim, name: string) => { const p = P(s.pr, name); return p ? partOp(s, p, Number.MAX_SAFE_INTEGER) : null; };
const vAcross = (s: Sim, name: string) => { const r = pv(s, name); return r ? r.v[0] - r.v[1] : undefined; };
const iInto = (s: Sim, name: string) => pv(s, name)?.i[0];
const tranAt = (s: Sim, name: string, t: number, what: 'v' | 'i') => {
  const r = s.res, p = P(s.pr, name);
  if (!isTran(r) || !p) return undefined;
  const nets = s.conn.pinNets.get(p.id)!;
  if (what === 'v') return interp(r.t, r.nodes[nets[0]], t) - interp(r.t, r.nodes[nets[1]], t);
  for (const [el, own] of s.conn.elOwner) if (own.part === p.id) { const k = own.pins.indexOf(0); if (k >= 0) return interp(r.t, r.els[el].i[k], t); }
  return undefined;
};
const phasor = (s: Sim, name: string, fi = 0) => { const p = P(s.pr, name); return p ? partPhasor(s, p, fi) : null; };
const mag = (z: [number, number]) => Math.hypot(z[0], z[1]);
const deg = (z: [number, number]) => Math.atan2(z[1], z[0]) * 180 / Math.PI;
const okOp = (s: Sim) => isOp(s.res) || isAc(s.res);

export const EXPERIMENTS: Experiment[] = [
  {
    id: 'ohm', title: 'Ohmsches Gesetz', group: 'Gleichstrom',
    goal: 'Zusammenhang zwischen Spannung, Strom und Widerstand messen.',
    theory: ['Der Strom durch einen ohmschen Widerstand ist proportional zur angelegten Spannung: I = U / R.', 'Die umgesetzte Leistung ist P = U · I = I² · R = U² / R.'],
    tasks: ['Spannung von V1 ändern und den Strom beobachten.', 'R1 verdoppeln: was passiert mit I und P?'],
    build: () => { const b = new B('Ohmsches Gesetz'); const v = b.add('vdc', 100, 200, { v: 12 }, 0, 'V1'); const a = b.add('ammeter', 200, 140, {}, 0, 'A1'); const r = b.add('R', 300, 200, { r: 1000 }, 1, 'R1'); b.gnd(100, 270);
      b.w(b.pin(v, 0), [100, 140], b.pin(a, 0)); b.w(b.pin(a, 1), [300, 140], b.pin(r, 0)); b.w(b.pin(r, 1), [300, 250], [100, 250], b.pin(v, 1)); b.w([100, 250], [100, 270]); b.pr.an.mode = 'op'; return b.pr; },
    rows: (pr) => { const U = num(pr, 'V1', 'v'), R = num(pr, 'R1', 'r'); return [
      { label: 'Strom I', unit: 'A', expect: U / R, steps: [`I = U / R = ${f(U, 'V')} / ${f(R, 'Ω')} = ${f(U / R, 'A')}`], measure: (s) => (okOp(s) ? iInto(s, 'A1') : undefined) },
      { label: 'Leistung P', unit: 'W', expect: U * U / R, steps: [`P = U² / R = (${f(U, 'V')})² / ${f(R, 'Ω')} = ${f(U * U / R, 'W')}`], measure: (s) => (okOp(s) ? pv(s, 'R1')?.p : undefined) },
    ]; },
  },
  {
    id: 'reihe-parallel', title: 'Reihen- und Parallelschaltung', group: 'Gleichstrom',
    goal: 'Ersatzwiderstand einer gemischten Schaltung bestimmen und mit der Messung vergleichen.',
    theory: ['Reihenschaltung: R = R₁ + R₂ + …, der Strom ist überall gleich.', 'Parallelschaltung: 1/R = 1/R₂ + 1/R₃, die Spannung ist an allen Zweigen gleich.'],
    build: () => { const b = new B('Reihen- und Parallelschaltung'); const v = b.add('vdc', 100, 200, { v: 10 }, 0, 'V1'); const r1 = b.add('R', 200, 140, { r: 100 }, 0, 'R1'); const r2 = b.add('R', 300, 200, { r: 200 }, 1, 'R2'); const r3 = b.add('R', 400, 200, { r: 300 }, 1, 'R3'); b.gnd(100, 270);
      b.w(b.pin(v, 0), [100, 140], b.pin(r1, 0)); b.w(b.pin(r1, 1), [300, 140], b.pin(r2, 0)); b.w([300, 140], [400, 140], b.pin(r3, 0)); b.w(b.pin(r2, 1), [300, 250]); b.w(b.pin(r3, 1), [400, 250], [300, 250], [100, 250], b.pin(v, 1)); b.w([100, 250], [100, 270]); return b.pr; },
    rows: (pr) => { const U = num(pr, 'V1', 'v'), R1 = num(pr, 'R1', 'r'), R2 = num(pr, 'R2', 'r'), R3 = num(pr, 'R3', 'r'); const Rp = R2 * R3 / (R2 + R3), Rg = R1 + Rp, I = U / Rg; return [
      { label: 'Ersatzwiderstand R_ges', unit: 'Ω', expect: Rg, steps: [`R₂ ∥ R₃ = R₂·R₃ / (R₂ + R₃) = ${f(Rp, 'Ω')}`, `R_ges = R₁ + R₂∥R₃ = ${f(R1, 'Ω')} + ${f(Rp, 'Ω')} = ${f(Rg, 'Ω')}`], measure: (s) => { const i = iInto(s, 'R1'); return okOp(s) && i ? U / i : undefined; } },
      { label: 'Gesamtstrom I', unit: 'A', expect: I, steps: [`I = U / R_ges = ${f(U, 'V')} / ${f(Rg, 'Ω')} = ${f(I, 'A')}`], measure: (s) => (okOp(s) ? iInto(s, 'R1') : undefined) },
      { label: 'Spannung an R₂', unit: 'V', expect: I * Rp, steps: [`U₂ = I · (R₂∥R₃) = ${f(I, 'A')} · ${f(Rp, 'Ω')} = ${f(I * Rp, 'V')}`], measure: (s) => (okOp(s) ? vAcross(s, 'R2') : undefined) },
      { label: 'Strom durch R₃', unit: 'A', expect: I * Rp / R3, steps: [`I₃ = U₂ / R₃ = ${f(I * Rp / R3, 'A')}`], measure: (s) => (okOp(s) ? iInto(s, 'R3') : undefined) },
    ]; },
  },
  {
    id: 'teiler', title: 'Spannungsteiler', group: 'Gleichstrom',
    goal: 'Unbelasteten und belasteten Spannungsteiler vergleichen.',
    theory: ['Unbelastet: U₂ = U · R₂ / (R₁ + R₂).', 'Mit Last R_L liegt R₂ ∥ R_L an Stelle von R₂: die Ausgangsspannung sinkt.'],
    tasks: ['Schalter S1 schliessen, um die Last zuzuschalten.'],
    build: () => { const b = new B('Spannungsteiler'); const v = b.add('vdc', 100, 200, { v: 9 }, 0, 'V1'); const r1 = b.add('R', 200, 140, { r: 10000 }, 0, 'R1'); const r2 = b.add('R', 300, 200, { r: 4700 }, 1, 'R2'); const s = b.add('switch', 370, 140, {}, 0, 'S1'); const rl = b.add('R', 440, 200, { r: 10000 }, 1, 'RL'); const vm = b.add('voltmeter', 300, 330, {}, 0, 'VM1'); b.gnd(100, 270);
      b.w(b.pin(v, 0), [100, 140], b.pin(r1, 0)); b.w(b.pin(r1, 1), [300, 140], b.pin(r2, 0)); b.w([300, 140], b.pin(s, 0)); b.w(b.pin(s, 1), [440, 140], b.pin(rl, 0)); b.w(b.pin(rl, 1), [440, 250], [300, 250], [100, 250], b.pin(v, 1)); b.w(b.pin(r2, 1), [300, 250]); b.w([100, 250], [100, 270]);
      b.w([230, 140], [230, 330], b.pin(vm, 0)); b.w(b.pin(vm, 1), [380, 330], [380, 250]); b.pr.an.mode = 'op'; return b.pr; },
    rows: (pr) => { const U = num(pr, 'V1', 'v'), R1 = num(pr, 'R1', 'r'), R2 = num(pr, 'R2', 'r'), RL = num(pr, 'RL', 'r'), Ri = num(pr, 'VM1', 'ri'); const on = !!P(pr, 'S1')?.p.on;
      const Rx = 1 / (1 / R2 + (on ? 1 / RL : 0) + 1 / Ri), U2 = U * Rx / (R1 + Rx);
      return [{ label: on ? 'U₂ belastet' : 'U₂ unbelastet', unit: 'V', expect: U2, steps: [on ? `R₂ ∥ R_L ∥ R_i = ${f(Rx, 'Ω')}` : `R₂ ∥ R_i(Voltmeter) = ${f(Rx, 'Ω')} (≈ R₂)`, `U₂ = U · R_x / (R₁ + R_x) = ${f(U, 'V')} · ${f(Rx, 'Ω')} / ${f(R1 + Rx, 'Ω')} = ${f(U2, 'V')}`], measure: (s) => (okOp(s) ? vAcross(s, 'VM1') : undefined) }]; },
  },
  {
    id: 'kirchhoff', title: 'Kirchhoffsche Gesetze', group: 'Gleichstrom',
    goal: 'Knoten- und Maschenregel an einer Schaltung mit zwei Quellen prüfen.',
    theory: ['Knotenregel: Die Summe aller zufliessenden Ströme ist null (ΣI = 0).', 'Maschenregel: Die Summe aller Spannungen in einer Masche ist null (ΣU = 0).', 'Knotenpotentialverfahren: (U₁ − U_K)/R₁ + (U₂ − U_K)/R₂ = U_K/R₃.'],
    build: () => { const b = new B('Kirchhoff'); const v1 = b.add('vdc', 100, 200, { v: 10 }, 0, 'V1'); const v2 = b.add('vdc', 500, 200, { v: 5 }, 0, 'V2'); const r1 = b.add('R', 200, 140, { r: 1000 }, 0, 'R1'); const r2 = b.add('R', 400, 140, { r: 2000 }, 0, 'R2'); const r3 = b.add('R', 300, 200, { r: 3000 }, 1, 'R3'); b.gnd(300, 270);
      b.w(b.pin(v1, 0), [100, 140], b.pin(r1, 0)); b.w(b.pin(r1, 1), [300, 140], b.pin(r2, 0)); b.w([300, 140], b.pin(r3, 0)); b.w(b.pin(r2, 1), [500, 140], b.pin(v2, 0)); b.w(b.pin(v1, 1), [100, 250], [500, 250], b.pin(v2, 1)); b.w(b.pin(r3, 1), [300, 250], [300, 270]); return b.pr; },
    rows: (pr) => { const U1 = num(pr, 'V1', 'v'), U2 = num(pr, 'V2', 'v'), R1 = num(pr, 'R1', 'r'), R2 = num(pr, 'R2', 'r'), R3 = num(pr, 'R3', 'r');
      const Uk = (U1 / R1 + U2 / R2) / (1 / R1 + 1 / R2 + 1 / R3);
      return [
        { label: 'Knotenspannung U_K', unit: 'V', expect: Uk, steps: [`U_K · (1/R₁ + 1/R₂ + 1/R₃) = U₁/R₁ + U₂/R₂`, `U_K = (${f(U1 / R1, 'A')} + ${f(U2 / R2, 'A')}) / ${f(1 / R1 + 1 / R2 + 1 / R3, 'S')} = ${f(Uk, 'V')}`], measure: (s) => (okOp(s) ? vAcross(s, 'R3') : undefined) },
        { label: 'I₁ (durch R₁)', unit: 'A', expect: (U1 - Uk) / R1, steps: [`I₁ = (U₁ − U_K) / R₁ = ${f((U1 - Uk) / R1, 'A')}`], measure: (s) => (okOp(s) ? iInto(s, 'R1') : undefined) },
        { label: 'I₂ (durch R₂, von V2 her)', unit: 'A', expect: (U2 - Uk) / R2, steps: [`I₂ = (U₂ − U_K) / R₂ = ${f((U2 - Uk) / R2, 'A')}`], measure: (s) => { const i = iInto(s, 'R2'); return okOp(s) && i !== undefined ? -i : undefined; } },
        { label: 'Knotenregel I₁ + I₂ − I₃', unit: 'A', expect: 0, tol: 1e-9, steps: ['Muss null ergeben.'], measure: (s) => { const a = iInto(s, 'R1'), c = iInto(s, 'R2'), d = iInto(s, 'R3'); return okOp(s) && a !== undefined && c !== undefined && d !== undefined ? a - c - d : undefined; } },
      ]; },
  },
  {
    id: 'rc', title: 'Kondensator laden (RC)', group: 'Zeitverhalten',
    goal: 'Ladekurve eines Kondensators und die Zeitkonstante τ = R·C bestimmen.',
    theory: ['u_C(t) = U · (1 − e^(−t/τ)), τ = R · C.', 'Nach einer Zeitkonstante sind 63,2 % erreicht, nach 5 τ praktisch 100 % (99,3 %).'],
    tasks: ['Im Oszilloskop mit den Cursorn die Zeit bis 63,2 % ablesen.'],
    build: () => { const b = new B('RC-Glied'); const v = b.add('vdc', 100, 200, { v: 10 }, 0, 'V1'); const r = b.add('R', 200, 140, { r: 1000 }, 0, 'R1'); const c = b.add('C', 300, 200, { c: 1e-6, ic: 0 }, 1, 'C1'); b.gnd(100, 270);
      b.w(b.pin(v, 0), [100, 140], b.pin(r, 0)); b.w(b.pin(r, 1), [300, 140], b.pin(c, 0)); b.w(b.pin(c, 1), [300, 250], [100, 250], b.pin(v, 1)); b.w([100, 250], [100, 270]);
      b.pr.an = { ...b.pr.an, mode: 'tran', tran: { tstop: 5e-3, tstep: 5e-6, uic: true } }; b.pr.probes = [{ id: uid('pr'), x: 300, y: 140, color: '#f2c12e', label: 'u_C' }]; return b.pr; },
    rows: (pr) => { const U = num(pr, 'V1', 'v'), R = num(pr, 'R1', 'r'), C = num(pr, 'C1', 'c'), tau = R * C; return [
      { label: 'Zeitkonstante τ', unit: 's', expect: tau, steps: [`τ = R · C = ${f(R, 'Ω')} · ${f(C, 'F')} = ${f(tau, 's')}`], measure: (s) => { const r = s.res; const p = P(s.pr, 'C1'); if (!isTran(r) || !p) return undefined; const n = s.conn.pinNets.get(p.id)!; const y = r.nodes[n[0]]; const target = 0.632121 * U; for (let i = 1; i < r.t.length; i++) if (y[i] >= target) return r.t[i - 1] + (target - y[i - 1]) / (y[i] - y[i - 1]) * (r.t[i] - r.t[i - 1]); return undefined; } },
      { label: 'u_C(τ)', unit: 'V', expect: U * (1 - Math.exp(-1)), steps: [`u_C(τ) = U · (1 − e⁻¹) = ${f(U, 'V')} · 0,632 = ${f(U * (1 - Math.exp(-1)), 'V')}`], measure: (s) => tranAt(s, 'C1', tau, 'v') },
      { label: 'i(0)', unit: 'A', expect: U / R, steps: [`Im ersten Moment ist C ungeladen: i(0) = U / R = ${f(U / R, 'A')}`], measure: (s) => { const r = s.res; return isTran(r) ? tranAt(s, 'R1', 0, 'i') : undefined; } },
    ]; },
  },
  {
    id: 'rl', title: 'Spule einschalten (RL)', group: 'Zeitverhalten',
    goal: 'Stromanstieg in einer Spule und die Zeitkonstante τ = L/R.',
    theory: ['i(t) = (U/R) · (1 − e^(−t/τ)), τ = L / R.', 'Die Spule wirkt einer Stromänderung entgegen: im ersten Moment liegt die ganze Spannung an ihr.'],
    build: () => { const b = new B('RL-Glied'); const v = b.add('vdc', 100, 200, { v: 10 }, 0, 'V1'); const r = b.add('R', 200, 140, { r: 100 }, 0, 'R1'); const l = b.add('L', 300, 200, { l: 10e-3 }, 1, 'L1'); b.gnd(100, 270);
      b.w(b.pin(v, 0), [100, 140], b.pin(r, 0)); b.w(b.pin(r, 1), [300, 140], b.pin(l, 0)); b.w(b.pin(l, 1), [300, 250], [100, 250], b.pin(v, 1)); b.w([100, 250], [100, 270]);
      b.pr.an = { ...b.pr.an, mode: 'tran', tran: { tstop: 0.5e-3, tstep: 0.5e-6, uic: true } }; b.pr.probes = [{ id: uid('pr'), x: 300, y: 140, color: '#f2c12e', label: 'u_L' }]; return b.pr; },
    rows: (pr) => { const U = num(pr, 'V1', 'v'), R = num(pr, 'R1', 'r'), L = num(pr, 'L1', 'l'), tau = L / R; return [
      { label: 'Zeitkonstante τ', unit: 's', expect: tau, steps: [`τ = L / R = ${f(L, 'H')} / ${f(R, 'Ω')} = ${f(tau, 's')}`], measure: (s) => { const r = s.res; if (!isTran(r)) return undefined; const target = 0.632121 * U / R; let prev = 0; for (let i = 0; i < r.t.length; i++) { const v = tranAt(s, 'L1', r.t[i], 'i')!; if (v >= target && i) return r.t[i - 1] + (target - prev) / (v - prev) * (r.t[i] - r.t[i - 1]); prev = v; } return undefined; } },
      { label: 'i(τ)', unit: 'A', expect: U / R * (1 - Math.exp(-1)), steps: [`i(τ) = U/R · 0,632 = ${f(U / R * (1 - Math.exp(-1)), 'A')}`], measure: (s) => tranAt(s, 'L1', tau, 'i') },
      { label: 'Endstrom', unit: 'A', expect: U / R, steps: [`Für t → ∞ wirkt L wie eine Leitung: I = U / R = ${f(U / R, 'A')}`], measure: (s) => { const r = s.res; return isTran(r) ? tranAt(s, 'L1', r.t[r.t.length - 1], 'i') : undefined; }, tol: 0.01 },
    ]; },
  },
  {
    id: 'rlc', title: 'RLC-Reihenschwingkreis', group: 'Wechselstrom',
    goal: 'Resonanzfrequenz, Güte und Bandbreite aus dem Frequenzgang bestimmen.',
    theory: ['Resonanz: X_L = X_C ⇒ f₀ = 1 / (2π·√(L·C)). Dort ist Z = R minimal und der Strom maximal.', 'Güte Q = (1/R)·√(L/C); Spannung an C bei Resonanz = Q · U.', 'Bandbreite B = f₀ / Q (zwischen den −3-dB-Punkten).'],
    build: () => { const b = new B('RLC-Schwingkreis'); const v = b.add('vac', 100, 200, { amp: 1, f: 1000 }, 0, 'V1'); const r = b.add('R', 200, 140, { r: 10 }, 0, 'R1'); const l = b.add('L', 300, 140, { l: 1e-3 }, 0, 'L1'); const c = b.add('C', 400, 200, { c: 1e-6 }, 1, 'C1'); b.gnd(100, 270);
      b.w(b.pin(v, 0), [100, 140], b.pin(r, 0)); b.w(b.pin(r, 1), b.pin(l, 0)); b.w(b.pin(l, 1), [400, 140], b.pin(c, 0)); b.w(b.pin(c, 1), [400, 250], [100, 250], b.pin(v, 1)); b.w([100, 250], [100, 270]);
      b.pr.an = { ...b.pr.an, mode: 'ac', ac: { fstart: 500, fstop: 50000, ppd: 200 } }; b.pr.probes = [{ id: uid('pr'), x: 400, y: 140, color: '#f2c12e', label: 'u_C' }]; return b.pr; },
    rows: (pr) => { const R = num(pr, 'R1', 'r'), L = num(pr, 'L1', 'l'), C = num(pr, 'C1', 'c'), U = num(pr, 'V1', 'amp'); const f0 = 1 / (2 * Math.PI * Math.sqrt(L * C)), Q = Math.sqrt(L / C) / R;
      const peak = (s: Sim) => { const r = s.res; if (!isAc(r)) return null; let best = -1, bi = 0; for (let k = 0; k < r.f.length; k++) { const z = phasor(s, 'R1', k); if (!z) return null; const m = mag(z.i); if (m > best) { best = m; bi = k; } } return { k: bi, i: best }; };
      return [
        { label: 'Resonanzfrequenz f₀', unit: 'Hz', expect: f0, tol: 0.02, steps: [`f₀ = 1 / (2π·√(L·C)) = 1 / (2π·√(${f(L, 'H')} · ${f(C, 'F')})) = ${f(f0, 'Hz')}`, 'Messung: Frequenz des grössten Stroms im Sweep (Auflösung durch Punkte pro Dekade begrenzt).'], measure: (s) => { const p = peak(s); return p && isAc(s.res) ? s.res.f[p.k] : undefined; } },
        { label: 'Strom bei Resonanz Î', unit: 'A', expect: U / R, tol: 0.02, steps: [`Î = Û / R = ${f(U, 'V')} / ${f(R, 'Ω')} = ${f(U / R, 'A')}`], measure: (s) => peak(s)?.i },
        { label: 'Güte Q', unit: '', expect: Q, tol: 0.02, steps: [`Q = (1/R)·√(L/C) = ${fmtNum(Q)}`, 'Messung: Û_C / Û bei der Resonanzfrequenz.'], measure: (s) => { const p = peak(s); const z = p && phasor(s, 'C1', p.k); return z ? mag(z.v) / U : undefined; } },
        { label: 'Bandbreite B', unit: 'Hz', expect: f0 / Q, tol: 0.01, steps: [`B = f₀ / Q = ${f(f0 / Q, 'Hz')}`, 'Messung: Abstand der −3-dB-Punkte, logarithmisch zwischen den Frequenzpunkten interpoliert.'], measure: (s) => { const p = peak(s); const r = s.res; if (!p || !isAc(r)) return undefined; const lim = p.i / Math.SQRT2; const m = (k: number) => mag(phasor(s, 'R1', k)!.i);
          const cross = (k0: number, k1: number) => { const a = m(k0), c = m(k1), t = (lim - a) / (c - a); return Math.exp(Math.log(r.f[k0]) + t * (Math.log(r.f[k1]) - Math.log(r.f[k0]))); };
          let lo, hi; for (let k = p.k; k > 0; k--) if (m(k - 1) < lim) { lo = cross(k, k - 1); break; } for (let k = p.k; k + 1 < r.f.length; k++) if (m(k + 1) < lim) { hi = cross(k, k + 1); break; } return lo && hi ? hi - lo : undefined; } },
      ]; },
  },
  {
    id: 'impedanz', title: 'Impedanz und Phasenverschiebung', group: 'Wechselstrom',
    goal: 'Scheinwiderstand und Phasenwinkel einer RC-Reihenschaltung.',
    theory: ['X_C = 1 / (2π·f·C), Z = √(R² + X_C²).', 'Beim kapazitiven Verbraucher eilt der Strom der Spannung voraus: φ = arctan(X_C / R).'],
    build: () => { const b = new B('Impedanz RC'); const v = b.add('vac', 100, 200, { amp: 10, f: 1000 }, 0, 'V1'); const r = b.add('R', 200, 140, { r: 1000 }, 0, 'R1'); const c = b.add('C', 300, 200, { c: 220e-9 }, 1, 'C1'); b.gnd(100, 270);
      b.w(b.pin(v, 0), [100, 140], b.pin(r, 0)); b.w(b.pin(r, 1), [300, 140], b.pin(c, 0)); b.w(b.pin(c, 1), [300, 250], [100, 250], b.pin(v, 1)); b.w([100, 250], [100, 270]);
      b.pr.an = { ...b.pr.an, mode: 'ac', ac: { fstart: 1000, fstop: 1000, ppd: 1 } }; return b.pr; },
    rows: (pr) => { const R = num(pr, 'R1', 'r'), C = num(pr, 'C1', 'c'), fr = num(pr, 'V1', 'f'), U = num(pr, 'V1', 'amp'); const Xc = 1 / (2 * Math.PI * fr * C), Z = Math.hypot(R, Xc), phi = Math.atan2(Xc, R) * 180 / Math.PI;
      const fi = (s: Sim) => { const r = s.res; if (!isAc(r)) return -1; let k = 0; for (let i = 0; i < r.f.length; i++) if (Math.abs(r.f[i] - fr) < Math.abs(r.f[k] - fr)) k = i; return Math.abs(r.f[k] - fr) / fr < 1e-3 ? k : -1; };
      return [
        { label: 'Blindwiderstand X_C', unit: 'Ω', expect: Xc, steps: [`X_C = 1 / (2π · ${f(fr, 'Hz')} · ${f(C, 'F')}) = ${f(Xc, 'Ω')}`], measure: (s) => { const k = fi(s); const z = k >= 0 ? phasor(s, 'C1', k) : null; return z ? mag(z.v) / mag(z.i) : undefined; } },
        { label: 'Scheinwiderstand Z', unit: 'Ω', expect: Z, steps: [`Z = √(R² + X_C²) = √(${f(R, 'Ω')}² + ${f(Xc, 'Ω')}²) = ${f(Z, 'Ω')}`], measure: (s) => { const k = fi(s); const z = k >= 0 ? phasor(s, 'R1', k) : null; return z ? U / mag(z.i) : undefined; } },
        { label: 'Phasenwinkel φ (I gegen U)', unit: '°', expect: phi, steps: [`φ = arctan(X_C / R) = ${fmtNum(phi)}°, Strom eilt vor`], measure: (s) => { const k = fi(s); const z = k >= 0 ? phasor(s, 'R1', k) : null; return z ? deg(z.i) : undefined; } },
      ]; },
  },
  {
    id: 'leistungsfaktor', title: 'Leistungsfaktor', group: 'Wechselstrom',
    goal: 'Wirk-, Blind- und Scheinleistung eines induktiven Verbrauchers.',
    theory: ['S = U · I, P = U · I · cos φ, Q = U · I · sin φ (Effektivwerte).', 'Für R-L in Reihe: cos φ = R / Z.'],
    build: () => { const b = new B('Leistungsfaktor'); const v = b.add('vac', 100, 200, { amp: 325.27, f: 50 }, 0, 'V1'); const r = b.add('R', 200, 140, { r: 40 }, 0, 'R1'); const l = b.add('L', 300, 200, { l: 30 / (2 * Math.PI * 50) }, 1, 'L1'); b.gnd(100, 270);
      b.w(b.pin(v, 0), [100, 140], b.pin(r, 0)); b.w(b.pin(r, 1), [300, 140], b.pin(l, 0)); b.w(b.pin(l, 1), [300, 250], [100, 250], b.pin(v, 1)); b.w([100, 250], [100, 270]);
      b.pr.an = { ...b.pr.an, mode: 'ac', ac: { fstart: 50, fstop: 50, ppd: 1 } }; return b.pr; },
    rows: (pr) => { const R = num(pr, 'R1', 'r'), L = num(pr, 'L1', 'l'), fr = num(pr, 'V1', 'f'), U = num(pr, 'V1', 'amp') / Math.SQRT2; const X = 2 * Math.PI * fr * L, Z = Math.hypot(R, X), I = U / Z;
      const pq = (s: Sim) => { const z = isAc(s.res) && s.res.f.length === 1 ? phasor(s, 'V1', 0) : null; if (!z) return null; const P = -0.5 * (z.v[0] * z.i[0] + z.v[1] * z.i[1]), Q = -0.5 * (z.v[1] * z.i[0] - z.v[0] * z.i[1]); return { P, Q, S: Math.hypot(P, Q) }; };
      return [
        { label: 'Scheinleistung S', unit: 'VA', expect: U * I, steps: [`X_L = 2π·f·L = ${f(X, 'Ω')}, Z = √(R² + X_L²) = ${f(Z, 'Ω')}`, `I = U / Z = ${f(U, 'V')} / ${f(Z, 'Ω')} = ${f(I, 'A')}`, `S = U · I = ${f(U * I, 'VA')}`], measure: (s) => pq(s)?.S },
        { label: 'Wirkleistung P', unit: 'W', expect: I * I * R, steps: [`P = I² · R = ${f(I * I * R, 'W')}`], measure: (s) => pq(s)?.P },
        { label: 'Blindleistung Q', unit: 'var', expect: I * I * X, steps: [`Q = I² · X_L = ${f(I * I * X, 'var')}`], measure: (s) => pq(s)?.Q },
        { label: 'cos φ', unit: '', expect: R / Z, steps: [`cos φ = R / Z = ${fmtNum(R / Z)}`], measure: (s) => { const x = pq(s); return x ? x.P / x.S : undefined; } },
      ]; },
  },
  ...(['stern', 'dreieck'] as const).map((kind): Experiment => ({
    id: 'drehstrom-' + kind, title: kind === 'stern' ? 'Drehstrom: Sternschaltung' : 'Drehstrom: Dreieckschaltung', group: 'Drehstrom',
    goal: kind === 'stern' ? 'Strang- und Leiterspannung, Strangstrom und Gesamtleistung bei symmetrischer Sternlast.' : 'Strangstrom, Leiterstrom und Leistung bei symmetrischer Dreiecklast.',
    theory: kind === 'stern'
      ? ['Stern: U_Str = U_L / √3, I_L = I_Str.', 'Symmetrische Last: Sternpunkt liegt auf 0 V, der Neutralleiter führt keinen Strom.', 'P = 3 · U_Str · I_Str · cos φ = √3 · U_L · I_L · cos φ.']
      : ['Dreieck: Jeder Strang liegt an der Leiterspannung U_L = √3 · U_Str(Netz).', 'I_L = √3 · I_Str. Die Leistung ist dreimal so gross wie in Sternschaltung.'],
    build: () => {
      const b = new B(kind === 'stern' ? 'Drehstrom Stern' : 'Drehstrom Dreieck');
      const L = 30 / (2 * Math.PI * 50);
      const vs = [0, -120, 120].map((ph, i) => b.add('vac', 100, 140 + i * 120, { amp: 325.27, f: 50, ph }, 0, `L${i + 1}`));
      b.gnd(60, 600);
      vs.forEach((v) => { b.w(b.pin(v, 1), [60, b.pin(v, 1)[1]]); });
      b.w([60, b.pin(vs[0], 1)[1]], [60, 600]);
      if (kind === 'stern') {
        vs.forEach((v, i) => { const y = 110 + i * 120; const r = b.add('R', 240, y, { r: 40 }, 0, `R${i + 1}`); const l = b.add('L', 340, y, { l: L }, 0, `X${i + 1}`); b.w(b.pin(v, 0), b.pin(r, 0)); b.w(b.pin(r, 1), b.pin(l, 0)); b.w(b.pin(l, 1), [420, y]); });
        b.w([420, 110], [420, 350]); b.add('label', 420, 230, { net: 'Sternpunkt' });
      } else {
        const pts: [number, number][] = vs.map((v) => b.pin(v, 0));
        const pairs = [[0, 1], [1, 2], [2, 0]];
        pairs.forEach(([a, c], i) => { const y = 470 + i * 50; const r = b.add('R', 260, y, { r: 40 }, 0, `R${i + 1}`); const l = b.add('L', 360, y, { l: L }, 0, `X${i + 1}`);
          b.w(b.pin(r, 1), b.pin(l, 0)); b.add('label', b.pin(r, 0)[0], y, { net: `L${a + 1}` }); b.add('label', b.pin(l, 1)[0], y, { net: `L${c + 1}` }); });
        pts.forEach(([x, y], i) => { b.w([x, y], [x + 40, y]); b.add('label', x + 40, y, { net: `L${i + 1}` }); });
      }
      b.pr.an = { ...b.pr.an, mode: 'ac', ac: { fstart: 50, fstop: 50, ppd: 1 } };
      return b.pr;
    },
    rows: (pr) => {
      const U = num(pr, 'L1', 'amp') / Math.SQRT2, R = num(pr, 'R1', 'r'), X = 2 * Math.PI * 50 * num(pr, 'X1', 'l'), Z = Math.hypot(R, X), UL = U * Math.sqrt(3);
      const Ustr = kind === 'stern' ? U : UL, Istr = Ustr / Z, P = 3 * Istr * Istr * R;
      const ptot = (s: Sim) => { if (!isAc(s.res) || s.res.f.length !== 1) return undefined; let p = 0; for (const n of ['R1', 'R2', 'R3']) { const z = phasor(s, n, 0); if (!z) return undefined; p += 0.5 * (z.v[0] * z.i[0] + z.v[1] * z.i[1]); } return p; };
      const istr = (s: Sim) => { const z = isAc(s.res) && s.res.f.length === 1 ? phasor(s, 'R1', 0) : null; return z ? mag(z.i) / Math.SQRT2 : undefined; };
      const rows: Row[] = [
        { label: 'Leiterspannung U_L', unit: 'V', expect: UL, steps: [`U_L = √3 · U_Str = √3 · ${f(U, 'V')} = ${f(UL, 'V')}`], measure: (s) => { const a = isAc(s.res) && s.res.f.length === 1 ? phasor(s, 'L1', 0) : null, c = a ? phasor(s, 'L2', 0) : null; return a && c ? Math.hypot(a.v[0] - c.v[0], a.v[1] - c.v[1]) / Math.SQRT2 : undefined; } },
        { label: 'Strangstrom I_Str', unit: 'A', expect: Istr, steps: [`Z = √(R² + X_L²) = ${f(Z, 'Ω')}`, `I_Str = U_Strang / Z = ${f(Ustr, 'V')} / ${f(Z, 'Ω')} = ${f(Istr, 'A')}`], measure: istr },
        { label: 'Wirkleistung P (gesamt)', unit: 'W', expect: P, steps: [`P = 3 · I_Str² · R = ${f(P, 'W')}`, `cos φ = R / Z = ${fmtNum(R / Z)}`], measure: ptot },
      ];
      if (kind === 'stern') rows.push({ label: 'Sternpunktspannung', unit: 'V', expect: 0, tol: 1e-6, steps: ['Symmetrische Last: 0 V'], measure: (s) => { const r = s.res; const n = isAc(r) ? r.nodes.Sternpunkt : undefined; return n ? Math.hypot(n.re[0], n.im[0]) / Math.SQRT2 : undefined; } });
      else rows.push({ label: 'Leiterstrom I_L', unit: 'A', expect: Istr * Math.sqrt(3), steps: [`I_L = √3 · I_Str = ${f(Istr * Math.sqrt(3), 'A')}`], measure: (s) => { const z = isAc(s.res) && s.res.f.length === 1 ? phasor(s, 'L1', 0) : null; return z ? mag(z.i) / Math.SQRT2 : undefined; } });
      return rows;
    },
  })),
  {
    id: 'einweg', title: 'Einweggleichrichter', group: 'Halbleiter',
    goal: 'Gleichrichtung mit einer Diode, Spitzen- und Mittelwert der Ausgangsspannung.',
    theory: ['Die Diode leitet nur in einer Halbwelle. Am Ausgang fehlt die Flussspannung U_F (Silizium ≈ 0,7 V, bei Strom abhängig).', 'Mittelwert der Einweggleichrichtung: Ū ≈ Û_aus / π.'],
    build: () => { const b = new B('Einweggleichrichter'); const v = b.add('vac', 100, 200, { amp: 10, f: 50 }, 0, 'V1'); const d = b.add('D', 200, 140, { model: '1N4007' }, 0, 'D1'); const r = b.add('R', 300, 200, { r: 1000 }, 1, 'RL'); b.gnd(100, 270);
      b.w(b.pin(v, 0), [100, 140], b.pin(d, 0)); b.w(b.pin(d, 1), [300, 140], b.pin(r, 0)); b.w(b.pin(r, 1), [300, 250], [100, 250], b.pin(v, 1)); b.w([100, 250], [100, 270]);
      b.pr.an = { ...b.pr.an, mode: 'tran', tran: { tstop: 60e-3, tstep: 20e-6, uic: false } }; b.pr.probes = [{ id: uid('pr'), x: 100, y: 140, color: '#f2c12e', label: 'u_ein' }, { id: uid('pr'), x: 300, y: 140, color: '#3fb6ff', label: 'u_aus' }]; return b.pr; },
    rows: (pr) => { const U = num(pr, 'V1', 'amp'), uf = 0.7; const out = (s: Sim) => { const r = s.res, p = P(s.pr, 'RL'); if (!isTran(r) || !p) return null; const n = s.conn.pinNets.get(p.id)!; return { t: r.t, y: r.nodes[n[0]], T: r.t[r.t.length - 1] }; };
      return [
        { label: 'Spitzenwert Û_aus', unit: 'V', expect: U - uf, tol: 0.05, steps: [`Û_aus ≈ Û − U_F ≈ ${f(U, 'V')} − 0,7 V = ${f(U - uf, 'V')}`, 'U_F hängt vom Strom ab; Abweichung bis ±5 % ist zu erwarten.'], measure: (s) => { const o = out(s); return o ? minMax(o.y)[1] : undefined; } },
        { label: 'Mittelwert Ū_aus', unit: 'V', expect: (U - uf) / Math.PI, tol: 0.08, steps: [`Ū ≈ Û_aus / π = ${f((U - uf) / Math.PI, 'V')} (Näherung: Diode als ideale Schwelle)`], measure: (s) => { const o = out(s); return o ? mean(o.t, o.y, o.T - 0.04, o.T) : undefined; } },
        { label: 'Effektivwert U_aus', unit: 'V', expect: (U - uf) / 2, tol: 0.08, steps: [`U_eff ≈ Û_aus / 2 = ${f((U - uf) / 2, 'V')}`], measure: (s) => { const o = out(s); return o ? rms(o.t, o.y, o.T - 0.04, o.T) : undefined; } },
      ]; },
  },
  {
    id: 'bruecke', title: 'Brückengleichrichter mit Ladekondensator', group: 'Halbleiter',
    goal: 'Zweiweggleichrichtung, Glättung und Brummspannung.',
    theory: ['Bei der Brückenschaltung leiten in jeder Halbwelle zwei Dioden: Û_aus ≈ Û − 2·U_F.', 'Brummspannung (Näherung): ΔU ≈ I / (2·f·C).'],
    build: () => { const b = new B('Brückengleichrichter'); const v = b.add('vac', 80, 220, { amp: 17, f: 50 }, 0, 'V1');
      const d1 = b.add('D', 220, 160, { model: '1N4007' }, 3, 'D1'); const d2 = b.add('D', 300, 160, { model: '1N4007' }, 3, 'D2'); const d3 = b.add('D', 220, 280, { model: '1N4007' }, 3, 'D3'); const d4 = b.add('D', 300, 280, { model: '1N4007' }, 3, 'D4');
      const c = b.add('C', 420, 220, { c: 2200e-6 }, 1, 'C1'); const r = b.add('R', 500, 220, { r: 100 }, 1, 'RL');
      b.w(b.pin(d1, 1), [220, 120], [300, 120], b.pin(d2, 1)); b.w([300, 120], [420, 120], [500, 120]); b.w([420, 120], b.pin(c, 0)); b.w([500, 120], b.pin(r, 0));
      b.w(b.pin(d3, 0), [220, 320], [300, 320], b.pin(d4, 0)); b.w([300, 320], [420, 320], [500, 320]); b.w(b.pin(c, 1), [420, 320]); b.w(b.pin(r, 1), [500, 320]);
      b.w(b.pin(d1, 0), b.pin(d3, 1)); b.w(b.pin(d2, 0), b.pin(d4, 1));
      b.w(b.pin(v, 0), [80, 160], [180, 160], [180, 220], [220, 220]); b.w(b.pin(v, 1), [80, 360], [340, 360], [340, 220], [300, 220]);
      b.gnd(500, 340); b.w([500, 320], [500, 340]);
      b.pr.an = { ...b.pr.an, mode: 'tran', tran: { tstop: 0.2, tstep: 20e-6, uic: true } }; b.pr.probes = [{ id: uid('pr'), x: 500, y: 120, color: '#3fb6ff', label: 'u_aus' }]; return b.pr; },
    rows: (pr) => { const U = num(pr, 'V1', 'amp'), C = num(pr, 'C1', 'c'), R = num(pr, 'RL', 'r'), fr = num(pr, 'V1', 'f'); const Uo = U - 1.6; let dU = Uo / R / (2 * fr * C); for (let k = 0; k < 5; k++) dU = (Uo - dU / 2) / R / (2 * fr * C); const I = (Uo - dU / 2) / R;
      const out = (s: Sim) => { const r = s.res, p = P(s.pr, 'RL'); if (!isTran(r) || !p) return null; const n = s.conn.pinNets.get(p.id)!; const T = r.t[r.t.length - 1]; const [a, b] = [r.t.findIndex((t) => t >= T - 0.04), r.t.length - 1]; const y = Float64Array.from(r.t, (_, i) => r.nodes[n[0]][i] - r.nodes[n[1]][i]); return { t: r.t, y, a, b, T }; };
      return [
        { label: 'Spitzenwert Û_aus', unit: 'V', expect: Uo, tol: 0.05, steps: [`Û_aus ≈ Û − 2·U_F ≈ ${f(U, 'V')} − 1,6 V = ${f(Uo, 'V')}`], measure: (s) => { const o = out(s); return o ? minMax(o.y, o.a, o.b)[1] : undefined; } },
        { label: 'Brummspannung ΔU (Spitze-Spitze)', unit: 'V', expect: I / (2 * fr * C), tol: 0.15, steps: [`mittlerer Laststrom I ≈ (Û_aus − ΔU/2) / R = ${f(I, 'A')}`, `ΔU ≈ I / (2·f·C) = ${f(I, 'A')} / (2 · ${f(fr, 'Hz')} · ${f(C, 'F')}) = ${f(I / (2 * fr * C), 'V')}`, 'Die Näherung nimmt konstanten Laststrom und sofortiges Nachladen an.'], measure: (s) => { const o = out(s); if (!o) return undefined; const [lo, hi] = minMax(o.y, o.a, o.b); return hi - lo; } },
      ]; },
  },
  {
    id: 'relais', title: 'Relaissteuerung', group: 'Steuerung',
    goal: 'Eine Lampe über ein Relais mit einem Schalter steuern.',
    theory: ['Der Steuerstromkreis (Schalter, Spule) ist vom Laststromkreis (Kontakt, Lampe) getrennt.', 'Das Relais zieht an, sobald der Spulenstrom U/R_Spule den Anzugsstrom übersteigt.'],
    tasks: ['S1 umschalten und beobachten, wie die Lampe H1 reagiert.', 'In der Transientenanalyse die Anzugsverzögerung durch die Spuleninduktivität ansehen.'],
    build: () => { const b = new B('Relaissteuerung'); const v = b.add('vdc', 80, 220, { v: 12 }, 0, 'V1'); const s = b.add('switch', 180, 140, {}, 0, 'S1'); const k = b.add('relay', 300, 200, {}, 0, 'K1'); const h = b.add('lamp', 460, 220, { un: 12, pn: 5 }, 1, 'H1'); b.gnd(80, 300);
      b.w(b.pin(v, 0), [80, 140], b.pin(s, 0)); b.w(b.pin(s, 1), [270, 140], [270, 180], b.pin(k, 0)); b.w(b.pin(k, 1), [270, 280], [80, 280], b.pin(v, 1)); b.w([80, 280], [80, 300]);
      b.w([80, 140], [80, 110], [320, 110], b.pin(k, 3)); b.w(b.pin(k, 2), [330, 250], [380, 250], [380, 160], [460, 160], b.pin(h, 0)); b.w(b.pin(h, 1), [460, 280], [270, 280]);
      b.pr.an = { ...b.pr.an, mode: 'op' }; return b.pr; },
    rows: (pr) => { const U = num(pr, 'V1', 'v'), Rc = num(pr, 'K1', 'rc'), Ip = num(pr, 'K1', 'ipull'), Un = num(pr, 'H1', 'un'), Pn = num(pr, 'H1', 'pn'); const on = !!P(pr, 'S1')?.p.on; const pulls = on && U / Rc >= Ip;
      return [
        { label: 'Spulenstrom', unit: 'A', expect: on ? U / Rc : 0, tol: 1e-3, steps: [on ? `I_Spule = U / R_Spule = ${f(U, 'V')} / ${f(Rc, 'Ω')} = ${f(U / Rc, 'A')} ${U / Rc >= Ip ? '≥' : '<'} Anzugsstrom ${f(Ip, 'A')}` : 'S1 offen: kein Spulenstrom'], measure: (s) => (okOp(s) ? iInto(s, 'K1') : undefined) },
        { label: 'Lampenleistung', unit: 'W', expect: pulls ? (U * U) / (Un * Un / Pn) : 0, tol: 0.01, steps: [pulls ? `Relais zieht an: P = U² / R_Lampe = ${f(U, 'V')}² / ${f(Un * Un / Pn, 'Ω')} = ${f(U * U / (Un * Un / Pn), 'W')}` : 'Relais abgefallen: Lampe aus'], measure: (s) => (okOp(s) ? pv(s, 'H1')?.p : undefined) },
      ]; },
  },
  {
    id: 'transistor', title: 'Transistor als Schalter', group: 'Beispiel',
    goal: 'NPN-Transistor schaltet eine LED. Basiswiderstand für Übersteuerung dimensionieren.',
    theory: ['I_B = (U_St − U_BE) / R_B; gesättigt, wenn B · I_B > I_C(Last).'],
    build: () => { const b = new B('Transistor als Schalter'); const v = b.add('vdc', 80, 200, { v: 5 }, 0, 'V1'); const sw = b.add('switch', 160, 260, { on: true }, 0, 'S1'); const rb = b.add('R', 260, 260, { r: 4700 }, 0, 'RB'); const q = b.add('npn', 320, 260, {}, 0, 'Q1'); const rc = b.add('R', 330, 140, { r: 220 }, 1, 'RV'); const led = b.add('LED', 330, 200, { model: 'gruen' }, 1, 'LED1'); b.gnd(80, 330);
      b.w(b.pin(v, 0), [80, 80], [330, 80], b.pin(rc, 0)); b.w(b.pin(rc, 1), b.pin(led, 0)); b.w(b.pin(led, 1), b.pin(q, 1)); b.w([80, 80], [80, 100], [130, 100], [130, 260], b.pin(sw, 0)); b.w(b.pin(sw, 1), b.pin(rb, 0)); b.w(b.pin(rb, 1), b.pin(q, 0)); b.w(b.pin(q, 2), [330, 310], [80, 310], b.pin(v, 1)); b.w([80, 310], [80, 330]); return b.pr; },
    rows: () => [],
  },
  {
    id: 'invertierer', title: 'Invertierender Verstärker', group: 'Beispiel',
    goal: 'Operationsverstärker mit Gegenkopplung: V = −R₂/R₁.',
    theory: ['Bei hoher Leerlaufverstärkung stellt sich U_d ≈ 0 ein (virtuelle Masse am −-Eingang).'],
    build: () => { const b = new B('Invertierender Verstärker'); const g = b.add('fgen', 80, 220, { f: 1000, amp: 0.5 }, 0, 'G1'); const r1 = b.add('R', 180, 160, { r: 1000 }, 0, 'R1'); const r2 = b.add('R', 300, 100, { r: 10000 }, 0, 'R2'); const u = b.add('opamp', 300, 170, {}, 0, 'U1'); const rl = b.add('R', 380, 230, { r: 10000 }, 1, 'RL'); b.gnd(80, 300);
      b.w(b.pin(g, 0), [80, 160], b.pin(r1, 0)); b.w(b.pin(r1, 1), [240, 160], b.pin(u, 0)); b.w([240, 160], [240, 100], b.pin(r2, 0)); b.w(b.pin(r2, 1), [380, 100], [380, 170], b.pin(u, 2)); b.w([380, 170], b.pin(rl, 0)); b.w(b.pin(u, 1), [260, 180], [260, 280]); b.w(b.pin(rl, 1), [380, 280], [80, 280], b.pin(g, 1)); b.w([80, 280], [80, 300]);
      b.pr.an = { ...b.pr.an, mode: 'tran', tran: { tstop: 3e-3, tstep: 2e-6, uic: false } }; b.pr.probes = [{ id: uid('pr'), x: 80, y: 160, color: '#f2c12e', label: 'u_ein' }, { id: uid('pr'), x: 380, y: 170, color: '#3fb6ff', label: 'u_aus' }]; return b.pr; },
    rows: (pr) => { const R1 = num(pr, 'R1', 'r'), R2 = num(pr, 'R2', 'r'), Ue = num(pr, 'G1', 'amp'); const rg = num(pr, 'G1', 'rout', 0); const V = -R2 / (R1 + rg);
      return [{ label: 'Ausgangsamplitude', unit: 'V', expect: Math.abs(V * Ue), tol: 0.01, steps: [`V = −R₂ / (R₁ + R_G) = ${fmtNum(V)}`, `Û_aus = |V| · Û_ein = ${f(Math.abs(V * Ue), 'V')}`], measure: (s) => { const r = s.res, p = P(s.pr, 'RL'); if (!isTran(r) || !p) return undefined; const n = s.conn.pinNets.get(p.id)!; return minMax(r.nodes[n[0]], Math.floor(r.t.length / 3))[1]; } }]; },
  },
  {
    id: 'netzteil', title: 'Netzteil mit 7805', group: 'Beispiel',
    goal: 'Transformator, Brückengleichrichter, Ladekondensator und Linearregler.',
    theory: ['Der Regler hält 5 V, solange die Eingangsspannung um die Dropout-Spannung darüber liegt.'],
    build: () => { const b = new B('Netzteil 5 V'); const v = b.add('vac', 60, 220, { amp: 325.27, f: 50 }, 0, 'V1'); const t = b.add('xfmr', 150, 220, { ratio: 20, l1: 20, r1: 20, r2: 0.2 }, 0, 'T1');
      const d1 = b.add('D', 240, 160, { model: '1N4007' }, 3, 'D1'); const d2 = b.add('D', 300, 160, { model: '1N4007' }, 3, 'D2'); const d3 = b.add('D', 240, 280, { model: '1N4007' }, 3, 'D3'); const d4 = b.add('D', 300, 280, { model: '1N4007' }, 3, 'D4');
      const c = b.add('C', 380, 220, { c: 1000e-6 }, 1, 'C1'); const u = b.add('reg', 450, 120, { model: '7805' }, 0, 'U1'); const c2 = b.add('C', 520, 220, { c: 10e-6 }, 1, 'C2'); const rl = b.add('R', 580, 220, { r: 100 }, 1, 'RL');
      b.w(b.pin(v, 0), [60, 160], [100, 160], [100, 200], b.pin(t, 0)); b.w(b.pin(v, 1), [60, 280], [100, 280], [100, 240], b.pin(t, 1)); b.gnd(60, 300); b.w([60, 280], [60, 300]);
      b.w(b.pin(t, 2), [200, 200], [200, 220], [240, 220]); b.w(b.pin(t, 3), [200, 240], [200, 340], [330, 340], [330, 220], [300, 220]);
      b.w(b.pin(d1, 0), b.pin(d3, 1)); b.w(b.pin(d2, 0), b.pin(d4, 1));
      b.w(b.pin(d1, 1), [240, 120], [300, 120], b.pin(d2, 1)); b.w([300, 120], [380, 120], b.pin(u, 0)); b.w([380, 120], b.pin(c, 0));
      b.w(b.pin(d3, 0), [240, 320], [300, 320], b.pin(d4, 0)); b.w([300, 320], [380, 320], [450, 320], [520, 320], [580, 320]); b.w(b.pin(c, 1), [380, 320]); b.w(b.pin(u, 1), [450, 320]);
      b.w(b.pin(u, 2), [520, 120], [580, 120], b.pin(rl, 0)); b.w([520, 120], b.pin(c2, 0)); b.w(b.pin(c2, 1), [520, 320]); b.w(b.pin(rl, 1), [580, 320]); b.gnd(580, 340); b.w([580, 320], [580, 340]);
      b.pr.an = { ...b.pr.an, mode: 'tran', tran: { tstop: 0.2, tstep: 20e-6, uic: true } }; b.pr.probes = [{ id: uid('pr'), x: 380, y: 120, color: '#f2c12e', label: 'u_C1' }, { id: uid('pr'), x: 580, y: 120, color: '#3fb6ff', label: 'u_aus' }]; return b.pr; },
    rows: () => [],
  },
];

export function compare(row: Row, sim: Sim | null): { got?: number; dev?: number; ok?: boolean } {
  if (!sim || !sim.res.ok) return {};
  let got: number | undefined;
  try { got = row.measure(sim); } catch { got = undefined; }
  if (got === undefined || !Number.isFinite(got)) return {};
  const dev = row.expect === 0 ? Math.abs(got) : (got - row.expect) / Math.abs(row.expect);
  const tol = row.tol ?? 0.005;
  return { got, dev, ok: row.expect === 0 ? Math.abs(got) <= Math.max(tol, 1e-9) : Math.abs(dev) <= tol };
}
