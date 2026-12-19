import { createServer } from 'vite';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENCABLE_BIN ?? resolve(app, '../target/debug/opencable' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const ifcFixture = resolve(app, '../crates/opencable-core/tests/fixtures/sample-mm.ifc');
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'opencable-e2e-'));
const data = join(dir, 'data');
const out = join(dir, 'out');
mkdirSync(out);
process.env.OPENCABLE_BIN = bin;
process.env.OPENCABLE_BRIDGE_DATA = data;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5261, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name);
    console.log(`FAIL ${name}\n     ${String(e.message).split('\n')[0]}`);
    if (process.env.FAILSHOTS) await page.screenshot({ path: join(process.env.FAILSHOTS, `fail-${failures.length}.png`) }).catch(() => undefined);
  }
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
await page.addInitScript(() => { if (!localStorage.getItem('opencable.lang')) localStorage.setItem('opencable.lang', 'en'); });
await page.goto('http://localhost:5261/');

const sb = () => page.locator('.ou-statusbar').innerText();
const sbHas = (s) => page.waitForFunction((x) => document.querySelector('.ou-statusbar')?.innerText.includes(x), s, { timeout: 10000 });
const nav = (v) => page.locator(`.ou-nav button[data-view="${v}"]`);
const dialog = (id) => page.locator(`dialog[data-dialog="${id}"]`);
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s, { timeout: 10000 });
const cableRow = (id) => page.locator(`.oc-cables tbody tr[data-key="${id}"]`);
const inspector = () => page.locator('.oc-inspector').innerText();
const search = async (q) => { await page.locator('input[aria-label="Search cables"]').fill(q); };

await check('starts with an empty project and an empty plan', async () => {
  await page.locator('.oc-plan').waitFor();
  assert(await page.locator('.oc-plan-empty').isVisible(), 'empty plan hint');
  assert((await sb()).includes('0 cables, 0 routed'), await sb());
});

await check('new project with sample data routes the cables', async () => {
  await page.keyboard.press('Control+n');
  await dialog('new').locator('[data-testid="with-sample"]').check();
  await dialog('new').locator('button[type="submit"]').click();
  await sbHas('48 cables, 47 routed');
  assert((await sb()).includes('1 without route'), await sb());
  assert(await page.locator('[data-seg]').count() === 13, `segments ${await page.locator('[data-seg]').count()}`);
  assert(await page.locator('[data-eq]').count() > 10, 'equipment drawn');
  assert((await nav('cables').innerText()).includes('48'), await nav('cables').innerText());
  await eventually(async () => await page.locator('.oc-seg.oc-fill-warn').count() === 1, 'one warning segment (S6)');
});

await check('cable schedule search, sort and route state', async () => {
  await page.keyboard.press('Alt+2');
  await page.locator('.oc-cables tbody tr[data-key]').first().waitFor();
  await search('WP-017');
  await page.waitForFunction(() => document.querySelectorAll('.oc-cables tbody tr[data-key]').length === 1);
  assert((await cableRow('W43').innerText()).includes('No route'), await cableRow('W43').innerText());
  await cableRow('W43').click();
  assert((await inspector()).includes('only blocked by allowed categories or separation rules'), await inspector());
  await search('');
  await page.locator('.oc-cables th', { hasText: 'Length m' }).click();
  await eventually(async () => await page.locator('.oc-cables th', { hasText: 'Length m' }).getAttribute('aria-sort') === 'ascending', 'sorted');
  await page.locator('.oc-cables th', { hasText: 'Length m' }).click();
  await eventually(async () => await page.locator('.oc-cables th', { hasText: 'Length m' }).getAttribute('aria-sort') === 'descending', 'sorted desc');
  await page.locator('.oc-cables th', { hasText: 'Tag' }).click();
  await page.locator('select[aria-label="Filter by route state"]').selectOption('problems');
  await page.waitForFunction(() => document.querySelectorAll('.oc-cables tbody tr[data-key]').length === 1);
  await page.locator('select[aria-label="Filter by route state"]').selectOption('');
});

await check('inline edit, undo and redo', async () => {
  await search('WP-001');
  await cableRow('W1').locator('td[data-col="drum"]').dblclick();
  await page.locator('.oc-cell-edit').fill('D-01');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.querySelector('.oc-cables tr[data-key="W1"] td[data-col="drum"]')?.textContent === 'D-01');
  assert(await page.locator('.oc-dirty').count() === 1, 'dirty mark');
  await page.keyboard.press('Control+z');
  await page.waitForFunction(() => document.querySelector('.oc-cables tr[data-key="W1"] td[data-col="drum"]')?.textContent === '');
  await toastHas('Undone: cable');
  await page.keyboard.press('Control+y');
  await page.waitForFunction(() => document.querySelector('.oc-cables tr[data-key="W1"] td[data-col="drum"]')?.textContent === 'D-01');
});

await check('selected cable shows its route and length breakdown on the plan', async () => {
  await cableRow('W1').click();
  await page.keyboard.press('Enter');
  await page.locator('.oc-route[data-route="W1"] polyline').waitFor();
  const ins = await inspector();
  assert(ins.includes('Route in trays') && ins.includes('Reserve') && /Total length\s*[\d.,]+ m/.test(ins), ins);
  assert(await page.locator('.oc-seg.oc-on-route').count() === 2, 'two segments on route');
});

await check('segment inspector shows fill, reserve and compartments', async () => {
  await page.keyboard.press('Alt+5');
  await page.locator('.oc-segments tbody tr[data-key="S6"]').click();
  const ins = await inspector();
  assert(ins.includes('Above warning') && ins.includes('Reserve') && ins.includes('Compartments'), ins);
  assert(await page.locator('.oc-fillrow').count() === 2, 'two compartments');
});

await check('invalid number in a table cell is marked and not saved', async () => {
  await page.keyboard.press('Alt+3');
  await page.locator('.oc-types tbody tr[data-key="T1"] td[data-col="outer_diameter_mm"]').dblclick();
  await page.locator('.oc-cell-edit').fill('abc');
  await page.keyboard.press('Enter');
  await eventually(async () => await page.locator('.oc-cell-edit[aria-invalid="true"]').count() === 1, 'marked invalid');
  await page.keyboard.press('Escape');
  await eventually(async () => await page.locator('.oc-cell-edit').count() === 0, 'editor closed');
});

await check('lower maximum fill marks overfilled segments; undo restores', async () => {
  await page.keyboard.press('Alt+8');
  await eventually(async () => (await page.locator('.oc-normative').innerText()).includes('not taken from a standard'), 'normative note');
  await page.locator('input[aria-label="Warning from"]').fill('10');
  await page.locator('input[aria-label="Maximum fill"]').fill('15');
  await page.locator('button', { hasText: 'Apply settings' }).click();
  await sbHas('overfilled');
  await page.keyboard.press('Alt+9');
  await eventually(async () => (await page.locator('.oc-issues').innerText()).includes('above the maximum of 15%'), async () => await page.locator('.oc-issues').innerText());
  await page.keyboard.press('Control+z');
  await page.waitForFunction(() => !document.querySelector('.ou-statusbar')?.innerText.includes('overfilled'));
});

await check('locked cables and a stricter rule show a separation conflict on the plan', async () => {
  await page.keyboard.press('Alt+2');
  for (const [tag, id] of [['WP-001', 'W1'], ['WD-001', 'W4']]) {
    await search(tag);
    await cableRow(id).click({ button: 'right' });
    await page.locator('.oc-menu [role="menuitem"]', { hasText: 'Set status: Pulled' }).click();
    await page.waitForFunction((x) => document.querySelector(`.oc-cables tr[data-key="${x}"]`)?.innerText.includes('Locked'), id);
  }
  await page.keyboard.press('Alt+8');
  await page.locator('select[aria-label="Requirement 1"]').selectOption('separate_segment');
  await page.locator('button', { hasText: 'Apply categories and rules' }).click();
  await page.locator('[data-testid="sb-separation"]').waitFor();
  await page.keyboard.press('Alt+1');
  await page.locator('[data-conflict="S5"]').waitFor();
  await page.locator('[data-conflict="S5"]').click();
  assert((await inspector()).includes('Power (low voltage) and Data and telecom share the segment'), await inspector());
  await page.evaluate(() => document.querySelectorAll('.ou-toast button').forEach((b) => b.click()));
  if (shots) await page.screenshot({ path: join(shots, 'opencable-conflict-light-1280.png') });
  await page.keyboard.press('Control+z');
  await page.waitForFunction(() => !document.querySelector('[data-conflict]'));
});

await check('save as writes the project; save again keeps a backup', async () => {
  const path = join(out, 'sample.json');
  await page.keyboard.press('Control+Shift+s');
  await dialog('saveas').locator('[data-testid="save-path"]').fill(path);
  await dialog('saveas').locator('button[type="submit"]').click();
  await toastHas('Saved to');
  await page.waitForFunction(() => !document.querySelector('.oc-dirty'));
  assert(existsSync(path), 'project written');
  const j = JSON.parse(readFileSync(path, 'utf8'));
  assert(j.format === 'opencable-project' && j.cables.length === 48, 'project content');
  await page.keyboard.press('Alt+2');
  await search('WP-002');
  await cableRow('W3').locator('td[data-col="drum"]').dblclick();
  await page.locator('.oc-cell-edit').fill('D-02');
  await page.keyboard.press('Enter');
  await page.locator('.oc-dirty').waitFor();
  await page.keyboard.press('Control+s');
  await toastHas('Previous version kept');
  assert(existsSync(`${path}.bak`), 'backup exists');
  assert(/\d{2}\/\d{2}\/\d{4}/.test(await sb()), await sb());
});

await check('exports CSV and XLSX files', async () => {
  const csv = join(out, 'cables.csv');
  await page.keyboard.press('Control+e');
  await dialog('export').locator('[data-testid="export-kind"]').selectOption('csv_cables');
  await dialog('export').locator('[data-testid="export-path"]').fill(csv);
  await dialog('export').locator('button[type="submit"]').click();
  await toastHas('Exported to');
  const text = readFileSync(csv, 'utf8');
  assert(text.charCodeAt(0) === 0xfeff && text.includes('WP-001') && text.includes('D-02'), text.slice(0, 200));
  const xlsx = join(out, 'schedule.xlsx');
  await page.keyboard.press('Control+e');
  await dialog('export').locator('[data-testid="export-kind"]').selectOption('xlsx');
  await dialog('export').locator('[data-testid="export-path"]').fill(xlsx);
  await dialog('export').locator('button[type="submit"]').click();
  await toastHas('schedule.xlsx');
  const b = readFileSync(xlsx);
  assert(b[0] === 0x50 && b[1] === 0x4b && b.length > 2000, `xlsx ${b.length}`);
});

await check('plan tools add a node and a segment', async () => {
  await page.keyboard.press('Alt+1');
  await page.locator('[data-seg]').first().waitFor({ state: 'attached' });
  const nodes = await page.locator('[data-node]').count();
  const segs = await page.locator('[data-seg]').count();
  await page.locator('.oc-plan').focus();
  await page.keyboard.press('n');
  const box = await page.locator('.oc-plan-svg').boundingBox();
  await page.mouse.click(box.x + box.width - 60, box.y + 60);
  await toastHas('Node added');
  assert(await page.locator('[data-node]').count() === nodes + 1, 'node added');
  await page.keyboard.press('s');
  const ids = await page.locator('[data-node]').evaluateAll((l) => l.map((e) => e.getAttribute('data-node')));
  const newId = ids[ids.length - 1];
  await page.locator(`[data-node="${newId}"] rect`).click();
  await page.locator(`[data-node="${ids[0]}"] rect`).click({ force: true });
  await toastHas('Segment added');
  assert(await page.locator('[data-seg]').count() === segs + 1, 'segment added');
  await page.keyboard.press('Escape');
});

await check('German UI uses Swiss number formats', async () => {
  await page.locator('button[aria-label="Preferences"]').click();
  await dialog('prefs').locator('[data-testid="pref-lang"]').selectOption('de');
  await dialog('prefs').locator('button', { hasText: 'Schliessen' }).click();
  await page.waitForFunction(() => document.querySelector('.ou-statusbar')?.innerText.includes('Kabel'));
  const s = await sb();
  assert(/Kabel 1’\d{3}\.\d m/.test(s), s);
  assert(/\d{2}\.\d{2}\.\d{4}/.test(s), s);
  assert((await nav('cables').innerText()).includes('Kabelliste'), await nav('cables').innerText());
  if (shots) await page.screenshot({ path: join(shots, 'opencable-de-light-1280.png') });
  await page.locator('button[aria-label="Einstellungen"]').click();
  await dialog('prefs').locator('[data-testid="pref-lang"]').selectOption('en');
  await dialog('prefs').locator('button', { hasText: 'Close' }).click();
});

await check('IFC import into a new project builds the tray network', async () => {
  await page.keyboard.press('Control+n');
  await dialog('new').locator('[data-testid="with-sample"]').uncheck();
  assert(await dialog('new').locator('button[type="submit"]').isDisabled(), 'create disabled while dirty');
  await dialog('new').locator('[data-testid="discard"]').check();
  await dialog('new').locator('button[type="submit"]').click();
  await toastHas('New project created');
  await page.keyboard.press('Control+i');
  await dialog('ifc').locator('[data-testid="ifc-path"]').fill(ifcFixture);
  await dialog('ifc').locator('button[type="submit"]').click();
  await dialog('ifc').locator('[data-testid="ifc-preview"]').waitFor();
  assert((await dialog('ifc').locator('[data-testid="ifc-segments"]').innerText()).startsWith('3'), await dialog('ifc').locator('[data-testid="ifc-segments"]').innerText());
  await dialog('ifc').locator('button[type="submit"]').click();
  await toastHas('IFC imported');
  await page.locator('.oc-segments tbody tr[data-key]').first().waitFor();
  assert(await page.locator('.oc-segments tbody tr[data-key]').count() === 4, 'four segments after split');
  await page.keyboard.press('Control+z');
  await page.waitForFunction(() => document.querySelectorAll('.oc-segments tbody tr[data-key]').length === 0);
});

await check('unsaved changes block open until confirmed, then the saved project opens', async () => {
  await page.keyboard.press('Control+y');
  await page.locator('.oc-dirty').waitFor();
  await page.keyboard.press('Control+o');
  await dialog('open').locator('[data-testid="open-path"]').fill(join(out, 'sample.json'));
  assert(await dialog('open').locator('button[type="submit"]').isDisabled(), 'open disabled while dirty');
  await dialog('open').locator('[data-testid="discard"]').check();
  await dialog('open').locator('button[type="submit"]').click();
  await sbHas('48 cables');
  assert((await page.locator('[data-testid="doc-name"]').innerText()).includes('Sample floor'), await page.locator('[data-testid="doc-name"]').innerText());
});

await check('no console errors', async () => {
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) {
  const prep = async () => {
    await page.locator('.ou-statusbar').waitFor();
    await page.keyboard.press('Alt+1');
    await page.locator('[data-seg]').first().waitFor({ state: 'attached' });
    await page.keyboard.press('Alt+2');
    await search('WD-005');
    await cableRow('W17').click();
    await page.keyboard.press('Enter');
    await page.locator('.oc-route[data-route="W17"]').waitFor();
  };
  await page.evaluate(() => localStorage.setItem('opencable.theme', 'light'));
  await page.reload();
  await prep();
  await page.screenshot({ path: join(shots, 'opencable-plan-light-1280.png') });
  await page.keyboard.press('Alt+2');
  await search('');
  await cableRow('W17').click();
  await page.screenshot({ path: join(shots, 'opencable-cables-light-1280.png') });
  await page.keyboard.press('Alt+5');
  await page.locator('.oc-segments tbody tr[data-key="S6"]').click();
  await page.screenshot({ path: join(shots, 'opencable-network-light-1280.png') });
  await page.keyboard.press('Alt+7');
  await page.locator('.oc-materials h3').first().waitFor();
  await page.screenshot({ path: join(shots, 'opencable-materials-light-1280.png') });
  await page.evaluate(() => localStorage.setItem('opencable.theme', 'dark'));
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await prep();
    await page.screenshot({ path: join(shots, `opencable-dark-${w}.png`) });
  }
}

await browser.close();
const { stop } = await import('./bridge.mjs');
stop();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
