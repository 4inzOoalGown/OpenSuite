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

await check('drums: enter, assign, fix by hand, leftover, order and undo', async () => {
  await nav('drums').click();
  const pick = (sel, label) => page.locator(`${sel}[aria-label="${label}"]`);
  const type = await pick('select', 'Type').inputValue();
  await pick('input', 'Drum length').fill('12');
  await pick('input', 'Number of drums').fill('1');
  await pick('input', 'Name of the drum').fill('Short');
  await page.locator('button', { hasText: 'Add drum' }).click();
  await page.locator('.oc-drumstock tbody tr[data-key]').waitFor();
  await pick('select', 'Type').selectOption(type);
  await pick('input', 'Drum length').fill('100');
  await pick('input', 'Number of drums').fill('3');
  await pick('input', 'Name of the drum').fill('Big');
  await page.locator('button', { hasText: 'Add drum' }).click();
  await eventually(async () => await page.locator('.oc-drumstock tbody tr[data-key]').count() === 2, 'two entries');
  await eventually(async () => (await page.locator('.oc-msgs').innerText()).includes('still ha'), 'pending hint');
  await page.locator('button', { hasText: 'Assign cables' }).click();
  await toastHas('assigned');
  const used = async () => page.locator('.oc-cuts tbody tr[data-key]').evaluateAll((l) => l.filter((r) => /^(Big-|Short)/.test(r.querySelector('td[data-col="drum"]').textContent)).map((r) => r.getAttribute('data-key')));
  await eventually(async () => (await used()).length > 1, 'cables on drums');
  const id = (await used())[0];
  const cell = page.locator(`.oc-cuts tr[data-key="${id}"] td[data-col="drum"]`);
  const badge = page.locator(`.oc-cuts tr[data-key="${id}"] td[data-col="assignment"]`);
  assert((await badge.innerText()).includes('Automatic'), await badge.innerText());
  await cell.dblclick();
  await page.locator('select.oc-cell-edit').selectOption('Big-3');
  await page.keyboard.press('Enter');
  await eventually(async () => (await cell.innerText()) === 'Big-3' && (await badge.innerText()).includes('Fixed'), async () => `${await cell.innerText()} ${await badge.innerText()}`);
  await page.locator('button', { hasText: 'Assign cables' }).click();
  await eventually(async () => !(await page.locator('.oc-msgs').count()) || !(await page.locator('.oc-msgs').innerText()).includes('still ha'), 'nothing pending');
  assert((await cell.innerText()) === 'Big-3', 'fixed cable stays');
  if (shots) await page.screenshot({ path: join(shots, 'opencable-cutting-light-1280.png') });
  await page.locator('[data-tab="use"]').click();
  await eventually(async () => await page.locator('.oc-drumuse tbody tr[data-key^="big-"]').count() === 3, 'drums with leftover');
  const rests = await page.locator('.oc-drumuse tbody tr[data-key^="big-"] td[data-col="rest"]').allInnerTexts();
  assert(rests.every((x) => Number(x) >= 0 && Number(x) <= 100), rests.join(' '));
  await page.locator('[data-tab="order"]').click();
  await eventually(async () => await page.locator('.oc-order tbody tr[data-key]').count() > 3, 'types to order');
});

await check('cutting list as PDF, XLSX and CSV', async () => {
  for (const [kind, file, sig] of [['pdf_cutting', 'cut.pdf', '%PDF-'], ['xlsx_cutting', 'cut.xlsx', 'PK'], ['csv_cutting', 'cut.csv', null]]) {
    await page.locator('.ou-main button, .oc-main button', { hasText: 'Export' }).first().click();
    await dialog('export').locator('[data-testid="export-kind"]').selectOption(kind);
    await dialog('export').locator('[data-testid="export-path"]').fill(join(out, file));
    await dialog('export').locator('button[type="submit"]').click();
    await toastHas(file);
    const b = readFileSync(join(out, file));
    assert(sig ? b.subarray(0, sig.length).toString('latin1') === sig : b.toString('utf8').includes('Big-3'), file);
  }
});

await check('installation progress: steps, dates, measured length and open work', async () => {
  await nav('progress').click();
  await page.locator('.oc-progress tbody tr[data-key]').first().waitFor();
  const total = () => page.locator('[data-testid="progress-total"]').innerText();
  const before = await total();
  await page.locator('input[aria-label="Search cables"]').fill('WP-00');
  await page.locator('input[aria-label="Date"]').fill('31/02/2026');
  await page.locator('input[aria-label="Name"]').fill('Tester');
  await eventually(async () => await page.locator('input[aria-label="Date"]').getAttribute('aria-invalid') === 'true', 'bad date marked');
  await page.locator('input[aria-label="Date"]').fill('03/12/2026');
  await page.locator('input[aria-label="Name"]').click();
  await page.locator('button', { hasText: /^Mark \d+ cable/ }).click();
  await page.locator('dialog[open] button', { hasText: /^Mark \d+ cable/ }).click();
  const row = page.locator('.oc-progress tr[data-key="W3"]');
  await eventually(async () => (await row.locator('td[data-col="pulled"]').innerText()).includes('03/12/2026'), async () => row.innerText());
  await eventually(async () => await total() !== before, 'total changed');
  await row.click();
  await page.locator('.oc-inspector input[data-step="end_a"]').click();
  await eventually(async () => await page.locator('.oc-inspector input[data-step="end_a"]').isChecked(), 'connected at A');
  await page.locator('.oc-inspector input[aria-label="Name: A connected"]').fill('Anna');
  await page.keyboard.press('Tab');
  await eventually(async () => await row.locator('td[data-col="end_a"]').getAttribute('title') === 'Anna', 'name kept');
  await row.locator('td[data-col="actual"]').dblclick();
  await page.locator('.oc-cell-edit').fill('50');
  await page.keyboard.press('Enter');
  await eventually(async () => (await row.locator('td[data-col="actual"]').innerText()) === '50.00' && /^[+-]\d/.test(await row.locator('td[data-col="diff"]').innerText()), async () => row.innerText());
  await page.locator('select[aria-label="Show"]').selectOption('end_a');
  await eventually(async () => await row.count() === 0, 'done step is hidden');
  await page.locator('select[aria-label="Show"]').selectOption('diff');
  await eventually(async () => await page.locator('.oc-progress tbody tr[data-key]').count() === 1, 'one difference');
  await page.locator('.oc-inspector input[data-step="end_b"]').click();
  await eventually(async () => await page.locator('.oc-inspector select[aria-label="Status"]').inputValue() === 'connected', 'status follows the steps');
  if (shots) await page.screenshot({ path: join(shots, 'opencable-progress-light-1280.png') });
  await page.locator('.oc-inspector select[aria-label="Status"]').selectOption('planned');
  await page.locator('dialog[open]', { hasText: 'Change the status of WP-002?' }).locator('button', { hasText: 'Cancel' }).click();
  await eventually(async () => await page.locator('.oc-inspector select[aria-label="Status"]').inputValue() === 'connected', 'kept after cancel');
  await page.locator('.oc-inspector input[data-step="pulled"]').click();
  await page.locator('dialog[open]', { hasText: 'Change the status of WP-002?' }).locator('button', { hasText: 'Cancel' }).click();
  await eventually(async () => await page.locator('.oc-inspector input[data-step="pulled"]').isChecked(), 'steps kept after cancel');
  await page.locator('[data-tab="systems"]').click();
  await eventually(async () => await page.locator('.oc-groups tbody tr[data-key]').count() > 1, 'systems');
});

await check('labels: sheet, start position, order and exports', async () => {
  await nav('labels').click();
  await page.locator('.oc-sheet').waitFor();
  await eventually(async () => await page.locator('.oc-label').count() === 30, '3 x 10 labels');
  await page.locator('input[aria-label="Columns"]').fill('2');
  await page.keyboard.press('Tab');
  await page.locator('input[aria-label="Rows"]').fill('8');
  await page.keyboard.press('Tab');
  await eventually(async () => await page.locator('.oc-label').count() === 16, '2 x 8 labels');
  await page.locator('[data-label="4"]').click();
  await eventually(async () => await page.locator('.oc-label-free').count() === 3, 'three free fields');
  const first = () => page.locator('[data-label="4"]').innerHTML();
  const byCable = await first();
  await page.locator('select[aria-label="Order"]').selectOption('walk');
  await eventually(async () => await first() !== byCable, 'walking order');
  await page.locator('input[aria-label="Columns"]').fill('60');
  await page.keyboard.press('Tab');
  await page.locator('.oc-labelprev [role="alert"]').waitFor();
  await page.locator('input[aria-label="Columns"]').fill('2');
  await page.keyboard.press('Tab');
  await eventually(async () => await page.locator('.oc-labelprev [role="alert"]').count() === 0, 'valid again');
  if (shots) await page.screenshot({ path: join(shots, 'opencable-labels-light-1280.png') });
  for (const [btn, file] of [['PDF', 'labels.pdf'], ['CSV', 'labels.csv']]) {
    await page.locator('.oc-main button', { hasText: btn }).click();
    if (btn === 'CSV') await dialog('export').locator('[data-testid="export-exact"]').check();
    await dialog('export').locator('[data-testid="export-path"]').fill(join(out, file));
    await dialog('export').locator('button[type="submit"]').click();
    await toastHas(file);
  }
  const pdf = readFileSync(join(out, 'labels.pdf')).toString('latin1');
  assert(pdf.startsWith('%PDF-') && pdf.trimEnd().endsWith('%%EOF'), 'label pdf');
  const csv = readFileSync(join(out, 'labels.csv'), 'utf8').trim().split(/\r?\n/);
  assert(csv.length === 97, `two labels per cable: ${csv.length - 1}`);
});

await check('drums and progress survive saving and opening', async () => {
  await page.keyboard.press('Control+s');
  await page.waitForFunction(() => !document.querySelector('.oc-dirty'));
  const j = JSON.parse(readFileSync(join(out, 'sample.json'), 'utf8'));
  const c = j.cables.find((x) => x.id === 'W3');
  assert(j.version === 2 && j.drums.length === 2, `version ${j.version}`);
  assert(c.status === 'connected' && c.install.length_m === 50 && c.install.pulled.date === '2026-12-03' && c.install.pulled.by === 'Tester' && c.install.end_a.by === 'Anna', JSON.stringify(c.install));
  await page.keyboard.press('Control+o');
  await dialog('open').locator('[data-testid="open-path"]').fill(join(out, 'sample.json'));
  await dialog('open').locator('button[type="submit"]').click();
  await toastHas('Opened');
  await nav('progress').click();
  await page.locator('.oc-progress tbody tr[data-key]').first().waitFor();
  await page.locator('input[aria-label="Search cables"]').fill('WP-002');
  await eventually(async () => (await page.locator('.oc-progress tr[data-key="W3"] td[data-col="actual"]').innerText()) === '50.00', 'length kept');
});

await check('new pages fit at 960 px in German', async () => {
  await page.evaluate(() => { localStorage.setItem('opencable.lang', 'de'); localStorage.setItem('opencable.theme', 'dark'); });
  await page.setViewportSize({ width: 960, height: 640 });
  await page.reload();
  await page.waitForFunction(() => document.querySelector('.ou-statusbar')?.innerText.includes('Kabel'));
  const bad = [];
  const look = async (name) => {
    await page.waitForTimeout(250);
    const r = await page.evaluate(() => {
      const wide = (e) => e.scrollWidth > e.clientWidth + 1;
      const out = [];
      for (const q of ['body', '.ou-toolbar', '.ou-statusbar', '.oc-main', '.oc-bar', '.ou-tabs', '.oc-total', '.oc-labels', '.oc-msgs']) document.querySelectorAll(q).forEach((e) => { if (wide(e)) out.push(`${q} ${e.scrollWidth}>${e.clientWidth}`); });
      const main = document.querySelector('.oc-main').getBoundingClientRect();
      document.querySelectorAll('.oc-main button, .oc-main select, .oc-main input, .oc-main h2').forEach((e) => { const b = e.getBoundingClientRect(); if (b.width && b.right > main.right + 1) out.push(`${e.textContent.slice(0, 20) || e.getAttribute('aria-label')} outside`); });
      document.querySelectorAll('.oc-main .ou-btn, .ou-nav button .ou-trunc').forEach((e) => { if (wide(e)) out.push(`"${e.textContent}" cut`); });
      return out;
    });
    bad.push(...r.map((x) => `${name}: ${x}`));
    if (shots) await page.screenshot({ path: join(shots, `opencable-de-dark-960-${name}.png`) });
  };
  await nav('drums').click();
  await page.locator('.oc-drumstock').waitFor();
  await look('drums');
  for (const x of ['use', 'cuts', 'order']) { await page.locator(`[data-tab="${x}"]`).click(); await look(x); }
  await nav('progress').click();
  await page.locator('input[aria-label="Kabel suchen"]').fill('WP-0');
  await page.locator('.oc-progress tbody tr[data-key="W3"]').click();
  await look('progress');
  await page.locator('[data-tab="categories"]').click();
  await look('categories');
  await nav('labels').click();
  await page.locator('.oc-sheet').waitFor();
  await look('labels');
  await page.evaluate(() => { localStorage.setItem('opencable.lang', 'en'); localStorage.setItem('opencable.theme', 'light'); });
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.reload();
  await page.locator('.ou-statusbar').waitFor();
  assert(!bad.length, bad.join(' | '));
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
