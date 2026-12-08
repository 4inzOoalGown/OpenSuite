import { Singular, solveComplex, solveReal } from './linalg.ts';
import { checkTopology } from './topology.ts';
import { breakpoints, srcAc, srcAt } from './waves.ts';
import { DEFAULT_OPTIONS, SimError, type AcResult, type Analysis, type Diagnostic, type El, type ElOp, type Netlist, type OpResult, type Options, type Result, type TranEvent, type TranResult } from './types.ts';

const Q = 1.602176634e-19, KB = 1.380649e-23;
const ROPEN = 1e9;

interface Dev { el: El; nd: number[]; br: number; st: any }
interface Ctx {
  A: Float64Array; b: Float64Array; n: number; x: Float64Array;
  dc: boolean; t: number | null; h: number; trap: boolean; scale: number; gshunt: number;
  limited: boolean; vt: number; gmin: number;
}
interface Compiled { nodes: string[]; index: Map<string, number>; nn: number; size: number; devs: Dev[]; vars: string[]; opt: Options; vt: number }

const branches = (e: El) => (({ V: 1, L: 1, E: 1, OA: 1, K: 2, DCM: 2, RELAY: 1, PSU: 1, REG: 1 }) as Record<string, number>)[e.t] || 0;

export function compile(nl: Netlist, opt: Options = DEFAULT_OPTIONS): Compiled {
  const index = new Map<string, number>(), nodes: string[] = [];
  for (const e of nl.els) for (const x of e.n) if (x !== '0' && !index.has(x)) { index.set(x, nodes.length); nodes.push(x); }
  let k = nodes.length;
  const vars = [...nodes];
  const devs: Dev[] = nl.els.map((el) => {
    const nb = branches(el), br = nb ? k : -1;
    for (let i = 0; i < nb; i++) vars.push(nb > 1 ? `${el.name}#${i}` : el.name);
    k += nb;
    return { el, nd: el.n.map((x) => (x === '0' ? -1 : index.get(x)!)), br, st: { lin: null } };
  });
  return { nodes, index, nn: nodes.length, size: k, devs, vars, opt, vt: KB * (opt.temp + 273.15) / Q };
}

const add = (c: Ctx, i: number, j: number, v: number) => { if (i >= 0 && j >= 0) c.A[i * c.n + j] += v; };
const rhs = (c: Ctx, i: number, v: number) => { if (i >= 0) c.b[i] += v; };
const V = (x: Float64Array, i: number) => (i < 0 ? 0 : x[i]);
const cond = (c: Ctx, a: number, b: number, g: number) => { add(c, a, a, g); add(c, b, b, g); add(c, a, b, -g); add(c, b, a, -g); };
const branchKcl = (c: Ctx, a: number, b: number, k: number) => { add(c, a, k, 1); add(c, b, k, -1); };

function coef(c: Ctx, xp: number, dp: number): [number, number] {
  if (c.dc) return [0, 0];
  if (c.trap) { const a = 2 / c.h; return [a, -a * xp - dp]; }
  return [1 / c.h, -xp / c.h];
}

function stampLin(c: Ctx, d: Dev, rows: number[], f0: number[], ctrl: [number, number][], G: number[][], u0: number[]) {
  for (let r = 0; r < rows.length; r++) {
    const row = rows[r];
    let k = f0[r];
    for (let j = 0; j < ctrl.length; j++) {
      const g = G[r][j];
      if (!g) continue;
      k -= g * u0[j];
      add(c, row, ctrl[j][0], g); add(c, row, ctrl[j][1], -g);
    }
    rhs(c, row, -k);
  }
  d.st.lin = { rows, ctrl, G };
}

function expl(x: number): number { return x > 80 ? Math.exp(80) * (1 + x - 80) : Math.exp(x); }
function dexpl(x: number): number { return x > 80 ? Math.exp(80) : Math.exp(x); }

function pnjlim(vnew: number, vold: number, vt: number, vcrit: number, c: Ctx): number {
  if (vnew > vcrit && Math.abs(vnew - vold) > 2 * vt) {
    c.limited = true;
    if (vold > 0) { const arg = 1 + (vnew - vold) / vt; return arg > 0 ? vold + vt * Math.log(arg) : vcrit; }
    return vt * Math.log(vnew / vt);
  }
  return vnew;
}

export function diodeEval(m: { is: number; n: number; bv: number; ibv: number }, vd: number, vt: number, gmin: number): [number, number] {
  const nvt = m.n * vt;
  let id = m.is * (expl(vd / nvt) - 1), gd = m.is / nvt * dexpl(vd / nvt);
  if (isFinite(m.bv) && m.bv > 0) {
    const z = -(vd + m.bv) / nvt;
    id -= m.ibv * expl(z); gd += m.ibv / nvt * dexpl(z);
  }
  return [id + gmin * vd, gd + gmin];
}

function bjtEval(m: Extract<El, { t: 'Q' }>['m'], vbe: number, vbc: number, vt: number, gmin: number) {
  const ef = m.nf * vt, er = m.nr * vt;
  const If = m.is * (expl(vbe / ef) - 1) + gmin * vbe, gif = m.is / ef * dexpl(vbe / ef) + gmin;
  const Ir = m.is * (expl(vbc / er) - 1) + gmin * vbc, gir = m.is / er * dexpl(vbc / er) + gmin;
  const inv = isFinite(m.vaf) && m.vaf > 0 ? 1 / m.vaf : 0;
  const kq = Math.max(1 - vbc * inv, 0.05), dkq = kq > 0.05 ? -inv : 0;
  const ict = (If - Ir) * kq;
  const ic = ict - Ir / m.br, ib = If / m.bf + Ir / m.br;
  const dic_be = gif * kq, dic_bc = -gir * kq + (If - Ir) * dkq - gir / m.br;
  const dib_be = gif / m.bf, dib_bc = gir / m.br;
  return { ic, ib, dic_be, dic_bc, dib_be, dib_bc };
}

export function mosCore(m: { vto: number; kp: number; lambda: number }, vgs: number, vds: number): [number, number, number] {
  const vov = vgs - m.vto, cl = 1 + m.lambda * vds;
  if (vov <= 0) return [0, 0, 0];
  if (vds < vov) return [m.kp * (vov * vds - vds * vds / 2) * cl, m.kp * vds * cl, m.kp * (vov - vds) * cl + m.kp * (vov * vds - vds * vds / 2) * m.lambda];
  return [m.kp / 2 * vov * vov * cl, m.kp * vov * cl, m.kp / 2 * vov * vov * m.lambda];
}

function mosEval(m: Extract<El, { t: 'M' }>['m'], vgs: number, vds: number, gmin: number) {
  let id: number, gm: number, gds: number;
  if (vds >= 0) [id, gm, gds] = mosCore(m, vgs, vds);
  else { const [i2, gm2, gds2] = mosCore(m, vgs - vds, -vds); id = -i2; gm = -gm2; gds = gm2 + gds2; }
  return { id: id + gmin * vds, gm, gds: gds + gmin };
}

const tanhv = (x: number) => Math.tanh(x);
function opampEval(m: Extract<El, { t: 'OA' }>['m'], u: number) {
  const vh = (m.vhi - m.vlo) / 2, vm = (m.vhi + m.vlo) / 2, z = m.a * u / vh, th = tanhv(z);
  return { g: vm + vh * th, dg: m.a * (1 - th * th), z };
}
const SMOOTH = 0.05;
function regEval(m: Extract<El, { t: 'REG' }>['m'], u: number) {
  const a = m.vset, b = u - m.vdrop, s = Math.sqrt((a - b) ** 2 + SMOOTH * SMOOTH);
  const mn = (a + b - s) / 2, dmn = (1 + (a - b) / s) / 2;
  const s2 = Math.sqrt(mn * mn + SMOOTH * SMOOTH);
  return { g: (mn + s2) / 2, dg: (1 + mn / s2) / 2 * dmn };
}

function load(d: Dev, c: Ctx, cmp: Compiled) {
  const e = d.el, n = d.nd, x = c.x, k = d.br, st = d.st;
  switch (e.t) {
    case 'R': cond(c, n[0], n[1], 1 / e.r); break;
    case 'SW': cond(c, n[0], n[1], 1 / (e.on ? e.ron : e.roff)); break;
    case 'FUSE': cond(c, n[0], n[1], 1 / (st.blown ? ROPEN : e.r)); break;
    case 'C': {
      if (c.dc) break;
      const [al, be] = coef(c, st.v ?? 0, st.d ?? 0);
      cond(c, n[0], n[1], e.c * al);
      rhs(c, n[0], -e.c * be); rhs(c, n[1], e.c * be);
      break;
    }
    case 'L': {
      branchKcl(c, n[0], n[1], k);
      add(c, k, n[0], 1); add(c, k, n[1], -1);
      if (!c.dc) { const [al, be] = coef(c, st.i ?? 0, st.d ?? 0); add(c, k, k, -e.l * al); rhs(c, k, e.l * be); }
      break;
    }
    case 'V': {
      branchKcl(c, n[0], n[1], k);
      add(c, k, n[0], 1); add(c, k, n[1], -1);
      rhs(c, k, srcAt(e.src, c.t) * c.scale);
      break;
    }
    case 'I': { const i = srcAt(e.src, c.t) * c.scale; rhs(c, n[0], -i); rhs(c, n[1], i); break; }
    case 'PSU': {
      branchKcl(c, n[0], n[1], k);
      if (st.cc) { add(c, k, k, 1); rhs(c, k, -e.ilim * c.scale); }
      else { add(c, k, n[0], 1); add(c, k, n[1], -1); rhs(c, k, e.v * c.scale); }
      break;
    }
    case 'E': {
      branchKcl(c, n[0], n[1], k);
      add(c, k, n[0], 1); add(c, k, n[1], -1); add(c, k, n[2], -e.gain); add(c, k, n[3], e.gain);
      break;
    }
    case 'OA': {
      add(c, n[2], k, 1);
      let u = V(x, n[0]) - V(x, n[1]);
      const vh = (e.m.vhi - e.m.vlo) / 2;
      if (st.z !== undefined) {
        const z = e.m.a * u / vh;
        if (Math.abs(z - st.z) > 3) { c.limited = true; u = (st.z + Math.sign(z - st.z) * 3) * vh / e.m.a; }
      }
      const r = opampEval(e.m, u);
      st.z = r.z; st.u = u;
      add(c, k, n[2], 1); add(c, k, k, -e.m.rout); add(c, k, n[0], -r.dg); add(c, k, n[1], r.dg);
      rhs(c, k, r.g - r.dg * u);
      break;
    }
    case 'REG': {
      add(c, n[0], k, -1); add(c, n[2], k, 1);
      rhs(c, n[0], -e.m.iq * c.scale); rhs(c, n[1], e.m.iq * c.scale);
      const u = V(x, n[0]) - V(x, n[1]);
      const r = regEval(e.m, u);
      add(c, k, n[2], 1); add(c, k, n[1], -1); add(c, k, n[0], -r.dg); add(c, k, n[1], r.dg);
      rhs(c, k, r.g - r.dg * u);
      break;
    }
    case 'D': {
      const m = e.m, nvt = m.n * c.vt, vcrit = nvt * Math.log(nvt / (Math.SQRT2 * m.is));
      let vd = V(x, n[0]) - V(x, n[1]);
      if (st.vd === undefined) vd = c.dc && c.t === null ? Math.min(vcrit, 0.6) : vd;
      else {
        if (isFinite(m.bv) && m.bv > 0 && vd < Math.min(0, -m.bv + 10 * nvt)) {
          const vt2 = pnjlim(-(vd + m.bv), -(st.vd + m.bv), nvt, vcrit, c);
          vd = -(vt2 + m.bv);
        } else vd = pnjlim(vd, st.vd, nvt, vcrit, c);
      }
      st.vd = vd;
      const [id, gd] = diodeEval(m, vd, c.vt, c.gmin);
      stampLin(c, d, [n[0], n[1]], [id, -id], [[n[0], n[1]]], [[gd], [-gd]], [vd]);
      break;
    }
    case 'Q': {
      const m = e.m, p = m.pol;
      const ef = m.nf * c.vt, er = m.nr * c.vt;
      let vbe = p * (V(x, n[1]) - V(x, n[2])), vbc = p * (V(x, n[1]) - V(x, n[0]));
      if (st.vbe === undefined) { vbe = ef * Math.log(ef / (Math.SQRT2 * m.is)); vbc = 0; }
      else {
        vbe = pnjlim(vbe, st.vbe, ef, ef * Math.log(ef / (Math.SQRT2 * m.is)), c);
        vbc = pnjlim(vbc, st.vbc, er, er * Math.log(er / (Math.SQRT2 * m.is)), c);
      }
      st.vbe = vbe; st.vbc = vbc;
      const r = bjtEval(m, vbe, vbc, c.vt, c.gmin);
      const ie = -(r.ic + r.ib), die_be = -(r.dic_be + r.dib_be), die_bc = -(r.dic_bc + r.dib_bc);
      stampLin(c, d, [n[0], n[1], n[2]], [p * r.ic, p * r.ib, p * ie], [[n[1], n[2]], [n[1], n[0]]],
        [[r.dic_be, r.dic_bc], [r.dib_be, r.dib_bc], [die_be, die_bc]], [p * vbe, p * vbc]);
      break;
    }
    case 'M': {
      const m = e.m, p = m.pol;
      let vgs = p * (V(x, n[1]) - V(x, n[2])), vds = p * (V(x, n[0]) - V(x, n[2]));
      if (st.vgs !== undefined) {
        const lim = (v: number, o: number, mx: number) => { const dv = v - o; if (Math.abs(dv) > mx) { c.limited = true; return o + Math.sign(dv) * mx; } return v; };
        vgs = lim(vgs, st.vgs, Math.max(1, 0.5 * Math.abs(st.vgs - m.vto)));
        vds = lim(vds, st.vds, Math.max(2, 0.5 * Math.abs(st.vds)));
      }
      st.vgs = vgs; st.vds = vds;
      const r = mosEval(m, vgs, vds, c.gmin);
      stampLin(c, d, [n[0], n[2]], [p * r.id, -p * r.id], [[n[1], n[2]], [n[0], n[2]]], [[r.gm, r.gds], [-r.gm, -r.gds]], [p * vgs, p * vds]);
      break;
    }
    case 'K': {
      const k1 = k, k2 = k + 1, M = e.k * Math.sqrt(e.l1 * e.l2);
      branchKcl(c, n[0], n[1], k1); branchKcl(c, n[2], n[3], k2);
      add(c, k1, n[0], 1); add(c, k1, n[1], -1); add(c, k2, n[2], 1); add(c, k2, n[3], -1);
      add(c, k1, k1, -e.r1); add(c, k2, k2, -e.r2);
      if (!c.dc) {
        const [al, b1] = coef(c, st.i1 ?? 0, st.d1 ?? 0), [, b2] = coef(c, st.i2 ?? 0, st.d2 ?? 0);
        add(c, k1, k1, -e.l1 * al); add(c, k1, k2, -M * al); rhs(c, k1, e.l1 * b1 + M * b2);
        add(c, k2, k2, -e.l2 * al); add(c, k2, k1, -M * al); rhs(c, k2, e.l2 * b2 + M * b1);
      }
      break;
    }
    case 'DCM': {
      const ki = k, kw = k + 1;
      branchKcl(c, n[0], n[1], ki);
      add(c, ki, n[0], 1); add(c, ki, n[1], -1); add(c, ki, ki, -e.ra); add(c, ki, kw, -e.ke);
      add(c, kw, kw, e.b); add(c, kw, ki, -e.ke); rhs(c, kw, -e.tl * c.scale);
      if (!c.dc) {
        const [al, bi] = coef(c, st.i ?? 0, st.di ?? 0), [, bw] = coef(c, st.w ?? 0, st.dw ?? 0);
        add(c, ki, ki, -e.la * al); rhs(c, ki, e.la * bi);
        add(c, kw, kw, e.j * al); rhs(c, kw, -e.j * bw);
      }
      break;
    }
    case 'RELAY': {
      branchKcl(c, n[0], n[1], k);
      add(c, k, n[0], 1); add(c, k, n[1], -1); add(c, k, k, -e.rc);
      if (!c.dc) { const [al, be] = coef(c, st.i ?? 0, st.d ?? 0); add(c, k, k, -e.lc * al); rhs(c, k, e.lc * be); }
      cond(c, n[2], n[3], 1 / (st.on ? e.ron : e.roff));
      cond(c, n[2], n[4], 1 / (st.on ? e.roff : e.ron));
      break;
    }
  }
}

function reactive(d: Dev, add2: (i: number, j: number, v: number) => void) {
  const e = d.el, n = d.nd, k = d.br;
  const c2 = (a: number, b: number, g: number) => { add2(a, a, g); add2(b, b, g); add2(a, b, -g); add2(b, a, -g); };
  switch (e.t) {
    case 'C': c2(n[0], n[1], e.c); break;
    case 'L': add2(k, k, -e.l); break;
    case 'K': { const M = e.k * Math.sqrt(e.l1 * e.l2); add2(k, k, -e.l1); add2(k, k + 1, -M); add2(k + 1, k + 1, -e.l2); add2(k + 1, k, -M); break; }
    case 'DCM': add2(k, k, -e.la); add2(k + 1, k + 1, e.j); break;
    case 'RELAY': add2(k, k, -e.lc); break;
  }
}

function currents(d: Dev, x: Float64Array, c: Ctx): number[] {
  const e = d.el, n = d.nd, k = d.br, st = d.st;
  const dv = (a: number, b: number) => V(x, a) - V(x, b);
  switch (e.t) {
    case 'R': { const i = dv(n[0], n[1]) / e.r; return [i, -i]; }
    case 'SW': { const i = dv(n[0], n[1]) / (e.on ? e.ron : e.roff); return [i, -i]; }
    case 'FUSE': { const i = dv(n[0], n[1]) / (st.blown ? ROPEN : e.r); return [i, -i]; }
    case 'C': { if (c.dc) return [0, 0]; const [al, be] = coef(c, st.v ?? 0, st.d ?? 0); const i = e.c * (al * dv(n[0], n[1]) + be); return [i, -i]; }
    case 'L': case 'V': case 'PSU': case 'DCM': return [x[k], -x[k]];
    case 'E': return [x[k], -x[k], 0, 0];
    case 'I': { const i = srcAt(e.src, c.t) * c.scale; return [i, -i]; }
    case 'OA': return [0, 0, x[k]];
    case 'REG': return [-x[k] + e.m.iq, -e.m.iq, x[k]];
    case 'K': return [x[k], -x[k], x[k + 1], -x[k + 1]];
    case 'RELAY': {
      const gno = 1 / (st.on ? e.ron : e.roff), gnc = 1 / (st.on ? e.roff : e.ron);
      const ino = dv(n[2], n[3]) * gno, inc = dv(n[2], n[4]) * gnc;
      return [x[k], -x[k], ino + inc, -ino, -inc];
    }
    case 'D': { const [id] = diodeEval(e.m, dv(n[0], n[1]), c.vt, c.gmin); return [id, -id]; }
    case 'Q': {
      const p = e.m.pol, r = bjtEval(e.m, p * dv(n[1], n[2]), p * dv(n[1], n[0]), c.vt, c.gmin);
      return [p * r.ic, p * r.ib, -p * (r.ic + r.ib)];
    }
    case 'M': { const p = e.m.pol, r = mosEval(e.m, p * dv(n[1], n[2]), p * dv(n[0], n[2]), c.gmin); return [p * r.id, 0, -p * r.id]; }
  }
}

function elState(d: Dev, x: Float64Array): Record<string, number | string | boolean> | undefined {
  const e = d.el, st = d.st;
  switch (e.t) {
    case 'DCM': return { rpm: x[d.br + 1] * 60 / (2 * Math.PI), torque: e.ke * x[d.br] };
    case 'RELAY': return { on: !!st.on };
    case 'FUSE': return { blown: !!st.blown, i2t: st.e ?? 0 };
    case 'PSU': return { cc: !!st.cc };
    case 'SW': return { on: e.on };
    default: return undefined;
  }
}

function makeCtx(cmp: Compiled, x: Float64Array): Ctx {
  const n = cmp.size;
  return { A: new Float64Array(n * n), b: new Float64Array(n), n, x, dc: true, t: null, h: 0, trap: false, scale: 1, gshunt: 0, limited: false, vt: cmp.vt, gmin: cmp.opt.gmin };
}

function varName(cmp: Compiled, i: number) {
  return i < cmp.nn ? `Knoten ${cmp.nodes[i]}` : `Strom in ${cmp.vars[i].split('#')[0]}`;
}

function newton(cmp: Compiled, c: Ctx, x0: Float64Array): { x: Float64Array; it: number } {
  let x: Float64Array = x0;
  const o = cmp.opt;
  for (let it = 1; it <= o.maxIter; it++) {
    c.A.fill(0); c.b.fill(0); c.limited = false; c.x = x;
    for (const d of cmp.devs) load(d, c, cmp);
    if (c.gshunt > 0) for (let i = 0; i < cmp.nn; i++) c.A[i * c.n + i] += c.gshunt;
    let xn: Float64Array;
    try { xn = solveReal(c.n, c.A, c.b); }
    catch (err) {
      if (err instanceof Singular) throw new SimError('singular', `Matrix singulär bei ${varName(cmp, err.index)}: die Gleichungen bestimmen diese Grösse nicht eindeutig.`, { nodes: err.index < cmp.nn ? [cmp.nodes[err.index]] : [], elements: err.index >= cmp.nn ? [cmp.vars[err.index].split('#')[0]] : [] });
      throw err;
    }
    for (let i = 0; i < xn.length; i++) if (!Number.isFinite(xn[i])) throw new SimError('nan', `Ungültiges Zwischenergebnis (${varName(cmp, i)}).`);
    let conv = !c.limited;
    if (conv) for (let i = 0; i < xn.length; i++) {
      const tol = o.reltol * Math.max(Math.abs(xn[i]), Math.abs(x[i])) + (i < cmp.nn ? o.vntol : o.abstol);
      if (Math.abs(xn[i] - x[i]) > tol) { conv = false; break; }
    }
    x = xn;
    if (conv && it > 1) return { x, it };
  }
  throw new SimError('noconv', `Keine Konvergenz nach ${o.maxIter} Newton-Iterationen.`);
}

function resetIter(cmp: Compiled) {
  for (const d of cmp.devs) { delete d.st.vd; delete d.st.vbe; delete d.st.vbc; delete d.st.vgs; delete d.st.vds; delete d.st.z; }
}

function opSolve(cmp: Compiled, t: number | null, diags: Diagnostic[]): { x: Float64Array; it: number } {
  const c = makeCtx(cmp, new Float64Array(cmp.size));
  c.t = t;
  const attempt = (): { x: Float64Array; it: number } => {
    resetIter(cmp);
    try { return newton(cmp, c, new Float64Array(cmp.size)); }
    catch (err) { if (!(err instanceof SimError) || err.code !== 'noconv') throw err; }
    let total = 0, x: Float64Array = new Float64Array(cmp.size);
    try {
      resetIter(cmp);
      for (let g = 1e-2; g >= 1e-13; g /= 10) { c.gshunt = g; const r = newton(cmp, c, x); x = r.x; total += r.it; }
      c.gshunt = 0;
      const r = newton(cmp, c, x);
      diags.push({ level: 'info', code: 'gminstep', text: 'Arbeitspunkt über Gmin-Stepping gefunden.' });
      return { x: r.x, it: total + r.it };
    } catch (err) { c.gshunt = 0; if (!(err instanceof SimError) || err.code !== 'noconv') throw err; }
    resetIter(cmp);
    x = new Float64Array(cmp.size); total = 0;
    let s = 0, ds = 0.1;
    while (s < 1) {
      const s1 = Math.min(1, s + ds);
      c.scale = s1;
      try { const r = newton(cmp, c, x); x = r.x; total += r.it; s = s1; ds = Math.min(ds * 1.5, 0.25); }
      catch (err) {
        if (!(err instanceof SimError) || err.code !== 'noconv') throw err;
        ds /= 4;
        if (ds < 1e-4) { c.scale = 1; throw new SimError('noconv', 'Kein Arbeitspunkt gefunden: Newton-Verfahren, Gmin-Stepping und Quellen-Stepping konvergieren nicht.'); }
      }
    }
    c.scale = 1;
    diags.push({ level: 'info', code: 'srcstep', text: 'Arbeitspunkt über Quellen-Stepping gefunden.' });
    return { x, it: total };
  };
  let r = attempt();
  for (let loop = 0; loop < 30; loop++) {
    if (!discrete(cmp, r.x, c, null)) return r;
    r = attempt();
  }
  diags.push({ level: 'warning', code: 'toggle', text: 'Relais oder Strombegrenzung schalten im Gleichstrom-Arbeitspunkt hin und her; Ergebnis ist der letzte Zustand.' });
  return r;
}

function discrete(cmp: Compiled, x: Float64Array, c: Ctx, events: TranEvent[] | null): boolean {
  let changed = false;
  for (const d of cmp.devs) {
    const e = d.el, st = d.st;
    if (e.t === 'RELAY') {
      const i = Math.abs(x[d.br]);
      if (!st.on && i >= e.ipull) { st.on = true; changed = true; events?.push({ t: c.t ?? 0, text: `${e.name} zieht an (${fmtA(i)})`, el: e.name, set: { on: true } }); }
      else if (st.on && i < e.idrop) { st.on = false; changed = true; events?.push({ t: c.t ?? 0, text: `${e.name} fällt ab (${fmtA(i)})`, el: e.name, set: { on: false } }); }
    } else if (e.t === 'PSU') {
      const i = -x[d.br], v = V(x, d.nd[0]) - V(x, d.nd[1]);
      if (!st.cc && i > e.ilim * (1 + 1e-6)) { st.cc = true; changed = true; events?.push({ t: c.t ?? 0, text: `${e.name}: Strombegrenzung aktiv`, el: e.name, set: { cc: true } }); }
      else if (st.cc && v > e.v * (1 + 1e-6)) { st.cc = false; changed = true; events?.push({ t: c.t ?? 0, text: `${e.name}: Konstantspannung`, el: e.name, set: { cc: false } }); }
    }
  }
  return changed;
}

const fmtA = (i: number) => `${(i * 1000).toPrecision(3)} mA`;

function collectOp(cmp: Compiled, x: Float64Array, c: Ctx): Pick<OpResult, 'nodes' | 'els'> {
  const nodes: Record<string, number> = { '0': 0 };
  cmp.nodes.forEach((nm, i) => { nodes[nm] = x[i]; });
  const els: Record<string, ElOp> = {};
  for (const d of cmp.devs) {
    const i = currents(d, x, c), v = d.nd.map((k) => V(x, k));
    els[d.el.name] = { i, v, p: i.reduce((s, ii, k) => s + ii * v[k], 0), state: elState(d, x) };
  }
  return { nodes, els };
}

function opDiagnostics(cmp: Compiled, res: Pick<OpResult, 'els'>, diags: Diagnostic[]) {
  for (const d of cmp.devs) {
    const e = d.el, r = res.els[e.name];
    if (e.t === 'FUSE' && Math.abs(r.i[0]) > e.inom) diags.push({ level: 'warning', code: 'overload', text: `${e.name}: Dauerstrom ${Math.abs(r.i[0]).toPrecision(3)} A über Nennstrom ${e.inom} A. Das Auslöseverhalten wird nur in der Transientenanalyse (I²t-Modell) nachgebildet.`, elements: [e.name] });
    if (e.t === 'OA') { const v = r.v[2]; if (v > e.m.vhi - 0.05 * (e.m.vhi - e.m.vlo) || v < e.m.vlo + 0.05 * (e.m.vhi - e.m.vlo)) diags.push({ level: 'info', code: 'saturated', text: `${e.name}: Ausgang in der Begrenzung (${v.toPrecision(3)} V).`, elements: [e.name] }); }
  }
}

export function opAnalysis(nl: Netlist, opt: Options = DEFAULT_OPTIONS): OpResult {
  const diags = preflight(nl, false);
  const cmp = compile(nl, opt);
  const r = opSolve(cmp, null, diags);
  const c = makeCtx(cmp, r.x);
  const out = collectOp(cmp, r.x, c);
  opDiagnostics(cmp, out, diags);
  return { ok: true, kind: 'op', ...out, iterations: r.it, diags };
}

function preflight(nl: Netlist, uic: boolean): Diagnostic[] {
  const d = checkTopology(nl, uic);
  const err = d.find((x) => x.level === 'error');
  if (err) throw Object.assign(new SimError(err.code, err.text), { diags: d });
  return d;
}

export function tranAnalysis(nl: Netlist, an: Extract<Analysis, { kind: 'tran' }>, opt: Options = DEFAULT_OPTIONS): TranResult {
  const { tstop, tstep, uic } = an;
  if (!(tstop > 0) || !(tstep > 0) || tstep > tstop) throw new SimError('badtran', 'Simulationszeit und Schrittweite müssen positiv sein, die Schrittweite kleiner als die Simulationszeit.');
  if (tstop / tstep > 2e5) throw new SimError('toomany', `Zu viele Zeitschritte (${Math.round(tstop / tstep)}). Höchstens 200 000: Schrittweite vergrössern.`);
  const diags = preflight(nl, uic);
  const cmp = compile(nl, opt);
  const events: TranEvent[] = [];
  let x: Float64Array;
  const c = makeCtx(cmp, new Float64Array(cmp.size));
  if (!uic) {
    x = opSolve(cmp, 0, diags).x;
    for (const d of cmp.devs) initHist(d, x, false);
  } else {
    for (const d of cmp.devs) initHist(d, null, true);
    resetIter(cmp);
    c.dc = false; c.t = 0; c.h = tstep * 1e-6; c.trap = false;
    x = newton(cmp, c, new Float64Array(cmp.size)).x;
  }
  const T: number[] = [];
  const NV: number[][] = cmp.nodes.map(() => []);
  const EI: Record<string, number[][]> = {}, EP: Record<string, number[]> = {}, RPM: Record<string, number[]> = {};
  for (const d of cmp.devs) { EI[d.el.name] = d.el.n.map(() => []); EP[d.el.name] = []; if (d.el.t === 'DCM') RPM[d.el.name] = []; }
  const record = (t: number, xx: Float64Array, cc: Ctx) => {
    T.push(t);
    for (let i = 0; i < cmp.nn; i++) NV[i].push(xx[i]);
    for (const d of cmp.devs) {
      const ii = cc.dc ? currents(d, xx, cc) : d.st.cur as number[];
      const arr = EI[d.el.name];
      let p = 0;
      for (let k = 0; k < ii.length; k++) { arr[k].push(ii[k]); p += ii[k] * V(xx, d.nd[k]); }
      EP[d.el.name].push(p);
      if (d.el.t === 'DCM') RPM[d.el.name].push(xx[d.br + 1] * 60 / (2 * Math.PI));
    }
  };
  c.dc = true; c.t = 0; c.x = x;
  if (uic) { c.dc = false; for (const d of cmp.devs) d.st.cur = currents(d, x, c); }
  record(0, x, c);

  const bps = [...new Set(nl.els.flatMap((e) => (e.t === 'V' || e.t === 'I') ? breakpoints(e.src.wave, tstop) : []).concat([tstop]).map((t) => +t.toPrecision(12)))].filter((t) => t > 0).sort((a, b) => a - b);
  const hmax = tstep, hmin = Math.max(tstop * 1e-12, 1e-18), eps = tstop * 1e-12;
  let t = 0, h = Math.min(hmax, tstop / 100) / 10, useBE = true, steps = 0, rejected = 0, bi = 0;
  c.dc = false;
  const maxSteps = Math.ceil(tstop / tstep) * 20 + 1000;
  while (t < tstop - eps) {
    if (steps + rejected > maxSteps) throw new SimError('toomany', 'Transientenanalyse abgebrochen: zu viele Zeitschritte.');
    while (bi < bps.length && bps[bi] <= t + eps) bi++;
    const nbp = bi < bps.length ? bps[bi] : tstop;
    let hh = Math.min(h, nbp - t);
    if (nbp - t - hh < hmin * 10) hh = nbp - t;
    c.t = t + hh; c.h = hh; c.trap = !useBE;
    let x1: Float64Array;
    try { x1 = newton(cmp, c, x).x; }
    catch (err) {
      if (!(err instanceof SimError) || (err.code !== 'noconv' && err.code !== 'nan')) throw err;
      rejected++; h = hh / 8; useBE = true;
      if (h < hmin) throw new SimError('timestep', `Zeitschritt zu klein bei t = ${t.toExponential(3)} s: keine Konvergenz.`);
      continue;
    }
    steps++;
    c.x = x1;
    for (const d of cmp.devs) { d.st.cur = currents(d, x1, c); accept(d, x1, c, events); }
    t += hh;
    record(t, x1, c);
    x = x1;
    const changed = discrete(cmp, x1, c, events);
    const hitBp = Math.abs(t - nbp) <= eps * 10 || t >= nbp;
    useBE = changed || hitBp || cmp.devs.some((d) => d.st.justBlown);
    for (const d of cmp.devs) d.st.justBlown = false;
    h = useBE ? Math.min(hmax, Math.max(hh, hmax / 10)) : Math.min(hmax, hh * 2);
  }
  const nodes: Record<string, Float64Array> = { '0': new Float64Array(T.length) };
  cmp.nodes.forEach((nm, i) => { nodes[nm] = Float64Array.from(NV[i]); });
  const els: TranResult['els'] = {};
  for (const d of cmp.devs) els[d.el.name] = { i: EI[d.el.name].map((a) => Float64Array.from(a)), p: Float64Array.from(EP[d.el.name]), ...(RPM[d.el.name] ? { rpm: Float64Array.from(RPM[d.el.name]) } : {}) };
  for (const ev of events) diags.push({ level: 'info', code: 'event', text: `t = ${ev.t.toExponential(3)} s: ${ev.text}` });
  return { ok: true, kind: 'tran', t: Float64Array.from(T), nodes, els, events, diags, steps, rejected };
}

function initHist(d: Dev, x: Float64Array | null, uic: boolean) {
  const e = d.el, st = d.st, k = d.br;
  const dv = (a: number, b: number) => (x ? V(x, a) - V(x, b) : 0);
  switch (e.t) {
    case 'C': st.v = uic ? (e.ic ?? 0) : dv(d.nd[0], d.nd[1]); st.d = 0; break;
    case 'L': st.i = uic ? (e.ic ?? 0) : x![k]; st.d = 0; break;
    case 'RELAY': st.i = uic ? 0 : x![k]; st.d = 0; break;
    case 'K': st.i1 = uic ? 0 : x![k]; st.i2 = uic ? 0 : x![k + 1]; st.d1 = 0; st.d2 = 0; break;
    case 'DCM': st.i = uic ? 0 : x![k]; st.w = uic ? 0 : x![k + 1]; st.di = 0; st.dw = 0; break;
    case 'FUSE': st.e = 0; st.blown = false; break;
  }
}

function accept(d: Dev, x: Float64Array, c: Ctx, events: TranEvent[]) {
  const e = d.el, st = d.st, k = d.br;
  switch (e.t) {
    case 'C': { const v = V(x, d.nd[0]) - V(x, d.nd[1]); const [al, be] = coef(c, st.v, st.d); st.d = al * v + be; st.v = v; break; }
    case 'L': case 'RELAY': { const i = x[k]; const [al, be] = coef(c, st.i, st.d); st.d = al * i + be; st.i = i; break; }
    case 'K': {
      const [al, b1] = coef(c, st.i1, st.d1), [, b2] = coef(c, st.i2, st.d2);
      st.d1 = al * x[k] + b1; st.i1 = x[k]; st.d2 = al * x[k + 1] + b2; st.i2 = x[k + 1]; break;
    }
    case 'DCM': {
      const [al, bi] = coef(c, st.i, st.di), [, bw] = coef(c, st.w, st.dw);
      st.di = al * x[k] + bi; st.i = x[k]; st.dw = al * x[k + 1] + bw; st.w = x[k + 1]; break;
    }
    case 'FUSE': {
      if (st.blown) break;
      const i = (V(x, d.nd[0]) - V(x, d.nd[1])) / e.r;
      st.e = (st.e ?? 0) + i * i * c.h;
      if (st.e >= e.i2t) { st.blown = true; st.justBlown = true; events.push({ t: c.t ?? 0, text: `${e.name} schmilzt (I²t = ${st.e.toPrecision(3)} A²s erreicht)`, el: e.name, set: { blown: true } }); }
      break;
    }
  }
}

export function acAnalysis(nl: Netlist, an: Extract<Analysis, { kind: 'ac' }>, opt: Options = DEFAULT_OPTIONS): AcResult {
  const { fstart, fstop, ppd } = an;
  if (!(fstart > 0) || !(fstop >= fstart) || !(ppd >= 1)) throw new SimError('badac', 'Frequenzbereich ungültig: Startfrequenz > 0, Endfrequenz ≥ Startfrequenz.');
  const op = opAnalysis(nl, opt);
  const cmp = compile(nl, opt);
  const r = opSolve(cmp, null, []);
  const c = makeCtx(cmp, r.x);
  c.A.fill(0); c.b.fill(0);
  for (const d of cmp.devs) load(d, c, cmp);
  const n = cmp.size, G = c.A.slice(), B = new Float64Array(n * n);
  for (const d of cmp.devs) reactive(d, (i, j, v) => { if (i >= 0 && j >= 0) B[i * n + j] += v; });
  const br = new Float64Array(n), bi = new Float64Array(n);
  for (const d of cmp.devs) {
    const e = d.el;
    if (e.t === 'V') { const s = srcAc(e.src), ph = s.phase * Math.PI / 180; br[d.br] += s.mag * Math.cos(ph); bi[d.br] += s.mag * Math.sin(ph); }
    if (e.t === 'I') { const s = srcAc(e.src), ph = s.phase * Math.PI / 180; const ir = s.mag * Math.cos(ph), ii = s.mag * Math.sin(ph); if (d.nd[0] >= 0) { br[d.nd[0]] -= ir; bi[d.nd[0]] -= ii; } if (d.nd[1] >= 0) { br[d.nd[1]] += ir; bi[d.nd[1]] += ii; } }
  }
  const nf = fstop === fstart ? 1 : Math.max(2, Math.ceil(Math.log10(fstop / fstart) * ppd) + 1);
  if (nf > 20000) throw new SimError('toomany', 'Zu viele Frequenzpunkte (höchstens 20 000).');
  const F = new Float64Array(nf);
  const NR = cmp.nodes.map(() => new Float64Array(nf)), NI = cmp.nodes.map(() => new Float64Array(nf));
  const ER: Record<string, Float64Array[]> = {}, EIm: Record<string, Float64Array[]> = {};
  for (const d of cmp.devs) { ER[d.el.name] = d.el.n.map(() => new Float64Array(nf)); EIm[d.el.name] = d.el.n.map(() => new Float64Array(nf)); }
  const Ai = new Float64Array(n * n);
  for (let p = 0; p < nf; p++) {
    const f = nf === 1 ? fstart : fstart * Math.pow(fstop / fstart, p / (nf - 1));
    F[p] = f;
    const w = 2 * Math.PI * f;
    for (let i = 0; i < n * n; i++) Ai[i] = w * B[i];
    let xr: Float64Array, xi: Float64Array;
    try { [xr, xi] = solveComplex(n, G, Ai, br, bi); }
    catch (err) {
      if (err instanceof Singular) throw new SimError('singular', `AC-Matrix singulär bei f = ${f.toPrecision(4)} Hz (${varName(cmp, err.index)}).`);
      throw err;
    }
    for (let i = 0; i < cmp.nn; i++) { NR[i][p] = xr[i]; NI[i][p] = xi[i]; }
    for (const d of cmp.devs) {
      const [ir, ii] = acCurrents(d, xr, xi, w);
      for (let k = 0; k < ir.length; k++) { ER[d.el.name][k][p] = ir[k]; EIm[d.el.name][k][p] = ii[k]; }
    }
  }
  const nodes: AcResult['nodes'] = { '0': { re: new Float64Array(nf), im: new Float64Array(nf) } };
  cmp.nodes.forEach((nm, i) => { nodes[nm] = { re: NR[i], im: NI[i] }; });
  const els: AcResult['els'] = {};
  for (const d of cmp.devs) els[d.el.name] = { re: ER[d.el.name], im: EIm[d.el.name] };
  return { ok: true, kind: 'ac', f: F, nodes, els, op, diags: op.diags };
}

function acCurrents(d: Dev, xr: Float64Array, xi: Float64Array, w: number): [number[], number[]] {
  const e = d.el, n = d.nd, k = d.br, st = d.st;
  const dr = (a: number, b: number) => V(xr, a) - V(xr, b), di = (a: number, b: number) => V(xi, a) - V(xi, b);
  const gpair = (g: number, a: number, b: number): [number[], number[]] => { const ir = g * dr(a, b), ii = g * di(a, b); return [[ir, -ir], [ii, -ii]]; };
  switch (e.t) {
    case 'R': return gpair(1 / e.r, n[0], n[1]);
    case 'SW': return gpair(1 / (e.on ? e.ron : e.roff), n[0], n[1]);
    case 'FUSE': return gpair(1 / (st.blown ? ROPEN : e.r), n[0], n[1]);
    case 'C': { const ir = -w * e.c * di(n[0], n[1]), ii = w * e.c * dr(n[0], n[1]); return [[ir, -ir], [ii, -ii]]; }
    case 'L': case 'V': case 'PSU': case 'DCM': return [[xr[k], -xr[k]], [xi[k], -xi[k]]];
    case 'E': return [[xr[k], -xr[k], 0, 0], [xi[k], -xi[k], 0, 0]];
    case 'I': { const s = srcAc(e.src), ph = s.phase * Math.PI / 180; const ir = s.mag * Math.cos(ph), ii = s.mag * Math.sin(ph); return [[ir, -ir], [ii, -ii]]; }
    case 'OA': return [[0, 0, xr[k]], [0, 0, xi[k]]];
    case 'REG': return [[-xr[k], 0, xr[k]], [-xi[k], 0, xi[k]]];
    case 'K': return [[xr[k], -xr[k], xr[k + 1], -xr[k + 1]], [xi[k], -xi[k], xi[k + 1], -xi[k + 1]]];
    case 'RELAY': {
      const gno = 1 / (st.on ? e.ron : e.roff), gnc = 1 / (st.on ? e.roff : e.ron);
      const nr = dr(n[2], n[3]) * gno, ni = di(n[2], n[3]) * gno, cr = dr(n[2], n[4]) * gnc, ci = di(n[2], n[4]) * gnc;
      return [[xr[k], -xr[k], nr + cr, -nr, -cr], [xi[k], -xi[k], ni + ci, -ni, -ci]];
    }
    case 'D': case 'Q': case 'M': {
      const lin = st.lin as { rows: number[]; ctrl: [number, number][]; G: number[][] };
      const ir = e.n.map(() => 0), ii = e.n.map(() => 0);
      const map = e.t === 'M' ? [0, 2] : e.t === 'D' ? [0, 1] : [0, 1, 2];
      lin.rows.forEach((_, r) => {
        let sr = 0, si = 0;
        lin.ctrl.forEach(([a, b], j) => { sr += lin.G[r][j] * dr(a, b); si += lin.G[r][j] * di(a, b); });
        ir[map[r]] = sr; ii[map[r]] = si;
      });
      return [ir, ii];
    }
  }
}

export function simulate(nl: Netlist, an: Analysis, opt: Partial<Options> = {}): Result {
  const o = { ...DEFAULT_OPTIONS, ...opt };
  try {
    if (an.kind === 'op') return opAnalysis(nl, o);
    if (an.kind === 'ac') return acAnalysis(nl, an, o);
    return tranAnalysis(nl, an, o);
  } catch (err: any) {
    const diags: Diagnostic[] = err?.diags || [];
    if (err instanceof SimError) {
      if (!diags.some((d) => d.text === err.message)) diags.unshift({ level: 'error', code: err.code, text: err.message, ...(err.diag || {}) } as Diagnostic);
      return { ok: false, kind: an.kind, error: err.message, code: err.code, diags };
    }
    return { ok: false, kind: an.kind, error: 'Interner Fehler: ' + String(err?.message || err), code: 'internal', diags: [{ level: 'error', code: 'internal', text: String(err?.message || err) }] };
  }
}
