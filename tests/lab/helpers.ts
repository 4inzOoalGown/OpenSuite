import assert from 'node:assert/strict';
import { simulate } from '../../src/modules/lab/engine/solver.ts';
import type { AcResult, Analysis, Netlist, OpResult, TranResult } from '../../src/modules/lab/engine/types.ts';

export const dc = (v: number) => ({ dc: v });
export const acs = (mag: number, phase = 0) => ({ dc: 0, ac: { mag, phase } });
export const sine = (va: number, freq: number, phase = 0) => ({ dc: 0, wave: { kind: 'sine' as const, vo: 0, va, freq, phase, td: 0, theta: 0 } });

export function close(actual: number, expected: number, rel: number, abs = 1e-12, what = '') {
  const tol = rel * Math.abs(expected) + abs;
  assert.ok(Number.isFinite(actual), `${what}: Ergebnis ${actual} ist keine Zahl`);
  assert.ok(Math.abs(actual - expected) <= tol, `${what}: ${actual} statt ${expected} (Toleranz ±${tol.toExponential(2)})`);
}

export function op(nl: Netlist): OpResult {
  const r = simulate(nl, { kind: 'op' });
  if (!r.ok) assert.fail(`Simulation fehlgeschlagen: ${r.error}`);
  return r as OpResult;
}
export function tran(nl: Netlist, an: Omit<Extract<Analysis, { kind: 'tran' }>, 'kind'>): TranResult {
  const r = simulate(nl, { kind: 'tran', ...an });
  if (!r.ok) assert.fail(`Simulation fehlgeschlagen: ${r.error}`);
  return r as TranResult;
}
export function ac(nl: Netlist, an: Omit<Extract<Analysis, { kind: 'ac' }>, 'kind'>): AcResult {
  const r = simulate(nl, { kind: 'ac', ...an });
  if (!r.ok) assert.fail(`Simulation fehlgeschlagen: ${r.error}`);
  return r as AcResult;
}
export function at(t: ArrayLike<number>, y: ArrayLike<number>, x: number): number {
  let i = 0;
  while (i < t.length - 2 && t[i + 1] < x) i++;
  const f = (x - t[i]) / (t[i + 1] - t[i]);
  return y[i] + f * (y[i + 1] - y[i]);
}
