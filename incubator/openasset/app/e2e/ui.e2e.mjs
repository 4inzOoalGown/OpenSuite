import { createServer } from 'vite';
import { existsSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { makeLibrary, snapshot, SUPPORTED } from './fixture.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENASSET_BIN ?? [resolve(app, `../target/debug/openasset${exe}`), `/home/user/cargo-target-new/debug/openasset${exe}`].find((p) => existsSync(p));
if (!bin || !existsSync(bin)) throw new Error('build the CLI first (cargo build -p openasset-cli) or set OPENASSET_BIN');
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openasset-e2e-'));
const lib = join(dir, 'Library');
const data = join(dir, 'data');
makeLibrary(lib);
const before = snapshot(lib);
process.env.OPENASSET_BIN = bin;
process.env.OPENASSET_BRIDGE_DATA = data;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5251, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${String(e.message).split('\n')[0]}`); }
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
await ctx.addInitScript(() => { if (!localStorage.getItem('openasset.theme')) localStorage.setItem('openasset.theme', 'light'); });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5251/');

const tile = (name) => page.locator('.oa-tile', { has: page.locator('.oa-tname', { hasText: new RegExp(`^${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`) }) });
const nav = (label) => page.locator('.ou-nav > button', { hasText: label }).first();
const count = () => page.getByTestId('count').innerText();
const sbScan = () => page.getByTestId('sb-scan').innerText();
const insp = () => page.getByTestId('inspector');
const waitCount = (n) => page.waitForFunction((x) => document.querySelector('[data-testid="count"]')?.textContent?.startsWith(x), `${n} asset`);
const waitInspector = (name) => page.waitForFunction((x) => document.querySelector('[data-testid="inspector"] .oa-ihead b')?.textContent === x, name);
const select = async (name) => { await tile(name).click(); await waitInspector(name); };
const search = async (q) => { await page.fill('input[aria-label="Search"]', q); await page.press('input[aria-label="Search"]', 'Enter'); };

await check('empty catalogue explains how to start', async () => {
  await page.getByTestId('empty-libraries').waitFor();
  assert((await sbScan()).includes('Not indexed yet'), await sbScan());
});

await check('adding a folder validates the path', async () => {
  await page.keyboard.press('Control+o');
  await page.getByTestId('folder-path').fill('relative/path');
  await page.locator('dialog[data-dialog="add-folder"] button[type="submit"]').click();
  await page.locator('dialog[data-dialog="add-folder"] [role="alert"]', { hasText: 'Not an absolute path' }).waitFor();
  await page.getByTestId('folder-path').fill(join(dir, 'nope'));
  await page.locator('dialog[data-dialog="add-folder"] button[type="submit"]').click();
  await page.locator('dialog[data-dialog="add-folder"] [role="alert"]', { hasText: 'Not a folder' }).waitFor();
});

await check('add library folder, indexing finishes in the status bar', async () => {
  await page.getByTestId('folder-path').fill(lib);
  await page.locator('dialog[data-dialog="add-folder"] button[type="submit"]').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="sb-scan"]')?.textContent?.startsWith('Indexing finished'), null, { timeout: 30000 });
  const s = await sbScan();
  assert(s === `Indexing finished: ${SUPPORTED} new, 0 changed, 0 missing, 3 problems`, s);
  await waitCount(SUPPORTED);
  await page.waitForFunction((n) => document.querySelector('[data-testid="sb-count"]')?.textContent?.startsWith(`${n} assets`), SUPPORTED);
  assert(await page.locator('.oa-tile').count() === SUPPORTED, 'tiles');
  assert((await page.locator('li[role="treeitem"][data-library]').getAttribute('data-library')) === lib, 'library in tree');
  for (const [label, n] of [['Images', 8], ['Audio', 2], ['3D models', 5], ['Textures', 3], ['Duplicates', 1], ['Problems', 3]]) {
    const c = await nav(label).locator('.ou-count').innerText();
    assert(c === String(n), `${label}: ${c}`);
  }
});

await check('thumbnails load for images, audio and models; failures show a placeholder', async () => {
  await page.locator('.oa-content').evaluate((el) => { el.scrollTop = el.scrollHeight; });
  try {
    await page.waitForFunction(() => [...document.querySelectorAll('.oa-tile')].every((t) => t.querySelector('img')?.complete), null, { timeout: 30000 });
  } catch (e) {
    throw new Error(`no thumbnail: ${await page.$$eval('.oa-tile', (l) => l.filter((t) => !t.querySelector('img')).map((t) => `${t.querySelector('.oa-tname').textContent}:${t.querySelector('.oa-tthumb').dataset.thumb}`).join(', '))}`);
  }
  const sizes = await page.$$eval('.oa-tile img', (l) => l.map((i) => i.naturalWidth));
  assert(sizes.every((w) => w > 0), JSON.stringify(sizes));
  const g = await tile('garbage.png').locator('.oa-tthumb').getAttribute('data-thumb');
  assert(g === 'error', `garbage.png thumbnail: ${g}`);
  assert((await tile('garbage.png').locator('.oa-tthumb').getAttribute('title')).includes('could not be determined'), 'reason as tooltip');
});

await check('image inspector shows metadata, preview zooms', async () => {
  await select('harbour.png');
  const t = await insp().innerText();
  assert(t.includes('320 × 240 px') && t.includes('Rgb8') && t.includes('1 identical copy elsewhere'), t.replace(/\n/g, ' | '));
  await page.waitForFunction(() => document.querySelector('[data-testid="inspector"] .oa-imgbox img')?.complete);
  const z0 = await page.getByTestId('zoom').innerText();
  await insp().locator('button[aria-label="Zoom in"]').click();
  let z1;
  await eventually(async () => { z1 = await page.getByTestId('zoom').innerText(); return parseInt(z1) > parseInt(z0); }, async () => `${z0} -> ${z1}`);
  await insp().locator('button', { hasText: '100 %' }).click();
  await eventually(async () => (await page.getByTestId('zoom').innerText()) === '100 %', 'zoom 100');
});

await check('audio preview plays a WAV data URL with its real duration', async () => {
  await select('hum.wav');
  const t = await insp().innerText();
  assert(t.includes('1.50 s') && t.includes('8,000 Hz'), t);
  await page.waitForFunction(() => { const a = document.querySelector('[data-testid="audio"]'); return a && a.readyState >= 1 && Math.abs(a.duration - 1.5) < 0.05; }, null, { timeout: 10000 });
});

await check('3D preview renders the GLB with materials listed', async () => {
  await select('barrel.glb');
  const t = await insp().innerText();
  assert(t.includes('Rusty Steel') && t.includes('Triangles') && t.includes('12'), t);
  await page.waitForFunction(() => {
    const m = document.querySelector('[data-testid="model-viewer"]');
    return m?.dataset.rendered === 'true' || document.querySelector('[data-testid="inspector"] .oa-model [role="alert"]');
  }, null, { timeout: 20000 });
  const rendered = await page.locator('[data-testid="model-viewer"][data-rendered="true"]').count();
  console.log(`     3D preview: ${rendered ? 'rendered with WebGL' : await insp().locator('.oa-model [role="alert"]').innerText()}`);
  assert(rendered === 1, 'model not rendered');
  await select('crate.obj');
  const o = await insp().innerText();
  assert(o.includes('textures/wood_albedo.png') && o.includes('Wood'), o);
});

await check('corrupt files show the parser reason, never crash', async () => {
  await select('cut.stl');
  const msg = await page.getByTestId('asset-error').innerText();
  assert(msg.includes('could not be read'), msg);
  await nav('Problems').click();
  await page.locator('.oa-issues tbody tr').first().waitFor();
  assert(await page.locator('.oa-issues tbody tr').count() === 3, 'three issues');
  assert((await page.locator('.oa-issues').innerText()).includes('garbage.png'), 'issue path');
});

await check('search by name, folder and metadata; filters', async () => {
  await nav('All assets').click();
  await search('harbour');
  await waitCount(2);
  await search('Rusty');
  await waitCount(1);
  await search('type:audio');
  await waitCount(2);
  await search('');
  await waitCount(SUPPORTED);
  await page.locator('button[aria-label="Filters"]').first().click();
  await page.fill('input[aria-label="Min. width"]', '300');
  await waitCount(3);
  await page.locator('.oa-filters button', { hasText: 'Reset filters' }).click();
  await waitCount(SUPPORTED);
  await page.locator('button[aria-label="Filters"]').first().click();
});

await check('tag, rating, collection and licence persist after reload', async () => {
  await select('panorama.png');
  await page.getByTestId('tag-input').fill('Skyline, outdoor');
  await page.press('[data-testid="tag-input"]', 'Enter');
  await page.locator('.oa-tagnav', { hasText: 'Skyline' }).waitFor();
  await tile('panorama.png').click();
  await page.locator('.oa-content').focus();
  await page.keyboard.press('4');
  await tile('panorama.png').locator('.oa-rate', { hasText: '★★★★' }).waitFor();
  await page.locator('button[aria-label="New collection"]').click();
  await page.getByTestId('group-name').fill('Hero shots');
  await page.press('[data-testid="group-name"]', 'Enter');
  await page.locator('.oa-groupnav[data-group="Hero shots"] .ou-count', { hasText: '1' }).waitFor();
  await page.getByTestId('licence').fill('CC-BY-4.0');
  await page.getByTestId('source-url').fill('javascript:alert(1)');
  assert(await insp().locator('.oa-licence button[type="submit"]').isDisabled(), 'bad URL accepted');
  await page.getByTestId('source-url').fill('https://example.org/panorama');
  await page.getByTestId('attribution').fill('Synthetic test image');
  await insp().locator('.oa-licence button[type="submit"]').click();
  await page.locator('.ou-toast', { hasText: 'Licence saved' }).waitFor();
  await page.reload();
  await waitCount(SUPPORTED);
  await select('panorama.png');
  const t = await insp().innerText();
  assert(t.includes('Skyline') && t.includes('outdoor') && t.includes('Hero shots'), t);
  assert((await page.getByTestId('licence').inputValue()) === 'CC-BY-4.0', 'licence');
  assert((await page.getByTestId('source-url').inputValue()) === 'https://example.org/panorama', 'url');
  assert(await tile('panorama.png').locator('.oa-rate', { hasText: '★★★★' }).count() === 1, 'rating');
  await search('tag:skyline');
  await waitCount(1);
  await search('');
  await page.locator('.oa-tagnav', { hasText: 'outdoor' }).click();
  await waitCount(1);
});

await check('duplicate group opens and verifies the full content hash', async () => {
  await nav('Duplicates').click();
  await page.locator('.oa-dups tbody tr').first().waitFor();
  assert(await page.locator('.oa-dups tbody tr').count() === 1, 'one group');
  assert((await page.locator('.oa-dups tbody tr').innerText()).includes('harbour copy.png'), 'names');
  await page.locator('.oa-dups tbody tr').click();
  await waitCount(2);
  await page.getByTestId('verify').click();
  let v;
  await eventually(async () => { v = await page.getByTestId('verify-result').innerText(); return v.startsWith('All 2 files are identical'); }, async () => v);
  if (shots) {
    await select('harbour copy.png');
    await page.screenshot({ path: join(shots, 'openasset-duplicates-light-1280.png') });
  }
});

await check('texture override from the inspector', async () => {
  await nav('All assets').click();
  await waitCount(SUPPORTED);
  await select('harbour.png');
  await insp().locator('select[aria-label="Texture"]').selectOption('yes');
  await page.waitForFunction(() => document.querySelector('.ou-nav > button:nth-of-type(3) .ou-count')?.textContent === '4');
  await insp().locator('select[aria-label="Texture"]').selectOption('auto');
  await page.waitForFunction(() => document.querySelector('.ou-nav > button:nth-of-type(3) .ou-count')?.textContent === '3');
});

await check('a deleted file is shown as missing until removed from the catalogue', async () => {
  rmSync(join(lib, 'photos', 'gone.png'));
  const closed = await page.waitForFunction(() => !document.querySelector('dialog[open]'), null, { timeout: 10000 }).then(() => true, () => false);
  if (!closed) {
    console.log(`     still open before the rescan: ${await page.locator('dialog[open]').first().evaluate((d) => `${d.className} ${d.getAttribute('aria-label') ?? ''}: ${d.innerText.replace(/\s+/g, ' ').slice(0, 200)}`)}`);
    await page.keyboard.press('Escape');
    await page.waitForFunction(() => !document.querySelector('dialog[open]'));
  }
  for (let i = 0; ; i++) {
    await page.keyboard.press('F5');
    const seen = await page.waitForFunction(() => document.querySelector('[data-testid="sb-scan"]')?.textContent?.includes('1 missing'), null, { timeout: 15000 }).then(() => true, () => false);
    if (seen) break;
    if (i === 2) throw new Error(`missing file not reported after 3 rescans: ${await sbScan()}`);
  }
  assert((await sbScan()) === 'Indexing finished: 0 new, 0 changed, 1 missing, 3 problems', await sbScan());
  await nav('Missing').click();
  await waitCount(1);
  await select('gone.png');
  assert((await insp().innerText()).includes('The file is missing'), await insp().innerText());
  await page.locator('.oa-head button', { hasText: 'Remove all missing' }).click();
  await page.locator('dialog.ou-dialog[open] button.ou-danger').click();
  await page.locator('.ou-empty', { hasText: 'No missing files' }).waitFor();
  await page.waitForFunction(() => [...document.querySelectorAll('.ou-nav > button')].find((b) => b.textContent.startsWith('Missing'))?.querySelector('.ou-count')?.textContent === '0');
});

await check('list view, German formats and settings', async () => {
  await nav('All assets').click();
  await page.keyboard.press('Control+2');
  await page.locator('.oa-list tbody tr').first().waitFor();
  await page.keyboard.press('Control+,');
  await page.locator('dialog[data-dialog="settings"] select[aria-label="Language"]').selectOption('de');
  await page.getByTestId('cache-stats').waitFor();
  assert((await page.getByTestId('preview-log').innerText()).includes('garbage.png'), await page.getByTestId('preview-log').innerText());
  await page.getByTestId('cache-mb').fill('64');
  await page.locator('dialog[data-dialog="settings"] button[type="submit"]').click();
  await page.locator('.ou-toast', { hasText: 'Einstellungen gespeichert' }).waitFor();
  let row;
  await eventually(async () => { row = await page.locator('.oa-list tbody tr', { hasText: 'panorama.png' }).innerText(); return row.includes('1’200 × 16') && /\d\d\.\d\d\.\d{4}/.test(row); }, async () => row);
  assert((await page.getByTestId('sb-count').innerText()).includes(`${SUPPORTED - 1} Assets`), await page.getByTestId('sb-count').innerText());
  assert((await sbScan()).startsWith('Indexierung abgeschlossen'), await sbScan());
  if (shots) await page.screenshot({ path: join(shots, 'openasset-de-list-light-1280.png') });
  await page.keyboard.press('Control+1');
});

await check('originals were never modified and no console errors', async () => {
  const after = snapshot(lib);
  delete before['photos/gone.png'];
  assert(JSON.stringify(after) === JSON.stringify(before), 'library files changed');
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) {
  await page.evaluate(() => { localStorage.setItem('openasset.lang', 'en'); localStorage.setItem('openasset.theme', 'light'); localStorage.setItem('openasset.mode', 'grid'); });
  await page.reload();
  await waitCount(SUPPORTED - 1);
  await select('harbour.png');
  await page.waitForFunction(() => document.querySelector('[data-testid="inspector"] .oa-imgbox img')?.complete && [...document.querySelectorAll('.oa-tile img')].every((i) => i.complete));
  await page.screenshot({ path: join(shots, 'openasset-light-1280.png') });
  await page.evaluate(() => { localStorage.setItem('openasset.theme', 'dark'); });
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await waitCount(SUPPORTED - 1);
    await select('barrel.glb');
    await page.waitForFunction(() => document.querySelector('[data-testid="model-viewer"]')?.dataset.rendered === 'true' && [...document.querySelectorAll('.oa-tile img')].every((i) => i.complete), null, { timeout: 20000 });
    await page.screenshot({ path: join(shots, `openasset-dark-${w}.png`) });
  }
}

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
