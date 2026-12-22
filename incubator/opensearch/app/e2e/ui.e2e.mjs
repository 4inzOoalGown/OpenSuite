import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, writeFileSync, rmSync, utimesSync, renameSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { pdf, xlsx } from './fixture.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENSEARCH_BIN ?? resolve(app, '../target/debug/opensearch' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'opensearch-e2e-'));
const tree = join(dir, 'Documents');
const put = (rel, size = 10, age = 0, body = null) => {
  const p = join(tree, rel);
  mkdirSync(join(p, '..'), { recursive: true });
  writeFileSync(p, body ?? Buffer.alloc(size, 120));
  if (age) { const t = Date.now() / 1000 - age * 86400; utimesSync(p, t, t); }
};
put('Finance/Budget 2027.xlsx', 0, 3, xlsx('Kosten', ['Solaranlage', 'Montage im April']));
put('Finance/Invoice 0042.pdf', 220_000, 40);
put('Finance/Invoice 0043.pdf', 0, 2, pdf('Zahlungsfrist 30 Tage', 180_000));
put('Projects/OpenSearch/notes.md', 0, 0, 'Meeting notes\n\nThe steering committee approved the quarterly budget for the archive migration.\nNext review in March.\n');
put('Projects/OpenSearch/design.pdf', 3_500_000, 400);
put('Photos/2026/IMG_0001.jpg', 2_400_000, 10);
put('Photos/2026/IMG_0002.jpg', 2_600_000, 10);
put('node_modules/left-pad/index.js', 120);
for (let i = 0; i < 5000; i++) put(`Archive/batch${Math.floor(i / 250)}/log-${String(i).padStart(5, '0')}.txt`, i % 997, 30);
const big = join(dir, 'Big');
for (let d = 0; d < 80; d++) {
  mkdirSync(join(big, `d${d}`), { recursive: true });
  for (let f = 0; f < 500; f++) writeFileSync(join(big, `d${d}`, `f${f}.dat`), '');
}

process.env.OPENSEARCH_BIN = bin;
process.env.OPENSEARCH_BRIDGE_DATA = join(dir, 'data');

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5198, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${e.message.split("\n")[0]}`); if (process.env.FAILSHOTS) await page.screenshot({ path: join(process.env.FAILSHOTS, `fail-${passed + failures.length}.png`) }); }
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
await ctx.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: 'http://localhost:5198' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
const status = () => page.locator('.ou-statusbar').innerText();
const count = async () => Number(((await status()).match(/([\d,'’]+) (results|Treffer)/)?.[1] ?? '-1').replace(/\D/g, ''));
const waitCount = async (n, ms = 5000) => {
  for (const end = Date.now() + ms; Date.now() < end;) { if ((await count()) === n) return; await page.waitForTimeout(50); }
  throw new Error(`expected ${n} results, status: ${await status()}`);
};
const names = () => page.locator('.os-body .os-row .os-name span').allInnerTexts();
const search = async (s) => { await page.fill('.os-query input', s); };
const waitNames = async (want) => {
  for (let i = 0; i < 100; i++) { if ((await names()).join() === want.join()) return; await page.waitForTimeout(50); }
  throw new Error(`expected ${want.join()}, got ${(await names()).join()}`);
};
const reset = async () => {
  await page.keyboard.press('Escape');
  if (await page.locator('button:has-text("Reset filters")').count()) await page.click('button:has-text("Reset filters")');
  if ((await page.getAttribute('button[aria-label="Regular expression"]', 'aria-pressed')) === 'true') await page.click('button[aria-label="Regular expression"]');
  await search('');
  const nameHead = page.locator('[role=columnheader]').first();
  for (let i = 0; i < 3 && (await nameHead.count()) && (await nameHead.getAttribute('aria-sort')) !== 'ascending'; i++) await nameHead.click();
};
async function shot(name) {
  if (!shots) return;
  for (const b of await page.locator('.ou-toast button[aria-label="Close"]').all()) await b.click().catch(() => {});
  await page.locator('.ou-toast').first().waitFor({ state: 'detached', timeout: 5000 }).catch(() => {});
  await page.screenshot({ path: join(shots, name) });
}

const TOTAL = 5008 + 28;

await page.goto('http://localhost:5198/');
await page.waitForLoadState('networkidle');

await check('empty state asks for a folder', async () => {
  await page.locator('.ou-empty:has-text("No folder is indexed yet")').waitFor();
  await page.locator('.os-watch[data-state=on]').waitFor({ timeout: 10000 });
  await shot('opensearch-empty-1280.png');
});

await check('adding a folder indexes it', async () => {
  await page.fill('input[aria-label="Folder path"]', tree);
  await page.locator('.os-add button:has-text("Add")').first().click();
  await page.locator('.ou-toast:has-text("Index updated")').waitFor({ timeout: 30000 });
  let meta;
  await eventually(async () => { meta = await page.locator('.os-root-meta').first().innerText(); return meta.includes('5,008'); }, async () => meta);
  await waitCount(TOTAL);
});

await check('watcher status is shown in the status bar', async () => {
  await page.locator('.os-watch[data-state="on"]:has-text("Watching 1 folder")').waitFor({ timeout: 15000 });
});

await check('typing searches names instantly', async () => {
  await search('invoice');
  await waitCount(2);
  const n = await names();
  assert(n.join() === 'Invoice 0042.pdf,Invoice 0043.pdf', n.join());
  await search('img jpg');
  await waitCount(2);
  await search('*.xlsx');
  await waitCount(1);
  await search('opensearch/');
  await waitCount(2);
});

await check('filters: extension, size, kind, date and reset', async () => {
  await search('');
  await page.fill('input[aria-label="Extensions"]', '.pdf');
  await page.keyboard.press('Enter');
  await waitCount(3);
  await page.selectOption('select[aria-label="Size"]', 'medium');
  await waitNames(['design.pdf']);
  await page.selectOption('select[aria-label="Size"]', 'any');
  await page.selectOption('select[aria-label="Modified"]', 'week');
  await waitNames(['Invoice 0043.pdf']);
  await page.click('button:has-text("Reset filters")');
  await page.selectOption('select[aria-label="Type"]', 'dir');
  await waitCount(28);
  await page.selectOption('select[aria-label="Type"]', 'any');
  await waitCount(TOTAL);
  assert(await page.inputValue('input[aria-label="Extensions"]') === '', 'reset clears the extension field');
});

await check('sorting by column header', async () => {
  await reset();
  await search('pdf');
  await waitCount(3);
  await page.click('[role=columnheader]:has-text("Size")');
  await page.waitForFunction(() => document.querySelector('.os-body .os-row .os-name span')?.textContent === 'design.pdf');
  assert(await page.getAttribute('[role=columnheader]:has-text("Size")', 'aria-sort') === 'descending', 'size sorts descending first');
  await page.click('[role=columnheader]:has-text("Size")');
  await page.waitForFunction(() => document.querySelector('.os-body .os-row .os-name span')?.textContent === 'Invoice 0043.pdf');
});

await check('large result lists are virtualised and load while scrolling', async () => {
  await reset();
  await search('log-');
  await waitCount(5000);
  const rendered = await page.locator('.os-body .os-row').count();
  assert(rendered < 80, `rendered ${rendered} rows for 5000 results`);
  const t0 = Date.now();
  await page.locator('.os-body').evaluate((e) => { e.scrollTop = e.scrollHeight; });
  await page.waitForFunction(() => [...document.querySelectorAll('.os-body .os-row .os-name span')].some((s) => s.textContent === 'log-04999.txt'), null, { timeout: 5000 });
  console.log(`     last page visible after ${Date.now() - t0} ms`);
  await page.locator('.os-body').evaluate((e) => { e.scrollTop = 0; });
});

await check('keyboard: arrows, End and Ctrl+C copy the path', async () => {
  await reset();
  await search('log-');
  await waitCount(5000);
  await page.locator('.os-body').focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await eventually(async () => (await page.locator('.os-row[aria-selected=true] .os-name span').innerText()) === 'log-00002.txt', 'third row selected');
  await page.keyboard.press('End');
  await page.waitForFunction(() => document.querySelector('.os-row[aria-selected=true] .os-name span')?.textContent === 'log-04999.txt');
  await page.keyboard.press('Control+c');
  await page.locator('.ou-toast:has-text("Copied")').waitFor();
  const clip = await page.evaluate(() => navigator.clipboard.readText());
  assert(clip.endsWith('log-04999.txt') && clip.startsWith(tree), clip);
});

await check('context menu with keyboard navigation', async () => {
  await reset();
  await search('budget');
  await waitCount(1);
  await page.locator('.os-body .os-row').first().click({ button: 'right' });
  await page.locator('.os-menu').waitFor();
  assert(await page.locator('.os-menu [role=menuitem]').count() === 4, 'four actions');
  assert(await page.evaluate(() => document.activeElement?.textContent) === 'Open', 'first item focused');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await page.locator('.ou-toast:has-text("Budget 2027.xlsx")').last().waitFor();
  await eventually(async () => await page.locator('.os-menu').count() === 0, 'menu closed');
  await page.locator('.os-body .os-row').first().click({ button: 'right' });
  await page.keyboard.press('Escape');
  await eventually(async () => await page.locator('.os-menu').count() === 0, 'escape closes');
});

await check('regular expression toggle and error', async () => {
  await reset();
  await page.click('button[aria-label="Regular expression"]');
  await search('^IMG_\\d{4}\\.jpg$');
  await waitCount(2);
  await search('(');
  await page.locator('.ou-inline-msg.ou-error:has-text("regular expression")').waitFor();
  await page.click('button[aria-label="Regular expression"]');
  await search('');
  await waitCount(TOTAL);
});

await shot('opensearch-results-1280.png');

await check('exclusions remove matches immediately', async () => {
  await reset();
  await search('left-pad');
  await waitCount(1);
  await page.fill('input[aria-label="Exclusions"]', 'node_modules');
  await page.locator('section:has(h4:has-text("Exclusions")) button:has-text("Add")').click();
  await waitCount(0);
  await page.locator('.ou-empty:has-text("Nothing matches")').waitFor();
});

await check('saved searches and recent searches', async () => {
  await reset();
  await search('invoice');
  await page.keyboard.press('Enter');
  await page.fill('input[aria-label="Extensions"]', 'pdf');
  await page.keyboard.press('Enter');
  await page.click('button:has-text("Save search")');
  await page.fill('input[aria-label="Name of the saved search"]', 'Invoices');
  await page.locator('dialog[open] button:has-text("Save")').click();
  await page.locator('.os-side button:has-text("Invoices")').waitFor();
  await page.click('button:has-text("Reset filters")');
  await search('');
  await waitCount(TOTAL - 3);
  await page.click('.os-side button:has-text("Invoices")');
  await waitCount(2);
  assert(await page.inputValue('input[aria-label="Extensions"]') === 'pdf', 'filter restored');
  await page.locator('section:has(h4:has-text("Recent searches")) button:has-text("invoice")').waitFor();
});

await check('watcher picks up created, renamed and deleted files', async () => {
  await reset();
  await search('watched');
  await waitCount(0);
  put('Finance/Watched 0001.pdf', 2000);
  await waitCount(1, 15000);
  await waitNames(['Watched 0001.pdf']);
  await page.locator('.os-watch:has-text("updated")').waitFor({ timeout: 15000 });
  renameSync(join(tree, 'Finance/Watched 0001.pdf'), join(tree, 'Finance/Renamed 0001.pdf'));
  await waitCount(0, 15000);
  await search('renamed 0001');
  await waitCount(1, 15000);
  rmSync(join(tree, 'Finance/Renamed 0001.pdf'));
  await waitCount(0, 15000);
  mkdirSync(join(tree, 'Finance/Moved'), { recursive: true });
  put('Finance/Moved/inner-1.txt');
  put('Finance/Moved/inner-2.txt');
  await search('inner-');
  await waitCount(2, 15000);
  renameSync(join(tree, 'Finance/Moved'), join(tree, 'Finance/Moved Again'));
  await search('moved again/inner');
  await waitCount(2, 15000);
  rmSync(join(tree, 'Finance/Moved Again'), { recursive: true });
  await search('inner-');
  await waitCount(0, 15000);
});

await check('watching can be turned off in settings', async () => {
  await page.click('button[aria-label="Settings"]');
  const sw = page.locator('dialog[open] input[aria-label="Watch folders for changes"]');
  assert(await sw.isChecked(), 'watching is on by default');
  await sw.uncheck();
  await page.keyboard.press('Escape');
  await page.locator('.os-watch[data-state="off"]:has-text("Watching off")').waitFor();
});

await check('re-indexing picks up new, renamed and deleted files', async () => {
  await reset();
  await search('invoice');
  put('Finance/Invoice 0044.pdf', 1000);
  rmSync(join(tree, 'Finance/Invoice 0042.pdf'));
  await page.click('button:has-text("Update index")');
  await page.locator(".ou-toast:has-text(\"+1 ~\")").waitFor({ timeout: 20000 });
  await waitNames(['Invoice 0043.pdf', 'Invoice 0044.pdf']);
});

await check('indexing a large folder can be stopped', async () => {
  await reset();
  await page.fill('input[aria-label="Folder path"]', big);
  await page.locator('.os-add button:has-text("Add")').first().click();
  await page.locator('button:has-text("Stop")').click();
  await page.locator('.ou-toast:has-text("Indexing stopped")').waitFor({ timeout: 20000 });
  await page.locator('.os-root:has-text("Big") .ou-badge:has-text("incomplete")').waitFor();
});

await check('removing a folder asks first', async () => {
  await page.locator('.os-root:has-text("Big") button:has-text("Remove")').click();
  await page.locator('dialog[open]:has-text("No files are deleted")').waitFor();
  await page.locator('dialog[open] button.ou-danger').click();
  await page.waitForFunction(() => !document.body.innerText.includes('/Big'));
  assert(existsSync(join(big, 'd0', 'f0.dat')), 'files untouched');
});

await check('content search shows a snippet and works with content:', async () => {
  await reset();
  await page.click('button[aria-label="Settings"]');
  await page.locator(`dialog[open] input[aria-label="Index contents: ${tree}"]`).check();
  await page.locator('.ou-toast:has-text("file contents indexed")').waitFor({ timeout: 20000 });
  await page.keyboard.press('Escape');
  await page.locator('.os-root:has-text("Documents") .ou-badge:has-text("contents")').waitFor();
  await page.click('button[aria-label="Search file contents"]');
  await search('steering');
  await waitCount(1);
  await page.locator('.os-head [role=columnheader]:has-text("Match")').waitFor();
  let snip;
  await eventually(async () => { snip = await page.locator('.os-body .os-row .os-snippet').first().innerText(); return /steering committee/i.test(snip); }, async () => snip);
  assert(await page.locator('.os-body .os-row .os-snippet mark').first().innerText() === 'steering', 'match is marked');
  await page.locator('.os-body .os-row').first().click();
  await page.locator('.os-detail:has-text("notes.md") mark:has-text("steering")').waitFor();
  await shot('opensearch-content-1280.png');
  await search('budget migration');
  await waitCount(1);
  await search('photosynthesis');
  await waitCount(0);
  await page.click('button[aria-label="Search file contents"]');
  await search('notes content:quarterly');
  await waitCount(1);
  await search('budget content:quarterly');
  await waitCount(0);
  await search('');
});

await check('content search finds text in documents', async () => {
  await reset();
  for (const [word, file] of [['Solaranlage', 'Budget 2027.xlsx'], ['Zahlungsfrist', 'Invoice 0043.pdf']]) {
    await search(`content:${word}`);
    await waitCount(1);
    await waitNames([file]);
    let mark;
    await eventually(async () => { mark = await page.locator('.os-body .os-row .os-snippet mark').allInnerTexts(); return mark.join() === word; }, () => `marked: ${mark}`);
  }
  await search('budget content:zahlungsfrist');
  await waitCount(0);
  await search('');
});

await check('unreadable documents are counted when contents are turned on', async () => {
  await page.click('button[aria-label="Settings"]');
  const sw = page.locator(`dialog[open] input[aria-label="Index contents: ${tree}"]`);
  await page.locator('dialog[open] .os-set-hint:has-text("PDF, DOCX, XLSX, PPTX, ODT, ODS, ODP")').waitFor();
  const saved = page.waitForResponse((r) => r.url().endsWith('/set_root_options'));
  await sw.uncheck();
  await (await saved).finished();
  await sw.check();
  await page.locator('.ou-toast:has-text("2 documents not readable")').waitFor({ timeout: 20000 });
  await page.keyboard.press('Escape');
});

await check('settings: German, dark theme', async () => {
  await page.click('button[aria-label="Settings"]');
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.selectOption('dialog[open] select[aria-label="Darstellung"]', 'dark');
  await page.locator('dialog[open] .os-set-hint:has-text("Dokumente bis 50 MB (PDF, DOCX")').waitFor();
  await page.keyboard.press('Escape');
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  await search('');
  await page.waitForFunction(() => /Treffer/.test(document.querySelector('.ou-statusbar')?.textContent ?? ''));
  await waitCount(TOTAL - 3);
  assert(/5['’]033 Treffer/.test(await status()), await status());
});

for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(150);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    const nameW = await page.locator('.os-head [role=columnheader]').first().evaluate((e) => e.getBoundingClientRect().width);
    assert(nameW >= 150, `name column ${nameW}`);
    const filters = await page.locator('.os-filters').evaluate((e) => e.scrollWidth <= e.clientWidth);
    assert(filters, 'filter bar fits');
    const side = await page.locator('.os-side').evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
    assert(side.s <= side.c, `sidebar overflows: ${JSON.stringify(side)}`);
    await shot(`opensearch-dark-${w}.png`);
  });
}

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
(await import('./bridge.mjs')).close();
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
