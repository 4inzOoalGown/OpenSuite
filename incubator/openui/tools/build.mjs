import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
export const loadTokens = () => JSON.parse(readFileSync(join(root, 'tokens', 'tokens.json'), 'utf8'));

function hexToRgb(hex) {
  const m = /^#([0-9a-f]{6})$/i.exec(hex);
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function luminance([r, g, b]) {
  const c = [r, g, b].map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
}

export function contrast(a, b) {
  const la = luminance(hexToRgb(a)), lb = luminance(hexToRgb(b));
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

export function checkContrast(t) {
  const fails = [];
  for (const theme of Object.keys(t.color))
    for (const [fg, bg, min] of t.contrast) {
      const c = contrast(t.color[theme][fg], t.color[theme][bg]);
      if (c < min) fails.push(`${theme}: ${fg} on ${bg} = ${c.toFixed(2)} < ${min}`);
    }
  return fails;
}

const vars = (obj, prefix) => Object.entries(obj).map(([k, v]) => `  --ou-${prefix}${k}: ${v};`).join('\n');

export function toCss(t) {
  const shared = [vars(t.font, 'font-'), vars(t.size, ''), vars(t.space, 'space-'), vars(t.radius, 'radius-'), vars(t.motion, 'motion-')].join('\n');
  return `/* OpenUI ${t.version} tokens, generated from tokens/tokens.json */
:root {
${shared}
}
:root, [data-theme="light"] {
${vars(t.color.light, '')}
  color-scheme: light;
}
[data-theme="dark"] {
${vars(t.color.dark, '')}
  color-scheme: dark;
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme]) {
${vars(t.color.dark, '').replace(/^/gm, '  ')}
    color-scheme: dark;
  }
}
`;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const t = loadTokens();
  const fails = checkContrast(t);
  if (fails.length) { console.error(fails.join('\n')); process.exit(1); }
  mkdirSync(join(root, 'dist'), { recursive: true });
  const css = toCss(t);
  writeFileSync(join(root, 'dist', 'tokens.css'), css);
  writeFileSync(join(root, 'dist', 'openui.css'), css + '\n' + readFileSync(join(root, 'css', 'components.css'), 'utf8'));
  writeFileSync(join(root, 'dist', 'tokens.json'), JSON.stringify(t, null, 2));
  console.log(`ok: ${t.contrast.length * Object.keys(t.color).length} contrast pairs pass, dist/ written`);
}
