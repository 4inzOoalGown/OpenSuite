import { describe, it } from 'node:test';
import { ac, acs, at, close, dc, op, sine, tran } from './helpers.ts';
import { mean, rms } from '../../src/modules/lab/engine/measure.ts';

const R = (name: string, a: string, b: string, r: number) => ({ t: 'R' as const, name, n: [a, b] as [string, string], r });

describe('Gleichstrom', () => {
  it('Ohmsches Gesetz: I = U / R', () => {
    const r = op({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(12) }, R('R1', 'a', '0', 1000)] });
    close(r.els.R1.i[0], 12 / 1000, 1e-9, 0, 'I(R1)');
    close(r.els.V1.p, -12 * 12 / 1000, 1e-9, 0, 'P(V1)');
    close(r.els.R1.p, 0.144, 1e-9, 0, 'P(R1)');
  });
  it('Reihen- und Parallelschaltung', () => {
    const r = op({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(10) }, R('R1', 'a', 'b', 100), R('R2', 'b', '0', 200), R('R3', 'b', '0', 300)] });
    const rp = 200 * 300 / 500, rt = 100 + rp;
    close(-r.els.V1.i[0], 10 / rt, 1e-9, 0, 'Gesamtstrom');
    close(r.nodes.b, 10 * rp / rt, 1e-9, 0, 'U(b)');
    close(r.els.R2.i[0] + r.els.R3.i[0], 10 / rt, 1e-9, 0, 'Knotenregel');
  });
  it('Spannungsteiler unbelastet und belastet', () => {
    close(op({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(9) }, R('R1', 'a', 'b', 10e3), R('R2', 'b', '0', 4.7e3)] }).nodes.b, 9 * 4.7 / 14.7, 1e-9, 0, 'unbelastet');
    close(op({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(9) }, R('R1', 'a', 'b', 10e3), R('R2', 'b', '0', 10e3), R('RL', 'b', '0', 10e3)] }).nodes.b, 3, 1e-9, 0, 'belastet');
  });
  it('Kirchhoffsche Gesetze mit zwei Quellen', () => {
    const r = op({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(10) }, { t: 'V', name: 'V2', n: ['c', '0'], src: dc(5) }, R('R1', 'a', 'b', 1e3), R('R2', 'c', 'b', 2e3), R('R3', 'b', '0', 3e3)] });
    const vb = (10 / 1e3 + 5 / 2e3) / (1 / 1e3 + 1 / 2e3 + 1 / 3e3);
    close(r.nodes.b, vb, 1e-9, 0, 'Knotenpotential');
    close(r.els.R1.i[1] + r.els.R2.i[1] + r.els.R3.i[0], 0, 0, 1e-12, 'Knotenregel');
    close((10 - r.nodes.b) - r.els.R1.i[0] * 1e3, 0, 0, 1e-9, 'Maschenregel');
  });
  it('Stromquelle in Widerstandsnetz', () => {
    const r = op({ els: [{ t: 'I', name: 'I1', n: ['0', 'a'], src: dc(2e-3) }, R('R1', 'a', '0', 1e3), R('R2', 'a', '0', 1e3)] });
    close(r.nodes.a, 1, 1e-9, 0, 'U = I · (R1 ∥ R2)');
  });
});

describe('Transient', () => {
  it('RC: Laden mit τ = R·C', () => {
    const r = tran({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(10) }, R('R1', 'a', 'b', 1e3), { t: 'C', name: 'C1', n: ['b', '0'], c: 1e-6, ic: 0 }] }, { tstop: 5e-3, tstep: 5e-6, uic: true });
    for (const x of [0.5e-3, 1e-3, 2e-3, 3e-3, 5e-3]) close(at(r.t, r.nodes.b, x), 10 * (1 - Math.exp(-x / 1e-3)), 1e-3, 1e-4, `u(${x})`);
    close(at(r.t, r.els.C1.i[0], 1e-3), 10 / 1e3 * Math.exp(-1), 2e-3, 1e-7, 'i(τ)');
  });
  it('RC: Entladen aus dem Arbeitspunkt (Rechteck)', () => {
    const src = { dc: 0, wave: { kind: 'pulse' as const, v1: 5, v2: 0, td: 1e-3, tr: 1e-9, tf: 1e-9, pw: 1, per: 0 } };
    const r = tran({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src }, R('R1', 'a', 'b', 10e3), { t: 'C', name: 'C1', n: ['b', '0'], c: 100e-9 }] }, { tstop: 6e-3, tstep: 5e-6, uic: false });
    close(at(r.t, r.nodes.b, 0.9e-3), 5, 1e-6, 1e-6, 'Arbeitspunkt');
    close(at(r.t, r.nodes.b, 2e-3), 5 * Math.exp(-1), 2e-3, 1e-4, 'u(td+τ)');
  });
  it('RL: Stromanstieg mit τ = L/R', () => {
    const r = tran({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(10) }, R('R1', 'a', 'b', 100), { t: 'L', name: 'L1', n: ['b', '0'], l: 10e-3, ic: 0 }] }, { tstop: 0.5e-3, tstep: 0.5e-6, uic: true });
    for (const x of [0.05e-3, 0.1e-3, 0.3e-3]) close(at(r.t, r.els.L1.i[0], x), 0.1 * (1 - Math.exp(-x / 1e-4)), 1e-3, 1e-6, `i(${x})`);
  });
  it('RLC: gedämpfte Schwingung mit ω_d', () => {
    const Rv = 10, L = 1e-3, C = 1e-6;
    const r = tran({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(1) }, R('R1', 'a', 'b', Rv), { t: 'L', name: 'L1', n: ['b', 'c'], l: L, ic: 0 }, { t: 'C', name: 'C1', n: ['c', '0'], c: C, ic: 0 }] }, { tstop: 2e-3, tstep: 0.5e-6, uic: true });
    const a = Rv / (2 * L), w0 = 1 / Math.sqrt(L * C), wd = Math.sqrt(w0 * w0 - a * a);
    const exact = (t: number) => 1 - Math.exp(-a * t) * (Math.cos(wd * t) + a / wd * Math.sin(wd * t));
    for (const x of [1e-4, 3e-4, 7e-4, 1.5e-3]) close(at(r.t, r.nodes.c, x), exact(x), 0, 2e-3, `u_C(${x})`);
  });
  it('Sinus: Effektivwert und Mittelwert', () => {
    const r = tran({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: sine(325.27, 50) }, R('R1', 'a', '0', 100)] }, { tstop: 0.1, tstep: 1e-5, uic: false });
    close(rms(r.t, r.nodes.a, 0.02, 0.1), 325.27 / Math.SQRT2, 1e-4, 0, 'U_eff');
    close(mean(r.t, r.nodes.a, 0.02, 0.1), 0, 0, 0.05, 'Mittelwert');
  });
});

describe('Wechselstrom (AC)', () => {
  it('RLC-Reihenschwingkreis: Resonanzfrequenz, Güte', () => {
    const Rv = 10, L = 1e-3, C = 1e-6, f0 = 1 / (2 * Math.PI * Math.sqrt(L * C));
    const nl = { els: [{ t: 'V' as const, name: 'V1', n: ['a', '0'] as [string, string], src: acs(1) }, R('R1', 'a', 'b', Rv), { t: 'L' as const, name: 'L1', n: ['b', 'c'] as [string, string], l: L }, { t: 'C' as const, name: 'C1', n: ['c', '0'] as [string, string], c: C }] };
    const r = ac(nl, { fstart: f0, fstop: f0, ppd: 1 });
    close(r.els.R1.re[0][0], 1 / Rv, 1e-9, 0, 'Re I(f0)');
    close(r.els.R1.im[0][0], 0, 0, 1e-9, 'Im I(f0)');
    const Qf = Math.sqrt(L / C) / Rv;
    close(Math.hypot(r.nodes.c.re[0], r.nodes.c.im[0]), Qf, 1e-6, 0, 'Spannungsüberhöhung = Güte');
    const fl = f0 * (Math.sqrt(1 + 1 / (4 * Qf * Qf)) - 1 / (2 * Qf));
    const r2 = ac(nl, { fstart: fl, fstop: fl, ppd: 1 });
    close(Math.hypot(r2.els.R1.re[0][0], r2.els.R1.im[0][0]), 1 / Rv / Math.SQRT2, 1e-6, 0, '−3-dB-Grenze');
  });
  it('RC-Tiefpass: Betrag und Phase bei der Grenzfrequenz', () => {
    const Rv = 1e3, C = 159.15494e-9, fc = 1 / (2 * Math.PI * Rv * C);
    const r = ac({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: acs(1) }, R('R1', 'a', 'b', Rv), { t: 'C', name: 'C1', n: ['b', '0'], c: C }] }, { fstart: fc, fstop: fc, ppd: 1 });
    close(Math.hypot(r.nodes.b.re[0], r.nodes.b.im[0]), 1 / Math.SQRT2, 1e-9, 0, '|H|');
    close(Math.atan2(r.nodes.b.im[0], r.nodes.b.re[0]) * 180 / Math.PI, -45, 1e-9, 0, 'φ');
  });
  it('RL: Phasenverschiebung zwischen Spannung und Strom', () => {
    const f = 50, Rv = 40, XL = 30, L = XL / (2 * Math.PI * f);
    const r = ac({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: sine(325.27, f) }, R('R1', 'a', 'b', Rv), { t: 'L', name: 'L1', n: ['b', '0'], l: L }] }, { fstart: f, fstop: f, ppd: 1 });
    const phiI = Math.atan2(r.els.R1.im[0][0], r.els.R1.re[0][0]) * 180 / Math.PI;
    close(phiI, -Math.atan2(XL, Rv) * 180 / Math.PI, 1e-9, 0, 'Strom eilt nach');
    close(Math.hypot(r.els.R1.re[0][0], r.els.R1.im[0][0]), 325.27 / 50, 1e-9, 0, '|I| = Û / |Z|');
  });
  it('Drehstrom Stern und Dreieck: Leistung', () => {
    const f = 50, Up = 230 * Math.SQRT2, Rv = 40, L = 30 / (2 * Math.PI * f);
    const ph = [0, -120, 120];
    const src = ph.map((p, i) => ({ t: 'V' as const, name: `V${i + 1}`, n: [`L${i + 1}`, '0'] as [string, string], src: sine(Up, f, p) }));
    const star = [...src, ...[1, 2, 3].flatMap((i) => [R(`R${i}`, `L${i}`, `x${i}`, Rv), { t: 'L' as const, name: `X${i}`, n: [`x${i}`, 'S'] as [string, string], l: L }]), R('RN', 'S', '0', 1e6)];
    const r = ac({ els: star }, { fstart: f, fstop: f, ppd: 1 });
    let P = 0;
    for (const i of [1, 2, 3]) P += 0.5 * (r.els[`R${i}`].re[0][0] ** 2 + r.els[`R${i}`].im[0][0] ** 2) * Rv;
    close(P, 3 * 230 ** 2 * Rv / (Rv ** 2 + 30 ** 2), 1e-6, 0, 'P Stern');
    close(Math.hypot(r.nodes.S.re[0], r.nodes.S.im[0]), 0, 0, 1e-6, 'Sternpunkt symmetrisch');
    const delta = [...src, ...[[1, 2], [2, 3], [3, 1]].flatMap(([a, b]) => [R(`R${a}${b}`, `L${a}`, `y${a}${b}`, Rv), { t: 'L' as const, name: `X${a}${b}`, n: [`y${a}${b}`, `L${b}`] as [string, string], l: L }])];
    const d = ac({ els: delta }, { fstart: f, fstop: f, ppd: 1 });
    let Pd = 0;
    for (const k of ['R12', 'R23', 'R31']) Pd += 0.5 * (d.els[k].re[0][0] ** 2 + d.els[k].im[0][0] ** 2) * Rv;
    close(Pd, 3 * (230 * Math.sqrt(3)) ** 2 * Rv / (Rv ** 2 + 30 ** 2), 1e-6, 0, 'P Dreieck = 3 · P Stern');
    close(Pd / P, 3, 1e-6, 0, 'Verhältnis');
  });
  it('Leistungsfaktor: P, Q, S, cos φ', () => {
    const f = 50, Rv = 40, XL = 30, L = XL / (2 * Math.PI * f), Up = 230 * Math.SQRT2;
    const r = ac({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: sine(Up, f) }, R('R1', 'a', 'b', Rv), { t: 'L', name: 'L1', n: ['b', '0'], l: L }] }, { fstart: f, fstop: f, ppd: 1 });
    const ir = -r.els.V1.re[0][0], ii = -r.els.V1.im[0][0];
    const P = 0.5 * (Up * ir), Qv = 0.5 * (-Up * ii), S = 0.5 * Up * Math.hypot(ir, ii);
    close(P / S, 0.8, 1e-9, 0, 'cos φ');
    close(P, 230 ** 2 * Rv / 2500, 1e-9, 0, 'P');
    close(Qv, 230 ** 2 * XL / 2500, 1e-9, 0, 'Q');
  });
});
