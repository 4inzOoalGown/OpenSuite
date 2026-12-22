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
if (process.env.DEBUG_SHOTS) page.setDefaultTimeout(6000);
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5203/');

const rows = () => page.locator('.op-articles tbody tr');
const row = (n) => page.locator('.op-articles tbody tr', { hasText: n });
const dialog = (id) => page.locator(`dialog[open][data-dialog="${id}"]`);
const toast = (text) => page.locator('.ou-toast', { hasText: text });
async function scanner(code) {
  await page.evaluate((keys) => {
    const target = document.activeElement || document.body;
    for (const key of keys) target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  }, [...code, 'Enter']);
}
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
  await eventually(async () => await page.locator('.op-preview tbody tr').count() === PARTS.length, 'all rows listed');
  assert(count('articles') === 0 && count('movements') === 0, 'nothing written');
});

await check('the corrected file imports all rows in one step', async () => {
  await page.fill('[data-testid="import-path"]', partsCsv(dir));
  await page.click('dialog[open] button:has-text("Check file")');
  await page.locator('.op-import-summary', { hasText: `Ready: ${PARTS.length} new, 0 updated, 23 with opening stock` }).waitFor();
  let info;
  await eventually(async () => { info = await page.locator('.op-import-summary').innerText(); return info.includes('New locations: CABINET-1, SHELF-A, SHELF-B, VAN') && info.includes('separator ;'); }, async () => info);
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
  await eventually(async () => (await rows().first().innerText()).includes('C-2003'), 'largest stock first');
  await page.click('.op-articles th:has-text("Number")');
});

await check('a keyboard-wedge scan (fast typing plus Enter) opens the article', async () => {
  await page.locator('.op-head-text').click();
  await scanner('L-5001');
  await page.locator('.op-dhead', { hasText: 'L-5001' }).waitFor();
  await toast('Scanned: L-5001').waitFor();
  await scanner('3374650247434');
  await page.locator('.op-dhead', { hasText: 'L-5001' }).waitFor();
  await scanner('NOPE-1');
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
  let m;
  await eventually(async () => { m = await page.locator('dialog[open] [role="alert"]').innerText(); return m.includes('Not enough stock of B-1002 at SHELF-A: 12 pcs available, 13 pcs requested'); }, async () => m);
  assert(count('movements') === before && stockOf('B-1002') === 12, 'unchanged');
  await page.fill('dialog[open] input[aria-label="Quantity"]', '5');
  await page.fill('dialog[open] input[aria-label="Reference"]', 'Job 17 / BE 12345');
  await page.click('dialog[open] button:has-text("Book issue")');
  await toast('Stock now 7 pcs').waitFor();
});

await check('an adjustment needs a reason and books the counted difference', async () => {
  await openMove('Adjustment');
  await page.fill('dialog[open] input[aria-label="Counted quantity"]', '6');
  await eventually(async () => (await page.locator('dialog[open] .ou-hint').first().innerText()).includes('Change: -1 pcs'), 'difference shown');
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
  let t;
  await eventually(async () => { t = await page.locator('.op-stock').innerText(); return t.includes('SHELF-A') && t.includes('3.5 pcs') && t.includes('VAN') && t.includes('2.5 pcs') && t.includes('6 pcs'); }, async () => t);
  await tab('History').click();
  let h;
  await eventually(async () => { h = await page.locator('.op-history tbody').innerText(); return h.includes('Transfer') && h.includes('SHELF-A → VAN') && h.includes('Stocktake') && h.includes('Delivery note 4711'); }, async () => h);
  assert((await page.locator('.op-history tbody tr').count()) === 5, 'five movements');
  assert((await page.locator('.op-history tbody tr').first().innerText()).includes('±0'), 'transfer keeps the total');
});

await check('low-stock list and journal view', async () => {
  await nav('Below minimum').click();
  await page.waitForFunction(() => document.querySelector('.op-head-text span')?.textContent === '6 entries');
  let t;
  await eventually(async () => { t = await page.locator('.op-articles tbody').innerText(); return t.includes('M-6002') && !t.includes('B-1001'); }, async () => t);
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
  await eventually(async () => (await page.locator('dialog[open] .ou-error-text').innerText()).includes('Article number b-1001 already exists'), 'duplicate');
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
  await eventually(async () => (await page.locator('dialog[open] .ou-error-text').innerText()).includes('Barcode 0087295110397 is already used by B-1001'), 'barcode clash');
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
  let info;
  await eventually(async () => { info = await page.locator('[data-code128]').innerText(); return info.includes('Code128-B with the article number B-1002: check value 55, 101 modules') && info.includes('Not verified with a real barcode scanner'); }, async () => info);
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
  let msg;
  await eventually(async () => { msg = await page.locator('[data-code128-error]').innerText(); return msg === 'Code128 unavailable for this article: character Ö at position 1 is not printable ASCII (Code128-B). The label has the QR code only.'; }, async () => msg);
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
  let e;
  await eventually(async () => { e = await page.locator('.ou-toast.ou-error').first().innerText(); return /Integrity check failed|not a readable SQLite database/.test(e); }, async () => e);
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

await check('GTIN: wrong check digits are refused, scanning an EAN finds the article', async () => {
  await selectArticle('B-1001');
  await page.keyboard.press('F2');
  await dialog('article').waitFor();
  await page.fill('dialog[open] input[aria-label="GTIN / EAN"]', '4006381333932');
  await eventually(async () => (await page.locator('dialog[open] .ou-error-text').innerText()) === 'Wrong check digit: the last digit is 2, it must be 1', 'live check');
  assert(await page.locator('dialog[open] button:has-text("Save")').isDisabled(), 'save disabled');
  await page.fill('dialog[open] input[aria-label="GTIN / EAN"]', '400 6381 33393');
  await eventually(async () => (await page.locator('dialog[open] .ou-error-text').innerText()).includes('8 or 13 digits, not 12'), 'length');
  await page.fill('dialog[open] input[aria-label="GTIN / EAN"]', '4006381333931');
  await page.locator('dialog[open] .ou-hint', { hasText: 'Valid EAN-13' }).waitFor();
  await page.click('dialog[open] button:has-text("Save")');
  await toast('B-1001 saved').waitFor();
  assert(ipc('scan', { code: '4006381333931' }).ok.number === 'B-1001', 'stored GTIN');
  await tab('Details').click();
  await eventually(async () => (await page.locator('[data-testid="gtin"]').innerText()) === '4006381333931', 'details');
  await selectArticle('B-1002');
  await page.locator('.op-head-text').click();
  await scanner('4006381333931');
  await page.locator('.op-dhead', { hasText: 'B-1001' }).waitFor();
  await scanner('4006381333938');
  await page.locator('.ou-toast.ou-error', { hasText: 'Wrong check digit in 4006381333938: the last digit is 8, it must be 1' }).waitFor();
  const e = JSON.parse(ipc('scan', { code: '4006381333938' }).err);
  assert(e.code === 'gtin_check' && e.params.expected === 1, JSON.stringify(e));
  await clearToasts();
});

await check('suppliers: customer number, supplier article numbers and dated prices', async () => {
  await nav('Suppliers').click();
  await page.locator('.op-suppliers tbody tr', { hasText: 'Bossard' }).dblclick();
  await dialog('supplier').waitFor();
  await page.fill('dialog[open] input[aria-label="Customer number"]', 'K-4711');
  await page.click('dialog[open] button:has-text("Save")');
  await page.locator('.op-suppliers tbody tr', { hasText: 'K-4711' }).waitFor();
  assert(ipc('list_suppliers').ok.find((s) => s.name === 'Bossard').customer_number === 'K-4711', 'stored');
  await nav('Articles').click();
  await selectArticle('B-1001');
  await tab('Suppliers').click();
  await page.locator('.op-supprices tr[data-supplier="Moto Parts AG"]').waitFor();
  await page.click('.op-details button:has-text("Add supplier")');
  await dialog('supplier-article').waitFor();
  await page.selectOption('dialog[open] select[aria-label="Supplier"]', { label: 'Bossard' });
  await page.fill('dialog[open] input[aria-label="Supplier order number"]', 'BN 4711-8');
  await page.fill('dialog[open] input[aria-label="Price"]', '7.95');
  await eventually(async () => (await page.locator('dialog[open] .ou-error-text').innerText()) === 'A price needs the date of the offer', 'date needed');
  assert(await page.locator('dialog[open] button:has-text("Save")').isDisabled(), 'save disabled');
  await page.fill('dialog[open] input[aria-label="Price date"]', '2026-12-01');
  await page.click('dialog[open] button:has-text("Save")');
  const r = page.locator('.op-supprices tr[data-supplier="Bossard"]');
  await r.waitFor();
  let text;
  await eventually(async () => { text = await r.innerText(); return text.includes('BN 4711-8') && text.includes('CHF 7.95') && text.includes('01/12/2026'); }, async () => text);
  const id = ipc('scan', { code: 'B-1001' }).ok.id;
  const sa = ipc('supplier_articles', { article_id: id }).ok.find((x) => x.supplier === 'Bossard');
  assert(sa.price === 7.95 && sa.price_date === '2026-12-01' && sa.currency === 'CHF' && !sa.main, JSON.stringify(sa));
});

let po;
await check('purchase order: lines, ordered, partial receipt, over-receipt only with confirmation', async () => {
  await nav('Purchase orders').click();
  await page.locator('.ou-empty', { hasText: 'No purchase orders yet' }).waitFor();
  await page.click('.op-head button:has-text("New order")');
  await dialog('order').waitFor();
  await page.selectOption('dialog[open] select[aria-label="Supplier"]', { label: 'Bossard' });
  await page.fill('dialog[open] input[aria-label="Reference"]', 'Offer 2026-118');
  await page.click('dialog[open] button:has-text("Create order")');
  const head = page.locator('.op-details [data-order-detail]');
  await head.waitFor();
  po = await head.getAttribute('data-order-detail');
  assert(/^PO-\d{4}-0001$/.test(po), po);
  await eventually(async () => (await head.locator('.op-dhead').innerText()).includes('Draft'), 'draft');
  await page.click('.op-details button:has-text("Add line")');
  await dialog('line').waitFor();
  await page.fill('dialog[open] input[aria-label="Article number"]', 'B-1001');
  await page.fill('dialog[open] input[aria-label="Quantity"]', '10');
  await page.locator('dialog[open] .ou-hint', { hasText: 'Empty: supplier price CHF 7.95 from 2026-12-01' }).waitFor();
  await page.click('dialog[open] footer button:has-text("Add line")');
  await page.locator('.op-lines tr[data-line="B-1001"]').waitFor();
  await page.click('.op-details button:has-text("Add line")');
  await page.fill('dialog[open] input[aria-label="Article number"]', 'F-4003');
  await page.fill('dialog[open] input[aria-label="Quantity"]', '200');
  await page.fill('dialog[open] input[aria-label="Unit price"]', '0.025');
  assert(await page.locator('dialog[open] footer button:has-text("Add line")').isDisabled(), 'price with 3 decimals');
  await page.fill('dialog[open] input[aria-label="Unit price"]', '0.03');
  await page.click('dialog[open] footer button:has-text("Add line")');
  await page.locator('.op-lines tr[data-line="F-4003"]').waitFor();
  await eventually(async () => (await page.locator('.op-details .op-props').innerText()).includes('CHF 85.50'), 'total 10 x 7.95 + 200 x 0.03');
  await page.click('.op-details button:has-text("Mark as ordered")');
  await toast(`${po} marked as ordered`).waitFor();
  await page.locator('.op-orders tr[data-order] [data-status="ordered"]').waitFor();
  const b1001 = ipc('scan', { code: 'B-1001' }).ok;
  assert(b1001.on_order === 10 && b1001.stock === 12, JSON.stringify(b1001));
  assert(!(await page.locator('.op-details button:has-text("Add line")').count()), 'lines are fixed once ordered');

  const moves = count('movements');
  await page.click('.op-details button:has-text("Receive goods")');
  await dialog('receive').waitFor();
  assert((await page.inputValue('dialog[open] input[aria-label="Quantity to receive for B-1001"]')) === '10', 'open qty prefilled');
  await page.fill('dialog[open] input[aria-label="Quantity to receive for B-1001"]', '4');
  await page.fill('dialog[open] input[aria-label="Quantity to receive for F-4003"]', '');
  await page.fill('dialog[open] input[aria-label="Delivery note"]', 'LS 9001');
  await page.click('dialog[open] button:has-text("Book receipt")');
  await toast(`1 lines booked; ${po} is now Partially received.`).waitFor();
  assert(stockOf('B-1001') === 16 && count('movements') === moves + 1, 'one receipt booked');
  const rec = ipc('movements', { limit: 1 }).ok[0];
  assert(rec.kind === 'receipt' && rec.reference === `${po} / LS 9001` && rec.unit_price === 7.95, JSON.stringify(rec));

  await page.click('.op-details button:has-text("Receive goods")');
  await dialog('receive').waitFor();
  await page.fill('dialog[open] input[aria-label="Quantity to receive for B-1001"]', '8');
  await page.locator('dialog[open] .op-over', { hasText: 'More than ordered: B-1001 (+2 pcs).' }).waitFor();
  assert(await page.locator('dialog[open] button:has-text("Book receipt")').isDisabled(), 'needs confirmation');
  await page.check('[data-testid="confirm-over"]');
  await page.click('dialog[open] button:has-text("Book receipt")');
  await toast(`2 lines booked; ${po} is now Received.`).waitFor();
  assert(stockOf('B-1001') === 24 && stockOf('F-4003') === 620, 'both lines received');
  const d = ipc('order', { id: ipc('orders').ok.find((o) => o.number === po).id }).ok;
  assert(d.order.status === 'received' && d.lines[0].received === 12 && d.events.map((e) => e.kind).join() === 'created,ordered,received,received,over_confirmed', JSON.stringify(d.events));
  assert(ipc('scan', { code: 'B-1001' }).ok.on_order === 0, 'nothing on order');
  await eventually(async () => { const ev = await page.locator('.op-events').innerText(); return ev.includes('Over-receipt confirmed') && ev.includes('B-1001'); }, async () => await page.locator('.op-events').innerText());
  assert(ipc('verify').ok.ok === true, 'journal and order lines agree');
  if (shots) { await clearToasts(); await page.screenshot({ path: join(shots, 'openparts-orders-light-1280.png') }); }
});

await check('open orders count in the low-stock report; a cancelled order keeps its history', async () => {
  await page.click('.op-head button:has-text("New order")');
  await page.selectOption('dialog[open] select[aria-label="Supplier"]', { label: 'Moto Parts AG' });
  await page.click('dialog[open] button:has-text("Create order")');
  await page.locator('.op-details [data-order-detail]:not([data-order-detail="' + po + '"])').waitFor();
  const po2 = await page.locator('.op-details [data-order-detail]').getAttribute('data-order-detail');
  await page.click('.op-details button:has-text("Add line")');
  await page.fill('dialog[open] input[aria-label="Article number"]', 'M-6002');
  await page.fill('dialog[open] input[aria-label="Quantity"]', '5');
  await page.click('dialog[open] footer button:has-text("Add line")');
  await page.locator('.op-lines tr[data-line="M-6002"]').waitFor();
  await page.click('.op-details button:has-text("Mark as ordered")');
  await toast(`${po2} marked as ordered`).waitFor();
  await nav('Reports').click();
  await page.click('.op-report-tabs [role="tab"]:has-text("Low stock")');
  const low = page.locator('.op-report[data-report="low"] tr[data-number="M-6002"]');
  await low.waitFor();
  let lt;
  await eventually(async () => { lt = await low.innerText(); return lt.includes('5') && lt.includes('covered'); }, async () => lt);
  await nav('Purchase orders').click();
  await page.locator(`.op-orders tr[data-order="${po2}"]`).click();
  await page.click('.op-details button:has-text("Cancel order")');
  await page.locator('dialog[open] header', { hasText: `Cancel order ${po2}?` }).waitFor();
  await page.click('dialog[open] footer .ou-danger');
  await toast(`${po2} cancelled`).waitFor();
  await page.locator(`.op-orders tr[data-order="${po2}"] [data-status="cancelled"]`).waitFor();
  assert((await page.locator('.op-lines tr[data-line="M-6002"]').count()) === 1, 'lines kept');
  assert(!(await page.locator('.op-details button:has-text("Receive goods")').count()), 'no receipt on a cancelled order');
  const d = ipc('order', { id: ipc('orders').ok.find((o) => o.number === po2).id }).ok;
  assert(d.order.status === 'cancelled' && d.lines.length === 1 && d.events.map((e) => e.kind).join() === 'created,ordered,cancelled', JSON.stringify(d.events));
  assert(ipc('scan', { code: 'M-6002' }).ok.on_order === 0, 'cancelled orders are not open');
  const e = JSON.parse(ipc('receive_order', { order_id: d.order.id, lines: [{ line_id: d.lines[0].id, qty: 1, location_id: 1 }] }).err);
  assert(e.code === 'order_state', JSON.stringify(e));
  await page.selectOption('select[aria-label="Filter by status"]', 'open');
  await page.locator('.ou-empty', { hasText: 'No orders match the filter' }).waitFor();
  await page.selectOption('select[aria-label="Filter by status"]', '');
});

await check('reports: value by location and category, movements in a period, slow movers, CSV and PDF', async () => {
  await nav('Reports').click();
  await page.click('.op-report-tabs [role="tab"]:has-text("Value by location")');
  await page.locator('.op-report[data-report="value_location"] tfoot').waitFor();
  const api = ipc('report', { kind: 'value_location' }).ok;
  const chf = api.filter((r) => r.currency === 'CHF').reduce((s, r) => s + r.value, 0);
  const total = await page.locator('.op-report [data-total]').innerText();
  assert(total.includes(`CHF ${chf.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`) && total.includes('EUR'), `${total} vs ${chf}`);
  assert(await page.locator('.op-report tbody tr').count() === api.length, 'one row per location and currency');
  await page.click('.op-report-tabs [role="tab"]:has-text("Value by category")');
  await page.locator('.op-report[data-report="value_category"] tbody tr', { hasText: 'Ignition' }).first().waitFor();
  await page.click('.op-report-tabs [role="tab"]:has-text("Movements")');
  await page.selectOption('select[aria-label="Period…"]', 'month');
  const mv = ipc('report', { kind: 'movements', from_ms: Date.now() - 86_400_000, to_ms: Date.now() + 86_400_000 }).ok;
  await page.locator('.op-report-sub', { hasText: `${mv.count} movements from` }).waitFor();
  let b1;
  await eventually(async () => { b1 = await page.locator('.op-report[data-report="movements"] tr[data-number="B-1001"]').innerText(); return b1.includes('24') && b1.includes('3'); }, async () => `B-1001: opening stock 12 plus 4 and 8 received: ${b1}`);
  await page.fill('input[aria-label="From"]', '2020-01-01');
  await page.fill('input[aria-label="To"]', '2020-01-31');
  await page.locator('.ou-empty', { hasText: 'No movements in this period' }).waitFor();
  await page.selectOption('select[aria-label="Period…"]', 'd30');
  await page.click('.op-report-tabs [role="tab"]:has-text("Slow movers")');
  await page.locator('.op-report[data-report="slow"] tbody tr').first().waitFor();
  assert(await page.locator('.op-report[data-report="slow"] tbody tr').count() === ipc('report', { kind: 'slow', days: 180 }).ok.length, 'slow movers');
  const rep = join(out, 'reports');
  mkdirSync(rep);
  await page.fill('[data-testid="report-dir"]', rep);
  await page.click('.op-details button:has-text("Save CSV")');
  await toast('rows written').waitFor();
  await page.click('.op-details button:has-text("Save PDF")');
  await toast('PDF report written').waitFor();
  const files = readdirSync(rep).sort();
  assert(files.length === 2 && files[0].endsWith('.pdf') && files[1].startsWith('openparts-report-slow-'), files.join());
  assert(readFileSync(join(rep, files[0])).subarray(0, 5).toString() === '%PDF-', 'pdf');
  const csv = readFileSync(join(rep, files[1]), 'utf8').replace(/\r\n$/, '').split(/\r\n/);
  assert(csv.length === 1 + ipc('report', { kind: 'slow', days: 180 }).ok.length && csv[0].startsWith('﻿number,name'), csv[0]);
  if (shots) { await clearToasts(); await page.click('.op-report-tabs [role="tab"]:has-text("Value by location")'); await page.locator('.op-report tfoot').waitFor(); await page.screenshot({ path: join(shots, 'openparts-reports-light-1280.png') }); }
});

await check('attachments: copied with SHA-256, original untouched, verify, remove only the copy, in the backup', async () => {
  const orig = join(dir, 'originals');
  mkdirSync(orig);
  const pdf = Buffer.concat([Buffer.from('%PDF-1.4\n% synthetic datasheet\n'), Buffer.alloc(3000, 0x41)]);
  const png = readFileSync(join(out, 'labels', 'label-B-1002.png'));
  writeFileSync(join(orig, 'NGK BR8ES datasheet.pdf'), pdf);
  writeFileSync(join(orig, 'spark-plug.png'), png);
  await nav('Articles').click();
  await selectArticle('B-1001');
  await tab('Files').click();
  await page.locator('.op-details', { hasText: 'No datasheets or images.' }).waitFor();
  await page.fill('[data-testid="attach-path"]', join(orig, 'NGK BR8ES datasheet.pdf'));
  await page.click('.op-details button:has-text("Copy in")');
  await toast('NGK BR8ES datasheet.pdf copied in').waitFor();
  await page.fill('[data-testid="attach-path"]', join(orig, 'spark-plug.png'));
  await page.click('.op-details button:has-text("Copy in")');
  await page.locator('.op-files tr[data-file="spark-plug.png"]').waitFor();
  const list = ipc('attachments', { article_id: ipc('scan', { code: 'B-1001' }).ok.id }).ok;
  const sha = (b) => require('node:crypto').createHash('sha256').update(b).digest('hex');
  assert(list.length === 2 && list.find((a) => a.kind === 'datasheet').sha256 === sha(pdf) && list.find((a) => a.kind === 'image').sha256 === sha(png), JSON.stringify(list));
  assert(readdirSync(join(data, 'attachments')).length === 2, 'two copies');
  assert(readFileSync(join(orig, 'NGK BR8ES datasheet.pdf')).equals(pdf), 'original unchanged');
  await page.click('.op-files tr[data-file="spark-plug.png"] button[aria-label="Preview"]');
  await page.waitForFunction(() => document.querySelector('.op-file-preview')?.naturalWidth > 0);
  await page.click('.op-details button:has-text("Verify")');
  await toast('All files unchanged').waitFor();
  const copy = join(data, 'attachments', list.find((a) => a.kind === 'datasheet').stored);
  writeFileSync(copy, Buffer.concat([pdf, Buffer.from('x')]));
  await page.click('.op-details button:has-text("Verify")');
  await toast('Files missing or changed').waitFor();
  await page.locator('.op-files tr[data-file="NGK BR8ES datasheet.pdf"] .ou-badge', { hasText: 'changed' }).waitFor();
  await page.click('.op-files tr[data-file="NGK BR8ES datasheet.pdf"] button[aria-label^="Open"]');
  await page.locator('.ou-toast.ou-error', { hasText: 'has changed' }).waitFor();
  await page.click('.op-files tr[data-file="NGK BR8ES datasheet.pdf"] button[aria-label^="Remove"]');
  await page.click('dialog[open] footer .ou-danger');
  await toast('Copy of NGK BR8ES datasheet.pdf removed').waitFor();
  assert(!existsSync(copy) && readdirSync(join(data, 'attachments')).length === 1, 'app copy removed');
  assert(readFileSync(join(orig, 'NGK BR8ES datasheet.pdf')).equals(pdf), 'original kept');
  await page.locator('.op-details [role="tab"]', { hasText: 'Files (1)' }).waitFor();
  const b = ipc('backup', { dir: out }).ok;
  assert(b.attachments === 1 && b.attachments_missing === 0 && b.schema === 3, JSON.stringify(b));
  if (shots) { await clearToasts(); await page.screenshot({ path: join(shots, 'openparts-files-light-1280.png') }); }
});

await check('label sheets: A4 EAN template, printed module width, PDF and PNG, narrow-bar warning', async () => {
  await nav('Label sheets').click();
  await page.selectOption('select[aria-label="Template"]', { label: 'A4 3 x 8, 70 x 37 mm, EAN' });
  await page.locator('.ou-empty', { hasText: 'No labels to print' }).waitFor();
  await page.fill('input[aria-label="Article number or code"]', '4006381333931');
  await page.press('input[aria-label="Article number or code"]', 'Enter');
  await page.locator('.op-queue tr[data-queue="B-1001"]').waitFor();
  await page.fill('input[aria-label="Copies of B-1001"]', '30');
  await page.fill('input[aria-label="Skip"]', '2');
  await page.waitForFunction(() => document.querySelector('.op-pages')?.getAttribute('data-pages') === '2');
  const info = await page.locator('[data-testid="sheet-info"]').innerText();
  const tpl = ipc('label_templates').ok.find((t) => t.name === 'A4 3 x 8, 70 x 37 mm, EAN');
  const r = ipc('render_labels', { template_id: tpl.id, items: [{ id: ipc('scan', { code: 'B-1001' }).ok.id, copies: 30 }], skip: 2 }).ok;
  const mm = r.bars.module_mm.toFixed(3);
  assert(info.includes('30 labels on 2 pages of 210 × 297 mm') && info.includes(`EAN-13: module ${mm} mm = ${r.bars.dots} dots at 300 dpi, 95 modules`) && info.includes('check digit 1'), info);
  assert(Math.abs(r.bars.dots * 25.4 / 300 - r.bars.module_mm) < 0.001 && !r.bars.narrow, JSON.stringify(r.bars));
  assert(!(await page.locator('[data-testid="module-warn"]').count()), 'no warning at this size');
  await page.waitForFunction(() => [...document.querySelectorAll('.op-page img')].every((i) => i.naturalWidth > 0));
  await page.fill('input[aria-label="Article number or code"]', 'B-1002');
  await page.press('input[aria-label="Article number or code"]', 'Enter');
  await page.locator('[data-testid="sheet-problems"]', { hasText: 'B-1002 has no GTIN for an EAN barcode' }).waitFor();
  await page.click('button[aria-label="Remove B-1002"]');
  await page.locator('[data-testid="sheet-problems"]').waitFor({ state: 'detached' });
  const sheets = join(out, 'sheets');
  mkdirSync(sheets);
  await page.fill('[data-testid="labels-dir"]', sheets);
  await page.click('.op-head button:has-text("Save PDF")');
  await toast('PDF with 30 labels written').waitFor();
  await page.click('.op-head button:has-text("Save PNG")');
  await toast('2 PNG pages written at 300 dpi').waitFor();
  const files = readdirSync(sheets).sort();
  assert(files.length === 3 && files[0].endsWith('.pdf') && files[1] === 'openparts-labels-p1.png' && files[2] === 'openparts-labels-p2.png', files.join());
  const pdfText = readFileSync(join(sheets, files[0])).toString('latin1');
  assert(pdfText.startsWith('%PDF-') && pdfText.split('(006381) Tj').length - 1 === 30, 'one EAN text per label');
  const pngBuf = readFileSync(join(sheets, files[1]));
  assert(pngBuf.readUInt32BE(16) === 2480 && pngBuf.readUInt32BE(20) === 3508, `png ${pngBuf.readUInt32BE(16)}x${pngBuf.readUInt32BE(20)}`);
  if (shots) { await clearToasts(); await page.screenshot({ path: join(shots, 'openparts-labels-light-1280.png') }); }
  await page.evaluate(() => { window.__printed = 0; window.print = () => { window.__printed++; }; });
  await page.click('.op-head button:has-text("Print")');
  await page.waitForFunction(() => window.__printed === 1 && document.querySelectorAll('.op-print-sheet img').length === 2);
  await page.evaluate(() => window.dispatchEvent(new Event('afterprint')));

  await page.click('.op-details button:has-text("New template")');
  await dialog('template').waitFor();
  await page.fill('dialog[open] input[aria-label="Template name"]', 'Small EAN 22 x 12 mm');
  await page.fill('dialog[open] input[aria-label="Label width (mm)"]', '22');
  await page.fill('dialog[open] input[aria-label="Label height (mm)"]', '12');
  await page.selectOption('dialog[open] select[aria-label="Barcode"]', 'ean');
  await page.selectOption('dialog[open] select[aria-label="Printer resolution"]', '203');
  await page.selectOption('dialog[open] select[aria-label="Paper"]', 'a4');
  await page.fill('dialog[open] input[aria-label="Columns"]', '12');
  await page.click('dialog[open] button:has-text("Save")');
  await page.locator('dialog[open] [role="alert"]', { hasText: 'The labels need 264 × ' }).waitFor();
  await page.selectOption('dialog[open] select[aria-label="Paper"]', 'single');
  await page.click('dialog[open] button:has-text("Save")');
  await page.locator('[data-testid="module-warn"]').waitFor();
  const w = await page.locator('[data-testid="module-warn"]').innerText();
  assert(/The narrowest bar is 0\.\d+ mm, below the minimum of 0\.264 mm/.test(w), w);
  const small = ipc('label_templates').ok.find((t) => t.name === 'Small EAN 22 x 12 mm');
  assert(small && small.width === 22 && small.dpi === 203 && small.code === 'ean' && small.sheet === 'single', JSON.stringify(small));
  await page.locator('.op-pages[data-pages="30"]').waitFor();
  await nav('Articles').click();
});

await check('pick list: add by code and scanner, reserved and missing, take out part, return, export, order draft', async () => {
  const before = stockOf('F-4001');
  await nav('Pick lists').click();
  await page.locator('.ou-empty', { hasText: 'No pick lists yet' }).waitFor();
  await page.click('.op-head button:has-text("New pick list")');
  await page.fill('dialog[open] input[aria-label="Name"]', 'Trailer rebuild');
  await page.click('dialog[open] button:has-text("Save")');
  await page.locator('.ou-empty', { hasText: 'No articles yet. Scan' }).waitFor();
  const add = async (code, qty) => {
    await page.fill('input[aria-label="Article number or code"]', code);
    await page.fill('.op-addbar input[aria-label="Quantity"]', qty);
    await page.press('.op-addbar input[aria-label="Quantity"]', 'Enter');
    await page.locator(`.op-picklines tr[data-line="${code}"]`).waitFor();
  };
  await add('F-4001', '20');
  await add('F-4002', '50');
  await page.locator('.op-head-text').click();
  await scanner('T-7001');
  await page.locator('.op-picklines tr[data-line="T-7001"]').waitFor();
  await scanner('T-7001');
  await eventually(async () => await page.inputValue('input[aria-label="Needed quantity of T-7001"]') === '2', 'a second scan adds one');
  const short = 50 - stockOf('F-4002');
  await eventually(async () => (await page.locator('.op-picklines tr[data-line="F-4002"] td').nth(5).innerText()) === String(short), 'missing');
  if (shots) { await clearToasts(); await page.screenshot({ path: join(shots, 'openparts-pick-light-1280.png') }); }
  await page.click('.op-head button:has-text("Take out")');
  await dialog('pick-book').locator('.ou-warn', { hasText: 'F-4002' }).waitFor();
  const order = await page.locator('.op-bookrows li').evaluateAll((l) => l.map((e) => e.dataset.row));
  assert(order.join() === 'F-4001,F-4002,T-7001', `walking order ${order}`);
  await page.fill('dialog[open] input[aria-label="Quantity of F-4001 at SHELF-B"]', '5');
  await page.click('dialog[open] button:has-text("Book take-out")');
  await toast('Taken out: Trailer rebuild').waitFor();
  assert(stockOf('F-4001') === before - 5 && stockOf('F-4002') === 0, 'booked');
  await page.locator('[data-pick-detail] [data-status="partial"]').waitFor();
  await page.click('.op-head button:has-text("Return")');
  await page.fill('dialog[open] input[aria-label="Quantity of F-4001 at SHELF-B"]', '2');
  await page.fill('dialog[open] input[aria-label="Quantity of F-4002 at SHELF-B"]', String(50 - short));
  await page.click('dialog[open] button:has-text("Book return")');
  await toast('Returned: Trailer rebuild').waitFor();
  assert(stockOf('F-4001') === before - 3 && stockOf('F-4002') === 50 - short, 'returned');
  const lists = join(out, 'lists');
  mkdirSync(lists);
  await page.fill('[data-testid="work-dir"]', lists);
  await page.click('.op-details button:has-text("Save PDF")');
  await eventually(() => readdirSync(lists).some((n) => n.endsWith('.pdf')), 'PDF');
  await page.click('.op-details button:has-text("Save CSV")');
  await eventually(() => readdirSync(lists).some((n) => n.endsWith('.csv')), 'CSV');
  await page.click('.op-head button:has-text("Copy")');
  await page.fill('dialog[open] input[aria-label="Name"]', 'Second trailer');
  await page.click('dialog[open] footer button:has-text("Copy")');
  await page.locator('.op-head-text', { hasText: 'Second trailer' }).waitFor();
  await eventually(async () => (await page.locator('.op-picklines tr[data-line="F-4001"] td').nth(4).innerText()) === '15', 'reserved by the first list');
  const drafts = ipc('orders', { status: 'draft' }).ok.length;
  await page.click('.op-head button:has-text("Order missing")');
  await page.locator('.ou-toast', { hasText: 'Order drafts created' }).waitFor();
  assert(ipc('orders', { status: 'draft' }).ok.length > drafts, 'draft');
  await page.click('.op-details button:has-text("Delete")');
  await page.click('dialog[open] footer .ou-danger');
  await page.locator('.op-picks tr[data-pick]').first().waitFor();
  await eventually(async () => await page.locator('.op-picks tr[data-pick]').count() === 1, 'copy deleted');
  assert(ipc('verify').ok.ok, 'journal');
});

await check('stocktaking: blind count by scan and typing, continue later, movement while counting, recount, book', async () => {
  const oil = stockOf('L-5001');
  const spray = stockOf('L-5002');
  await nav('Stocktaking').click();
  await page.click('.op-head button:has-text("New stocktaking")');
  await page.selectOption('dialog[open] select[aria-label="Category"]', { label: 'Lubricants' });
  await page.click('dialog[open] button:has-text("Start counting")');
  await page.locator('.op-count tr[data-count="L-5001"]').waitFor();
  assert(!(await page.locator('.op-count thead').innerText()).includes('Expected'), 'expected hidden');
  await page.locator('.op-head-text').click();
  await scanner('L-5001');
  await page.locator('[data-counted="L-5001"]').waitFor();
  await scanner('3374650247434');
  const field = (n) => page.locator(`.op-count tr[data-count="${n}"] input`);
  await eventually(async () => await field('L-5001').inputValue() === '2', 'two scans');
  await field('L-5002').fill(String(spray + 3));
  await field('L-5002').press('Enter');
  await page.locator('.op-count tr[data-count="L-5002"] [data-state="counted"]').waitFor();
  await page.click('.op-head button:has-text("Back")');
  await page.locator('.op-stocktakes tr[data-stocktake]').first().click();
  await eventually(async () => await field('L-5001').inputValue() === '2', 'continued');
  const a = ipc('scan', { code: 'L-5001' }).ok;
  ipc('move', { movement: { kind: 'issue', article_id: a.id, from_location_id: a.location_id, qty: '1' } });
  await page.locator('.op-head-text').click();
  await scanner('L-5001');
  await page.locator('.ou-toast.ou-error', { hasText: 'Count it again' }).waitFor();
  await clearToasts();
  await field('L-5001').fill(String(oil - 1));
  await field('L-5001').press('Enter');
  await eventually(() => ipc('stocktake', { id: 1 }).ok.lines.find((l) => l.number === 'L-5001').state === 'same', 'matches after the movement');
  await page.click('.op-head button:has-text("Check differences")');
  const r = page.locator('.op-check tr[data-check="L-5002"]');
  await r.waitFor();
  assert((await r.innerText()).includes(`+3 pcs`), await r.innerText());
  assert(await page.locator('.op-sumbar button:has-text("Book confirmed differences")').isDisabled(), 'nothing confirmed');
  await r.locator('button[aria-label="Recount L-5002"]').click();
  await r.locator('[data-state="recount"]').waitFor();
  assert(await r.locator('.op-confirm').isDisabled(), 'recount cannot be confirmed');
  await r.locator('button[aria-label="Keep the count of L-5002"]').click();
  await page.click('.op-sumbar button:has-text("Confirm all")');
  await eventually(async () => (await page.locator('[data-testid="count-sum"]').innerText()).includes('Differences: 1, confirmed: 1'), 'confirmed');
  const fit = await page.locator('.op-tablewrap').evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
  assert(fit.s <= fit.c, JSON.stringify(fit));
  if (shots) { await clearToasts(); await page.screenshot({ path: join(shots, 'openparts-stocktake-light-1280.png') }); }
  await page.click('.op-sumbar button:has-text("Book confirmed differences")');
  await page.click('dialog[open] footer button:has-text("Book confirmed differences")');
  await page.locator('.op-check tr[data-check="L-5002"] [data-state="booked"]').waitFor();
  assert(stockOf('L-5002') === spray + 3 && stockOf('L-5001') === oil - 1, 'stock');
  assert(ipc('movements', { limit: 1 }).ok[0].reference.startsWith('ST-'), 'reference');
  ipc('move', { movement: { kind: 'receipt', article_id: a.id, to_location_id: a.location_id, qty: '1' } });
  const b = ipc('scan', { code: 'L-5002' }).ok;
  ipc('move', { movement: { kind: 'issue', article_id: b.id, from_location_id: b.location_id, qty: '3' } });
  await page.reload();
  await eventually(async () => (await sb()).includes('6 below minimum'), sb);
  await nav('Articles').click();
});

await check('the take-out dialog fits a 390 px wide window', async () => {
  await nav('Pick lists').click();
  await page.locator('.op-picklines, .op-picks').first().waitFor();
  if (await page.locator('.op-picks .op-link').count()) await page.locator('.op-picks .op-link').first().click();
  await page.locator('.op-picklines tr[data-line="F-4001"]').waitFor();
  await page.click('.op-head button:has-text("Take out")');
  await dialog('pick-book').waitFor();
  await page.setViewportSize({ width: 390, height: 780 });
  const o = await page.locator('dialog[open] .op-bookrows').evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth, r: e.getBoundingClientRect().right }));
  assert(o.s <= o.c && o.r <= 390, JSON.stringify(o));
  await page.keyboard.press('Escape');
  await page.setViewportSize({ width: 1280, height: 720 });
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
  assert(s.includes('25 Artikel') && s.includes('6 unter Minimum') && /Lagerwert: CHF [\d’]+\.\d\d · EUR 145\.80/.test(s), s);
  assert((await row('F-4001').innerText()).includes('CHF 0.32'), 'price');
  assert((await page.locator('.op-articles thead').innerText()).includes('Bezeichnung'), 'German header');
  await row('C-2003').click();
  await tab('Details').click();
  let props;
  await eventually(async () => { props = await page.locator('.op-props').innerText(); return props.includes('640 pcs') && props.includes('Lagerwert') && props.includes('CHF 51.20'); }, async () => props);
  assert(/\d\d\.\d\d\.\d{4}/.test(props), 'de-CH date');
  await openMove('Ausgang');
  await page.fill('dialog[open] input[aria-label="Menge"]', '1000');
  await page.click('dialog[open] button:has-text("Ausgang buchen")');
  let m;
  await eventually(async () => { m = await page.locator('dialog[open] [role="alert"]').innerText(); return m.includes('Zu wenig Bestand von C-2003 an CABINET-1: 640 pcs verfügbar, 1’000 pcs verlangt'); }, async () => m);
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

await check('purchase orders, reports and label sheets in German fit at 960x640 (minimum window), 1280x720 and 3840x2160', async () => {
  for (const [w, h] of [[960, 640], [1280, 720], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    for (const v of ['Entnahmelisten', 'Inventur', 'Bestellungen', 'Berichte', 'Etikettenbogen']) {
      await nav(v).click();
      await page.waitForTimeout(250);
      const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
      assert(m.sw <= m.iw && m.sh <= m.ih, `${v} overflows: ${JSON.stringify(m)}`);
      const outside = await page.evaluate(() => [...document.querySelectorAll('.op-app *')].filter((e) => {
        const r = e.getBoundingClientRect();
        return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== 'hidden' && (r.right > innerWidth + 0.5 || r.left < -0.5);
      }).slice(0, 4).map((e) => `${e.tagName}.${String(e.className).slice(0, 30)} ${e.textContent.trim().slice(0, 20)} right=${Math.round(e.getBoundingClientRect().right)}`));
      assert(outside.length === 0, `${v} at ${w}: outside the window: ${outside.join(' | ')}`);
      for (const sel of ['.op-toolbar', '.op-head', '.op-details .ou-panel-head', '.ou-statusbar']) {
        const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
        assert(o.s <= o.c, `${v} ${sel} overflows: ${JSON.stringify(o)}`);
      }
    }
    const st = await page.locator('.op-head').first().innerText();
    assert(st.includes('Etikettenbogen'), st);
  }
  if (shots) {
    await page.setViewportSize({ width: 1280, height: 720 });
    for (const [v, n] of [['Entnahmelisten', 'pick'], ['Inventur', 'stocktake']]) {
      await nav(v).click();
      await page.waitForTimeout(300);
      if (await page.locator('.op-main .op-link').count()) await page.locator('.op-main .op-link').first().click();
      await page.locator('.op-picklines, .op-check').first().waitFor();
      await clearToasts();
      await page.screenshot({ path: join(shots, `openparts-${n}-dark-1280.png`) });
    }
  }
  await nav('Bestellungen').click();
  await page.locator('.op-orders [data-status="received"]', { hasText: 'Geliefert' }).waitFor();
  await page.locator('.op-orders [data-status="cancelled"]', { hasText: 'Storniert' }).waitFor();
  if (shots) { await page.locator('.op-orders tr[data-order]').first().click(); await clearToasts(); await page.screenshot({ path: join(shots, 'openparts-orders-dark-3840.png') }); }
  await nav('Berichte').click();
  await page.locator('.op-report-tabs [role="tab"]', { hasText: 'Wert nach Lagerort' }).click();
  let total;
  await eventually(async () => { total = await page.locator('.op-report [data-total]').innerText(); return /CHF \d{1,3}(’\d{3})*\.\d\d · EUR 145\.80/.test(total); }, async () => total);
  await page.setViewportSize({ width: 1280, height: 720 });
  await nav('Artikel').click();
});

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
