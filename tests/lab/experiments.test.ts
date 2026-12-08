import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { EXPERIMENTS, compare } from '../../src/modules/lab/experiments.ts';
import { analysisOf, connect, type Project } from '../../src/modules/lab/model.ts';
import { simulate } from '../../src/modules/lab/engine/solver.ts';
import type { Sim } from '../../src/modules/lab/readings.ts';

export function run(pr: Project): Sim {
  const conn = connect(pr);
  assert.deepEqual(conn.diags.filter((d) => d.level === 'error'), []);
  const an = analysisOf(pr.an);
  return { res: simulate(conn.netlist, an), conn, an, ms: 0, stamp: 0, pr };
}

describe('Versuche: Erwartung und Simulation stimmen überein', () => {
  for (const ex of EXPERIMENTS) it(ex.title, () => {
    const pr = ex.build();
    const sim = run(pr);
    assert.ok(sim.res.ok, sim.res.ok ? '' : sim.res.error);
    if (ex.id !== 'relais') assert.ok(!sim.res.diags.some((d) => d.code === 'dangling'), 'offene Enden: ' + sim.res.diags.filter((d) => d.code === 'dangling').map((d) => d.text).join('; '));
    for (const row of ex.rows(pr)) {
      const c = compare(row, sim);
      assert.ok(c.got !== undefined, `${row.label}: kein Messwert`);
      assert.ok(c.ok, `${row.label}: erwartet ${row.expect}, simuliert ${c.got} (${((c.dev ?? 0) * 100).toFixed(2)} %)`);
    }
  });
  it('Spannungsteiler belastet nach Umschalten', () => {
    const pr = EXPERIMENTS.find((e) => e.id === 'teiler')!.build();
    pr.parts.find((p) => p.name === 'S1')!.p.on = true;
    const sim = run(pr);
    for (const row of EXPERIMENTS.find((e) => e.id === 'teiler')!.rows(pr)) assert.ok(compare(row, sim).ok, row.label);
  });
  it('Relais zieht bei geschlossenem Schalter an', () => {
    const ex = EXPERIMENTS.find((e) => e.id === 'relais')!;
    const pr = ex.build();
    pr.parts.find((p) => p.name === 'S1')!.p.on = true;
    const sim = run(pr);
    for (const row of ex.rows(pr)) { const c = compare(row, sim); assert.ok(c.ok, `${row.label}: ${c.got} statt ${row.expect}`); }
  });
});
