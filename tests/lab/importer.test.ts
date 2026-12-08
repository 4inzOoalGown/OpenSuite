import { test } from 'node:test';
import assert from 'node:assert/strict';
import { REF_CASES } from './cases.ts';
import { netlistToProject } from '../../src/modules/lab/importer.ts';
import { connect } from '../../src/modules/lab/model.ts';
import { fromSpice, toSpice } from '../../src/modules/lab/engine/spice.ts';
import { simulate } from '../../src/modules/lab/engine/solver.ts';
import type { Result } from '../../src/modules/lab/engine/types.ts';
import { close } from './helpers.ts';

function sample(r: Result, node: string): number[] {
  assert.ok(r.ok, r.ok ? '' : r.error);
  if (r.kind === 'op') return [r.nodes[node]];
  if (r.kind === 'tran') { const y = r.nodes[node]; return [0.25, 0.5, 0.75, 1].map((f) => y[Math.round(f * (y.length - 1))]); }
  const z = r.nodes[node]; return [0, Math.floor(r.f.length / 2), r.f.length - 1].map((k) => Math.hypot(z.re[k], z.im[k]));
}

for (const c of REF_CASES) {
  const importable = c.nl.els.every((e) => ['R', 'C', 'L', 'V', 'I', 'E', 'D', 'Q', 'M', 'K'].includes(e.t));
  test(`Import als Schaltplan: ${c.id}`, { skip: importable ? false : 'enthält Verhaltensmodelle ohne SPICE-Gegenstück' }, () => {
    const { pr, warnings } = netlistToProject(c.nl, c.an, c.id);
    const conn = connect(pr);
    assert.deepEqual(conn.diags.filter((d) => d.level === 'error'), []);
    const a = simulate(c.nl, c.an), b = simulate(conn.netlist, c.an);
    for (const n of c.nodes) {
      const x = sample(a, n), y = sample(b, n);
      x.forEach((v, i) => close(y[i], v, 1e-6, 1e-9, `${c.id} ${n}[${i}]`));
    }
    assert.ok(warnings.every((w) => typeof w === 'string'));
  });
}

test('SPICE-Text → Schaltplan → gleiche Netzliste', () => {
  const text = '* RC\nV1 in 0 PULSE(0 5 0 1u 1u 1m 2m)\nR1 in out 1k\nC1 out 0 1u\n.tran 10u 4m\n.end\n';
  const r = fromSpice(text);
  assert.deepEqual(r.errors, []);
  const { pr } = netlistToProject(r.netlist, r.analysis, 'RC');
  assert.equal(pr.an.mode, 'tran');
  const conn = connect(pr);
  const back = fromSpice(toSpice(conn.netlist).text).netlist;
  const sig = (els: typeof back.els) => els.map((e) => `${e.t}:${e.name}:${e.n.join(',')}`).sort();
  assert.deepEqual(sig(back.els), sig(r.netlist.els));
});

test('Import als Schaltplan: P-MOSFET und Stromquelle', async () => {
  const { MOSFETS } = await import('../../src/modules/lab/engine/models.ts');
  const nl = { els: [
    { t: 'V' as const, name: 'V1', n: ['v', '0'], src: { dc: 10 } },
    { t: 'V' as const, name: 'VG', n: ['g', '0'], src: { dc: 6 } },
    { t: 'M' as const, name: 'M1', n: ['d', 'g', 'v'], m: MOSFETS.BS250.m },
    { t: 'R' as const, name: 'RL', n: ['d', '0'], r: 100 },
    { t: 'I' as const, name: 'I1', n: ['0', 'x'], src: { dc: 1e-3 } },
    { t: 'R' as const, name: 'RX', n: ['x', '0'], r: 2000 },
  ] };
  const { pr } = netlistToProject(nl, { kind: 'op' }, 'pmos');
  const a = simulate(nl, { kind: 'op' }), b = simulate(connect(pr).netlist, { kind: 'op' });
  assert.ok(a.ok && b.ok && a.kind === 'op' && b.kind === 'op');
  for (const n of ['d', 'x']) close(b.nodes[n], a.nodes[n], 1e-6, 1e-9, n);
  assert.ok(Math.abs(a.nodes.d) > 0.1 && Math.abs(a.nodes.x - 2) < 1e-6);
});
