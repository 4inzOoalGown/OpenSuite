import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { connect, emptyProject, newPart, pinCurrents, pinPoints, segmentCurrents, type Project } from '../../src/modules/lab/model.ts';
import { simulate } from '../../src/modules/lab/engine/solver.ts';
import { close } from './helpers.ts';

function divider(): Project {
  const pr = emptyProject('Teiler');
  const v = newPart('vdc', 0, 0, pr.parts); pr.parts.push(v);
  const r1 = { ...newPart('R', 60, -60, pr.parts), rot: 0 as const }; pr.parts.push(r1);
  const r2 = { ...newPart('R', 120, 0, pr.parts), rot: 1 as const }; pr.parts.push(r2);
  const g = newPart('gnd', 0, 60, pr.parts); pr.parts.push(g);
  v.p.v = 10;
  const [vp, vm] = pinPoints(v), [a1, a2] = pinPoints(r1), [b1, b2] = pinPoints(r2);
  const W = (x1: number, y1: number, x2: number, y2: number) => pr.wires.push({ id: `w${pr.wires.length}`, x1, y1, x2, y2 });
  W(vp[0], vp[1], vp[0], a1[1]); W(vp[0], a1[1], a1[0], a1[1]);
  W(a2[0], a2[1], b1[0], a2[1]); W(b1[0], a2[1], b1[0], b1[1]);
  W(b2[0], b2[1], b2[0], 30); W(b2[0], 30, vm[0], 30); W(vm[0], 30, vm[0], vm[1]); W(vm[0], vm[1], 0, 60);
  return pr;
}

describe('Schaltplan-Datenmodell', () => {
  it('Drehung und Spiegelung der Anschlüsse', () => {
    const p = newPart('R', 100, 100, []);
    assert.deepEqual(pinPoints(p), [[70, 100], [130, 100]]);
    assert.deepEqual(pinPoints({ ...p, rot: 1 }), [[100, 70], [100, 130]]);
    assert.deepEqual(pinPoints({ ...p, flip: true }), [[130, 100], [70, 100]]);
  });
  it('Netze aus Leitungen, Masse und T-Abzweig', () => {
    const pr = divider();
    const c = connect(pr);
    assert.deepEqual(c.diags, []);
    assert.equal(new Set(c.netOf.values()).size, 3);
    const r = simulate(c.netlist, { kind: 'op' });
    assert.ok(r.ok && r.kind === 'op');
    if (!r.ok || r.kind !== 'op') return;
    const mid = c.pinNets.get(pr.parts[1].id)![1];
    close(r.nodes[mid], 5, 1e-9, 0, 'Mitte');
    const pi = pinCurrents(c, (n) => r.els[n]?.i);
    const seg = segmentCurrents(pr, c, pi);
    c.segments.forEach((s, i) => {
      const toGnd = s.a === '0,60' || s.b === '0,60';
      close(Math.abs(seg[i]), toGnd ? 0 : 5e-3, 1e-9, 1e-15, `Strom in Leitungsstück ${s.a}–${s.b}`);
    });
  });
  it('Netzlabel verbinden ohne Leitung', () => {
    const pr = emptyProject();
    const v = newPart('vdc', 0, 0, pr.parts); pr.parts.push(v);
    const r = newPart('R', 200, 0, pr.parts); pr.parts.push(r);
    const [vp, vm] = pinPoints(v), [a, b] = pinPoints(r);
    pr.parts.push({ ...newPart('label', vp[0], vp[1], pr.parts), p: { net: 'VCC' } });
    pr.parts.push({ ...newPart('label', a[0], a[1], pr.parts), p: { net: 'VCC' } });
    pr.parts.push(newPart('gnd', vm[0], vm[1], pr.parts));
    pr.parts.push(newPart('gnd', b[0], b[1], pr.parts));
    const c = connect(pr);
    const res = simulate(c.netlist, { kind: 'op' });
    assert.ok(res.ok && res.kind === 'op' && Math.abs(res.nodes.VCC - 12) < 1e-9);
    const seg = segmentCurrents(pr, c, pinCurrents(c, (n) => (res.ok && res.kind === 'op' ? res.els[n]?.i : undefined)));
    assert.equal(seg.length, 0);
  });
  it('offener Anschluss bleibt eigenes Netz', () => {
    const pr = emptyProject();
    pr.parts.push(newPart('R', 0, 0, pr.parts));
    const c = connect(pr);
    assert.equal(new Set(c.pinNets.get(pr.parts[0].id)).size, 2);
    const r = simulate(c.netlist, { kind: 'op' });
    assert.equal(r.ok, false);
  });
});
