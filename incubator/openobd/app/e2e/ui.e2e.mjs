import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENOBD_BIN ?? resolve(process.env.CARGO_TARGET_DIR ?? resolve(app, '../target'), `debug/openobd${exe}`);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build -p openobd-cli), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openobd-e2e-'));
const data = join(dir, 'data');
const out = join(dir, 'out');
mkdirSync(out);
process.env.OPENOBD_BIN = bin;
process.env.OPENOBD_BRIDGE_DATA = data;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5227, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name);
    const toasts = await page.evaluate(() => [...document.querySelectorAll('.ou-toast')].map((t) => t.innerText.replace(/\n/g, ' ')).join(' / ')).catch(() => '');
    console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}${toasts ? `\n     toasts: ${toasts}` : ''}`);
    if (process.env.FAIL_SHOTS) await page.screenshot({ path: join(process.env.FAIL_SHOTS, `fail-${failures.length}.png`) }).catch(() => {});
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
await ctx.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: 'http://localhost:5227' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.addInitScript(() => { if (!localStorage.getItem('openobd.theme')) localStorage.setItem('openobd.theme', 'light'); });
await page.goto('http://localhost:5227/');

const nav = (v) => page.locator(`.ou-nav button[data-view="${v}"]`);
const details = () => page.locator('.ob-details-body');
const sb = () => page.locator('[data-testid="statusbar"]').innerText();
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s, { timeout: 15000 });
const sel = (label) => page.locator(`select[aria-label="${label}"]`);
const text = (css) => page.locator(css).first().innerText();
const outFiles = () => readdirSync(out).sort();
const closeToasts = () => page.evaluate(() => document.querySelectorAll('.ou-toast .ou-close, .ou-toast button').forEach((b) => b.click()));

async function connectSim(scenario, engine = true) {
  await nav('connection').click();
  if (await page.locator('.ob-section button', { hasText: 'Disconnect' }).count()) {
    await page.locator('.ob-section button', { hasText: 'Disconnect' }).click();
    await page.waitForFunction(() => document.querySelector('[data-testid="statusbar"]')?.innerText.includes('Not connected'));
  }
  await sel('Connection').selectOption('simulator');
  await sel('Simulated vehicle').selectOption(scenario);
  const sw = page.locator('input[aria-label="Engine running"]');
  if ((await sw.isChecked()) !== engine) await sw.click();
  await page.locator('[data-testid="connect"]').click();
}

await check('starts disconnected and every diagnosis view explains why it is empty', async () => {
  await page.waitForFunction(() => document.querySelector('[data-testid="statusbar"]')?.innerText.includes('Not connected'));
  for (const v of ['vehicle', 'dtcs', 'live', 'graphs']) {
    await nav(v).click();
    assert((await text('.ob-main .ou-empty')).includes('Connect an adapter or the simulator first'), v);
  }
  await nav('connection').click();
  await eventually(async () => await sel('Connection').inputValue() === 'simulator', 'simulator is the default');
});

await check('connection errors are shown: closed TCP port and adapter without vehicle', async () => {
  await sel('Connection').selectOption('tcp');
  await page.locator('input[aria-label="Address"]').fill('127.0.0.1:1');
  await page.locator('[data-testid="connect"]').click();
  await page.waitForSelector('[data-testid="conn-error"]');
  assert((await text('[data-testid="conn-error"]')).startsWith('Could not open 127.0.0.1:1'), await text('[data-testid="conn-error"]'));
  assert((await text('.ob-section .ou-inline-msg.ou-warn')).includes('have not been tested'), 'real adapter warning');
  await sel('Connection').selectOption('simulator');
  await sel('Simulated vehicle').selectOption('no_vehicle');
  await page.locator('[data-testid="connect"]').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="conn-error"]')?.innerText.includes('No control unit answered'));
  assert((await sb()).includes('Not connected'), await sb());
});

await check('simulator connects over CAN 11 bit and the communication log shows the AT dialogue', async () => {
  await connectSim('can11');
  await page.waitForFunction(() => document.querySelector('[data-testid="protocol"]')?.innerText.includes('11 bit'), null, { timeout: 15000 });
  const s = await sb();
  assert(s.includes('Simulator: Petrol car, CAN 11 bit') && s.includes('5 codes'), s.replace(/\n/g, ' | '));
  assert(s.includes('MIL on') && s.includes('14.1 V'), s.replace(/\n/g, ' | '));
  assert(await page.locator('[data-testid="source-badge"]').innerText() === 'Simulator', 'toolbar badge');
  await page.waitForFunction(() => document.querySelectorAll('[data-testid="trace"] tbody tr').length > 10);
  const trace = await text('[data-testid="trace"]');
  for (const c of ['ATZ', 'ATE0', 'ATSP0', '0100', '0902']) assert(trace.includes(c), `trace lacks ${c}`);
  assert((await text('.ob-conn')).includes('AT commands used: ATZ, ATE0'), 'AT command list');
});

await check('vehicle view decodes the VIN, readiness and both control units', async () => {
  await nav('vehicle').click();
  const vin = await text('[data-testid="vin"]');
  assert(/^1X9TSTV0[0-9X]T5000001$/.test(vin), vin);
  assert((await text('[data-testid="check-digit"]')).startsWith('Valid'), await text('[data-testid="check-digit"]'));
  const v = await text('.ob-main');
  assert(v.includes('North America') && v.includes('2026 (North American rule, position 7)'), 'region and model year');
  assert(v.includes('Not available: no freely licensed manufacturer table is included'), 'manufacturer unavailable with reason');
  assert(await page.locator('[data-testid="mil"]').innerText() === 'On', 'MIL');
  assert(await page.locator('[data-testid="ecus"] tbody tr').count() === 2, 'two ECUs');
  assert((await text('[data-testid="ecus"]')).includes('ECM-EngineControl') && (await text('[data-testid="ecus"]')).includes('SIMCAL-ECM-0001'), 'ECU name and CALID');
  assert((await text('[data-testid="readiness"]')).includes('Catalyst'), 'readiness monitors');
});

await check('trouble codes: stored, pending and permanent with freeze frame and no invented descriptions', async () => {
  await nav('dtcs').click();
  await page.waitForSelector('[data-testid="dtc-table"] tbody tr');
  const codes = await page.locator('[data-testid="dtc-table"] tbody tr').evaluateAll((r) => r.map((x) => `${x.dataset.key}`));
  assert(codes.join(' ') === 'stored:7E8:P0133 stored:7E8:P0420 stored:7E9:P0715 pending:7E8:P0301 permanent:7E8:P0420', codes.join(' '));
  assert(await page.locator('[data-testid="clear-codes"]').isDisabled(), 'clear disabled by default');
  assert((await text('.ob-banner')).includes('Clearing codes is turned off'), 'clear off banner');
  await page.locator('tr[data-code="P0133"]').click();
  await page.waitForSelector('[data-testid="freeze"]');
  let d;
  await eventually(async () => { d = await details().innerText(); return d.includes('Description not available') && d.includes('Fuel and air metering'); }, async () => d);
  const ff = await text('[data-testid="freeze"]');
  assert(ff.includes('Engine speed') && ff.includes('2,140 rpm'), ff);
  await sel('Type').selectOption('pending');
  await eventually(async () => await page.locator('[data-testid="dtc-table"] tbody tr').count() === 1, 'pending filter');
  await sel('Type').selectOption('all');
  await page.locator('input[aria-label="Filter"]').fill('7e9');
  await page.waitForFunction(() => document.querySelectorAll('[data-testid="dtc-table"] tbody tr').length === 1);
  await page.locator('input[aria-label="Filter"]').fill('');
});

await check('trouble code list: keyboard navigation and context menu', async () => {
  await page.locator('tr[data-code="P0133"]').click();
  await page.keyboard.press('ArrowDown');
  await eventually(async () => await page.locator('[data-testid="dtc-table"] tr[aria-selected="true"]').getAttribute('data-key') === 'stored:7E8:P0420', 'arrow down');
  await page.locator('tr[data-code="P0715"]').click({ button: 'right' });
  await page.waitForSelector('.ob-menu');
  await page.locator('.ob-menu button', { hasText: 'Copy code' }).click();
  await toastHas('P0715');
  assert(await page.evaluate(() => navigator.clipboard.readText()) === 'P0715', 'clipboard');
  if (shots) await page.screenshot({ path: join(shots, 'openobd-dtcs-light-1280.png') });
});

await check('live data polls the selected PIDs and estimates fuel consumption from MAF', async () => {
  await nav('live').click();
  await eventually(async () => await page.locator('[data-testid="sel-count"]').innerText() === '4 of 16 selected', async () => await page.locator('[data-testid="sel-count"]').innerText());
  await page.locator('[data-testid="live-toggle"]').click();
  await page.waitForFunction(() => /^[0-9,]+$/.test(document.querySelector('tr[data-ch="0C"] .ob-value')?.textContent ?? ''), null, { timeout: 15000 });
  await page.waitForFunction(() => /^\d+\.\d$/.test(document.querySelector('tr[data-ch="fuel_lph"] .ob-value')?.textContent ?? ''), null, { timeout: 15000 });
  const rpm = Number((await text('tr[data-ch="0C"] .ob-value')).replace(/,/g, ''));
  assert(rpm > 500 && rpm < 7000, `rpm ${rpm}`);
  await page.locator('tr[data-ch="fuel_lph"]').click();
  let d;
  await eventually(async () => { d = await details().innerText(); return d.includes('Estimate from mass air flow (MAF)') && d.includes('density 745 g/L') && d.includes('not a measured fuel flow'); }, async () => d);
  await page.locator('tr[data-ch="0C"]').click();
  await eventually(async () => (await details().innerText()).includes('(256 A + B) / 4'), async () => await details().innerText());
  assert(/Live: \d+ ms/.test(await sb()), await sb());
  await page.locator('tr[data-ch="0F"] input[type="checkbox"]').check();
  await page.waitForFunction(() => /^[−0-9]+$/.test(document.querySelector('tr[data-ch="0F"] .ob-value')?.textContent ?? ''), null, { timeout: 15000 });
  assert(await page.locator('[data-testid="sel-count"]').innerText() === '5 of 16 selected', 'five selected');
  if (shots) await page.screenshot({ path: join(shots, 'openobd-live-light-1280.png') });
});

await check('graphs draw a series per polled value and the fuel estimate', async () => {
  await nav('graphs').click();
  await page.waitForFunction(() => {
    const c = [...document.querySelectorAll('.ob-chart')];
    return c.length >= 6 && c.slice(0, 5).every((x) => Number(x.dataset.points) >= 3);
  }, null, { timeout: 20000 });
  assert(await page.locator('.ob-chart path.ou-series').count() >= 6, 'series paths');
  assert((await text('.ob-charts')).includes('Fuel rate (estimate)'), 'fuel chart labelled estimate');
  if (shots) await page.screenshot({ path: join(shots, 'openobd-graphs-light-1280.png') });
});

await check('recording writes rows at the logging interval and exports CSV', async () => {
  await page.locator('[data-testid="record"]').click();
  await toastHas('Recording started');
  await page.waitForFunction(() => /Recording: ([3-9]|\d{2,}) rows/.test(document.querySelector('[data-testid="statusbar"]')?.innerText ?? ''), null, { timeout: 20000 });
  await page.locator('[data-testid="record"]').click();
  await toastHas('Recording stopped');
  await nav('logs').click();
  await page.waitForSelector('[data-testid="log-table"] tbody tr');
  assert(await page.locator('[data-testid="log-table"] tbody tr').count() === 1, 'one log');
  await page.locator('[data-testid="log-table"] tbody tr').first().click();
  await page.waitForFunction(() => document.querySelectorAll('[data-testid="log-details"] .ob-chart').length >= 5);
  const rows = Number((await page.locator('[data-testid="log-table"] tbody tr td').nth(3).innerText()).replace(/,/g, ''));
  assert(rows >= 3, `rows ${rows}`);
  await page.locator('[data-testid="log-details"] button', { hasText: 'Export CSV' }).click();
  await page.locator('[data-testid="export-dir"]').fill(out);
  await page.locator('dialog[data-dialog="export"] button[type="submit"]').click();
  await toastHas('1 files written');
  const f = outFiles().find((x) => x.endsWith('.csv'));
  assert(f, outFiles().join(','));
  const csv = readFileSync(join(out, f), 'utf8').trim().split('\n');
  assert(csv[0].startsWith('time_utc,elapsed_s,') && csv[0].includes('Engine speed [rpm]') && csv[0].includes('Fuel consumption estimate [L/h]'), csv[0]);
  assert(csv.length - 1 === rows, `csv rows ${csv.length - 1} vs ${rows}`);
  await page.locator('[data-testid="log-details"] button', { hasText: 'Export CSV' }).click();
  await page.locator('dialog[data-dialog="export"] button[type="submit"]').click();
  await toastHas('1 files written');
  assert(outFiles().filter((x) => x.endsWith('.csv')).length === 2, 'second export creates a new file');
});

await check('report: create with notes, export HTML, Markdown, JSON and the OpenGarage file', async () => {
  await page.locator('.ob-toolbar button', { hasText: 'Create report' }).click();
  await page.locator('textarea[aria-label="Notes"]').fill('Synthetic e2e note');
  await page.locator('dialog[data-dialog="report"] button[type="submit"]').click();
  await toastHas('Report created');
  await page.waitForSelector('[data-testid="report-details"] table');
  let d;
  await eventually(async () => { d = await details().innerText(); return d.includes('P0133') && d.includes('Synthetic e2e note') && d.includes('Engine speed'); }, async () => d);
  await page.locator('[data-testid="report-details"] button', { hasText: 'Export' }).click();
  await page.locator('input[data-format="garage"]').check();
  await page.locator('dialog[data-dialog="export"] button[type="submit"]').click();
  await toastHas('4 files written');
  const files = outFiles().filter((x) => x.startsWith('openobd-report') || x.startsWith('openobd-garage'));
  assert(files.length === 4, files.join(','));
  const html = readFileSync(join(out, files.find((x) => x.endsWith('.html'))), 'utf8');
  assert(html.includes('SIMULATOR') && html.includes('P0420') && html.includes('Synthetic e2e note'), 'html content');
  const g = JSON.parse(readFileSync(join(out, files.find((x) => x.startsWith('openobd-garage'))), 'utf8'));
  assert(g.format === 'openobd.garage-export' && g.simulated === true && g.diagnostics.dtcs.length === 5, JSON.stringify(g).slice(0, 200));
  const md = readFileSync(join(out, files.find((x) => x.endsWith('.md'))), 'utf8');
  assert(md.includes('| P0133 |') || md.includes('P0133'), 'markdown codes');
});

await check('clearing codes: off by default, refused with the engine running, then one confirmed mode 04', async () => {
  await page.locator('[data-testid="live-toggle"]').click();
  await page.locator('.ob-toolbar .ou-icon-btn[aria-label="Settings"]').click();
  await page.locator('input[aria-label="Allow clearing trouble codes (mode 04)"]').check();
  await page.locator('dialog[data-dialog="settings"] button[type="submit"]').click();
  await toastHas('Settings saved');
  await nav('dtcs').click();
  await page.locator('[data-testid="clear-codes"]').click();
  await toastHas('The engine is running');
  assert(!(await page.locator('dialog[data-dialog="clear"]').count()), 'no dialog with engine running');
  await closeToasts();
  await connectSim('can11', false);
  await page.waitForFunction(() => document.querySelector('[data-testid="statusbar"]')?.innerText.includes('Simulator'));
  await nav('dtcs').click();
  await page.locator('[data-testid="clear-codes"]').click();
  await page.waitForSelector('dialog[data-dialog="clear"]');
  const dlg = await text('dialog[data-dialog="clear"]');
  assert(dlg.includes('readiness monitors are reset') && dlg.includes('emissions inspection') && dlg.includes('3 stored and 1 pending') && dlg.includes('Engine speed is 0 rpm'), dlg.replace(/\n/g, ' | '));
  const go = page.locator('dialog[data-dialog="clear"] button.ou-danger');
  assert(await go.isDisabled(), 'needs acknowledgement');
  if (shots) await page.screenshot({ path: join(shots, 'openobd-clear-light-1280.png') });
  await page.locator('[data-testid="clear-ack"]').check();
  await go.click();
  await toastHas('Trouble codes cleared');
  await page.waitForFunction(() => document.querySelectorAll('[data-testid="dtc-table"] tbody tr').length === 1);
  assert(await page.locator('[data-testid="dtc-table"] tbody tr').getAttribute('data-key') === 'permanent:7E8:P0420', 'only permanent code stays');
  await nav('vehicle').click();
  await eventually(async () => await page.locator('[data-testid="mil"]').innerText() === 'Off', 'MIL off after clear');
  assert((await text('[data-testid="readiness"]')).includes('Incomplete'), 'monitors reset');
});

await check('vehicle profile: edit name and displacement, used for the connected vehicle', async () => {
  await nav('profiles').click();
  await page.waitForSelector('[data-testid="profile-table"] tbody tr');
  await page.locator('[data-testid="profile-table"] tbody tr').first().click();
  await page.locator('[data-testid="profile-form"] input[aria-label="Name"]').fill('Test car');
  await page.locator('[data-testid="profile-form"] input[aria-label="Engine displacement (L)"]').fill('1.6');
  await page.locator('[data-testid="profile-form"] textarea').fill('Synthetic profile');
  await page.locator('[data-testid="profile-form"] button[type="submit"]').click();
  await toastHas('Test car saved');
  await page.waitForFunction(() => document.querySelector('[data-testid="profile-table"] tbody tr')?.innerText.includes('Test car'));
  await nav('vehicle').click();
  assert((await text('[data-testid="view-sub"]')) === 'Test car', await text('[data-testid="view-sub"]'));
  assert((await details().innerText()).includes('1.60 L') && (await details().innerText()).includes('Synthetic profile'), await details().innerText());
});

let sim = null;
if (process.env.SKIP_TCP_SIM !== '1') {
  await check('Wi-Fi path: simulator served on TCP loopback is read like a real adapter and marked not verified', async () => {
    sim = spawn(bin, ['simulate', '--scenario', 'can29', '--tcp', '127.0.0.1:0'], { stdio: ['pipe', 'pipe', 'inherit'] });
    const line = await new Promise((res, rej) => { createInterface({ input: sim.stdout }).once('line', res); sim.once('exit', () => rej(new Error('simulate exited'))); });
    const addr = /listening on (\S+)/.exec(line)?.[1];
    assert(addr?.startsWith('127.0.0.1:'), line);
    await nav('connection').click();
    await page.locator('.ob-section button', { hasText: 'Disconnect' }).click();
    await sel('Connection').selectOption('tcp');
    await page.locator('input[aria-label="Address"]').fill(addr);
    await page.locator('[data-testid="connect"]').click();
    await page.waitForFunction(() => document.querySelector('[data-testid="protocol"]')?.innerText.includes('29 bit'), null, { timeout: 15000 });
    const s = await sb();
    assert(s.includes(`TCP ${addr}`) && s.includes('Real adapter: not verified'), s);
    await nav('vehicle').click();
    assert(await text('[data-testid="vin"]') === 'VX9DSL00055000042', await text('[data-testid="vin"]'));
    assert((await text('.ob-main')).includes('Diesel'), 'fuel type diesel');
    await nav('dtcs').click();
    await page.waitForSelector('tr[data-code="U0100"]');
    assert((await text('tr[data-code="U0100"]')).includes('Network (U)'), 'network code');
  });
}

await check('German with Swiss formats and keyboard view switching', async () => {
  await connectSim('can11');
  await page.locator('.ob-toolbar .ou-icon-btn[aria-label="Settings"]').click();
  await sel('Language').selectOption('de');
  await page.locator('dialog[data-dialog="settings"] button', { hasText: 'Schliessen' }).click();
  await eventually(async () => (await nav('dtcs').innerText()).startsWith('Fehlercodes'), async () => await nav('dtcs').innerText());
  await page.waitForFunction(() => document.querySelector('[data-testid="statusbar"]')?.innerText.includes('Simulator: Benziner'));
  await page.locator('body').click({ position: { x: 600, y: 300 } });
  await page.keyboard.press('Control+3');
  await page.waitForSelector('[data-testid="dtc-table"]');
  assert((await text('.ob-head-text b')) === 'Fehlercodes', 'Ctrl+3');
  await page.locator('tr[data-code="P0133"]').click();
  const ff = await text('[data-testid="freeze"]');
  assert(ff.includes('2’140 1/min') || ff.includes('2’140 rpm'), ff);
  assert((await details().innerText()).includes('Beschreibung nicht verfügbar'), 'German no description');
  await page.keyboard.press('Control+4');
  await page.locator('[data-testid="live-toggle"]').click();
  await page.waitForFunction(() => /’|^\d{1,3}$/.test(document.querySelector('tr[data-ch="0C"] .ob-value')?.textContent ?? ''), null, { timeout: 15000 });
  const sbText = await sb();
  assert(sbText.includes('Daten:') && sbText.includes('Simulator'), sbText);
  await page.waitForTimeout(1500);
  if (shots) await page.screenshot({ path: join(shots, 'openobd-de-live-light-1280.png') });
  await page.locator('[data-testid="live-toggle"]').click();
  await page.locator('.ob-toolbar .ou-icon-btn[aria-label="Einstellungen"]').click();
  await sel('Sprache').selectOption('en');
  await page.locator('dialog[data-dialog="settings"] button', { hasText: 'Close' }).click();
});

await check('coding values: read a BMW twice, compare, export and never write', async () => {
  await page.evaluate(() => localStorage.setItem('openobd.lang', 'en'));
  await page.reload();
  await connectSim('bmw_e70', false);
  for (let i = 0; i < 2; i++) {
    await nav('coding').click();
    await page.locator('[data-testid="coding-start"]').click();
    await toastHas('Values read and saved');
    await closeToasts();
    if (!i) { await connectSim('bmw_e70', false); }
  }
  await eventually(async () => await page.locator('[data-testid="coding-table"] tbody tr').count() === 2, 'two readings');
  await page.locator('.ob-unit[data-unit="72"] summary').click();
  assert((await text('.ob-unit[data-unit="72"]')).includes('72 73 70 71'), await text('.ob-unit[data-unit="72"]'));
  await sel('Compare with').selectOption({ index: 1 });
  await page.waitForSelector('[data-testid="coding-diff"]');
  assert((await text('[data-testid="coding-diff"]')).startsWith('Differences: 0 '), await text('[data-testid="coding-diff"]'));
  if (shots) await page.screenshot({ path: join(shots, 'coding.png') });
  await page.locator('[data-testid="coding-details"] button', { hasText: 'Export' }).click();
  await page.locator('dialog[open] .ob-path input').fill(out);
  await page.locator('dialog[open] button.ou-primary').click();
  await eventually(() => outFiles().some((f) => /^openobd-coding-.*\.json$/.test(f)), 'coding file');
  assert(JSON.parse(readFileSync(join(out, outFiles().find((f) => f.startsWith('openobd-coding'))), 'utf8')).units.length === 4, 'four units');
  await connectSim('bmw_e70', true);
  await nav('coding').click();
  await page.locator('[data-testid="coding-start"]').click();
  await toastHas('engine is running');
});

await check('BMW fault codes: all units, unread ones are named, export', async () => {
  await connectSim('bmw_e70', true);
  await nav('faults').click();
  await page.locator('[data-testid="faults-start"]').click();
  await toastHas('4 codes in 4 control units');
  await closeToasts();
  const rows = page.locator('[data-testid="faults-table"] tbody tr');
  assert(await rows.count() === 4, 'four codes');
  assert((await text('[data-testid="faults-unread"]')).includes('40 CAS'), await text('[data-testid="faults-unread"]'));
  assert((await text('.ob-funit[data-unit="60"]')).includes('No faults'), 'cluster');
  assert((await text('.ob-funit[data-unit="40"]')).includes('Refused (11)'), 'CAS');
  await rows.filter({ hasText: '9CAC' }).click();
  const d = await text('[data-testid="fault-details"]');
  assert(d.includes('9CAC') && d.includes('No signal') && d.includes('Lights and windows'), d);
  if (shots) await page.screenshot({ path: join(shots, 'faults.png') });
  await page.locator('.ob-coding-bar button', { hasText: 'Export' }).click();
  await page.locator('dialog[open] .ob-path input').fill(out);
  await page.locator('dialog[open] button.ou-primary').click();
  await eventually(() => outFiles().some((f) => /^openobd-faults-.*\.json$/.test(f)), 'faults file');
  await connectSim('can11');
  await nav('faults').click();
  await page.locator('[data-testid="faults-start"]').click();
  await toastHas('not recognised');
  assert(!(await page.locator('[data-testid="faults-table"]').count()), 'old result is gone');
});

await check('no console errors', async () => {
  assert(errors.length === 0, errors.join('\n'));
});

if (sim) { sim.stdin.end(); }

if (shots) {
  await connectSim('can11');
  await page.waitForFunction(() => document.querySelector('[data-testid="statusbar"]')?.innerText.includes('Simulator'));
  await nav('vehicle').click();
  await page.screenshot({ path: join(shots, 'openobd-vehicle-light-1280.png') });
  await nav('connection').click();
  await page.screenshot({ path: join(shots, 'openobd-light-1280.png') });
  await page.evaluate(() => localStorage.setItem('openobd.theme', 'dark'));
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await page.waitForFunction(() => document.querySelector('[data-testid="statusbar"]')?.innerText.includes('Simulator'));
    await nav('dtcs').click();
    await page.locator('tr[data-code="P0133"]').click();
    await page.waitForSelector('[data-testid="freeze"]');
    await page.screenshot({ path: join(shots, `openobd-dark-${w}.png`) });
  }
}

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
