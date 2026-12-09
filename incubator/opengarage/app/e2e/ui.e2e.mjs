import { createServer } from 'vite';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { seed } from './fixture.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENGARAGE_BIN ?? resolve(process.env.CARGO_TARGET_DIR ?? resolve(app, '../target'), `debug/opengarage${exe}`);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build -p opengarage-cli), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'opengarage-e2e-'));
const data = join(dir, 'data');
process.env.OPENGARAGE_BIN = bin;
process.env.OPENGARAGE_BRIDGE_DATA = data;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5202, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${String(e.message).replace(/\s+/g, ' ').slice(0, 400)}`); }
}
const assert = (c, m) => { if (!c) throw new Error(m); };
const cli = (...args) => spawnSync(bin, args, { encoding: 'utf8' });

function parseCsv(text) {
  const rows = [];
  let row = [], cell = '', q = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (q) {
      if (ch === '"' && text[i + 1] === '"') { cell += '"'; i++; } else if (ch === '"') q = false; else cell += ch;
    } else if (ch === '"') q = true;
    else if (ch === ',') { row.push(cell); cell = ''; } else if (ch === '\n') { row.push(cell.replace(/\r$/, '')); rows.push(row); row = []; cell = ''; } else cell += ch;
  }
  if (cell || row.length) { row.push(cell); rows.push(row); }
  const [head, ...body] = rows;
  return body.map((r) => Object.fromEntries(head.map((h, i) => [h, r[i]])));
}

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error' && !m.text().includes('Failed to load resource')) errors.push(m.text()); });

await page.goto('http://localhost:5202/');

const dlg = (id) => page.locator(`[data-dialog="${id}"]`);
const menu = async (top, id) => { await page.locator('.ou-menubar > button', { hasText: top }).click(); await page.locator(`.ou-menu [data-id="${id}"]`).click(); };
const tab = (k) => page.locator(`button[data-tab="${k}"]`).click();
const rows = () => page.locator('.og-tablewrap table.og-table tbody tr[data-id]');
const cellsOf = async (i) => (await rows().nth(i).locator('td').allInnerTexts()).map((s) => s.trim());
async function record(values, checks = {}, before = async () => {}) {
  await page.locator('[data-act="new-entry"]').click();
  await dlg('record').waitFor();
  for (const [k, v] of Object.entries(values)) {
    const el = page.locator(`#fld-${k}`);
    if ((await el.evaluate((e) => e.tagName)) === 'SELECT') await el.selectOption(v); else await el.fill(String(v));
  }
  for (const [k, v] of Object.entries(checks)) await page.locator(`#fld-${k}`).setChecked(v);
  await before();
  await dlg('record').locator('button.ou-primary').click();
}
const saved = async () => { await dlg('record').waitFor({ state: 'detached' }); };

await check('empty start offers a new vehicle and explains what is missing', async () => {
  await page.locator('.og-nav').waitFor();
  const nav = await page.locator('.og-nav').innerText();
  assert(nav.includes('No vehicles yet'), nav);
  assert(await page.locator('[data-act="new-vehicle"]').isEnabled(), 'new vehicle enabled');
  assert(await page.locator('[data-act="new-entry"]').isDisabled(), 'new entry disabled without a vehicle');
});

await check('VIN check refuses a wrong length and accepts a European VIN without check digit', async () => {
  await page.locator('[data-act="new-vehicle"]').click();
  await dlg('vehicle').waitFor();
  await page.locator('#veh-vin').fill('WVWZZZ1KZ6W0001');
  await page.locator('#veh-name').focus();
  await page.locator('#veh-vin-err').waitFor();
  const err = await page.locator('#veh-vin-err').innerText();
  assert(err.includes('17 characters') && err.includes('15'), err);
  await page.locator('#veh-vin').fill('wvwzzzauzkp512345');
  await page.locator('#veh-name').focus();
  const vc = await page.locator('[data-testid="vin-check"]').innerText();
  assert(vc.includes('many European VINs do not use one') && vc.includes('Europe'), vc);
  await page.locator('#veh-vin').fill('1M8GDM9AXKP042788');
  await page.locator('#veh-name').focus();
  await page.locator('[data-testid="vin-check"]', { hasText: 'Check digit valid' }).waitFor();
  await page.locator('#veh-vin').fill('WVWZZZAUZKP512345');
});

await check('a vehicle is saved with purchase data and selected', async () => {
  await page.locator('#veh-name').fill('Test Golf');
  await page.locator('#veh-make').fill('Volkswagen');
  await page.locator('#veh-model').fill('Golf 1.5 TSI');
  await page.locator('#veh-year').fill('2019');
  await page.locator('#veh-plate').fill('ZH 100 200');
  await page.locator('#veh-purchase_date').fill('31/02/2024');
  await dlg('vehicle').locator('button.ou-primary').click();
  assert((await page.locator('#veh-purchase_date-err').innerText()).includes('Invalid date'), 'impossible date refused');
  await page.locator('#veh-purchase_date').fill('01/03/2024');
  await page.locator('#veh-purchase_price').fill("18'900");
  await page.locator('#veh-purchase_km').fill('9500');
  await dlg('vehicle').locator('button.ou-primary').click();
  await dlg('vehicle').waitFor({ state: 'detached' });
  await page.locator('.og-inspector', { hasText: 'WVWZZZAUZKP512345' }).waitFor();
  await page.locator('.og-nav button[data-vehicle]', { hasText: 'Test Golf' }).waitFor();
  const head = await page.locator('.og-head').innerText();
  assert(head.includes('Test Golf') && head.includes('ZH 100 200') && head.includes('9,500 km'), head);
  const insp = await page.locator('.og-inspector').innerText();
  assert(insp.includes('WVWZZZAUZKP512345') && insp.includes('CHF 18,900.00') && insp.includes('01/03/2024'), insp);
});

await check('fuel entries give full-to-full consumption including a partial fill', async () => {
  await tab('fuel');
  await record({ date: '01/04/2024', km: '10000', quantity: '40', amount: '76' });
  await saved();
  await record({ date: '15/04/2024', km: '10600', quantity: '30', amount: '57.00' }, { full: false });
  await saved();
  await record({ date: '01/05/2024', km: '11200', quantity: '40,0', amount: '76.00' });
  await saved();
  await page.waitForFunction(() => document.querySelectorAll('.og-table tbody tr[data-id]').length === 3);
  const top = await cellsOf(0);
  assert(top[0] === '01/05/2024' && top.includes('5.83 l/100 km'), top.join(' | '));
  const mid = await cellsOf(1);
  assert(mid.some((c) => c.startsWith('Partial')), mid.join(' | '));
  const sub = await page.locator('.og-sub').innerText();
  assert(sub.includes('5.83 l/100 km') && sub.includes('1,200 km'), sub);
});

await check('an odometer value lower than an earlier one is refused with a clear message', async () => {
  await record({ date: '10/05/2024', km: '9000', quantity: '20' });
  const msg = await dlg('record').locator('[role="alert"]').innerText();
  assert(msg.includes('9,000 km on 10/05/2024 is lower than 11,200 km on 01/05/2024'), msg);
  await dlg('record').locator('button', { hasText: 'Cancel' }).click();
  assert((await rows().count()) === 3, 'nothing saved');
});

await check('form validation marks bad fields instead of guessing', async () => {
  await record({ date: '02/05/2024', km: '11300', quantity: '0', amount: '1.234' });
  const q = await page.locator('#fld-quantity-err').innerText();
  const a = await page.locator('#fld-amount-err').innerText();
  assert(q.includes('above 0') && a.includes('2 decimals'), `${q} / ${a}`);
  await dlg('record').locator('button', { hasText: 'Cancel' }).click();
});

await check('costs and the cost analysis use exact amounts per currency', async () => {
  await tab('costs');
  await record({ date: '05/01/2024', category: 'insurance', amount: '1’200.00', period_from: '01/01/2024', period_to: '31/12/2024' });
  await saved();
  await record({ date: '10/06/2024', category: 'toll', amount: '48.50', note: 'Tunnel' }, {}, () => page.locator('[data-dialog="record"] select[name="currency"]').selectOption('EUR'));
  await saved();
  await page.locator('.og-tablewrap', { hasText: 'EUR 48.50' }).waitFor();
  const t = await page.locator('.og-tablewrap').innerText();
  assert(t.includes('CHF 1,200.00') && t.includes('EUR 48.50') && t.includes('01/01/2024 – 31/12/2024'), t);
  await tab('analysis');
  await page.locator('select[aria-label="Year"]').selectOption('2024');
  const chf = await page.locator('.og-analysis').innerText();
  assert(chf.includes('CHF 1,409.00') && chf.includes('Insurance') && !chf.includes('EUR 48.50'), chf.slice(0, 400));
  await page.locator('select[aria-label="Currency"]').selectOption('EUR');
  const eur = await page.locator('.og-analysis').innerText();
  assert(eur.includes('EUR 48.50') && !eur.includes('CHF 1,409.00'), eur.slice(0, 400));
  assert((await page.locator('.og-analysis svg.ou-chart').count()) >= 2, 'charts drawn');
});

await check('a maintenance item becomes due by date when the interval has passed', async () => {
  await tab('maintenance');
  await record({ name: 'Oil and filter', interval_km: '15000', interval_months: '12' });
  await saved();
  await rows().first().waitFor();
  const r = await cellsOf(0);
  assert(r[0] === 'Oil and filter' && r[1] === 'Due' && r[2] === '01/03/2025', r.join(' | '));
  await rows().first().click();
  const insp = await page.locator('.og-inspector').innerText();
  assert(insp.includes('01/03/2024 · 9,500 km') && insp.includes('24,500 km'), insp);
  await record({ name: 'Brake fluid' });
  assert((await page.locator('#fld-interval_km-err').innerText()).includes('interval'), 'interval required');
  await dlg('record').locator('button', { hasText: 'Cancel' }).click();
  const nav = await page.locator('.og-nav .og-count').innerText();
  assert(nav.trim() === '1', `reminder count ${nav}`);
});

await check('records persist after a reload', async () => {
  await page.reload();
  await page.locator('.og-nav button[data-vehicle]', { hasText: 'Test Golf' }).click();
  await tab('fuel');
  await page.waitForFunction(() => document.querySelectorAll('.og-table tbody tr[data-id]').length === 3);
  await tab('costs');
  await page.waitForFunction(() => document.querySelectorAll('.og-table tbody tr[data-id]').length === 2);
  const info = JSON.parse(cli('--data', data, 'ipc', 'info', '{}').stdout).ok;
  assert(info.counts.fuel === 3 && info.counts.costs === 2 && info.counts.items === 1, JSON.stringify(info.counts));
});

let fuelCsv = '';
await check('fuel CSV export parses and matches the entries', async () => {
  await menu('Export', 'export-fuel');
  await dlg('export').waitFor();
  fuelCsv = (await dlg('export').locator('.og-export-path').innerText()).trim();
  await dlg('export').locator('button.ou-primary').click();
  const rs = parseCsv(readFileSync(fuelCsv, 'utf8'));
  assert(rs.length === 3, `${rs.length} rows`);
  const last = rs.find((r) => r.date === '2024-05-01');
  assert(last && last.odometer_km === '11200' && Number(last.quantity) === 40 && last.currency === 'CHF' && Number(last.amount) === 76 && Number(last.consumption_per_100km).toFixed(2) === '5.83', JSON.stringify(last));
  assert(rs.find((r) => r.date === '2024-04-15').full === 'false', 'partial fill marked');
});

await check('printable HTML report is built from the stored data', async () => {
  await menu('Export', 'export-report');
  await dlg('export').waitFor();
  const p = (await dlg('export').locator('.og-export-path').innerText()).trim();
  await dlg('export').locator('button.ou-primary').click();
  const html = readFileSync(p, 'utf8');
  assert(p.endsWith('.html') && html.includes('Test Golf') && html.includes('WVWZZZAUZKP512345'), p);
  assert(html.includes('data-period="2024" data-currency="CHF"') && html.includes('CHF 1,409.00') && html.includes('EUR 48.50'), 'cost rows');
  assert(html.includes('5.83') && html.includes('Oil and filter') && html.includes('@media print'), 'consumption, reminders, print css');
});

await check('context menu deletes an entry after confirmation and consumption is recomputed', async () => {
  await tab('fuel');
  await rows().nth(1).click({ button: 'right' });
  await page.locator('.ou-menu [data-id="ctx-delete"]').click();
  await page.locator('dialog[open] button.ou-danger').click();
  await page.waitForFunction(() => document.querySelectorAll('.og-table tbody tr[data-id]').length === 2);
  const top = await cellsOf(0);
  assert(top.includes('3.33 l/100 km'), top.join(' | '));
});

await check('keyboard: Ctrl+F filters rows, Ctrl+N opens a new entry, Escape closes', async () => {
  await page.keyboard.press('Control+f');
  assert(await page.locator('input[type="search"]').evaluate((e) => e === document.activeElement), 'filter focused');
  await page.keyboard.type('01/05');
  await page.waitForFunction(() => document.querySelectorAll('.og-table tbody tr[data-id]').length === 1);
  await page.locator('input[type="search"]').fill('');
  await page.locator('.og-tablewrap').click({ position: { x: 5, y: 300 } });
  await page.keyboard.press('Control+n');
  await dlg('record').waitFor();
  await page.keyboard.press('Escape');
  await dlg('record').waitFor({ state: 'detached' });
});

const zip = join(dir, 'backup.zip');
await check('backup writes a verified zip and refuses to overwrite it', async () => {
  await menu('File', 'backup');
  await dlg('backup').waitFor();
  await page.locator('#bk-path').fill(zip);
  await dlg('backup').locator('button.ou-primary').click();
  const done = await dlg('backup').locator('[role="status"]').innerText();
  assert(done.includes('Backup written') && done.includes('backup.zip'), done);
  await dlg('backup').locator('button.ou-primary').click();
  const v = cli('verify', zip);
  assert(v.status === 0 && v.stdout.startsWith('ok'), v.stdout + v.stderr);
  await menu('File', 'backup');
  await page.locator('#bk-path').fill(zip);
  await dlg('backup').locator('button.ou-primary').click();
  const err = await dlg('backup').locator('[role="alert"]').innerText();
  assert(err.includes('already exists'), err);
  await dlg('backup').locator('button', { hasText: 'Cancel' }).click();
});

await check('restore validates first, needs confirmation to replace, and restores into a new folder', async () => {
  await menu('File', 'restore');
  await dlg('restore').waitFor();
  await page.locator('#rs-path').fill(join(dir, 'missing.zip'));
  await dlg('restore').locator('button', { hasText: 'Check' }).click();
  await dlg('restore').locator('[role="alert"]').waitFor();
  await page.locator('#rs-path').fill(zip);
  await dlg('restore').locator('button', { hasText: 'Check' }).click();
  const s = await dlg('restore').locator('.og-insp').innerText();
  assert(s.includes('The backup is valid') && /Vehicles: 1 · records: \d+ · attachments: 0/.test(s), JSON.stringify(s));
  const run = dlg('restore').locator('footer button.ou-primary');
  assert(await run.isDisabled(), 'replace needs confirmation');
  await dlg('restore').locator('input[name="mode"]').nth(1).check();
  const target = join(dir, 'restored');
  await dlg('restore').locator('input[aria-label="Target folder"]').fill(target);
  await run.click();
  const done = await dlg('restore').locator('[role="status"]', { hasText: 'Restore finished' }).innerText();
  assert(done.includes('Restored into') && done.includes('restored'), done);
  await dlg('restore').locator('button.ou-primary').click();
  const out = cli('--data', target, 'vehicles');
  assert(out.status === 0 && out.stdout.includes('Test Golf'), out.stdout + out.stderr);
  const fuel = JSON.parse(cli('--data', target, 'ipc', 'list', JSON.stringify({ kind: 'fuel', vehicle_id: 1 })).stdout).ok;
  assert(fuel.length === 2, `${fuel.length} fuel rows restored`);
});

await check('German UI uses Swiss number and date formats', async () => {
  await menu('View', 'lang-de');
  await tab('costs');
  const t = await page.locator('.og-tablewrap').innerText();
  assert(t.includes('CHF 1’200.00') && t.includes('05.01.2024') && t.includes('Versicherung'), t);
  const tabs = await page.locator('.og-tabs').innerText();
  assert(tabs.includes('Übersicht') && tabs.includes('Kosten') && tabs.includes('Wartung'), tabs);
  await page.waitForFunction(() => !document.querySelector('.ou-toasts')?.children.length, null, { timeout: 15000 });
  if (shots) await page.screenshot({ path: join(shots, 'opengarage-browser-costs-de-1280.png') });
  await menu('Ansicht', 'lang-en');
  await page.locator('.og-tabs', { hasText: 'Overview' }).waitFor();
});

await check('no layout overflow and no console errors', async () => {
  const w = await page.evaluate(() => [document.documentElement.scrollWidth, window.innerWidth]);
  assert(w[0] <= w[1], `page wider than window: ${w}`);
  assert(errors.length === 0, errors.join('\n'));
});

const demo = join(dir, 'demo');
seed(bin, join(demo, 'data'), demo);
process.env.OPENGARAGE_BRIDGE_DATA = join(demo, 'data');

await check('screenshots of a realistic garage in light and dark at several sizes', async () => {
  await page.reload();
  await page.locator('.og-nav button[data-vehicle]', { hasText: 'VW Golf Variant' }).click();
  await tab('overview');
  await page.locator('.og-overview', { hasText: 'Timing belt' }).waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'opengarage-browser-light-1280.png') });
  await tab('analysis');
  await page.locator('.og-analysis svg.ou-chart').first().waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'opengarage-browser-analysis-light-1280.png') });
  await menu('View', 'theme-dark');
  assert(await page.evaluate(() => document.documentElement.dataset.theme === 'dark'), 'dark theme applied');
  const sizes = [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]];
  for (const [w, h] of sizes) {
    await page.setViewportSize({ width: w, height: h });
    await tab(w === 1280 ? 'maintenance' : w === 1920 ? 'fuel' : w === 2560 ? 'timeline' : w === 3440 ? 'analysis' : 'overview');
    await rows().first().click().catch(() => {});
    await page.waitForTimeout(200);
    const o = await page.evaluate(() => [document.documentElement.scrollWidth, window.innerWidth, document.documentElement.scrollHeight, window.innerHeight]);
    assert(o[0] <= o[1] && o[2] <= o[3], `overflow at ${w}x${h}: ${o}`);
    if (shots) await page.screenshot({ path: join(shots, `opengarage-browser-dark-${w}.png`) });
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.locator('.og-nav button', { hasText: 'All reminders' }).click();
  await rows().first().waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'opengarage-browser-reminders-dark-1280.png') });
  assert(errors.length === 0, errors.join('\n'));
});

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
