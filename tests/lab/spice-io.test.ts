import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { fromSpice, toSpice } from '../../src/modules/lab/engine/spice.ts';
import { parseSpiceNumber } from '../../src/modules/lab/engine/models.ts';
import { simulate } from '../../src/modules/lab/engine/solver.ts';
import { REF_CASES } from './cases.ts';
import { close } from './helpers.ts';

describe('SPICE-Netzlisten', () => {
  it('Zahlen mit SPICE-Vorsätzen', () => {
    assert.equal(parseSpiceNumber('4.7k'), 4700);
    close(parseSpiceNumber('10u'), 1e-5, 1e-12);
    assert.equal(parseSpiceNumber('1meg'), 1e6);
    close(parseSpiceNumber('2.2M'), 2.2e-3, 1e-12);
    close(parseSpiceNumber('100nF'), 1e-7, 1e-12);
  });
  it('Export und Import ergeben dieselben Ergebnisse', () => {
    for (const c of REF_CASES) {
      if (c.nl.els.some((e) => e.t === 'OA')) continue;
      const { text } = toSpice(c.nl, c.an);
      const back = fromSpice(text);
      assert.deepEqual(back.errors, [], c.id + ': ' + back.errors.join('; '));
      assert.equal(back.analysis?.kind, c.an.kind);
      const a = simulate(c.nl, c.an), b = simulate(back.netlist, back.analysis!);
      assert.ok(a.ok && b.ok, c.id);
      if (a.ok && b.ok && a.kind === 'op' && b.kind === 'op') for (const n of c.nodes) close(b.nodes[n], a.nodes[n], 1e-6, 1e-9, `${c.id} ${n}`);
    }
  });
  it('Import mit Modellen, Fortsetzungszeilen und Kopplung', () => {
    const net = `Testschaltung
V1 in 0 DC 0 AC 1 SIN(0 10 1k)
R1 in mid 1k ; Kommentar
D1 mid out D1N4148
+
C1 out 0 10u IC=0
L1 p 0 1
L2 s 0 0.01
K1 L1 L2 0.99
Vp p 0 1
Rs s 0 10
.model D1N4148 D(IS=2.52n RS=0.568 N=1.752 BV=100 IBV=100u)
.tran 10u 5m uic
.end`;
    const r = fromSpice(net);
    assert.deepEqual(r.errors, []);
    assert.equal(r.netlist.els.filter((e) => e.t === 'K').length, 1);
    assert.equal(r.netlist.els.filter((e) => e.t === 'L').length, 0);
    assert.ok(r.warnings.some((w) => /RS/.test(w)), 'nicht unterstützte Modellparameter werden gemeldet');
    assert.deepEqual(r.analysis, { kind: 'tran', tstep: 1e-5, tstop: 5e-3, uic: true });
    const v1 = r.netlist.els.find((e) => e.name === 'V1');
    assert.ok(v1?.t === 'V' && v1.src.wave?.kind === 'sine' && v1.src.ac?.mag === 1);
  });
  it('nicht unterstützte Elemente werden als Fehler gemeldet', () => {
    const r = fromSpice('*x\nX1 a b sub\nJ1 a b c jmod\n.end');
    assert.equal(r.errors.length, 2);
  });
});
