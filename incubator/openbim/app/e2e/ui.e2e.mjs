import { createServer } from 'vite';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const fixtures = resolve(app, '../crates/openbim-core/tests/fixtures');
const bin = process.env.OPENBIM_BIN ?? resolve(app, '../target/debug/openbim' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openbim-e2e-'));
const models = join(dir, 'models');
const data = join(dir, 'data');
const out = join(dir, 'out');
mkdirSync(models);
mkdirSync(out);
for (const f of ['architecture.ifc', 'architecture-rev2.ifc', 'structure.ifc', 'mep.ifc']) copyFileSync(join(fixtures, f), join(models, f));
const sha = (p) => createHash('sha256').update(readFileSync(p)).digest('hex');
const before = Object.fromEntries(readdirSync(models).map((f) => [f, sha(join(models, f))]));
process.env.OPENBIM_BIN = bin;
process.env.OPENBIM_BRIDGE_DATA = data;
const project = () => JSON.parse(readFileSync(join(data, 'project.json'), 'utf8'));
const issuesFile = () => JSON.parse(readFileSync(join(data, 'issues.json'), 'utf8'));
const idOf = (name) => project().models.find((m) => m.name === name).id;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5229, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`); }
}
const assert = (c, m) => { if (!c) throw new Error(m); };

async function eventually(cond, msg, ms = 10000) {
  const end = Date.now() + ms;
  for (;;) {
    if (await cond()) return;
    if (Date.now() > end) return assert(false, typeof msg === 'function' ? await msg() : msg ?? 'condition not met');
    await new Promise((r) => setTimeout(r, 100));
  }
}

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5229/');

const dlg = () => page.locator('dialog[open]');
const toastHas = (s, timeout = 20000) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s, { timeout });
const insp = () => page.locator('.ob-insp-scroll');
const treeRow = (label, kind) => page.locator(`.ob-trow${kind ? `[data-kind="${kind}"]` : ''}`, { hasText: label }).first();
const tab = (k) => page.locator(`[role="tab"][data-tab="${k}"]`).click();
const sb = () => page.locator('.ou-statusbar').innerText();
const clearToasts = () => eventually(() => page.evaluate(() => { const l = document.querySelectorAll('.ou-toast button'); l.forEach((b) => b.click()); return !l.length; }), 'toasts closed');
const shot = async (name) => { if (!shots) return; await clearToasts(); await page.waitForTimeout(150); await page.screenshot({ path: join(shots, `${name}.png`) }); };
const view = (fn, arg) => page.evaluate(fn, arg);
const canvasCenter = async () => { const b = await page.locator('[data-testid="canvas"]').boundingBox(); return { x: b.x + b.width / 2, y: b.y + b.height / 2 }; };
const waitIdle = () => page.waitForFunction(() => !document.querySelector('.ob-loading'), null, { timeout: 30000 });
const addModel = async (file) => {
  await page.getByTestId('add-model').click();
  await page.getByTestId('add-path').fill(join(models, file));
  await dlg().locator('button[type="submit"]').click();
  await dlg().waitFor({ state: 'detached' });
  await waitIdle();
};

await check('starts empty with a hint to add models', async () => {
  await page.locator('.ob-overlay-empty').waitFor();
  assert((await sb()).includes('0 models'), await sb());
});

await check('a missing file is reported with a translated error and nothing is added', async () => {
  await page.getByTestId('add-model').click();
  await page.getByTestId('add-path').fill(join(models, 'missing.ifc'));
  await dlg().locator('button[type="submit"]').click();
  const msg = dlg().locator('.ou-inline-msg');
  await msg.waitFor();
  assert((await msg.innerText()).startsWith('File error'), await msg.innerText());
  await dlg().getByText('Cancel').click();
  assert(!existsSync(join(data, 'project.json')) || project().models.length === 0, 'no model added');
});

await check('architecture (IFC4), structure (IFC2x3, mm) and MEP models are federated', async () => {
  for (const f of ['architecture.ifc', 'structure.ifc', 'mep.ifc']) await addModel(f);
  await page.waitForFunction(() => document.querySelectorAll('.ob-trow[data-kind="model"]').length === 3);
  await page.waitForFunction(() => window.__openbim.viewer.models.size === 3, null, { timeout: 30000 });
  const p = project();
  assert(p.models.map((m) => `${m.name}:${m.discipline}`).join() === 'architecture:architectural,structure:structural,mep:mep_hvac', JSON.stringify(p.models.map((m) => [m.name, m.discipline])));
  await page.waitForFunction(() => document.querySelector('[data-testid="sb-elements"]').innerText.includes('25 visible'));
  const s = await sb();
  assert(s.includes('3 models') && /27 elements/.test(s), s);
  assert((await treeRow('structure', 'model').innerText()).includes('Structure'), await treeRow('structure', 'model').innerText());
  await shot('openbim-federated-light-1280');
});

await check('model inspector shows schema, unit, georeferencing and unsupported geometry', async () => {
  await treeRow('structure', 'model').click();
  await page.getByTestId('model-inspector').waitFor();
  let t = await insp().innerText();
  assert(t.includes('IFC2X3') && t.includes('millimetre (× 0.001 m)') && t.includes('no IfcMapConversion in the file'), t);
  await treeRow('architecture', 'model').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="mapconv"]')?.innerText.includes('2,600,000.000'));
  t = await insp().innerText();
  assert(t.includes('IFCADVANCEDBREP') && t.includes('EPSG:2056'), t);
});

await check('MEP is aligned to the architecture by its map conversion', async () => {
  await treeRow('mep', 'model').click();
  await page.getByTestId('align-ref').selectOption({ label: 'architecture' });
  await page.getByTestId('align-btn').click();
  await toastHas('mep aligned');
  const tr = project().models.find((m) => m.name === 'mep').transform;
  assert(Math.abs(tr.tx - 10) < 1e-9 && tr.ty === 0 && tr.rz_deg === 0, JSON.stringify(tr));
  await page.waitForFunction(() => document.querySelector('[data-testid="tf-tx"]').value === '10.000');
});

await check('storey tree selects a storey and an element shows its properties', async () => {
  await treeRow('EG', 'node').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="sb-sel"]')?.innerText.includes('selected'));
  assert((await insp().innerText()).includes('Elevation'), await insp().innerText());
  const wallGroup = page.locator('.ob-trow[data-kind="group"]', { hasText: 'Wall' }).first();
  await wallGroup.locator('.ob-twisty').click();
  await treeRow('W-01 South', 'el').click();
  await page.getByTestId('element-inspector').waitFor();
  let t;
  await eventually(async () => { t = await insp().innerText(); return t.includes('IFCWALL') && t.includes('Pset_WallCommon') && t.includes('EI 30') && t.includes('Brick 200') && t.includes('R 45 dB') && t.includes('Qto_WallBaseQuantities'); }, async () => t);
  assert(t.includes('House A') && t.includes('EG'), t);
  await shot('openbim-properties-light-1280');
});

await check('isolate, fit and a click on the canvas pick the element under the pointer', async () => {
  const guid = await page.getByTestId('guid').innerText();
  await page.keyboard.press('i');
  await page.keyboard.press('f');
  await page.waitForFunction(() => window.__openbim.viewer.hiddenCount() > 0);
  await treeRow('architecture', 'model').click();
  const c = await canvasCenter();
  await page.mouse.click(c.x, c.y);
  await page.getByTestId('element-inspector').waitFor();
  assert((await page.getByTestId('guid').innerText()) === guid, 'picked the isolated wall');
  await page.waitForFunction(() => {
    const t = document.querySelector('.ou-statusbar')?.innerText ?? '';
    return /1 visible/.test(t) && /26 hidden/.test(t);
  }, null, { timeout: 10000 }).catch(async () => assert(false, (await sb()).replace(/\s+/g, ' ')));
  await page.keyboard.press('Shift+H');
  await page.waitForFunction(() => window.__openbim.viewer.hiddenCount() === 0);
  await page.keyboard.press('h');
  await page.waitForFunction(() => window.__openbim.viewer.hiddenCount() === 1);
  await page.getByTestId('show-all').click();
  await page.waitForFunction(() => window.__openbim.viewer.hiddenCount() === 0);
});

await check('point-to-point measurement on the floor slab', async () => {
  await page.locator('.ob-tsearch input').fill('D-EG');
  await treeRow('D-EG Floor slab', 'el').click();
  await page.keyboard.press('i');
  await page.locator('.ob-tsearch input').fill('');
  const pts = await view(() => {
    const v = window.__openbim.viewer;
    v.fit(v.boxOf(v.selection), [0.02, -0.02, 1]);
    v.renderNow();
    return [v.screenOf([2, 6, 0]), v.screenOf([8, 6, 0])];
  });
  await clearToasts();
  await page.getByTestId('tool-measure').click();
  await page.mouse.click(pts[0].x, pts[0].y);
  await page.mouse.click(pts[1].x, pts[1].y);
  const d = page.locator('[data-testid="distance"]').first();
  await d.waitFor();
  const m = Number((await d.innerText()).replace(/[^0-9.]/g, ''));
  assert(Math.abs(m - 6) < 0.03, await d.innerText());
  assert((await page.locator('.ob-mlabel').count()) === 1, 'label drawn');
  await shot('openbim-measure-light-1280');
  await page.keyboard.press('Escape');
  await page.getByTestId('show-all').click();
  await view(() => window.__openbim.viewer.fitAll());
});

await check('section plane clips the view and is listed', async () => {
  await page.locator('.ob-toolbar button', { hasText: 'Section' }).click();
  await page.locator('tr[data-section]').waitFor();
  assert(await view(() => window.__openbim.viewer.material.clippingPlanes.length) === 1, 'one clipping plane');
  assert((await sb()).includes('1 section plane'), await sb());
  const z = await view(() => window.__openbim.viewer.sections[0].value);
  await page.locator('tr[data-section] select').selectOption('1');
  assert(await view(() => window.__openbim.viewer.sections[0].flip) === true, 'flipped');
  assert(z > -1 && z < 7, String(z));
  await shot('openbim-section-light-1280');
  await page.locator('.ob-tabbar button', { hasText: 'Clear all' }).click();
  assert(await view(() => window.__openbim.viewer.material.clippingPlanes.length) === 0, 'cleared');
});

await check('clash test MEP against architecture and structure finds 5 hard clashes', async () => {
  await tab('clashes');
  await page.locator('.ob-tabbar button', { hasText: 'New test' }).click();
  await dlg().getByLabel('Name').fill('MEP × building');
  await dlg().getByTestId('set-a').locator('label', { hasText: 'mep' }).locator('input').check();
  await dlg().getByTestId('set-b').locator('label', { hasText: 'architecture' }).locator('input').check();
  await dlg().getByTestId('set-b').locator('label', { hasText: 'structure' }).locator('input').check();
  await dlg().locator('button[type="submit"]').click();
  await dlg().waitFor({ state: 'detached' });
  await page.getByTestId('run-clash').click();
  await page.waitForFunction(() => document.querySelectorAll('tr[data-clash]').length === 5, null, { timeout: 30000 });
  let sum;
  await eventually(async () => { sum = await page.getByTestId('clash-summary').innerText(); return sum.includes('5 clashes') && sum.includes('1 inside openings ignored'); }, async () => sum);
  const last = project().clash_tests[0].last;
  assert(last.clashes.length === 5 && last.clashes.every((c) => c.kind === 'hard' && c.status === 'new'), JSON.stringify(last.clashes.map((c) => c.status)));
});

await check('a clash row zooms to and colours both elements; status change persists', async () => {
  await page.locator('tr[data-clash]').first().click();
  await page.getByTestId('clash-inspector').waitFor();
  await page.waitForFunction(() => [...window.__openbim.viewer.tint.values()].reduce((a, m) => a + m.size, 0) === 2, null, { timeout: 5000 });
  const id = await page.locator('tr[data-clash]').first().getAttribute('data-clash');
  await page.getByTestId('clash-inspector').locator('select').selectOption('approved');
  await page.waitForFunction((x) => document.querySelector(`tr[data-clash="${x}"]`)?.innerText.includes('Approved'), id);
  assert(project().clash_tests[0].last.clashes.find((c) => c.id === id).status === 'approved', 'approved saved');
  await shot('openbim-clashes-light-1280');
});

await check('issue from a clash stores a viewpoint with camera, colours and snapshot', async () => {
  await page.locator('tr[data-clash]').nth(1).click();
  await page.getByTestId('clash-inspector').getByText('Create issue').click();
  await toastHas('Issue created');
  const iss = issuesFile();
  assert(iss.length === 1 && iss[0].topic_type === 'Clash', JSON.stringify(iss.map((i) => i.topic_type)));
  const vp = iss[0].viewpoints[0];
  assert(vp.camera && vp.coloring.length === 2 && vp.selection.length === 2 && vp.snapshot, JSON.stringify(vp).slice(0, 300));
  const png = readFileSync(join(data, 'snapshots', vp.snapshot));
  assert(png.subarray(1, 4).toString() === 'PNG' && png.length > 2000, `snapshot ${png.length} bytes`);
  const clash = project().clash_tests[0].last.clashes.find((c) => c.id === iss[0].clash);
  assert(clash.issue === iss[0].guid && clash.status === 'active', JSON.stringify(clash).slice(0, 200));
});

await check('new issue from the current view, comment and viewpoint restore', async () => {
  await view(() => window.__openbim.viewer.fitAll([-1, -1, 0.5]));
  await tab('issues');
  await page.locator('.ob-tabbar button', { hasText: 'New issue' }).click();
  await dlg().getByLabel('Title').fill('Check shaft opening in 1.OG');
  await dlg().getByLabel('Priority').selectOption('High');
  await dlg().getByLabel('Assigned to').fill('hvac@example.org');
  await dlg().getByLabel('Labels').fill('shaft, HVAC');
  await eventually(async () => await dlg().getByTestId('issue-with-view').isChecked(), 'view attached by default');
  await dlg().locator('button[type="submit"]').click();
  await toastHas('Issue saved');
  await page.getByTestId('issue-inspector').waitFor();
  await page.getByTestId('issue-inspector').locator('textarea').fill('Shaft is 1.0 × 1.0 m, duct needs 1.2 m.');
  await page.getByTestId('issue-inspector').locator('button', { hasText: 'Add comment' }).click();
  await page.waitForFunction(() => document.querySelector('.ob-comments')?.innerText.includes('duct needs'));
  const iss = issuesFile();
  const n = iss.find((i) => i.title.startsWith('Check shaft'));
  assert(iss.length === 2 && n.priority === 'High' && n.labels.join() === 'shaft,HVAC' && n.comments.length === 1 && n.viewpoints.length === 1, JSON.stringify(n).slice(0, 300));
  await page.locator('tr[data-issue]', { hasText: 'MEP × building' }).click();
  await page.getByTestId('viewpoint').first().click();
  const cam = iss.find((i) => i.topic_type === 'Clash').viewpoints[0].camera;
  const now = await view(() => window.__openbim.viewer.getCamera());
  const d = Math.hypot(...cam.position.map((x, i) => x - now.position[i]));
  assert(d < 1e-3, `camera restored, off by ${d}`);
  await page.waitForFunction(() => document.querySelector('.ob-vp img'));
  await shot('openbim-issues-light-1280');
});

await check('BCF 3.0 and 2.1 export; re-import restores a deleted issue', async () => {
  for (const [v, f] of [['3.0', 'issues30.bcf'], ['2.1', 'issues21.bcf']]) {
    await page.locator('.ob-tabbar button', { hasText: 'Export BCF' }).click();
    await page.getByTestId('bcf-export-path').fill(join(out, f));
    await dlg().getByLabel('Version').selectOption(v);
    await dlg().locator('button[type="submit"]').click();
    await toastHas(`as BCF ${v}`);
  }
  const z30 = readFileSync(join(out, 'issues30.bcf')).toString('latin1');
  const z21 = readFileSync(join(out, 'issues21.bcf')).toString('latin1');
  assert(z30.startsWith('PK') && z30.includes('markup.bcf') && z30.includes('viewpoint.bcfv') && z30.includes('extensions.xml') && z30.includes('snapshot.png'), 'bcf 3.0 content');
  assert(z21.startsWith('PK') && z21.includes('markup.bcf') && !z21.includes('extensions.xml'), 'bcf 2.1 content');
  await page.locator('tr[data-issue]', { hasText: 'Check shaft' }).click();
  await page.getByTestId('issue-inspector').locator('button', { hasText: 'Delete' }).click();
  await dlg().locator('button.ou-danger').click();
  await page.waitForFunction(() => document.querySelectorAll('tr[data-issue]').length === 1);
  await page.locator('.ob-tabbar button', { hasText: 'Import BCF' }).click();
  await page.getByTestId('bcf-import-path').fill(join(out, 'issues30.bcf'));
  await dlg().locator('button[type="submit"]').click();
  await toastHas('1 new, 1 updated (BCF 3.0)');
  await page.waitForFunction(() => document.querySelectorAll('tr[data-issue]').length === 2);
  const back = issuesFile().find((i) => i.title.startsWith('Check shaft'));
  assert(back.comments.length === 1 && back.viewpoints.length === 1 && back.viewpoints[0].snapshot && back.assigned_to === 'hvac@example.org', JSON.stringify(back).slice(0, 300));
});

const qtyRow = (label) => page.locator('table.ob-qty tbody tr[data-i]', { hasText: label }).first();
const showRow = (label) => eventually(() => view((x) => {
  const box = document.querySelector('.ob-tablewrap');
  const inside = (r) => { const a = r.getBoundingClientRect(), b = box.getBoundingClientRect(); return a.top > b.top + 50 && a.bottom < b.bottom - 25; };
  const row = [...document.querySelectorAll('table.ob-qty tbody tr[data-i]')].find((r) => r.innerText.includes(x));
  if (row && inside(row)) return true;
  if (row) row.scrollIntoView({ block: 'center' });
  else if (box) box.scrollTop = box.scrollTop + box.clientHeight >= box.scrollHeight ? 0 : box.scrollTop + box.clientHeight / 2;
  return false;
}, label), `row ${label}`);
const by = (o) => JSON.stringify(o);
const selected = () => view(() => window.__openbim.viewer.selection.length);

await check('quantities by storey and category keep file values and calculated values apart', async () => {
  await tab('quantities');
  await showRow('Wall');
  const cells = async (r) => (await r.locator('td').allInnerTexts()).map((x) => x.replace(/\s+/g, ' ').trim());
  const wall = await cells(qtyRow('Wall'));
  assert(JSON.stringify(wall) === JSON.stringify(['EG', 'Wall', '4', '10.00 1', '26.00 3', '–', '99.00* 4', '5.08 1', '14.30* 3']), JSON.stringify(wall));
  const total = (await cells(page.getByTestId('qty-total')))[1];
  assert(total === '27', total);
  await qtyRow('Wall').click();
  await page.getByTestId('qty-inspector').waitFor();
  await eventually(async () => await selected() === 4, 'the four walls are selected');
  const i = await page.getByTestId('qty-inspector').innerText();
  assert(i.includes('NetVolume: 5.080 m³ (1)') && i.includes('volume of the mesh: 14.300 m³ (3)') && i.includes('openings not deducted: 2'), i);
  await shot('openbim-quantities-light-1280');
  await page.locator('.ob-tablewrap').press('ArrowDown');
  await eventually(async () => await page.locator('table.ob-qty tr[aria-selected="true"]').count() === 1 && !(await page.locator('table.ob-qty tr[aria-selected="true"]').innerText()).includes('Wall'), 'the arrow key moves on');
  await page.getByTestId('qty-total').click();
  await eventually(async () => await selected() === 27, 'the total selects every element');
});

await check('quantities group by a property and for one model', async () => {
  await page.getByTestId('qty-scope').selectOption({ label: 'architecture' });
  await eventually(async () => (await page.getByTestId('qty-total').innerText()).includes('12'), 'only one model');
  await page.getByTestId('qty-by-1').selectOption('');
  await eventually(async () => await page.getByTestId('qty-by-0').locator('option', { hasText: 'FireRating' }).count() > 0, 'property names listed');
  await page.getByTestId('qty-by-0').selectOption(by({ k: 'property', set: 'Pset_WallCommon', name: 'FireRating' }));
  let t;
  await eventually(async () => { t = await page.locator('table.ob-qty').innerText(); return t.includes('Pset_WallCommon.FireRating') && t.includes('EI 30') && t.includes('(not set)'); }, async () => t);
  await page.getByTestId('qty-by-0').selectOption(by({ k: 'storey' }));
  await page.getByTestId('qty-by-1').selectOption(by({ k: 'category' }));
  await page.getByTestId('qty-scope').selectOption('');
  await eventually(async () => (await page.getByTestId('qty-total').innerText()).includes('27'), 'all models again');
});

await check('quantities are exported as XLSX and CSV and an existing file is kept', async () => {
  const run = async (format, file) => {
    await page.getByTestId('qty-export').click();
    await dlg().getByLabel('Format').selectOption(format);
    await page.getByTestId('table-path').fill(join(out, file));
    await dlg().locator('button[type="submit"]').click();
  };
  await run('xlsx', 'quantities');
  await toastHas('rows written');
  await clearToasts();
  assert(readFileSync(join(out, 'quantities.xlsx')).subarray(0, 2).toString() === 'PK', 'xlsx');
  await run('csv', 'quantities.csv');
  await toastHas('rows written');
  const csv = readFileSync(join(out, 'quantities.csv'), 'utf8');
  assert(csv.includes('Volume from the file [m3]') && csv.includes('Volume calculated [m3]') && csv.includes('EG,Wall,4,10,1,Length (1),26,3'), csv.slice(0, 900));
  await run('csv', 'quantities.csv');
  await eventually(async () => (await dlg().locator('.ou-inline-msg').innerText().catch(() => '')).includes('already exists'), 'refused');
  await dlg().getByText('Cancel').click();
  assert(readFileSync(join(out, 'quantities.csv'), 'utf8') === csv, 'kept');
});

await check('rooms are listed, shown in the view, filtered and exported', async () => {
  await tab('rooms');
  const row = page.locator('table.ob-rooms tr[data-room="001"]');
  await row.waitFor();
  const cells = (await row.locator('td').allInnerTexts()).map((x) => x.trim());
  assert(JSON.stringify(cells) === JSON.stringify(['EG', '001', 'Living room', '72.96*', '2.75*', '200.64*', '–', '0']), JSON.stringify(cells));
  const sum = await page.getByTestId('room-summary').innerText();
  assert(sum.includes('1 room') && sum.includes('72.96 m²') && sum.includes('200.64 m³'), sum);
  await row.click();
  await page.getByTestId('room-inspector').waitFor();
  await eventually(() => view(() => window.__openbim.viewer.roomShown()), 'the room is drawn');
  const i = await page.getByTestId('room-inspector').innerText();
  assert(i.includes('72.960 m²') && i.includes('calculated from the shape'), i);
  await shot('openbim-rooms-light-1280');
  await page.getByTestId('room-search').fill('kitchen');
  await eventually(async () => await page.locator('table.ob-rooms').count() === 0, 'nothing matches');
  assert(await page.getByTestId('room-export').isDisabled(), 'nothing to export');
  await page.getByTestId('room-search').fill('living');
  await row.waitFor();
  for (const [f, name] of [['csv', 'rooms.csv'], ['xlsx', 'rooms']]) {
    await clearToasts();
    await page.getByTestId('room-export').click();
    await dlg().getByLabel('Format').selectOption(f);
    await page.getByTestId('table-path').fill(join(out, name));
    await dlg().locator('button[type="submit"]').click();
    await toastHas('1 rows written');
  }
  const csv = readFileSync(join(out, 'rooms.csv'), 'utf8');
  assert(csv.includes('EG,001,Living room,,72.96,calculated,2.75,calculated,200.64,calculated,0,architecture'), csv);
  assert(readFileSync(join(out, 'rooms.xlsx')).subarray(0, 2).toString() === 'PK', 'xlsx');
  await page.getByTestId('room-search').fill('');
  await tab('quantities');
  await showRow('Wall');
  await qtyRow('Wall').click();
  await eventually(async () => !(await view(() => window.__openbim.viewer.roomShown())), 'the outline goes away');
});

await check('revision comparison by GlobalId lists added, removed and changed elements', async () => {
  await addModel('architecture-rev2.ifc');
  await page.waitForFunction(() => window.__openbim.viewer.models.size === 4, null, { timeout: 30000 });
  await tab('compare');
  await page.getByTestId('cmp-old').selectOption({ label: 'architecture' });
  await page.getByTestId('cmp-new').selectOption({ label: 'architecture-rev2' });
  await page.getByTestId('cmp-run').click();
  const s = page.getByTestId('cmp-summary');
  await s.waitFor();
  let t;
  await eventually(async () => { t = await s.innerText(); return t.includes('Added: 1') && t.includes('Removed: 1') && t.includes('Changed: 3') && t.includes('Unchanged: 8'); }, async () => t);
  const rows = await page.locator('table.ob-cmp tbody').innerText();
  assert(rows.includes('W-05 Partition') && rows.includes('F-01') && rows.includes('moved 0.500 m') && rows.includes('EI 30 → EI 60'), rows);
  await page.locator('.ob-tabbar label', { hasText: 'Colour in view' }).locator('input').check();
  await page.waitForFunction(() => [...window.__openbim.viewer.tint.values()].reduce((a, m) => a + m.size, 0) === 5, null, { timeout: 5000 });
  await shot('openbim-compare-light-1280');
  assert(await view(() => window.__openbim.viewer.hiddenCount()) === 11, 'unchanged and changed old elements are hidden');
  await page.locator('.ob-tabbar label', { hasText: 'Colour in view' }).locator('input').uncheck();
  await eventually(async () => await view(() => window.__openbim.viewer.hiddenCount() === 0 && !window.__openbim.viewer.ghosted() && window.__openbim.viewer.tint.size === 0), 'view restored');
});

await check('changes are filtered by kind and exported', async () => {
  const rows = page.locator('table.ob-cmp tbody tr[data-i]');
  await page.getByTestId('cmp-filter').selectOption('properties');
  await eventually(async () => await rows.count() === 2, async () => `${await rows.count()} rows`);
  await page.getByTestId('cmp-filter').selectOption('position');
  await eventually(async () => await rows.count() === 1 && (await rows.first().innerText()).includes('W-03'), 'moved wall');
  await page.getByTestId('cmp-filter').selectOption('');
  await page.getByTestId('cmp-search').fill('EI 60');
  await eventually(async () => await rows.count() === 1 && (await rows.first().innerText()).includes('W-01'), 'found by the new value');
  await page.getByTestId('cmp-export').click();
  await page.getByTestId('table-path').fill(join(out, 'changes'));
  await clearToasts();
  await dlg().locator('button[type="submit"]').click();
  await toastHas('rows written');
  const csv = readFileSync(join(out, 'changes.csv'), 'utf8');
  assert(csv.includes('Pset_WallCommon.FireRating,EI 30,EI 60') && !csv.includes('W-03'), csv);
  await page.getByTestId('cmp-search').fill('');
  await page.getByTestId('cmp-tol').click();
  await page.getByTestId('cmp-tol-length').fill('600');
  await eventually(async () => await page.getByTestId('cmp-summary').count() === 0, 'a new tolerance needs a new comparison');
  await page.getByTestId('cmp-tol-length').fill('1');
  await page.getByTestId('cmp-summary').waitFor();
});

await check('an issue is created from a change with old and new values', async () => {
  await page.locator('.ob-tabbar label', { hasText: 'Colour in view' }).locator('input').check();
  await page.getByTestId('legend').waitFor();
  await page.locator('table.ob-cmp tr[data-change="changed"]', { hasText: 'W-03' }).click();
  await page.getByTestId('change-inspector').waitFor();
  const t = await page.getByTestId('old-new').innerText();
  assert(t.includes('5.000 / 7.900 / 1.375 m') && t.includes('5.000 / 8.400 / 1.375 m') && t.includes('Openings'), t);
  const n = issuesFile().length;
  await clearToasts();
  await page.getByTestId('change-issue').click();
  await toastHas('Issue created');
  const i = issuesFile().find((x) => x.title.startsWith('W-03'));
  assert(issuesFile().length === n + 1 && i.title === 'W-03 North: Geometry, Position' && i.description.includes('5.000 / 8.400 / 1.375 m'), JSON.stringify(i).slice(0, 400));
  const vp = i.viewpoints[0];
  assert(i.ifc_files.join() === 'architecture.ifc,architecture-rev2.ifc' && vp.selection.length === 1 && vp.snapshot && vp.coloring.length === 1, JSON.stringify(vp).slice(0, 400));
  assert(vp.exceptions.length === 0, `the hidden old version is not stored: ${vp.exceptions.length}`);
  await page.locator('.ob-tabbar label', { hasText: 'Colour in view' }).locator('input').uncheck();
  await tab('issues');
  await page.locator('tr[data-issue]', { hasText: 'W-03' }).click();
  await page.getByTestId('issue-inspector').locator('button', { hasText: 'Delete' }).click();
  await dlg().locator('button.ou-danger').click();
  await eventually(async () => issuesFile().length === n, 'removed again');
});

await check('two visible versions are reported as counted twice', async () => {
  await tab('quantities');
  await eventually(async () => (await page.getByTestId('qty-twice').innerText().catch(() => '')).startsWith('11 elements'), async () => await page.getByTestId('qty-twice').innerText().catch(() => 'no warning'));
});

await check('model transform is applied in the view only; transformed copy is a new file', async () => {
  await treeRow('structure', 'model').click();
  const id = idOf('structure');
  const z0 = await view((x) => window.__openbim.viewer.models.get(x).mesh.matrix.elements[14], id);
  await page.getByTestId('tf-tz').fill('1');
  await page.getByTestId('tf-apply').click();
  await page.waitForFunction(([x, z]) => Math.abs(window.__openbim.viewer.models.get(x).mesh.matrix.elements[14] - z - 1) < 1e-6, [id, z0]);
  assert(project().models.find((m) => m.id === id).transform.tz === 1, 'tz saved');
  await page.getByTestId('model-inspector').locator('button', { hasText: 'Export transformed copy' }).click();
  await page.getByTestId('copy-path').fill(join(out, 'structure-moved.ifc'));
  await dlg().locator('button[type="submit"]').click();
  await toastHas('Copy written');
  const copy = readFileSync(join(out, 'structure-moved.ifc'), 'utf8');
  assert(copy.startsWith('ISO-10303-21;') && copy.includes('OpenBIM') && copy !== readFileSync(join(models, 'structure.ifc'), 'utf8'), 'copy differs');
  for (const [f, h] of Object.entries(before)) assert(sha(join(models, f)) === h, `${f} unchanged`);
});

await check('coordination report in German with revision comparison', async () => {
  await page.getByTestId('report').click();
  await page.getByTestId('report-dir').fill(join(out, 'report'));
  await dlg().getByLabel('Language').selectOption('de');
  await dlg().getByLabel('Old revision').selectOption({ label: 'architecture' });
  await dlg().getByLabel('New revision').selectOption({ label: 'architecture-rev2' });
  await dlg().locator('button[type="submit"]').click();
  await toastHas('3 files written');
  const md = readFileSync(join(out, 'report', 'coordination-report.md'), 'utf8');
  const html = readFileSync(join(out, 'report', 'coordination-report.html'), 'utf8');
  const json = JSON.parse(readFileSync(join(out, 'report', 'coordination-report.json'), 'utf8'));
  assert(md.includes('Koordinationsbericht') && html.includes('<html lang="de') && json.issues.length === 2, md.slice(0, 200));
});

await check('German UI with de-CH number and date formats', async () => {
  await page.getByTestId('settings').click();
  await dlg().getByLabel('Language').selectOption('de');
  await dlg().locator('footer button', { hasText: 'Schliessen' }).click();
  await page.locator('.ob-toolbar', { hasText: 'Modell hinzufügen' }).waitFor();
  await treeRow('architecture', 'model').first().click();
  await page.waitForFunction(() => document.querySelector('[data-testid="mapconv"]')?.innerText.includes('2’600’000.000'));
  await tab('clashes');
  const sum = await page.getByTestId('clash-summary').innerText();
  assert(/\d{2}\.\d{2}\.\d{4}/.test(sum) && sum.includes('Kollisionen'), sum);
  assert((await sb()).includes('Modelle'), await sb());
  await shot('openbim-clashes-de-light-1280');
});

await check('dark theme', async () => {
  await page.getByTestId('settings').click();
  await dlg().getByLabel('Darstellung').selectOption('dark');
  await dlg().locator('footer button', { hasText: 'Schliessen' }).click();
  await page.getByTestId('settings').click();
  await dlg().getByLabel('Sprache').selectOption('en');
  await dlg().locator('footer button', { hasText: 'Close' }).click();
  await eventually(async () => await page.evaluate(() => document.documentElement.getAttribute('data-theme')) === 'dark', 'dark');
  await tab('clashes');
  await page.locator('tr[data-clash]').first().click();
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(300);
    await page.locator('tr[data-clash]').first().click();
    await shot(`openbim-clashes-dark-${w}x${h}`);
  }
  await page.setViewportSize({ width: 1280, height: 720 });
});

await check('quantities and comparison in German, dark, also at 960 px', async () => {
  await page.getByTestId('settings').click();
  await dlg().getByLabel('Language').selectOption('de');
  await dlg().locator('footer button', { hasText: 'Schliessen' }).click();
  await tab('quantities');
  await page.getByTestId('qty-scope').selectOption({ label: 'architecture' });
  await eventually(async () => (await page.locator('table.ob-qty').innerText()).includes('Wand') && (await page.getByTestId('qty-total').innerText()).includes('12'), 'German table');
  await showRow('Wand');
  await qtyRow('Wand').click();
  await eventually(async () => (await page.getByTestId('qty-inspector').innerText().catch(() => '')).includes('Öffnungen nicht abgezogen'), 'German inspector');
  const cut = await view(() => [...document.querySelectorAll('table.ob-qty .ou-num')].filter((e) => e.scrollWidth > e.clientWidth).map((e) => e.innerText));
  assert(!cut.length, `numbers are cut off: ${cut.join()}`);
  await shot('openbim-quantities-de-dark-1280');
  await tab('rooms');
  await page.locator('table.ob-rooms tr[data-room="001"]').first().click();
  await eventually(async () => (await page.getByTestId('room-inspector').innerText().catch(() => '')).includes('aus der Form berechnet'), 'German room');
  const short = await view(() => [...document.querySelectorAll('table.ob-rooms :is(th, tbody td)')].filter((e) => e.scrollWidth > e.clientWidth).map((e) => e.innerText));
  assert(!short.length, `cut off: ${short.join()}`);
  await shot('openbim-rooms-de-dark-1280');
  await tab('compare');
  await page.locator('.ob-tabbar label', { hasText: 'In Ansicht einfärben' }).locator('input').check();
  await page.locator('table.ob-cmp tr[data-change="changed"]', { hasText: 'W-03' }).click();
  await page.getByTestId('change-inspector').waitFor();
  await shot('openbim-compare-de-dark-1280');
  await page.setViewportSize({ width: 960, height: 640 });
  for (const k of ['quantities', 'rooms', 'compare']) {
    await tab(k);
    await page.waitForTimeout(300);
    const over = await view(() => {
      const bad = [];
      for (const css of ['.ob-toolbar', '.ou-statusbar', '.ob-tabbar', '.ob-summary']) {
        const e = document.querySelector(css);
        if (!e) continue;
        const r = e.getBoundingClientRect();
        for (const x of e.children) { const b = x.getBoundingClientRect(); if (b.width && (b.right > r.right + 1 || b.bottom > r.bottom + 1)) bad.push(`${css}: ${(x.innerText || x.className).slice(0, 30)} ${Math.round(b.right)} > ${Math.round(r.right)}`); }
      }
      if (document.documentElement.scrollWidth > innerWidth) bad.push('page');
      return bad;
    });
    await shot(`openbim-${k}-de-dark-960`);
    assert(!over.length, `${k}: ${over.join('; ')}`);
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.locator('.ob-tabbar label', { hasText: 'In Ansicht einfärben' }).locator('input').uncheck();
});

await check('no errors in the browser console', async () => {
  assert(errors.length === 0, errors.join('\n'));
});

await browser.close();
await server.close();
rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
if (failures.length) process.exit(1);
