// Holt die einzelnen Rechen- und Planungsseiten (Lichtberechnung, Elektroplaner-Toolbox, Beleuchtungsplaner,
// Schema-Generator) nach public/tools/ und ersetzt Google Fonts durch mitgelieferte Schriften (offline, USB-Stick).
// Quelle: TOOLS_DIR=…  oder der Lichtplaner-Ordner (../Lichtplaner, Desktop\Lichtplaner)
import fs from 'fs';
import path from 'path';
import os from 'os';

export const TOOLS = [
  { id: 'lichtberechnung', dir: 'lichtberechnung', title: 'Lichtberechnung' },
  { id: 'elektro', dir: 'elektroplaner-toolbox', title: 'Elektroplaner-Toolbox' },
  { id: 'beleuchtung', dir: 'beleuchtungsplaner', title: 'Beleuchtungsplaner' },
  { id: 'schema', dir: 'schema-generator', title: 'Schema-Generator' },
];

const cands = [process.env.TOOLS_DIR, process.env.LUX_DIR, path.resolve('..', 'Lichtplaner'), path.join(os.homedir(), 'Desktop', 'Lichtplaner')].filter(Boolean);
const src = cands.find((d) => fs.existsSync(path.join(d, TOOLS[0].dir, 'index.html')));
if (!src) { console.error('Seiten nicht gefunden (gesucht: ' + cands.join(', ') + '). TOOLS_DIR setzen.'); process.exit(1); }
const out = path.resolve('public', 'tools');
fs.mkdirSync(out, { recursive: true });

// Schriften: Barlow 400/500/600, Barlow Semi Condensed 500/600/700, nur woff2
const fontsDir = path.join(out, 'fonts');
fs.rmSync(fontsDir, { recursive: true, force: true });
fs.mkdirSync(path.join(fontsDir, 'files'), { recursive: true });
let css = '/* Barlow und Barlow Semi Condensed (SIL Open Font License), aus @fontsource */\n';
for (const [pkg, weights] of [['barlow', [400, 500, 600]], ['barlow-semi-condensed', [500, 600, 700]]]) {
  const base = path.resolve('node_modules', '@fontsource', pkg);
  for (const w of weights) {
    let c = fs.readFileSync(path.join(base, `${w}.css`), 'utf8');
    c = c.replace(/, url\(\.\/files\/[^)]+\.woff\) format\('woff'\)/g, '');
    for (const m of c.matchAll(/url\(\.\/files\/([^)]+\.woff2)\)/g)) fs.copyFileSync(path.join(base, 'files', m[1]), path.join(fontsDir, 'files', m[1]));
    css += c + '\n';
  }
}
fs.writeFileSync(path.join(fontsDir, 'fonts.css'), css);

const manifest = [];
for (const t of TOOLS) {
  const f = path.join(src, t.dir, 'index.html');
  if (!fs.existsSync(f)) { console.warn('fehlt:', f); continue; }
  let html = fs.readFileSync(f, 'utf8');
  const before = html.length;
  html = html.replace(/<link[^>]+fonts\.(googleapis|gstatic)\.com[^>]*>\s*/g, '');
  html = html.replace(/<\/head>/i, '<link rel="stylesheet" href="../fonts/fonts.css">\n</head>');
  const ext = html.match(/(src|href)="https?:\/\/[^"]+"/g) || [];
  fs.mkdirSync(path.join(out, t.id), { recursive: true });
  fs.writeFileSync(path.join(out, t.id, 'index.html'), html);
  manifest.push({ id: t.id, title: t.title, file: `tools/${t.id}/index.html` });
  console.log(`${t.title}: ${(before / 1024).toFixed(0)} KB${ext.length ? ', noch extern: ' + ext.join(' ') : ''}`);
}
fs.writeFileSync(path.join(out, 'tools.json'), JSON.stringify(manifest, null, 2));
console.log(`public/tools: ${manifest.length} Seiten, Schriften ${fs.readdirSync(path.join(fontsDir, 'files')).length} Dateien`);
