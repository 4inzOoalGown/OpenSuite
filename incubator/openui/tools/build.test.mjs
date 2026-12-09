import test from 'node:test';
import assert from 'node:assert/strict';
import { loadTokens, checkContrast, contrast, toCss } from './build.mjs';

test('contrast formula matches WCAG reference values', () => {
  assert.equal(contrast('#000000', '#ffffff').toFixed(2), '21.00');
  assert.equal(contrast('#777777', '#ffffff').toFixed(2), '4.48');
});

test('all declared token pairs meet their contrast minimum', () => assert.deepEqual(checkContrast(loadTokens()), []));

test('light and dark define the same colour tokens', () => {
  const t = loadTokens();
  assert.deepEqual(Object.keys(t.color.light).sort(), Object.keys(t.color.dark).sort());
});

test('css exposes every token as a custom property', () => {
  const t = loadTokens();
  const css = toCss(t);
  for (const k of Object.keys(t.color.light)) assert.ok(css.includes(`--ou-${k}:`), k);
  for (const k of Object.keys(t.size)) assert.ok(css.includes(`--ou-${k}:`), k);
});

test('no custom property name is defined by two token groups', () => {
  const t = loadTokens();
  const seen = new Map();
  const groups = { font: 'font-', size: '', space: 'space-', radius: 'radius-', motion: 'motion-', color: '' };
  for (const [g, prefix] of Object.entries(groups)) {
    const keys = g === 'color' ? Object.keys(t.color.light) : Object.keys(t[g]);
    for (const k of keys) {
      const name = `--ou-${prefix}${k}`;
      assert.ok(!seen.has(name), `${name} defined by ${seen.get(name)} and ${g}`);
      seen.set(name, g);
    }
  }
});

test('components only reference defined tokens', async () => {
  const { readFileSync } = await import('node:fs');
  const css = toCss(loadTokens());
  const comp = readFileSync(new URL('../css/components.css', import.meta.url), 'utf8');
  const used = new Set([...comp.matchAll(/var\((--ou-[\w-]+)/g)].map((m) => m[1]));
  for (const v of used) assert.ok(css.includes(`${v}:`), `${v} is not defined`);
});
