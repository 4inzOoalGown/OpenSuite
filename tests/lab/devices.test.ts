import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { close, dc, op, tran } from './helpers.ts';
import { REGULATORS } from '../../src/modules/lab/engine/models.ts';

describe('Bauteilmodelle', () => {
  it('Z-Diode stabilisiert in Sperrrichtung', () => {
    const r = op({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(12) }, { t: 'R', name: 'R1', n: ['a', 'k'], r: 470 }, { t: 'D', name: 'Z1', n: ['0', 'k'], m: { is: 1e-14, n: 1, bv: 5.1, ibv: 5e-3 } }] });
    assert.ok(r.nodes.k > 5.1 && r.nodes.k < 5.3, `U_Z = ${r.nodes.k}`);
  });
  it('Netzgerät: Strombegrenzung (CC) und Konstantspannung (CV)', () => {
    const cc = op({ els: [{ t: 'PSU', name: 'P1', n: ['a', '0'], v: 12, ilim: 0.1 }, { t: 'R', name: 'R1', n: ['a', '0'], r: 10 }] });
    close(cc.nodes.a, 1, 1e-9, 0, 'U bei Begrenzung');
    assert.equal(cc.els.P1.state?.cc, true);
    const cv = op({ els: [{ t: 'PSU', name: 'P1', n: ['a', '0'], v: 12, ilim: 2 }, { t: 'R', name: 'R1', n: ['a', '0'], r: 10 }] });
    close(cv.nodes.a, 12, 1e-9, 0, 'U ohne Begrenzung');
    assert.equal(cv.els.P1.state?.cc, false);
  });
  it('Spannungsregler: Regelung und Dropout', () => {
    const m = REGULATORS['7805'].m;
    const a = op({ els: [{ t: 'V', name: 'V1', n: ['i', '0'], src: dc(9) }, { t: 'REG', name: 'U1', n: ['i', '0', 'o'], m }, { t: 'R', name: 'RL', n: ['o', '0'], r: 100 }] });
    close(a.nodes.o, 5, 1e-3, 0, 'U_aus');
    close(-a.els.V1.i[0], 0.05 + m.iq, 1e-3, 0, 'I_ein = I_aus + I_q');
    const b = op({ els: [{ t: 'V', name: 'V1', n: ['i', '0'], src: dc(6) }, { t: 'REG', name: 'U1', n: ['i', '0', 'o'], m }, { t: 'R', name: 'RL', n: ['o', '0'], r: 100 }] });
    close(b.nodes.o, 4, 0.01, 0, 'U_aus im Dropout');
  });
  it('Gleichstrommotor: stationäre Drehzahl', () => {
    const ra = 2, ke = 0.02, B = 5e-6, V = 12;
    const r = op({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(V) }, { t: 'DCM', name: 'M1', n: ['a', '0'], ra, la: 1e-3, ke, j: 1e-5, b: B, tl: 0 }] });
    const w = V / (ra * B / ke + ke);
    close(r.els.M1.state!.rpm as number, w * 60 / (2 * Math.PI), 1e-9, 0, 'Drehzahl');
    const t = tran({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(V) }, { t: 'DCM', name: 'M1', n: ['a', '0'], ra, la: 1e-3, ke, j: 1e-5, b: B, tl: 0 }] }, { tstop: 1, tstep: 1e-3, uic: true });
    const iEnd = t.els.M1.i[0][t.t.length - 1];
    close(iEnd, B * w / ke, 0.02, 0, 'Leerlaufstrom nach Hochlauf');
    assert.ok(t.els.M1.i[0].some((i) => i > 1), 'Anlaufstrom deutlich höher');
  });
  it('Sicherung schmilzt nach I²t', () => {
    const r = tran({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(10) }, { t: 'FUSE', name: 'F1', n: ['a', 'b'], r: 0.01, inom: 1, i2t: 1 }, { t: 'R', name: 'R1', n: ['b', '0'], r: 0.99 }] }, { tstop: 0.05, tstep: 1e-5, uic: false });
    assert.equal(r.events.length, 1);
    close(r.events[0].t, 0.01, 0.01, 0, 'Schmelzzeit = I²t / I²');
    assert.ok(Math.abs(r.els.F1.i[0][r.t.length - 1]) < 1e-6, 'Strom unterbrochen');
  });
  it('Relais zieht an und schaltet Last', () => {
    const els = [
      { t: 'V' as const, name: 'V1', n: ['v', '0'] as [string, string], src: dc(12) },
      { t: 'SW' as const, name: 'S1', n: ['v', 's'] as [string, string], on: true, ron: 0.01, roff: 1e9 },
      { t: 'RELAY' as const, name: 'K1', n: ['s', '0', 'v', 'l', 'x'] as [string, string, string, string, string], rc: 400, lc: 0.5, ipull: 0.02, idrop: 0.008, ron: 0.05, roff: 1e9 },
      { t: 'R' as const, name: 'RL', n: ['l', '0'], r: 100 },
      { t: 'R' as const, name: 'RX', n: ['x', '0'], r: 100 },
    ];
    const r = op({ els });
    assert.equal(r.els.K1.state?.on, true);
    close(r.nodes.l, 12 * 100 / 100.05, 1e-6, 0, 'Last am Schliesser');
    const t = tran({ els }, { tstop: 0.02, tstep: 1e-5, uic: true });
    close(t.events[0].t, -0.5 / 400 * Math.log(1 - 0.02 / (12 / 400)), 0.01, 0, 'Anzugszeit aus τ = L/R');
    const off = op({ els: els.map((e) => (e.t === 'SW' ? { ...e, on: false } : e)) });
    assert.equal(off.els.K1.state?.on, false);
    assert.ok(Math.abs(off.nodes.x - 12 * 100 / 100.05) < 1e-3, 'Öffner geschlossen');
  });
  it('Transformator: Übersetzungsverhältnis', () => {
    const r = tran({ els: [{ t: 'V', name: 'V1', n: ['p', '0'], src: { dc: 0, wave: { kind: 'sine', vo: 0, va: 325, freq: 50, phase: 0, td: 0, theta: 0 } } }, { t: 'K', name: 'T1', n: ['p', '0', 's', '0'], l1: 10, l2: 0.1, k: 0.9999, r1: 0.5, r2: 0.005 }, { t: 'R', name: 'RL', n: ['s', '0'], r: 1000 }] }, { tstop: 0.1, tstep: 2e-5, uic: false });
    let mx = 0;
    for (let i = 0; i < r.t.length; i++) if (r.t[i] > 0.06) mx = Math.max(mx, r.nodes.s[i]);
    close(mx, 32.5, 0.01, 0, 'Û₂ ≈ Û₁ · √(L₂/L₁)');
  });
});
