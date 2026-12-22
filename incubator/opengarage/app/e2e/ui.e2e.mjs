import { createServer } from 'vite';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { pdfText, seed } from './fixture.mjs';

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
process.env.OPENOBD_DATA = join(dir, 'openobd');

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5202, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${String(e.message).replace(/\s+/g, ' ').slice(0, 400)}${errors.length ? `\n     page errors: ${errors.slice(-3).join(' | ').slice(0, 600)}` : ''}`); }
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
const ipc = (cmd, args = {}) => { const o = JSON.parse(cli('--data', data, 'ipc', cmd, JSON.stringify(args)).stdout); if (o.err) throw new Error(o.err); return o.ok; };
const now = new Date();
const todayIso = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
const plusDays = (n) => { const d = new Date(`${todayIso}T00:00:00Z`); d.setUTCDate(d.getUTCDate() + n); return d.toISOString().slice(0, 10); };
const enDate = (iso) => `${iso.slice(8, 10)}/${iso.slice(5, 7)}/${iso.slice(0, 4)}`;
const rowOf = (name) => rows().filter({ hasText: name });

await check('empty start offers a new vehicle and explains what is missing', async () => {
  await page.locator('.og-nav').waitFor();
  let nav;
  await eventually(async () => { nav = await page.locator('.og-nav').innerText(); return nav.includes('No vehicles yet'); }, async () => nav);
  assert(await page.locator('[data-act="new-vehicle"]').isEnabled(), 'new vehicle enabled');
  assert(await page.locator('[data-act="new-entry"]').isDisabled(), 'new entry disabled without a vehicle');
});

await check('VIN check refuses a wrong length and accepts a European VIN without check digit', async () => {
  await page.locator('[data-act="new-vehicle"]').click();
  await dlg('vehicle').waitFor();
  await page.locator('#veh-vin').fill('WVWZZZ1KZ6W0001');
  await page.locator('#veh-name').focus();
  await page.locator('#veh-vin-err').waitFor();
  let err;
  await eventually(async () => { err = await page.locator('#veh-vin-err').innerText(); return err.includes('17 characters') && err.includes('15'); }, async () => err);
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
  await eventually(async () => (await page.locator('#veh-purchase_date-err').innerText()).includes('Invalid date'), 'impossible date refused');
  await page.locator('#veh-purchase_date').fill('01/03/2024');
  await page.locator('#veh-purchase_price').fill("18'900");
  await page.locator('#veh-purchase_km').fill('9500');
  await dlg('vehicle').locator('button.ou-primary').click();
  await dlg('vehicle').waitFor({ state: 'detached' });
  await page.locator('.og-inspector', { hasText: 'WVWZZZAUZKP512345' }).waitFor();
  await page.locator('.og-nav button[data-vehicle]', { hasText: 'Test Golf' }).waitFor();
  let head;
  await eventually(async () => { head = await page.locator('.og-head').innerText(); return head.includes('Test Golf') && head.includes('ZH 100 200') && head.includes('9,500 km'); }, async () => head);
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
  await eventually(async () => (await rows().count()) === 3, 'nothing saved');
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
  let t;
  await eventually(async () => { t = await page.locator('.og-tablewrap').innerText(); return t.includes('CHF 1,200.00') && t.includes('EUR 48.50') && t.includes('01/01/2024 – 31/12/2024'); }, async () => t);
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
  assert(r[0] === 'Oil and filter' && r[1] === 'Overdue' && r[2] === '01/03/2025', r.join(' | '));
  await rows().first().click();
  let insp;
  await eventually(async () => { insp = await page.locator('.og-inspector').innerText(); return insp.includes('01/03/2024 · 9,500 km') && insp.includes('24,500 km'); }, async () => insp);
  await record({ name: 'Brake fluid' });
  assert((await page.locator('#fld-interval_km-err').innerText()).includes('interval'), 'interval required');
  await dlg('record').locator('button', { hasText: 'Cancel' }).click();
  let nav;
  await eventually(async () => { nav = await page.locator('.og-nav .og-count').innerText(); return nav.trim() === '1'; }, async () => `reminder count ${nav}`);
  assert((await page.locator('.ou-statusbar [data-sb="overdue"]').innerText()) === '1 overdue', 'status bar shows overdue');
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

await check('maintenance templates are added with edited intervals and existing names are skipped', async () => {
  await tab('maintenance');
  await menu('Edit', 'templates');
  await dlg('templates').waitFor();
  await dlg('templates').locator('[data-template="mfk"]').waitFor();
  assert(await dlg('templates').locator('#tpl-oil').isDisabled(), 'oil template already present');
  assert((await dlg('templates').locator('[data-template="oil"]').innerText()).includes('already present'), 'marked as present');
  assert(!(await dlg('templates').locator('[data-template="chain"]').count()), 'no motorcycle templates for a car');
  await dlg('templates').locator('#tpl-mfk').check();
  await dlg('templates').locator('input[name="months-mfk"]').fill('24');
  await dlg('templates').locator('#tpl-brake_fluid').check();
  const btn = dlg('templates').locator('footer button.ou-primary');
  assert((await btn.innerText()) === 'Add selected (2)', await btn.innerText());
  await btn.click();
  await dlg('templates').waitFor({ state: 'detached' });
  await page.waitForFunction(() => document.querySelectorAll('.og-table tbody tr[data-id]').length === 3);
  const items = ipc('list', { kind: 'item', vehicle_id: 1 });
  const mfk = items.find((i) => i.template === 'mfk');
  assert(mfk && mfk.name === 'MFK inspection' && mfk.interval_months === 24 && mfk.interval_km == null, JSON.stringify(items));
  const r = await rowOf('MFK inspection').locator('td').allInnerTexts();
  assert(r[1] === 'Overdue' && r[2] === '01/03/2026', r.join(' | '));
});

await check('marking a reminder done creates the service and restarts the interval in one step', async () => {
  await rowOf('Oil and filter').click();
  await page.locator('.og-inspector [data-act="done"]').click();
  await dlg('done').waitFor();
  assert((await page.locator('#done-date').inputValue()) === enDate(todayIso), 'defaults to today');
  await page.locator('#done-km').fill('9000');
  await dlg('done').locator('footer button.ou-primary').click();
  let msg;
  await eventually(async () => { msg = await dlg('done').locator('[role="alert"]').innerText(); return msg.includes('9,000 km') && msg.includes('lower than 11,200 km'); }, async () => msg);
  assert(ipc('list', { kind: 'service', vehicle_id: 1 }).length === 0, 'nothing saved after the refused attempt');
  await page.locator('#done-km').fill('11250');
  await page.locator('#done-workshop').fill('Garage Test');
  await page.locator('#done-amount').fill('189.50');
  await dlg('done').locator('footer button.ou-primary').click();
  await dlg('done').waitFor({ state: 'detached' });
  await page.locator('.og-tablewrap tr[data-id]', { hasText: 'Oil and filter' }).locator('td', { hasText: /^OK$/ }).waitFor();
  const r = await rowOf('Oil and filter').locator('td').allInnerTexts();
  assert(r[1] === 'OK' && r[4].includes(enDate(todayIso)) && r[4].includes('11,250 km'), r.join(' | '));
  await page.locator('.og-inspector [data-testid="history"] li[data-type="done"]').waitFor();
  let h;
  await eventually(async () => { h = await page.locator('.og-inspector [data-testid="history"]').innerText(); return h.includes('Marked done from the reminder') && h.includes('Garage Test') && h.includes('CHF 189.50'); }, async () => h);
  const svc = ipc('list', { kind: 'service', vehicle_id: 1 });
  const oil = ipc('list', { kind: 'item', vehicle_id: 1 }).find((i) => i.name === 'Oil and filter');
  assert(svc.length === 1 && svc[0].title === 'Oil and filter' && svc[0].km === 11250 && svc[0].amount === 18950 && svc[0].items[0] === oil.id && svc[0].date === todayIso, JSON.stringify(svc));
  await tab('services');
  await rowOf('Garage Test').waitFor();
  await tab('maintenance');
});

await check('postponing needs a reason, keeps the original due date and shows in the history', async () => {
  await rowOf('MFK inspection').click();
  await menu('Edit', 'postpone');
  await dlg('postpone').waitFor();
  assert((await dlg('postpone').innerText()).includes('Currently due: 01/03/2026'), 'shows the current due date');
  assert(!(await page.locator('#pp-km').count()), 'no km field for a date-only interval');
  await page.locator('#pp-date').fill(enDate(plusDays(60)));
  await dlg('postpone').locator('footer button.ou-primary').click();
  await eventually(async () => (await page.locator('#pp-reason-err').innerText()) === 'Required', 'reason required');
  await page.locator('#pp-reason').fill('Appointment booked');
  await dlg('postpone').locator('footer button.ou-primary').click();
  await dlg('postpone').waitFor({ state: 'detached' });
  await page.locator('.og-inspector', { hasText: 'Appointment booked' }).waitFor();
  const r = await rowOf('MFK inspection').locator('td').allInnerTexts();
  assert(r[1] === 'OK' && r[2] === enDate(plusDays(60)), r.join(' | '));
  const insp = await page.locator('.og-inspector').innerText();
  assert(insp.includes('Originally due') && insp.includes('01/03/2026'), insp);
  await page.locator('.og-inspector li[data-type="postponed"]').waitFor();
  assert((await page.locator('.og-inspector li[data-type="postponed"]').innerText()).includes('Reason: Appointment booked'), 'history entry');
  await page.locator('.og-inspector [data-act="cancel-postpone"]').click();
  await page.locator('dialog[open] footer button', { hasText: 'End postponement' }).click();
  await page.locator('.og-tablewrap tr[data-id]', { hasText: 'MFK inspection' }).locator('td', { hasText: /^Overdue$/ }).waitFor();
  const mfk = ipc('list', { kind: 'item', vehicle_id: 1 }).find((i) => i.template === 'mfk');
  const hist = ipc('item_history', { item_id: mfk.id, today: todayIso });
  assert(hist.reminder.status === 'overdue' && hist.reminder.postponed === null && hist.entries.some((e) => e.type === 'postponed' && e.reason === 'Appointment booked' && e.ended === todayIso), JSON.stringify(hist.entries));
  await page.locator('.og-inspector li[data-type="postponed"]', { hasText: `Ended on ${enDate(todayIso)}` }).waitFor();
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

await check('PDF report for a chosen period parses and contains the stored data', async () => {
  await menu('Export', 'export-pdf');
  await dlg('pdf').waitFor();
  await page.locator('#pdf-from').fill('01/01/2025');
  await page.locator('#pdf-to').fill('01/01/2024');
  await dlg('pdf').locator('footer button.ou-primary').click();
  await eventually(async () => (await page.locator('#pdf-to-err').innerText()).includes('ends before it starts'), 'period order checked');
  await dlg('pdf').locator('[data-preset="all"]').click();
  await eventually(async () => (await page.locator('#pdf-from').inputValue()) === '' && (await page.locator('#pdf-to').inputValue()) === '', 'all records clears the period');
  await dlg('pdf').locator('footer button.ou-primary').click();
  await dlg('export').waitFor();
  const p = (await dlg('export').locator('.og-export-path').innerText()).trim();
  await dlg('export').locator('button.ou-primary').click();
  const buf = readFileSync(p);
  assert(p.endsWith('.pdf') && buf.subarray(0, 5).toString() === '%PDF-' && buf.subarray(-6).toString().includes('%%EOF'), p);
  const txt = pdfText(buf);
  for (const s of ['Vehicle report – Test Golf', 'Period all records', 'WVWZZZAUZKP512345', 'CHF 1,409.00', 'EUR 48.50', '5.83 l/100 km', 'Oil and filter', 'MFK inspection', 'Overdue', 'Page 1 of'])
    assert(txt.includes(s), `missing ${s} in PDF text: ${txt.slice(0, 600)}`);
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
  let done;
  await eventually(async () => { done = await dlg('backup').locator('[role="status"]').first().innerText(); return done.includes('Backup written') && done.includes('backup.zip'); }, async () => done);
  await dlg('backup').locator('[data-testid="verification"][data-ok="true"]').waitFor();
  const steps = await dlg('backup').locator('tr[data-step]').evaluateAll((rs) => rs.map((r) => `${r.dataset.step}:${r.dataset.status}`));
  assert(steps.join(' ') === 'archive:ok manifest:ok entries:ok files:ok database:ok counts:ok documents:ok', steps.join(' '));
  await dlg('backup').locator('button.ou-primary').click();
  const st = ipc('settings');
  assert(st.last_verified_backup && st.last_verified_backup.path === zip && st.last_verified_backup.size === statSync(zip).size, JSON.stringify(st));
  const v = cli('verify', zip);
  assert(v.status === 0 && v.stdout.startsWith('ok'), v.stdout + v.stderr);
  await menu('File', 'backup');
  await page.locator('#bk-path').fill(zip);
  await dlg('backup').locator('button.ou-primary').click();
  let err;
  await eventually(async () => { err = await dlg('backup').locator('[role="alert"]').innerText(); return err.includes('already exists'); }, async () => err);
  await dlg('backup').locator('button', { hasText: 'Cancel' }).click();
});

await check('verify backup checks every step and reports a damaged archive without touching the last good one', async () => {
  const before = readFileSync(zip);
  await menu('File', 'verify-backup');
  await dlg('verify-backup').waitFor();
  await page.locator('#vb-path').fill(zip);
  await dlg('verify-backup').locator('footer button.ou-primary').click();
  await dlg('verify-backup').locator('[data-testid="verification"][data-ok="true"]').waitFor();
  let t;
  await eventually(async () => { t = await dlg('verify-backup').innerText(); return t.includes('The backup is complete and readable') && t.includes('integrity check passed') && t.includes('1 vehicles'); }, async () => t);
  const bad = join(dir, 'damaged.zip');
  writeFileSync(bad, before.subarray(0, Math.floor(before.length / 2)));
  await page.locator('#vb-path').fill(bad);
  await dlg('verify-backup').locator('footer button.ou-primary').click();
  await dlg('verify-backup').locator('[data-testid="verification"][data-ok="false"]').waitFor();
  const steps = await dlg('verify-backup').locator('tr[data-step]').evaluateAll((rs) => rs.map((r) => `${r.dataset.step}:${r.dataset.status}`));
  assert(steps[0] === 'archive:failed' && steps.slice(1).every((x) => x.endsWith(':skipped')) && steps.length === 7, steps.join(' '));
  assert((await dlg('verify-backup').innerText()).includes('The backup failed verification'), 'failure shown');
  await dlg('verify-backup').locator('footer button', { hasText: 'Close' }).click();
  assert(Buffer.compare(readFileSync(zip), before) === 0 && existsSync(bad), 'archives untouched');
  assert(ipc('settings').last_verified_backup.path === zip, 'a failed verification does not replace the last verified backup');
});

await check('restore validates first, needs confirmation to replace, and restores into a new folder', async () => {
  await menu('File', 'restore');
  await dlg('restore').waitFor();
  await page.locator('#rs-path').fill(join(dir, 'missing.zip'));
  await dlg('restore').locator('button', { hasText: 'Check' }).click();
  await dlg('restore').locator('[role="alert"]').waitFor();
  await page.locator('#rs-path').fill(zip);
  await dlg('restore').locator('button', { hasText: 'Check' }).click();
  let s;
  await eventually(async () => { s = await dlg('restore').locator('.og-insp').innerText(); return s.includes('The backup is valid') && /Vehicles: 1 · records: \d+ · attachments: 0/.test(s); }, async () => JSON.stringify(s));
  const run = dlg('restore').locator('footer button.ou-primary');
  assert(await run.isDisabled(), 'replace needs confirmation');
  await dlg('restore').locator('input[name="mode"]').nth(1).check();
  const target = join(dir, 'restored');
  await dlg('restore').locator('input[aria-label="Target folder"]').fill(target);
  await run.click();
  let done;
  await eventually(async () => { done = await dlg('restore').locator('[role="status"]', { hasText: 'Restore finished' }).innerText(); return done.includes('Restored into') && done.includes('restored'); }, async () => done);
  await dlg('restore').locator('button.ou-primary').click();
  const out = cli('--data', target, 'vehicles');
  assert(out.status === 0 && out.stdout.includes('Test Golf'), out.stdout + out.stderr);
  const fuel = JSON.parse(cli('--data', target, 'ipc', 'list', JSON.stringify({ kind: 'fuel', vehicle_id: 1 })).stdout).ok;
  assert(fuel.length === 2, `${fuel.length} fuel rows restored`);
});

await check('documents get an expiry date and links, can be filtered, and verify all reports changes without deleting', async () => {
  const src = join(dir, 'policy.pdf');
  writeFileSync(src, '%PDF-1.4\n% synthetic test document\nInsurance policy CHF 1200.00\n%%EOF\n');
  await tab('documents');
  await page.locator('[data-act="new-entry"]').click();
  await dlg('document').waitFor();
  await page.locator('#doc-path').fill(src);
  await page.locator('#doc-name').fill('Insurance policy');
  await page.locator('#doc-cat').selectOption('insurance');
  await page.locator('#doc-expires').fill('32/13/2026');
  await dlg('document').locator('footer button.ou-primary').click();
  await eventually(async () => (await page.locator('#doc-expires-err').innerText()) === 'Invalid date', 'expiry date validated');
  await page.locator('#doc-expires').fill(enDate(plusDays(10)));
  const costOpt = await page.locator('#doc-cost option', { hasText: 'Insurance' }).getAttribute('value');
  await page.locator('#doc-cost').selectOption(costOpt);
  await dlg('document').locator('footer button.ou-primary').click();
  await dlg('document').waitFor({ state: 'detached' });
  await rowOf('Insurance policy').waitFor();
  const r = await rowOf('Insurance policy').locator('td').allInnerTexts();
  assert(r[2].includes('Expires soon') && r[2].includes(enDate(plusDays(10))) && r[3].includes('Cost: Insurance CHF 1,200.00'), r.join(' | '));
  await page.locator('select[name="doc-category"]').selectOption('invoice');
  await page.locator('.og-tablewrap', { hasText: 'No entries match the filter.' }).waitFor();
  await page.locator('select[name="doc-category"]').selectOption('');
  await page.locator('select[name="doc-expiry"]').selectOption('expiring');
  await page.waitForFunction(() => document.querySelectorAll('.og-table tbody tr[data-id]').length === 1);
  await page.locator('select[name="doc-linked"]').selectOption('service');
  await page.locator('.og-tablewrap', { hasText: 'No entries match the filter.' }).waitFor();
  await page.locator('select[name="doc-linked"]').selectOption('cost');
  await rowOf('Insurance policy').waitFor();
  await page.locator('select[name="doc-expiry"]').selectOption('all');
  await page.locator('select[name="doc-linked"]').selectOption('all');
  const found = ipc('find_documents', { vehicle_id: 1, category: 'insurance', expiring_within: 30, linked: 'cost', today: todayIso });
  assert(found.length === 1 && found[0].name === 'Insurance policy', JSON.stringify(found));
  await page.locator('.og-nav button', { hasText: 'All reminders' }).click();
  await rowOf('Insurance policy (expires)').waitFor();
  assert((await rowOf('Insurance policy (expires)').locator('td').allInnerTexts())[2] === 'Due soon', 'expiry reminder');
  await page.locator('.og-nav button[data-vehicle]', { hasText: 'Test Golf' }).click();
  await tab('overview');
  const ov = await page.locator('.og-mini tr[data-source="document"]').locator('td').allInnerTexts();
  assert(ov[0] === 'Insurance policy (expires)' && ov[3] === '10 days' && ov[4] === 'Due soon', ov.join(' | '));
  await page.locator('.og-nav button', { hasText: 'All reminders' }).click();
  await rowOf('Insurance policy (expires)').dblclick();
  await page.locator('.og-inspector', { hasText: 'Insurance policy' }).waitFor();
  await page.locator('.og-inspector [data-act="edit-document"]').click();
  await dlg('document').waitFor();
  await page.locator('#doc-name').fill('Insurance policy 2024');
  await dlg('document').locator('footer button.ou-primary').click();
  await dlg('document').waitFor({ state: 'detached' });
  await rowOf('Insurance policy 2024').waitFor();
  await page.locator('[data-act="verify-docs"]').click();
  await dlg('verify-docs').locator('[data-testid="doc-verify"][data-problems="0"]').waitFor();
  await dlg('verify-docs').locator('footer button').click();
  const docs = ipc('list', { kind: 'document', vehicle_id: 1 });
  const stored = join(data, docs[0].stored);
  const orig = readFileSync(stored);
  writeFileSync(stored, Buffer.concat([orig, Buffer.from('tampered')]));
  await page.locator('[data-act="verify-docs"]').click();
  await dlg('verify-docs').locator('[data-testid="doc-verify"][data-problems="1"]').waitFor();
  let v;
  await eventually(async () => { v = await dlg('verify-docs').innerText(); return v.includes('1 stored copies have a problem') && v.includes('Changed') && v.includes('Nothing is deleted'); }, async () => v);
  await dlg('verify-docs').locator('footer button').click();
  await rowOf('Insurance policy 2024').locator('td', { hasText: 'Changed' }).waitFor();
  assert(existsSync(stored) && readFileSync(stored).length === orig.length + 8, 'the changed file is kept');
  writeFileSync(stored, orig);
  const rep = ipc('verify_documents', { vehicle_id: 1 });
  assert(rep.checked === 1 && rep.ok === 1 && rep.changed === 0 && rep.missing === 0, JSON.stringify(rep));
});

await check('the reminder lead time is a setting and the last verified backup is shown', async () => {
  await menu('File', 'settings');
  await dlg('settings').waitFor();
  assert((await dlg('settings').locator('[data-testid="last-verified"]').innerText()) === zip, 'last verified backup path');
  await dlg('settings').locator('input[name="lead-days"]').fill('5000');
  await dlg('settings').locator('[data-act="save-lead"]').click();
  await eventually(async () => (await dlg('settings').locator('[role="alert"]').innerText()).includes('between 0 and 3650'), 'range checked');
  await dlg('settings').locator('input[name="lead-days"]').fill('20');
  await dlg('settings').locator('[data-act="save-lead"]').click();
  await page.waitForFunction(() => document.querySelector('.ou-toasts')?.innerText.includes('Saved'));
  await dlg('settings').locator('footer button').click();
  assert(JSON.stringify(ipc('settings').lead) === '{"days":20,"km":1000}', 'saved in the database');
  await page.locator('.og-nav button', { hasText: 'All reminders' }).click();
  await page.locator('.og-head', { hasText: 'within 20 days or 1,000 km' }).waitFor();
  assert((await rowOf('Insurance policy 2024 (expires)').locator('td').allInnerTexts())[2] === 'Due soon', 'still within 20 days');
  ipc('set_lead', { lead: { days: 30, km: 1000 } });
  await page.locator('.og-nav button[data-vehicle]', { hasText: 'Test Golf' }).click();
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
  await menu('Export', 'export-pdf');
  await dlg('pdf').waitFor();
  await page.locator('#pdf-from').fill('01.01.2024');
  await page.locator('#pdf-to').fill('31.12.2024');
  await dlg('pdf').locator('footer button.ou-primary').click();
  await dlg('export').waitFor();
  const p = (await dlg('export').locator('.og-export-path').innerText()).trim();
  await dlg('export').locator('button.ou-primary').click();
  const txt = pdfText(readFileSync(p));
  for (const s of ['Fahrzeugbericht – Test Golf', 'Zeitraum 01.01.2024 – 31.12.2024', 'CHF 1’352.00', 'EUR 48.50', 'Versicherung', 'Seite 1 von'])
    assert(txt.includes(s), `missing ${s} in German PDF: ${txt.slice(0, 600)}`);
  assert(!txt.includes('Garage Test'), 'the service done today is outside 2024');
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
  await page.locator('select[aria-label="Year"]').selectOption('2025');
  const trendPts = await page.locator('[data-testid="chart-trend"] circle').count();
  await page.locator('[data-testid="table-trend"] summary').click();
  let trendRows;
  await eventually(async () => { trendRows = await page.locator('[data-testid="table-trend"] tbody tr').count(); return trendPts > 12 && trendRows >= trendPts; }, async () => `trend ${trendPts} points, ${trendRows} rows`);
  assert((await page.locator('[data-testid="chart-trend"] svg > title').first().textContent()).includes('Cost per km, rolling 12 months'), 'chart has a title');
  const consPts = await page.locator('[data-testid="chart-consumption"] circle').count();
  await page.locator('[data-testid="table-consumption"] summary').click();
  assert(consPts > 10 && consPts === await page.locator('[data-testid="table-consumption"] tbody tr').count(), `consumption ${consPts}`);
  assert((await page.locator('[data-testid="chart-consumption"] .og-avg text').textContent()).startsWith('average '), 'average line labelled');
  await page.locator('[data-testid="table-monthly"] summary').click();
  let monthly;
  await eventually(async () => { monthly = await page.locator('[data-testid="table-monthly"]').innerText(); return monthly.includes('01/2025') && monthly.includes('Insurance') && !monthly.includes('EUR'); }, async () => monthly.slice(0, 300));
  if (shots) await page.screenshot({ path: join(shots, 'opengarage-browser-analysis-light-1280.png') });
  await tab('documents');
  await rowOf('Insurance policy 2026').waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'opengarage-browser-documents-light-1280.png') });
  await tab('maintenance');
  await rowOf('Tyre change').click();
  await page.locator('.og-inspector li[data-type="postponed"]').waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'opengarage-browser-maintenance-light-1280.png') });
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

await check('readings from OpenOBD go to the right car or wait for an answer', async () => {
  const outbox = join(dir, 'openobd', 'garage-outbox');
  mkdirSync(outbox, { recursive: true });
  let n = 0;
  const put = (vin, name, km, kind, detail) => writeFileSync(join(outbox, `obd-${++n}.json`), JSON.stringify({
    format: 'openobd.garage-export', version: 2, id: `e2e-${n}`, kind, exported_at: '2026-01-10T10:00:00Z', read_at: `2026-01-10T1${n}:00:00Z`, simulated: false, vehicle: { vin, name }, odometer_km: km, ...detail,
  }));
  const codes = (...l) => ({ diagnostics: { dtcs: l.map((code) => ({ code, kind: 'stored', ecu: '7E8' })) } });
  put('WVWZZZAUZKP512345', null, null, 'obd', codes('P0420', 'P0301'));
  put('WBAFE41000L000001', 'BMW X5', 181234.5, 'bmw', { bmw: { complete: true, units: [
    { addr: '12', name: 'DME/DDE', result: 'ok', detail: null, faults: [{ code: '2A82', status: '64', state: 'active', symptom: 'no_signal', tested: true, lamp: false }] },
    { addr: '40', name: 'CAS', result: 'refused', detail: '11', faults: [] },
  ] } });
  put(null, null, null, 'obd', codes());
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  const open = page.locator('[data-testid="open-readings"]');
  await open.waitFor();
  assert((await open.innerText()).includes('2'), await open.innerText());
  assert(!existsSync(join(outbox, 'obd-1.json')), 'outbox is emptied');

  await page.locator('.og-veh', { hasText: 'Golf' }).first().click();
  await tab('diagnose');
  await rows().first().waitFor();
  assert((await cellsOf(0)).join('|').includes('2 faults|P0420, P0301'), (await cellsOf(0)).join('|'));
  await rows().first().click();
  const side = page.locator('.og-inspector');
  assert((await side.innerText()).includes('not reported by the car'), await side.innerText());
  assert(await page.locator('[data-act="edit"]').isDisabled(), 'readings cannot be edited');

  await page.locator('[data-act="show-assign"]').click();
  const item = (text) => dlg('assign').locator('li', { hasText: text });
  if (shots) await page.screenshot({ path: join(shots, 'opengarage-browser-assign-dark-1280.png') });
  await item('BMW X5').locator('[data-act="assign-new"]').click();
  const form = page.locator('dialog[open]');
  await form.locator('input').first().waitFor();
  const values = await form.locator('input').evaluateAll((l) => l.map((i) => i.value));
  assert(values.includes('BMW X5') && values.includes('WBAFE41000L000001'), values.join('|'));
  await form.locator('.ou-btn.ou-primary').click();
  await page.locator('dialog[open]', { hasText: 'Oil' }).waitFor();
  await page.keyboard.press('Escape');
  await eventually(async () => (await cellsOf(0)).join('|').includes('1 fault, incomplete|2A82'), async () => (await cellsOf(0)).join('|'));
  await rows().first().click();
  await eventually(async () => (await side.innerText()).includes('added to the odometer'), () => side.innerText());
  assert(/40 CAS/.test(await side.innerText()) && /12 DME\/DDE · active now/.test(await side.innerText()), await side.innerText());
  if (shots) await page.screenshot({ path: join(shots, 'opengarage-browser-diagnose-dark-1280.png') });
  await tab('timeline');
  await page.locator('.og-timeline tr', { hasText: '2A82' }).waitFor();
  await tab('overview');
  assert((await page.locator('.og-overview').innerText()).includes('BMW faults · 1 fault'), 'overview');

  await page.locator('[data-act="show-assign"]').click();
  const last = item('reported no VIN');
  await last.locator('select').selectOption({ label: 'BMW X5' });
  await last.locator('[data-act="assign"]').click();
  await open.waitFor({ state: 'detached' });
  await dlg('assign').waitFor({ state: 'detached' });
  await tab('diagnose');
  await eventually(async () => (await rows().count()) === 2, 'both readings');
  await page.setViewportSize({ width: 1280, height: 720 });
  assert(errors.length === 0, errors.join('\n'));
});

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
