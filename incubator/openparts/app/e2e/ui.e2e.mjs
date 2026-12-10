import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { partsCsv, PARTS } from './fixture.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENPARTS_BIN ?? resolve(app, '../target/debug/openparts' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openparts-e2e-'));
const data = join(dir, 'data');
const out = join(dir, 'out');
mkdirSync(out);
process.env.OPENPARTS_BIN = bin;
process.env.OPENPARTS_BRIDGE_DATA = data;
const ipc = (cmd, args = {}) => JSON.parse(execFileSync(bin, ['--data', data, 'ipc', cmd, JSON.stringify(args)], { encoding: 'utf8' }));
const count = (table) => ipc(table === 'movements' ? 'movements' : 'list_articles', { limit: 100000 }).ok.length;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5203, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`); if (process.env.DEBUG_SHOTS) { console.log(e.message.slice(0, 1500)); await page.screenshot({ path: join(process.env.DEBUG_SHOTS, `fail-${failures.length}.png`) }); } }
}
const assert = (c, m) => { if (!c) throw new Error(m); };

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
const page = await ctx.newPage();
const errors = [];
if (process.env.DEBUG_SHOTS) page.setDefaultTimeout(6000);
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5203/');

const rows = () => page.locator('.op-articles tbody tr');
const row = (n) => page.locator('.op-articles tbody tr', { hasText: n });
const dialog = (id) => page.locator(`dialog[open][data-dialog="${id}"]`);
const toast = (text) => page.locator('.ou-toast', { hasText: text });
const sb = () => page.locator('.ou-statusbar').innerText();
const nav = (name) => page.locator('.ou-nav button', { hasText: name }).first();
const tab = (name) => page.locator('.op-details [role="tab"]', { hasText: name });
const stockOf = (n) => ipc('scan', { code: n }).ok.stock;
async function clearToasts() {
  while (await page.locator('.ou-toast button').count()) await page.locator('.ou-toast button').first().click();
}
async function selectArticle(n) {
  await row(n).first().click();
  await page.locator('.op-dhead', { hasText: n }).waitFor();
}
async function openMove(kind) {
  await page.locator('.op-details .op-actions button', { hasText: kind }).click();
  await dialog('move').waitFor();
}

await check('empty start: guidance, database path and a passing journal check', async () => {
  await page.locator('.ou-empty', { hasText: 'No articles yet' }).waitFor();
  assert(await page.locator('.ou-empty button', { hasText: 'New article' }).count() === 1, 'new article button');
  await page.waitForFunction(() => document.querySelector('.op-sb-check')?.textContent.includes('passed'));
  const s = await sb();
  assert(s.includes(data) && s.includes('0 articles') && s.includes('unavailable: no priced stock'), s);
  assert(await page.locator('.op-tb-move').first().isDisabled(), 'movement buttons need an article');
});

await check('a CSV with bad rows is previewed per row and nothing is written', async () => {
  await page.click('.op-toolbar button[aria-label="Import"]');
  await dialog('import').waitFor();
  await page.fill('[data-testid="import-path"]', partsCsv(dir, { broken: true }));
  await page.click('dialog[open] button:has-text("Check file")');
  await page.locator('.op-import-summary', { hasText: '4 problems' }).waitFor();
  const bad = await page.locator('.op-preview tbody tr.op-bad-row').allInnerTexts();
  assert(bad.length === 4, `rows ${bad.length}`);
  const text = bad.join('\n');
  for (const s of ['Price: enter a number with at most 2 decimals', 'Article number appears twice in the file (first in line 7)', 'Currency must be CHF or EUR, not USD', 'Name is required']) assert(text.includes(s), `${s}\n${text}`);
  assert((await page.locator('.op-preview tr[data-line="4"]').innerText()).includes('C-2001'), 'line numbers from the file');
  assert(await page.locator('dialog[open] footer .ou-primary').isDisabled(), 'import disabled');
  await page.uncheck('dialog[open] .op-only-errors input');
  assert(await page.locator('.op-preview tbody tr').count() === PARTS.length, 'all rows listed');
  assert(count('articles') === 0 && count('movements') === 0, 'nothing written');
});

await check('the corrected file imports all rows in one step', async () => {
  await page.fill('[data-testid="import-path"]', partsCsv(dir));
  await page.click('dialog[open] button:has-text("Check file")');
  await page.locator('.op-import-summary', { hasText: `Ready: ${PARTS.length} new, 0 updated, 23 with opening stock` }).waitFor();
  const info = await page.locator('.op-import-summary').innerText();
  assert(info.includes('New locations: CABINET-1, SHELF-A, SHELF-B, VAN') && info.includes('separator ;'), info);
  await page.click(`dialog[open] footer button:has-text("Import ${PARTS.length} rows")`);
  await toast('Import finished').waitFor();
  await page.waitForFunction((n) => document.querySelectorAll('.op-articles tbody tr').length === n, PARTS.length);
  assert(count('movements') === 23, 'opening stock receipts');
  const s = await sb();
  assert(s.includes('24 articles') && s.includes('7 below minimum') && s.includes('CHF 829.45') && s.includes('EUR 145.80'), s);
  assert((await row('B-1002').innerText()).includes('CHF 11.50'), 'price shown');
});

await check('search filters the list and sorting by stock works', async () => {
  await page.fill('input[aria-label="Search or scan"]', 'fuse');
  await page.waitForFunction(() => document.querySelectorAll('.op-articles tbody tr').length === 2);
  await page.fill('input[aria-label="Search or scan"]', '');
  await page.waitForFunction((n) => document.querySelectorAll('.op-articles tbody tr').length === n, PARTS.length);
  await page.click('.op-articles th:has-text("Stock")');
  await page.click('.op-articles th:has-text("Stock")');
  assert((await rows().first().innerText()).includes('C-2003'), 'largest stock first');
  await page.click('.op-articles th:has-text("Number")');
});

await check('a keyboard-wedge scan (fast typing plus Enter) opens the article', async () => {
  await page.locator('.op-head-text').click();
  await page.keyboard.type('L-5001\n', { delay: 4 });
  await page.locator('.op-dhead', { hasText: 'L-5001' }).waitFor();
  await toast('Scanned: L-5001').waitFor();
  await page.keyboard.type('3374650247434\n', { delay: 3 });
  await page.locator('.op-dhead', { hasText: 'L-5001' }).waitFor();
  await page.keyboard.type('NOPE-1\n', { delay: 3 });
  await toast('No article with the code NOPE-1').waitFor();
  await page.keyboard.type('B-1002', { delay: 150 });
  await page.keyboard.press('Enter');
  await page.waitForTimeout(300);
  assert(await page.locator('.op-dhead', { hasText: 'L-5001' }).count() === 1, 'slow typing is not a scan');
  await page.fill('input[aria-label="Search or scan"]', 'f-4002');
  await page.press('input[aria-label="Search or scan"]', 'Enter');
  await page.locator('.op-dhead', { hasText: 'F-4002' }).waitFor();
  await page.fill('input[aria-label="Search or scan"]', '');
});

await check('receipt with a reference raises the stock', async () => {
  await selectArticle('B-1002');
  await openMove('Receipt');
  assert(await page.locator('dialog[open] select[aria-label="To location"]').inputValue() !== '', 'default location');
  await page.fill('dialog[open] input[aria-label="Quantity"]', '10');
  await page.fill('dialog[open] input[aria-label="Reference"]', 'Delivery note 4711');
  await page.click('dialog[open] button:has-text("Book receipt")');
  await toast('10 pcs of B-1002 received. Stock now 12 pcs.').waitFor();
  assert(stockOf('B-1002') === 12, 'stock in db');
  assert((await row('B-1002').innerText()).includes('12'), 'table updated');
});

await check('an issue beyond the stock is refused and books nothing', async () => {
  const before = count('movements');
  await openMove('Issue');
  await page.fill('dialog[open] input[aria-label="Quantity"]', '13');
  await page.click('dialog[open] button:has-text("Book issue")');
  const m = await page.locator('dialog[open] [role="alert"]').innerText();
  assert(m.includes('Not enough stock of B-1002 at SHELF-A: 12 pcs available, 13 pcs requested'), m);
  assert(count('movements') === before && stockOf('B-1002') === 12, 'unchanged');
  await page.fill('dialog[open] input[aria-label="Quantity"]', '5');
  await page.fill('dialog[open] input[aria-label="Reference"]', 'Job 17 / BE 12345');
  await page.click('dialog[open] button:has-text("Book issue")');
  await toast('Stock now 7 pcs').waitFor();
});

await check('an adjustment needs a reason and books the counted difference', async () => {
  await openMove('Adjustment');
  await page.fill('dialog[open] input[aria-label="Counted quantity"]', '6');
  assert((await page.locator('dialog[open] .ou-hint').first().innerText()).includes('Change: -1 pcs'), 'difference shown');
  assert(await page.locator('dialog[open] button:has-text("Book adjustment")').isDisabled(), 'reason required');
  await page.fill('dialog[open] input[aria-label="Reason"]', '   ');
  assert(await page.locator('dialog[open] button:has-text("Book adjustment")').isDisabled(), 'blank reason');
  await page.fill('dialog[open] input[aria-label="Reason"]', 'Stocktake');
  await page.click('dialog[open] button:has-text("Book adjustment")');
  await toast('B-1002 adjusted by 1 pcs. Stock now 6 pcs.').waitFor();
  const h = ipc('get_article', { id: ipc('scan', { code: 'B-1002' }).ok.id }).ok.history;
  assert(h[0].kind === 'adjustment' && h[0].reason === 'Stocktake' && h[0].delta === -1, JSON.stringify(h[0]));
});

await check('transfer between locations and the per-location stock', async () => {
  await openMove('Transfer');
  await page.selectOption('dialog[open] select[aria-label="To location"]', { label: 'VAN (0 pcs)' });
  await page.fill('dialog[open] input[aria-label="Quantity"]', '2.5');
  await page.click('dialog[open] button:has-text("Book transfer")');
  await toast('2.5 pcs of B-1002 transferred.').waitFor();
  await tab('Stock').click();
  const t = await page.locator('.op-stock').innerText();
  assert(t.includes('SHELF-A') && t.includes('3.5 pcs') && t.includes('VAN') && t.includes('2.5 pcs') && t.includes('6 pcs'), t);
  await tab('History').click();
  const h = await page.locator('.op-history tbody').innerText();
  assert(h.includes('Transfer') && h.includes('SHELF-A → VAN') && h.includes('Stocktake') && h.includes('Delivery note 4711'), h);
  assert((await page.locator('.op-history tbody tr').count()) === 5, 'five movements');
  assert((await page.locator('.op-history tbody tr').first().innerText()).includes('±0'), 'transfer keeps the total');
});

await check('low-stock list and journal view', async () => {
  await nav('Below minimum').click();
  await page.waitForFunction(() => document.querySelector('.op-head-text span')?.textContent === '6 entries');
  const t = await page.locator('.op-articles tbody').innerText();
  assert(t.includes('M-6002') && !t.includes('B-1001'), t);
  assert((await row('F-4002').innerText()).includes('15'), 'shortfall 50 - 35');
  await nav('Movements').click();
  await page.locator('.op-journal tbody tr').first().waitFor();
  assert(await page.locator('.op-journal tbody tr').count() === 27, `journal rows ${await page.locator('.op-journal tbody tr').count()}`);
  await page.selectOption('select[aria-label="Filter by movement type"]', 'adjustment');
  await page.waitForFunction(() => document.querySelectorAll('.op-journal tbody tr').length === 1);
  assert((await page.locator('.op-journal tbody tr').innerText()).includes('−1'), 'signed quantity');
  await page.selectOption('select[aria-label="Filter by movement type"]', '');
  await nav('Articles').click();
});

await check('new article with validation, edit through the context menu', async () => {
  await page.keyboard.press('Control+n');
  await dialog('article').waitFor();
  await page.fill('dialog[open] input[aria-label="Article number"]', 'b-1001');
  await page.fill('dialog[open] input[aria-label="Name"]', 'Duplicate');
  await page.fill('dialog[open] input[aria-label="Price"]', '1.234');
  assert(await page.locator('dialog[open] button:has-text("Save")').isDisabled(), 'bad price');
  await page.fill('dialog[open] input[aria-label="Price"]', '2.40');
  await page.click('dialog[open] button:has-text("Save")');
  assert((await page.locator('dialog[open] .ou-error-text').innerText()).includes('Article number b-1001 already exists'), 'duplicate');
  await page.fill('dialog[open] input[aria-label="Article number"]', 'R-9001');
  await page.fill('dialog[open] input[aria-label="Name"]', 'O-ring 20 x 2 NBR');
  await page.fill('dialog[open] input[aria-label="Minimum stock"]', '10');
  await page.selectOption('dialog[open] select[aria-label="Location"]', { label: 'SHELF-B' });
  await page.click('dialog[open] button:has-text("Save")');
  await toast('R-9001 saved').waitFor();
  await page.locator('.op-dhead', { hasText: 'R-9001' }).waitFor();
  await row('R-9001').click({ button: 'right' });
  await page.locator('.op-menu').waitFor();
  assert((await page.locator('.op-menu').innerText()).includes('Receipt…'), 'context menu');
  await page.click('.op-menu button:has-text("Edit…")');
  await dialog('article').waitFor();
  await page.fill('dialog[open] input[aria-label="Barcode / EAN"]', '0087295110397');
  await page.click('dialog[open] button:has-text("Save")');
  assert((await page.locator('dialog[open] .ou-error-text').innerText()).includes('Barcode 0087295110397 is already used by B-1001'), 'barcode clash');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Alt+r');
  await dialog('move').waitFor();
  await page.fill('dialog[open] input[aria-label="Quantity"]', '50');
  await page.click('dialog[open] button:has-text("Book receipt")');
  await toast('Stock now 50 pcs').waitFor();
});

await check('QR label: preview, SVG and PNG files, print layout', async () => {
  await selectArticle('B-1002');
  await tab('Label').click();
  await page.waitForFunction(() => document.querySelector('.op-label-svg')?.naturalWidth > 0 && document.querySelector('.op-label-png')?.naturalWidth > 0);
  const labels = join(out, 'labels');
  mkdirSync(labels);
  await page.fill('input[aria-label="Folder for label files"]', labels);
  await page.click('button:has-text("Save SVG")');
  await toast('Label saved').waitFor();
  await page.click('button:has-text("Save PNG")');
  for (let i = 0; i < 100 && readdirSync(labels).length < 2; i++) await page.waitForTimeout(50);
  const files = readdirSync(labels).sort();
  assert(files.join() === 'label-B-1002.png,label-B-1002.svg', files.join());
  const svg = readFileSync(join(labels, 'label-B-1002.svg'), 'utf8');
  assert(svg.includes('width="62mm"') && svg.includes('Spark plug NGK CR9EK') && svg.includes('SHELF-A / A-01'), svg.slice(0, 200));
  assert(readFileSync(join(labels, 'label-B-1002.png')).subarray(1, 4).toString() === 'PNG', 'png');
  if (shots) { await clearToasts(); await page.screenshot({ path: join(shots, 'openparts-label-light-1280.png') }); }
  await page.evaluate(() => { window.print = () => { window.__printed = (window.__printed ?? 0) + 1; }; });
  await page.click('.op-label-bar button:has-text("Print")');
  await page.waitForFunction(() => window.__printed === 1 && document.querySelectorAll('.op-print img').length === 1);
  await page.emulateMedia({ media: 'print' });
  assert(await page.locator('.op-print').isVisible() && !(await page.locator('.op-toolbar').isVisible()), 'only labels are printed');
  await page.emulateMedia({ media: 'screen' });
  await page.evaluate(() => window.dispatchEvent(new Event('afterprint')));
});

await check('Code128 label: bars in the SVG, barcode PNG, unavailable for a non-ASCII number (synthetic articles)', async () => {
  await clearToasts();
  await page.selectOption('select[aria-label="Codes on the label"]', 'qr_code128');
  await page.waitForFunction(() => document.querySelector('[data-code128]')?.getAttribute('data-code128') === '55');
  const info = await page.locator('[data-code128]').innerText();
  assert(info.includes('Code128-B with the article number B-1002: check value 55, 101 modules') && info.includes('Not verified with a real barcode scanner'), info);
  const labels = join(out, 'labels');
  await page.click('button:has-text("Save SVG")');
  await page.click('button:has-text("Save barcode PNG")');
  for (let i = 0; i < 100 && readdirSync(labels).length < 4; i++) await page.waitForTimeout(50);
  const files = readdirSync(labels).sort();
  assert(files.join() === 'label-B-1002-2.svg,label-B-1002-code128.png,label-B-1002.png,label-B-1002.svg', files.join());
  assert(readFileSync(join(labels, 'label-B-1002-2.svg'), 'utf8').split('<g transform=').length === 3, 'bars group');
  const png = readFileSync(join(labels, 'label-B-1002-code128.png'));
  assert(png.subarray(1, 4).toString() === 'PNG' && png.readUInt32BE(16) === (101 + 20) * 3 && png.readUInt32BE(20) === 120, 'barcode png size');
  if (shots) { await clearToasts(); await page.screenshot({ path: join(shots, 'openparts-code128-light-1280.png') }); }
  const id = ipc('save_article', { article: { number: 'ÖL-5W40', name: 'Motor oil 5W-40' } }).ok.id;
  await page.fill('input[aria-label="Search or scan"]', '5W40');
  await selectArticle('ÖL-5W40');
  await tab('Label').click();
  await page.locator('[data-code128-error]').waitFor();
  const msg = await page.locator('[data-code128-error]').innerText();
  assert(msg === 'Code128 unavailable for this article: character Ö at position 1 is not printable ASCII (Code128-B). The label has the QR code only.', msg);
  assert(!(await page.locator('button:has-text("Save barcode PNG")').count()), 'no barcode file without a barcode');
  await page.click('.op-label-bar button:has-text("Print")');
  await toast('Labels without Code128 (article number not printable ASCII), QR code only: 1').waitFor();
  await page.waitForFunction(() => window.__printed === 2);
  await page.evaluate(() => window.dispatchEvent(new Event('afterprint')));
  await clearToasts();
  await page.fill('input[aria-label="Search or scan"]', '');
  await selectArticle('B-1002');
  await page.selectOption('select[aria-label="Codes on the label"]', 'qr');
  await page.locator('[data-code128]').waitFor({ state: 'detached' });
  ipc('delete_article', { id });
  await page.fill('input[aria-label="Search or scan"]', 'b-1002');
  await row('ÖL-5W40').waitFor({ state: 'detached' });
  await page.fill('input[aria-label="Search or scan"]', '');
  await row('B-1001').waitFor();
  assert(!(await row('ÖL-5W40').count()), 'deleted article gone');
});

await check('CSV export writes a new file and never overwrites', async () => {
  await page.click('.op-toolbar button[aria-label="Export"]');
  await dialog('export').waitFor();
  await page.check('dialog[open] input[name="export-kind"] >> nth=2');
  await page.fill('[data-testid="export-dir"]', out);
  await page.click('dialog[open] button:has-text("Export")');
  await toast('28 rows exported').waitFor();
  const f = readdirSync(out).filter((n) => n.startsWith('openparts-movements-'));
  assert(f.length === 1, f.join());
  const csv = readFileSync(join(out, f[0]), 'utf8');
  assert(csv.startsWith('﻿id,time_utc,kind') && csv.includes('adjustment,B-1002,Spark plug NGK CR9EK,SHELF-A,,1,pcs,Stocktake'), csv.slice(0, 300));
});

let backupPath;
await check('backup is verified; restore replaces data only after confirmation', async () => {
  await page.click('.op-toolbar button[aria-label="Backup"]');
  await dialog('backup').waitFor();
  await page.fill('[data-testid="backup-dir"]', out);
  await page.click('dialog[open] button:has-text("Create backup")');
  await toast('Backup created').waitFor();
  backupPath = await page.inputValue('[data-testid="restore-file"]');
  assert(backupPath.startsWith(out) && backupPath.endsWith('.sqlite') && existsSync(backupPath), backupPath);
  await page.keyboard.press('Escape');
  ipc('save_article', { article: { number: 'AFTER-1', name: 'Added after the backup' } });
  const bad = join(out, 'broken.sqlite');
  writeFileSync(bad, Buffer.from(readFileSync(backupPath)).fill(0x5a, 4096, 12288));
  await page.click('.op-toolbar button[aria-label="Backup"]');
  await page.fill('[data-testid="restore-file"]', bad);
  await page.click('dialog[open] button:has-text("Restore…")');
  await page.click('dialog[open] footer .ou-danger:has-text("Restore")');
  await page.locator('.ou-toast.ou-error').first().waitFor();
  const e = await page.locator('.ou-toast.ou-error').first().innerText();
  assert(/Integrity check failed|not a readable SQLite database/.test(e), e);
  assert(count('articles') === 26, 'live data unchanged');
  await page.fill('[data-testid="restore-file"]', backupPath);
  await page.click('dialog[open][data-dialog="backup"] button:has-text("Restore…")');
  await page.locator('dialog[open] header', { hasText: 'Replace all data with the backup?' }).waitFor();
  await page.click('dialog[open] footer .ou-danger:has-text("Restore")');
  await toast('Restored: 25 articles, 28 movements').waitFor();
  assert(count('articles') === 25 && ipc('scan', { code: 'AFTER-1' }).ok === null, 'restored state');
  assert(readdirSync(join(data, 'backups')).length === 1, `one safety copy of the replaced data: ${readdirSync(join(data, 'backups'))}`);
  await page.waitForFunction(() => document.querySelector('.op-sb-check')?.textContent.includes('passed'));
});

await check('locations and suppliers views', async () => {
  await nav('Locations').click();
  await page.locator('.op-locations tbody tr', { hasText: 'SHELF-A' }).click();
  await page.locator('.op-related tbody tr').first().waitFor();
  assert((await page.locator('.op-related').innerText()).includes('B-1001'), 'articles at location');
  await page.click('.op-details button:has-text("Delete")');
  await page.click('dialog[open] footer .ou-danger');
  await page.locator('.ou-toast.ou-error', { hasText: 'Still used by' }).waitFor();
  await page.click('.op-head button:has-text("New location")');
  await page.fill('dialog[open] input[aria-label="Code"]', 'DRAWER-3');
  await page.fill('dialog[open] input[aria-label="Description"]', 'Bench drawer 3');
  await page.click('dialog[open] button:has-text("Save")');
  await page.locator('.op-locations tbody tr', { hasText: 'DRAWER-3' }).waitFor();
  await nav('Suppliers').click();
  await page.locator('.op-suppliers tbody tr', { hasText: 'Bossard' }).click();
  await page.waitForFunction(() => document.querySelectorAll('.op-related tbody tr').length === 4);
  await nav('Articles').click();
});

if (shots) {
  await selectArticle('B-1002');
  await tab('History').click();
  await clearToasts();
  await page.screenshot({ path: join(shots, 'openparts-light-1280.png') });
}

await check('German and dark theme with Swiss number formats', async () => {
  await page.click('button[aria-label="Settings"]');
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.selectOption('dialog[open] select[aria-label="Darstellung"]', 'dark');
  await page.keyboard.press('Escape');
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  const s = await sb();
  assert(s.includes('25 Artikel') && s.includes('6 unter Minimum') && /Lagerwert: CHF \d+\.\d\d · EUR 145\.80/.test(s), s);
  assert((await row('F-4001').innerText()).includes('CHF 0.32'), 'price');
  assert((await page.locator('.op-articles thead').innerText()).includes('Bezeichnung'), 'German header');
  await row('C-2003').click();
  await tab('Details').click();
  const props = await page.locator('.op-props').innerText();
  assert(props.includes('640 pcs') && props.includes('Lagerwert') && props.includes('CHF 51.20'), props);
  assert(/\d\d\.\d\d\.\d{4}/.test(props), 'de-CH date');
  await openMove('Ausgang');
  await page.fill('dialog[open] input[aria-label="Menge"]', '1000');
  await page.click('dialog[open] button:has-text("Ausgang buchen")');
  const m = await page.locator('dialog[open] [role="alert"]').innerText();
  assert(m.includes('Zu wenig Bestand von C-2003 an CABINET-1: 640 pcs verfügbar, 1’000 pcs verlangt'), m);
  await page.keyboard.press('Escape');
});

for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(200);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    for (const sel of ['.op-toolbar', '.ou-side .ou-panel-body', '.op-head', '.op-tablewrap', '.op-details .ou-panel-head', '.op-props', '.ou-statusbar']) {
      const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(o.s <= o.c, `${sel} overflows: ${JSON.stringify(o)}`);
    }
    const tb = await page.locator('.op-toolbar').evaluate((e) => e.getBoundingClientRect().height);
    assert(tb < 48, `toolbar wraps: ${tb}`);
    if (shots) { await clearToasts(); await page.screenshot({ path: join(shots, `openparts-dark-${w}.png`) }); }
  });
}

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
