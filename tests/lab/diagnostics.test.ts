import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { simulate } from '../../src/modules/lab/engine/solver.ts';
import type { Netlist, Result } from '../../src/modules/lab/engine/types.ts';
import { dc } from './helpers.ts';

function fails(nl: Netlist, code: string, an: any = { kind: 'op' }): Extract<Result, { ok: false }> {
  const r = simulate(nl, an);
  assert.equal(r.ok, false, 'Simulation hätte fehlschlagen müssen');
  if (r.ok) throw new Error();
  assert.equal(r.code, code, r.error);
  assert.ok(!('nodes' in r) && !('els' in r), 'keine Messwerte bei Fehler');
  return r;
}

describe('Fehlerhafte Schaltungen', () => {
  it('ohne Masse', () => { fails({ els: [{ t: 'V', name: 'V1', n: ['a', 'b'], src: dc(1) }, { t: 'R', name: 'R1', n: ['a', 'b'], r: 1 }] }, 'noground'); });
  it('leere Schaltung', () => { fails({ els: [] }, 'empty'); });
  it('schwebender Knoten hinter Kondensator', () => {
    const r = fails({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(1) }, { t: 'C', name: 'C1', n: ['a', 'b'], c: 1e-6 }, { t: 'R', name: 'R1', n: ['b', 'c'], r: 1 }] }, 'floating');
    assert.deepEqual(r.diags[0].nodes, ['b', 'c']);
  });
  it('Stromquelle in Kondensator (kein Gleichstrompfad)', () => { fails({ els: [{ t: 'I', name: 'I1', n: ['0', 'a'], src: dc(1e-3) }, { t: 'C', name: 'C1', n: ['a', '0'], c: 1e-6 }] }, 'floating'); });
  it('MOSFET-Gate offen', () => { fails({ els: [{ t: 'V', name: 'V1', n: ['d', '0'], src: dc(5) }, { t: 'M', name: 'M1', n: ['d', 'g', '0'], m: { pol: 1, vto: 2, kp: 0.1, lambda: 0 } }] }, 'floating'); });
  it('parallele Spannungsquellen (singulär)', () => { const r = fails({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(1) }, { t: 'V', name: 'V2', n: ['a', '0'], src: dc(1) }, { t: 'R', name: 'R1', n: ['a', '0'], r: 1 }] }, 'vloop'); assert.deepEqual(r.diags[0].elements?.sort(), ['V1', 'V2']); });
  it('Spannungsquelle mit idealer Spule kurzgeschlossen', () => { fails({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(1) }, { t: 'L', name: 'L1', n: ['a', '0'], l: 1e-3 }] }, 'vloop'); });
  it('Spannungsquelle mit Leitung kurzgeschlossen', () => { fails({ els: [{ t: 'V', name: 'V1', n: ['0', '0'], src: dc(1) }, { t: 'R', name: 'R1', n: ['a', '0'], r: 1 }] }, 'vshort'); });
  it('Widerstand 0 Ω', () => { fails({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(1) }, { t: 'R', name: 'R1', n: ['a', '0'], r: 0 }] }, 'badvalue'); });
  it('Transient: ungültige Zeiten', () => { fails({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(1) }, { t: 'R', name: 'R1', n: ['a', '0'], r: 1 }] }, 'badtran', { kind: 'tran', tstop: 1e-3, tstep: 1e-2, uic: false }); });
  it('Transient: zu viele Schritte', () => { fails({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(1) }, { t: 'R', name: 'R1', n: ['a', '0'], r: 1 }] }, 'toomany', { kind: 'tran', tstop: 1, tstep: 1e-9, uic: false }); });
  it('offenes Ende ist nur eine Warnung', () => {
    const r = simulate({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(1) }, { t: 'R', name: 'R1', n: ['a', '0'], r: 1 }, { t: 'R', name: 'R2', n: ['a', 'x'], r: 1 }] }, { kind: 'op' });
    assert.ok(r.ok);
    assert.ok(r.diags.some((d) => d.code === 'dangling' && d.nodes?.[0] === 'x'));
  });
  it('Kondensatoren mit Anfangsbedingung (UIC) sind ohne Gleichstrompfad lösbar', () => {
    const r = simulate({ els: [{ t: 'V', name: 'V1', n: ['a', '0'], src: dc(1) }, { t: 'C', name: 'C1', n: ['a', 'b'], c: 1e-6 }, { t: 'C', name: 'C2', n: ['b', '0'], c: 1e-6 }] }, { kind: 'tran', tstop: 1e-3, tstep: 1e-5, uic: true });
    assert.ok(r.ok, r.ok ? '' : r.error);
  });
});
