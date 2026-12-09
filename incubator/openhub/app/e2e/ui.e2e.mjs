import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { makeFixture } from './fixture.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENHUB_BIN ?? resolve(app, '../target/debug/openhub' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openhub-e2e-'));
const fx = makeFixture(dir, bin);
process.env.OPENHUB_BIN = bin;
process.env.OPENHUB_BRIDGE_ROOT = join(dir, 'hub');

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5199, strictPort: true }, logLevel: 'error' });
await server.listen();
const url = 'http://localhost:5199/';

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`); }
}
const assert = (c, m) => { if (!c) throw new Error(m); };

const browser = await chromium.launch();
const errors = [];
const page = await browser.newPage({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
const row = (name) => page.locator('.hub-table tbody tr', { hasText: name });
const toastText = () => page.locator('.ou-toast').allInnerTexts().then((l) => l.join(' | '));

await page.goto(url);
await page.waitForLoadState('networkidle');
await page.waitForTimeout(500);

await check('setup screen asks for a catalogue and a key', async () => {
  await page.waitForSelector('.hub-setup');
  await page.fill('#s-src', fx.source);
  await page.fill('#s-key', '{"key_id":"bad","public_key":"AAAA"}');
  await page.click('.hub-setup button.ou-primary');
  await page.waitForSelector('.hub-setup .ou-inline-msg.ou-error');
  await page.fill('#s-key', fx.publicKey);
  await page.click('.hub-setup button.ou-primary');
  await page.waitForSelector('.hub-table');
});

await check('library lists the verified catalogue', async () => {
  await page.waitForSelector('.hub-st-ok');
  const n = await page.locator('.hub-table tbody tr').count();
  assert(n === 5, `expected 5 apps, got ${n}`);
  assert((await row('OpenVault').innerText()).includes('Experimental only'), 'experimental-only app is labelled on stable');
  assert(await row('OpenVault').locator('button').count() === 0, 'and cannot be installed on stable');
  assert((await page.locator('.ou-statusbar').innerText()).includes('sequence 1'), 'status shows sequence');
});

if (shots) await page.screenshot({ path: join(shots, 'openhub-library-empty-1280.png') });

await check('install a zip package', async () => {
  await row('OpenSearch').locator('button:has-text("Install")').click();
  await page.waitForSelector('.ou-toast.ou-ok');
  assert((await toastText()).includes('OpenSearch 0.3.0 installed'), await toastText());
  await row('OpenSearch').locator('.ou-badge.ou-ok').waitFor();
  assert(existsSync(join(dir, 'hub/apps/opensearch/0.3.0/bin/run.sh')), 'files on disk');
});

await check('installer package is only downloaded', async () => {
  await row('OpenDisk').click();
  await page.locator('.hub-details button:has-text("Install")').click();
  await page.waitForSelector('.ou-toast.ou-warn');
  assert((await toastText()).includes('Start it yourself'), await toastText());
  assert(await row('OpenDisk').locator('.ou-badge.ou-ok').count() === 0, 'not marked installed');
});

await check('refresh finds an update and update all installs it', async () => {
  fx.publishUpdate();
  await page.click('button:has-text("Refresh")');
  await page.locator('button:has-text("Update all (1)")').waitFor();
  await page.locator('nav button:has-text("Updates")').click();
  assert(await page.locator('.hub-table tbody tr').count() === 1, 'updates list has one row');
  await page.click('button:has-text("Update all (1)")');
  await page.locator('.ou-toast:has-text("OpenSearch 0.4.0 installed")').waitFor();
  await page.locator('nav button:has-text("All applications")').click();
  await row('OpenSearch').locator('td:nth-child(3):has-text("0.4.0")').waitFor();
});

if (shots) await page.screenshot({ path: join(shots, 'openhub-library-1280.png') });

await check('rollback asks first and goes back', async () => {
  await row('OpenSearch').click();
  await page.locator('.hub-details button:has-text("Previous version")').click();
  await page.locator('dialog[open]:has-text("Go back to OpenSearch 0.3.0?")').waitFor();
  await page.locator('dialog[open] button:has-text("Previous version")').click();
  await page.locator('.ou-toast:has-text("now runs 0.3.0")').waitFor();
});

await check('versions tab installs a chosen version', async () => {
  await page.locator('.hub-details [role=tab]:has-text("Versions")').click();
  await page.locator('.hub-details tr:has-text("0.4.0") button').click();
  await page.locator('.ou-toast:has-text("OpenSearch 0.4.0 installed")').last().waitFor();
  await page.locator('.hub-details tr:has-text("0.4.0") .ou-badge.ou-ok').waitFor();
});

await check('integrity tab shows the hash and signing key', async () => {
  await page.locator('.hub-details [role=tab]:has-text("Integrity")').click();
  const txt = await page.locator('.hub-details').innerText();
  assert(/[0-9a-f]{64}/.test(txt), 'sha256 visible');
});

if (shots) await page.screenshot({ path: join(shots, 'openhub-integrity-1280.png') });

await check('uninstall needs confirmation', async () => {
  await page.locator('.hub-details button:has-text("Uninstall")').click();
  await page.locator('dialog[open] button:has-text("Cancel")').click();
  assert(existsSync(join(dir, 'hub/apps/opensearch')), 'cancel keeps files');
  await page.locator('.hub-details button:has-text("Uninstall")').click();
  await page.locator('dialog[open] button.ou-danger').click();
  await page.locator('.ou-toast:has-text("OpenSearch uninstalled")').waitFor();
  assert(!existsSync(join(dir, 'hub/apps/opensearch')), 'files removed');
});

await check('tampered catalogue is refused and the verified one stays', async () => {
  fx.tamper();
  await page.click('button:has-text("Refresh")');
  await page.locator('.ou-toast.ou-error').waitFor();
  assert((await toastText()).toLowerCase().includes('signature'), await toastText());
  assert(await page.locator('.hub-st-ok').count() === 1, 'cached verified catalogue still used');
});

await check('keyboard: arrows move the selection, Ctrl+F focuses search', async () => {
  await page.locator('.hub-table tbody').focus();
  const before = await page.locator('tr[aria-selected=true] .hub-name').innerText();
  await page.keyboard.press('ArrowDown');
  const after = await page.locator('tr[aria-selected=true] .hub-name').innerText();
  assert(before !== after, 'selection moved');
  await page.keyboard.press('Control+f');
  assert(await page.evaluate(() => document.activeElement?.getAttribute('aria-label')) === 'Search applications', 'search focused');
  await page.keyboard.type('calc');
  assert(await page.locator('.hub-table tbody tr').count() === 1, 'filtered');
  await page.keyboard.press('Escape');
});

await check('history records every action', async () => {
  await page.locator('nav button:has-text("History")').click();
  await page.waitForSelector('.ou-table tbody tr');
  const n = await page.locator('.ou-table tbody tr').count();
  assert(n === 6, `expected 6 history rows, got ${n}`);
});

await check('ecosystem view shows the registry', async () => {
  await page.locator('nav button:has-text("Ecosystem")').click();
  const n = await page.locator('.hub-eco-item').count();
  assert(n === 65, `expected 65 projects, got ${n}`);
  await page.locator('.hub-eco-item:has-text("OpenAIHub")').click();
  assert((await page.locator('.hub-eco-detail').innerText()).includes('trademark'), 'name check visible');
});

if (shots) await page.screenshot({ path: join(shots, 'openhub-ecosystem-1280.png') });

await check('German translation and dark theme', async () => {
  await page.locator('nav button:has-text("Settings")').click();
  await page.selectOption('select[aria-label="Language"]', 'de');
  await page.selectOption('select[aria-label="Darstellung"]', 'dark');
  await page.locator('nav button:has-text("Alle Programme")').click();
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  assert((await page.locator('.ou-statusbar').innerText()).includes('Katalog geprüft'), 'german status');
});

for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(100);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    const cols = await page.locator('.hub-table thead th').evaluateAll((l) => l.map((e) => Math.round(e.getBoundingClientRect().width)));
    assert(cols[0] >= 150, `name column too narrow: ${cols}`);
    const pane = await page.locator('.hub-table').evaluate((e) => ({ t: e.scrollWidth, p: e.parentElement.clientWidth }));
    assert(pane.t <= pane.p, `table wider than its pane: ${JSON.stringify(pane)}`);
    if (shots && (w === 1920 || w === 3440)) await page.screenshot({ path: join(shots, `openhub-library-dark-${w}.png`) });
  });
}

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
