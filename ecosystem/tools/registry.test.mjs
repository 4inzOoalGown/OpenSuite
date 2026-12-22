import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { validate, render, REGISTRY } from './registry.mjs';

const reg = () => JSON.parse(readFileSync(REGISTRY, 'utf8'));

test('registry is valid', () => assert.deepEqual(validate(reg()), []));

test('all assignment projects A01..H02 are present', () => {
  const ids = new Set(reg().projects.map((p) => p.id));
  const want = { A: 10, B: 5, C: 10, D: 9, E: 8, F: 8, G: 7, H: 2 };
  for (const [c, n] of Object.entries(want))
    for (let i = 1; i <= n; i++) assert.ok(ids.has(`${c}${String(i).padStart(2, '0')}`), `${c}${i}`);
});

test('rejects duplicates, unknown stage and dependency', () => {
  const r = reg();
  r.projects.push({ ...r.projects[0] });
  r.projects[1] = { ...r.projects[1], stage: 'Done', dependencies: ['Nope'] };
  const e = validate(r).join('\n');
  assert.match(e, /duplicate id/);
  assert.match(e, /unknown stage Done/);
  assert.match(e, /unknown dependency Nope/);
});

test('advanced stage without build or test record is rejected', () => {
  const r = reg();
  r.projects[0] = { ...r.projects[0], stage: 'Beta', build: 'none', tests: 'none' };
  assert.match(validate(r).join('\n'), /needs a build or test record/);
});

test('render lists every project once', () => {
  const r = reg();
  const md = render(r);
  for (const p of r.projects) assert.ok(md.includes(`| ${p.id} |`), p.id);
});
