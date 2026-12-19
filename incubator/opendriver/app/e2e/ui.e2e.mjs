import { createServer } from 'vite';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { syntheticSysfs } from './sysfs.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENDRIVER_BIN ?? resolve(process.env.CARGO_TARGET_DIR ?? resolve(app, '../target'), `debug/opendriver${exe}`);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build -p opendriver-cli), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'opendriver-e2e-'));
const data = join(dir, 'data');
const linux = process.platform === 'linux';
if (linux) {
  const s = syntheticSysfs(join(dir, 'fixture'));
  process.env.OPENDRIVER_SYS_ROOT = s.sys;
  process.env.OPENDRIVER_PROC_MODULES = s.proc;
  process.env.OPENDRIVER_IDS_DIR = s.ids;
}
process.env.OPENDRIVER_BIN = bin;
process.env.OPENDRIVER_BRIDGE_DATA = data;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5207, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${String(e.message).replace(/\s+/g, ' ').slice(0, 400)}`); }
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
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB', timezoneId: 'Europe/Zurich' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error' && !m.text().includes('Failed to load resource')) errors.push(m.text()); });

const rows = () => page.locator('.od-devtable tbody tr[data-id]');
const modRows = () => page.locator('.od-modtable tbody tr[data-id]');
const row = (text) => page.locator('.od-devtable tbody tr[data-id]', { hasText: text });
const count = (sel, n) => page.waitForFunction(([s, k]) => document.querySelectorAll(s).length === k, [sel, n], { timeout: 10000 });
const menu = async (top, id) => {
  await page.locator('.ou-menubar > button', { hasText: top }).dispatchEvent('mousedown');
  await page.locator(`.ou-menu [data-id="${id}"]`).click();
};
const noToasts = () => page.waitForFunction(() => !document.querySelector('.ou-toasts')?.children.length, null, { timeout: 15000 });
const insp = () => page.locator('.od-insp').innerText();

await page.goto('http://localhost:5207/');

if (linux) {
  await check('Linux: devices from a synthetic sysfs tree with bound drivers, modules and the read-only statement', async () => {
    await page.locator('[data-banner="fixture"]').waitFor();
    let ro;
    await eventually(async () => { ro = await page.locator('[data-banner="read-only"]').innerText(); return ro.includes('does not install, update, replace or download drivers'); }, async () => ro);
    const fx = await page.locator('[data-banner="fixture"]').innerText();
    assert(fx.includes('sysfs tree at') && fx.includes('opendriver-e2e-'), fx);
    await count('.od-devtable tbody tr[data-id]', 18);
    const gpu = await row('GA107M').innerText();
    assert(gpu.includes('NVIDIA Corporation GA107M [GeForce RTX 3050 Mobile]') && gpu.includes('nvidia') && gpu.includes('550.54.14') && gpu.includes('No'), gpu);
    await row('GA107M').click();
    const i = await insp();
    assert(i.includes('pci:v000010DEd000025A2') && i.includes('loadable module') && i.includes('POE') && i.includes('Tainted') && i.includes('PCI 10de:25a2'), i);
    const sm = await row('device 51a3').innerText();
    assert(sm.includes('No driver'), sm);
    const sb = await page.locator('.ou-statusbar').innerText();
    assert(sb.includes('Platform: Linux') && sb.includes('18 devices') && sb.includes('12 modules') && sb.includes('/proc') === false, sb);
    await row('Alder Lake-P GT2').click();
    await noToasts();
    if (shots) await page.screenshot({ path: join(shots, 'opendriver-browser-linux-light-1280.png') });
  });

  await check('Linux: loaded modules with taint flags, users and bound devices', async () => {
    await page.locator('.od-nav button[data-view="modules"]').click();
    await count('.od-modtable tbody tr[data-id]', 12);
    assert(await modRows().first().getAttribute('data-id') === 'ch341', 'modules sorted by name');
    await page.locator('.od-modtable tr[data-id="nvidia"]').click();
    const i = await insp();
    assert(i.includes('nvidia_modeset') && i.includes('550.54.14') && i.includes('P: proprietary (non-GPL) module') && i.includes('E: unsigned module'), i);
    const t = await page.locator('.od-modtable tr[data-id="fixture_vendor_mod"]').innerText();
    assert(t.includes('O'), t);
    if (shots) await page.screenshot({ path: join(shots, 'opendriver-browser-linux-modules-light-1280.png') });
    await page.locator('.od-insp .od-link', { hasText: 'GA107M' }).click();
    await page.locator('.od-devtable tr[aria-selected="true"]', { hasText: 'GA107M' }).waitFor();
    await page.locator('.od-nav button[data-view="tainted"]').click();
    await count('.od-devtable tbody tr[data-id]', 1);
    await page.locator('.od-nav button[data-view="all"]').click();
  });
}

await check('the synthetic Windows example is labelled as fixture and merges WMI rows', async () => {
  await page.locator('.od-data select').selectOption('example');
  await page.locator('[data-banner="fixture"]', { hasText: 'not read from a real computer' }).waitFor();
  await count('.od-devtable tbody tr[data-id]', 25);
  const sb = await page.locator('.ou-statusbar').innerText();
  assert(sb.includes('Platform: Windows') && sb.includes('fixture (synthetic)') && sb.includes('25 devices · 4 problems · 1 unsigned · 0 modules'), sb);
  assert(await page.locator('.od-nav button[data-view="modules"]').count() === 0, 'no module view for Windows');
  const r = await row('Example Iris Xe Graphics').innerText();
  assert(r.includes('Display') && r.includes('OK') && r.includes('igfx') && r.includes('31.0.101.4502') && r.includes('08/06/2023') && r.includes('Yes'), r);
  assert(await page.locator('.od-devtable th', { hasText: 'Provider' }).count() === 0, 'provider column hidden at 1280 px');
  await row('Example Iris Xe Graphics').click();
  assert((await insp()).includes('Driver providerIntel Corporation') || (await insp()).includes('Driver provider\tIntel Corporation'), await insp());
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.locator('.od-devtable th', { hasText: 'Provider' }).waitFor();
  assert((await row('Example Iris Xe Graphics').innerText()).includes('Intel Corporation'), 'provider column at 1920 px');
  await page.setViewportSize({ width: 1280, height: 720 });
});

await check('problem devices show the code and its meaning', async () => {
  await page.locator('.od-nav button[data-view="problem"]').click();
  await count('.od-devtable tbody tr[data-id]', 4);
  await row('Realtek PCIe GbE').click();
  const i = await insp();
  assert(i.includes('Code 10: This device cannot start.') && i.includes('oem18.inf') && i.includes('Microsoft Windows Hardware Compatibility Publisher'), i);
  assert(i.includes('PCI\\VEN_10EC&DEV_8168'), 'hardware IDs');
  await row('PCI Data Acquisition').click();
  const n = await insp();
  assert(n.includes('Code 28') && n.includes('drivers for this device are not installed') && n.includes('not reported by the source'), n);
  await noToasts();
  if (shots) await page.screenshot({ path: join(shots, 'opendriver-browser-light-1280.png') });
});

await check('unsigned and not-present devices are marked', async () => {
  await page.locator('.od-nav button[data-view="unsigned"]').click();
  await count('.od-devtable tbody tr[data-id]', 1);
  const r = await row('CH340').innerText();
  assert(r.includes('No') && r.includes('CH341SER_A64'), r);
  await row('CH340').click();
  assert((await insp()).includes('Unsigned'), 'unsigned flag');
  await page.locator('.od-nav button[data-view="not_present"]').click();
  await count('.od-devtable tbody tr[data-id]', 1);
  assert((await rows().first().innerText()).includes('Not present'), 'not present');
});

await check('classes, search, status filter, sorting and keyboard', async () => {
  assert(await page.locator('.od-nav button[data-class="NET"]').count() === 0, 'NET listed as its own class');
  await page.locator('.od-nav button[data-class="Net"]').click();
  await count('.od-devtable tbody tr[data-id]', 6);
  await row('WAN Miniport (IP)').click();
  assert((await insp()).includes('Class as reported') && (await insp()).includes('NET'), 'reported spelling kept in the detail pane');
  await page.keyboard.press('Control+1');
  await count('.od-devtable tbody tr[data-id]', 25);
  await page.locator('.od-search input').fill('oem61');
  await count('.od-devtable tbody tr[data-id]', 1);
  await page.locator('.od-search input').fill('code cannot start');
  await page.locator('.od-search input').fill('');
  await page.locator('.od-statusfilter').selectOption('no_driver');
  await count('.od-devtable tbody tr[data-id]', 1);
  await page.locator('.od-statusfilter').selectOption('all');
  await page.locator('.od-devtable th', { hasText: 'Date' }).click();
  await page.locator('.od-devtable th', { hasText: 'Date' }).click();
  await eventually(async () => (await rows().first().innerText()).includes('Example GeForce'), 'newest driver first');
  await page.locator('.od-devtable th', { hasText: 'Class' }).click();
  await rows().first().click();
  await page.locator('.od-devtable').focus();
  await page.keyboard.press('ArrowDown');
  await eventually(async () => (await page.locator('.od-devtable tr[aria-selected="true"]').innerText()).includes('Example Wireless Bluetooth'), 'arrow down');
  await rows().nth(3).click({ button: 'right' });
  const items = await page.locator('.ou-menu [role="menuitem"]').evaluateAll((b) => b.map((x) => x.textContent.trim()));
  assert(items.join('|') === 'Copy name|Copy device ID|Copy first hardware ID|Copy driver name', items.join('|'));
  await page.keyboard.press('Escape');
});

await check('there are no controls that install, update or change drivers', async () => {
  const labels = await page.locator('button, [role="menuitem"], option').evaluateAll((b) => b.map((x) => x.textContent.trim()));
  const menuLabels = [];
  for (const top of ['File', 'View', 'Help']) {
    await page.locator('.ou-menubar > button', { hasText: top }).dispatchEvent('mousedown');
    menuLabels.push(...await page.locator('.ou-menu [role="menuitem"]').evaluateAll((b) => b.map((x) => x.textContent.trim())));
    await page.keyboard.press('Escape');
  }
  for (const l of [...labels, ...menuLabels]) assert(!/\b(install|uninstall|update|upgrade|replace|download|rollback|roll back|disable|enable|scan for|fix|repair|delete|remove)\b/i.test(l), `control: ${l}`);
});

await check('CSV and JSON exports are written without overwriting', async () => {
  await menu('File', 'export-csv');
  const p = await page.locator('#exp-path').inputValue();
  assert(p.startsWith(join(data, 'exports')) && p.endsWith('.csv'), p);
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  await page.locator('.od-export-path').waitFor();
  const written = (await page.locator('.od-export-path').innerText()).trim();
  const csv = readFileSync(written, 'utf8');
  assert(csv.startsWith('\ufeffname,class,bus,status,problem_code') && csv.split('\r\n').filter(Boolean).length === 26 && csv.includes(',problem,10,This device cannot start.,problem,'), 'csv content');
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  await menu('File', 'export-json');
  assert((await page.locator('#exp-path').inputValue()).endsWith('.json'), 'json extension');
  await page.locator('[data-dialog="export"] input[value="csv"]').check();
  await eventually(async () => (await page.locator('#exp-path').inputValue()).endsWith('.csv'), 'extension follows the format');
  await page.locator('#exp-path').fill(written);
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  await page.locator('[data-dialog="export"] [role="alert"]').waitFor();
  assert((await page.locator('[data-dialog="export"] [role="alert"]').innerText()).includes('file exists already'), 'refuses to overwrite');
  await page.locator('[data-dialog="export"] input[value="json"]').check();
  await page.locator('#exp-path').fill(join(dir, 'drivers.json'));
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  await page.locator('.od-export-path').waitFor();
  const j = JSON.parse(readFileSync(join(dir, 'drivers.json'), 'utf8'));
  assert(j.origin === 'fixture' && j.devices.length === 25 && j.read_only.includes('does not install'), 'json content');
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  assert(readdirSync(join(data, 'exports')).length === 1, 'one file in exports');
});

await check('German texts and de-CH formats', async () => {
  if (await page.locator('dialog[open]').count()) await page.keyboard.press('Escape');
  await menu('View', 'lang-de');
  await page.locator('.ou-menubar > button', { hasText: 'Ansicht' }).waitFor();
  await page.locator('.od-nav button[data-view="problem"]').click();
  await row('Realtek PCIe GbE').click();
  await page.waitForFunction(() => document.querySelector('.od-insp')?.textContent.includes('Das Gerät kann nicht gestartet werden.'));
  let r;
  await eventually(async () => { r = await row('Realtek PCIe GbE').innerText(); return r.includes('14.10.2022') && r.includes('Problem'); }, async () => r);
  const i = await insp();
  assert(i.includes('Code 10: Das Gerät kann nicht gestartet werden.') && i.includes('Treiberanbieter') && i.includes('INF-Datei'), i);
  const sb = await page.locator('.ou-statusbar').innerText();
  assert(/Gelesen am \d\d\.\d\d\.\d{4} \d\d:\d\d/.test(sb) && sb.includes('25 Geräte · 4 Probleme · 1 unsigniert') && sb.includes('Nur lesen'), sb);
  assert((await page.locator('[data-banner="read-only"]').innerText()).includes('installiert, aktualisiert, ersetzt'), 'German read-only text');
  assert((await page.locator('[data-banner="fixture"]').innerText()).includes('nicht von einem echten Computer gelesen'), 'German fixture label');
  await noToasts();
  if (shots) await page.screenshot({ path: join(shots, 'opendriver-browser-de-light-1280.png') });
  await menu('Ansicht', 'lang-en');
  await page.locator('.ou-menubar > button', { hasText: 'View' }).waitFor();
  await page.locator('.od-nav button[data-view="all"]').click();
});

await check('no layout overflow and no console errors', async () => {
  const w = await page.evaluate(() => [document.documentElement.scrollWidth, window.innerWidth]);
  assert(w[0] <= w[1], `page wider than window: ${w}`);
  assert(errors.length === 0, errors.join('\n'));
});

await check('screenshots in dark at several sizes', async () => {
  await menu('View', 'theme-dark');
  assert(await page.evaluate(() => document.documentElement.dataset.theme === 'dark'), 'dark theme applied');
  const sizes = [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]];
  const pick = ['Realtek PCIe GbE', 'PCI Data Acquisition', 'Example Iris Xe', 'CH340', 'Example Headphones'];
  for (const [k, [w, h]] of sizes.entries()) {
    await page.setViewportSize({ width: w, height: h });
    await row(pick[k]).click();
    await noToasts();
    const o = await page.evaluate(() => [document.documentElement.scrollWidth, window.innerWidth, document.documentElement.scrollHeight, window.innerHeight]);
    assert(o[0] <= o[1] && o[2] <= o[3], `overflow at ${w}x${h}: ${o}`);
    if (shots) await page.screenshot({ path: join(shots, `opendriver-browser-dark-${w}.png`) });
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await menu('View', 'theme-light');
  assert(errors.length === 0, errors.join('\n'));
});

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
