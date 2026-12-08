import { describe, it } from 'node:test';
import { readFileSync } from 'node:fs';
import { simulate } from '../../src/modules/lab/engine/solver.ts';
import { REF_CASES } from './cases.ts';
import { at, close } from './helpers.ts';

const ref = JSON.parse(readFileSync(new URL('./reference/ngspice.json', import.meta.url), 'utf8'));

describe(`Vergleich mit ngspice (${ref.generator})`, () => {
  for (const c of REF_CASES) it(c.id, () => {
    const r = simulate(c.nl, c.an);
    if (!r.ok) throw new Error(r.error);
    const cols = ref.cases[c.id].cols;
    if (r.kind === 'op') for (const n of c.nodes) close(r.nodes[n], cols[`v(${n})`][0], 1e-4, 1e-6, `V(${n})`);
    if (r.kind === 'tran') for (const n of c.nodes) for (const x of c.at!) close(at(r.t, r.nodes[n], x), at(cols.time, cols[`v(${n})`], x), 0, 0.01 * Math.max(...cols[`v(${n})`].map(Math.abs)), `v(${n}, ${x} s)`);
    if (r.kind === 'ac') for (const n of c.nodes) cols.frequency.forEach((f: number, k: number) => {
      const i = r.f.findIndex((x) => Math.abs(x - f) / f < 1e-6);
      if (i < 0) throw new Error(`Frequenz ${f} fehlt`);
      const m0 = Math.hypot(cols[`vr(${n})`][k], cols[`vi(${n})`][k]);
      close(r.nodes[n].re[i], cols[`vr(${n})`][k], 0, 1e-3 * m0 + 1e-9, `Re V(${n}, ${f} Hz)`);
      close(r.nodes[n].im[i], cols[`vi(${n})`][k], 0, 1e-3 * m0 + 1e-9, `Im V(${n}, ${f} Hz)`);
    });
  });
});
