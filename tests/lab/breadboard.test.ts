import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { EXPERIMENTS } from '../../src/modules/lab/experiments.ts';
import { connect, type Project } from '../../src/modules/lab/model.ts';
import { autoLayout, holeName, leads, physLeads, resistorBands, stripAt, validate } from '../../src/modules/lab/breadboard.ts';

const withBoard = (pr: Project): Project => ({ ...pr, bb: autoLayout(pr, connect(pr)) });
const errs = (pr: Project) => validate(pr, connect(pr)).issues.filter((i) => i.level === 'error');
const byName = (pr: Project, n: string) => pr.parts.find((p) => p.name === n)!;

describe('Steckbrett: Raster', () => {
  it('Streifen und Schienen', () => {
    assert.equal(stripAt(30, 4, 3), 'A4');
    assert.equal(stripAt(30, 4, 7), 'A4');
    assert.equal(stripAt(30, 4, 9), 'B4');
    assert.equal(stripAt(30, 4, 8), null);
    assert.equal(stripAt(30, 0, 0), stripAt(30, 29, 0));
    assert.equal(stripAt(30, 30, 0), null);
    assert.equal(holeName(0, 3), 'a1');
    assert.equal(holeName(9, 13), 'j10');
  });
  it('Farbringe', () => {
    assert.deepEqual(resistorBands(4700).slice(0, 3), ['#f2d21b', '#7d3fb5', '#d42a20']);
    assert.deepEqual(resistorBands(100).slice(0, 3), ['#7b4a12', '#111', '#7b4a12']);
    assert.deepEqual(resistorBands(10).slice(0, 3), ['#7b4a12', '#111', '#111']);
  });
});

describe('Steckbrett: automatisch gesteckt und gegen den Schaltplan geprüft', () => {
  for (const ex of EXPERIMENTS) it(ex.title, () => {
    const pr = withBoard(ex.build());
    assert.deepEqual(errs(pr).map((i) => i.text), []);
    const c = validate(pr, connect(pr));
    assert.ok(c.ok && c.complete);
    for (const p of pr.parts) {
      const bp = pr.bb!.parts[p.id];
      if (!bp) continue;
      for (const l of physLeads(p, bp)) if (l.pin !== null && p.type !== 'vac' && !/^(vdc|battery|fgen|psu|vpulse|idc|vcvs|xfmr|relay|motor|ammeter|voltmeter|lamp)$/.test(p.type)) assert.ok(stripAt(pr.bb!.cols, l.x, l.y), `${p.name} ${l.label} nicht im Brett`);
    }
  });
});

describe('Steckbrett: Fehler werden erkannt', () => {
  const base = () => withBoard(EXPERIMENTS.find((e) => e.id === 'bruecke')!.build());
  it('Diode verkehrt herum', () => {
    const pr = base(), d = byName(pr, 'D1'), bp = pr.bb!.parts[d.id];
    const [[x1, y1], [x2, y2]] = leads(d, bp);
    pr.bb!.parts[d.id] = { x: x2, y: y2, x2: x1, y2: y1 };
    const e = errs(pr);
    assert.equal(e.length, 1, e.map((i) => i.text).join('\n'));
    assert.match(e[0].text, /D1 steckt verkehrt herum/);
  });
  it('Widerstand umgedreht ist kein Fehler', () => {
    const pr = base(), r = byName(pr, 'RL'), bp = pr.bb!.parts[r.id];
    const [[x1, y1], [x2, y2]] = leads(r, bp);
    pr.bb!.parts[r.id] = { x: x2, y: y2, x2: x1, y2: y1 };
    assert.deepEqual(errs(pr), []);
  });
  it('fehlende Drahtbrücke', () => {
    const pr = base();
    const j = pr.bb!.jumpers.findIndex((j) => j.y1 >= 0 && j.y2 >= 0);
    assert.ok(j >= 0);
    pr.bb!.jumpers.splice(j, 1);
    assert.ok(errs(pr).some((i) => /Verbindung fehlt/.test(i.text)));
  });
  it('Kurzschluss durch Drahtbrücke', () => {
    const pr = base();
    pr.bb!.jumpers.push({ id: 'k', x1: 0, y1: 0, x2: 0, y2: 1, color: '#000' });
    assert.ok(errs(pr).some((i) => /Falsche Verbindung/.test(i.text)));
  });
  it('doppelt belegtes Loch und nicht gesteckte Bauteile', () => {
    const pr = base(), c = byName(pr, 'C1'), r = byName(pr, 'RL');
    pr.bb!.parts[r.id] = { ...pr.bb!.parts[c.id] };
    assert.ok(errs(pr).some((i) => /doppelt belegt/.test(i.text)));
    delete pr.bb!.parts[r.id];
    const v = validate(pr, connect(pr));
    assert.ok(!v.ok && !v.complete);
    assert.deepEqual(v.unplaced, [r.id]);
  });
  it('Netzspannung wird angemahnt', () => {
    const pr = withBoard(EXPERIMENTS.find((e) => e.id === 'netzteil')!.build());
    const w = validate(pr, connect(pr)).issues.filter((i) => i.level === 'warning');
    assert.ok(w.some((i) => /V1 liefert 230 V/.test(i.text)));
    const ok = withBoard(EXPERIMENTS.find((e) => e.id === 'bruecke')!.build());
    assert.deepEqual(validate(ok, connect(ok)).issues.filter((i) => i.level === 'warning'), []);
  });
  it('Plusschiene nur für Versorgungsnetze', () => {
    const pr = withBoard(EXPERIMENTS.find((e) => e.id === 'invertierer')!.build());
    for (const p of pr.parts) { const bp = pr.bb!.parts[p.id]; if (bp && (p.type === 'R')) for (const l of physLeads(p, bp)) assert.notEqual(l.y, 1, `${p.name} steckt in der Plusschiene`); }
  });
  it('Transistor: Anschlussfolge E-B-C', () => {
    const pr = withBoard(EXPERIMENTS.find((e) => e.id === 'transistor')!.build());
    const q = byName(pr, 'Q1');
    assert.deepEqual(physLeads(q, pr.bb!.parts[q.id]).map((l) => l.label), ['E', 'B', 'C']);
    pr.bb!.parts[q.id] = { ...pr.bb!.parts[q.id], rot: 2, x: pr.bb!.parts[q.id].x + 2 };
    assert.ok(errs(pr).length > 0);
  });
});
