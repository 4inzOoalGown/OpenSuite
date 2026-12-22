import { createServer } from 'vite';
import { mkdtempSync, mkdirSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { bin, startFakes, writeGcode, SLICED, UNSAFE, withThumbnail } from './fakes.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openprint-e2e-'));
process.env.OPENPRINT_BIN = bin('openprint', 'OPENPRINT_BIN');
process.env.OPENPRINT_BRIDGE_DATA = join(dir, 'data');
process.env.OPENPRINT_NO_KEYCHAIN = '1';
const fakes = await startFakes(0.1);
const { urls, control } = fakes;
const cube = writeGcode(dir, 'cube.gcode', SLICED);
const benchy = writeGcode(dir, 'bracket.gcode', SLICED.replace('9.55', '4.20'));
const priced = writeGcode(dir, 'priced.gcode', withThumbnail(SLICED));
const svg = writeGcode(dir, 'svg.gcode', `; thumbnail begin 16x16 72\n; ${Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" onload="window.pwned=1"/>').toString('base64')}\n; thumbnail end\n${SLICED}`);
const exports = join(dir, 'exports');
mkdirSync(exports);
const unsafe = writeGcode(dir, 'unsafe.gcode', UNSAFE);
const long = writeGcode(dir, 'long-part.gcode', SLICED);

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5228, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name); console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`);
    if (process.env.DEBUG_SHOTS) await page.screenshot({ path: join(process.env.DEBUG_SHOTS, `fail-${failures.length}.png`) });
    for (let i = 0; i < 3 && await page.locator('dialog[open]').count(); i++) await page.keyboard.press('Escape');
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
async function until(fn, what, ms = 30_000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (await fn()) return;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`timed out waiting for ${what}`);
}

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
await ctx.grantPermissions(['clipboard-read', 'clipboard-write']);
const page = await ctx.newPage();
page.setDefaultTimeout(20_000);
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5228/');

const nav = (label) => page.locator('.ou-nav > button', { hasText: label }).first();
const prow = (name) => page.locator('.op-printers tbody tr', { hasText: name });
const detail = () => page.locator('.op-detail-body');
const dialog = (id) => page.locator(`dialog[data-dialog="${id}"]`);
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s);
const waitText = (sel, s) => page.waitForFunction(([a, b]) => document.querySelector(a)?.innerText.includes(b), [sel, s]);
const stateOf = (name) => prow(name).locator('.op-state').getAttribute('data-state');
const waitState = (name, st) => page.waitForFunction(([n, s]) => [...document.querySelectorAll('.op-printers tbody tr')].some((r) => r.innerText.includes(n) && r.querySelector('.op-state')?.getAttribute('data-state') === s), [name, st], { timeout: 40_000 });
const confirmDlg = () => page.locator('dialog.ou-dialog[open]').last();

async function addPrinter({ name, kind, url, auth, user, secret }) {
  await page.locator('.op-head .ou-btn', { hasText: 'Add printer' }).click();
  const d = dialog('printer');
  await d.locator('input[aria-label="Name"]').fill(name);
  await d.locator('select[aria-label="Printer API"]').selectOption(kind);
  await d.locator('input[aria-label="Address"]').fill(url);
  if (auth) await d.locator('select[aria-label="Authentication"]').selectOption(auth);
  if (user) await d.locator('input[aria-label="User name"]').fill(user);
  if (secret) await d.locator(`input[aria-label="${auth === 'digest' ? 'Password' : 'API key'}"]`).fill(secret);
  return d;
}

await check('starts empty with a clear first step and discovery switched off', async () => {
  await waitText('.op-tablewrap', 'No printers yet');
  assert(await page.locator('.ou-toolbar .ou-btn', { hasText: 'Discover' }).count() === 0, 'discover hidden while off');
  await waitText('.ou-statusbar', '0 printers');
});

await check('settings: faster status updates are saved and validated', async () => {
  await page.locator('.ou-toolbar button[aria-label="Settings"]').click();
  const d = dialog('settings');
  await d.locator('input[aria-label="Status update interval (s)"]').fill('0');
  await d.locator('button[type="submit"]').click();
  await d.locator('[role="alert"]').waitFor();
  assert((await d.innerText()).includes('between 1 and 60'), await d.innerText());
  await d.locator('input[aria-label="Status update interval (s)"]').fill('1');
  await d.locator('button[type="submit"]').click();
  await toastHas('Settings saved');
  await waitText('.ou-statusbar', 'every 1 s');
});

await check('Moonraker printer: connection test, unencrypted marker, ready state', async () => {
  const d = await addPrinter({ name: 'Voron Bench', kind: 'moonraker', url: urls.moonraker });
  await d.locator('[data-testid="unencrypted-note"]').waitFor();
  await d.locator('button', { hasText: 'Test connection' }).click();
  await d.locator('[data-testid="test-result"].ou-ok').waitFor();
  assert((await d.locator('[data-testid="test-result"]').innerText()).includes('Ready'), await d.locator('[data-testid="test-result"]').innerText());
  await d.locator('button[type="submit"]').click();
  await waitState('Voron Bench', 'idle');
  assert(await prow('Voron Bench').locator('.ou-badge[aria-label="Unencrypted"]').count() === 1, 'unencrypted badge');
  assert((await prow('Voron Bench').innerText()).includes('Moonraker'), 'kind');
});

await check('OctoPrint with API key: no keychain, explicit plaintext consent, warning in status bar', async () => {
  const d = await addPrinter({ name: 'Octo Shelf', kind: 'octoprint', url: urls.octoprint, auth: 'api_key', secret: 'WRONG-KEY' });
  await d.locator('button', { hasText: 'Test connection' }).click();
  await d.locator('[data-testid="test-result"].ou-error').waitFor();
  assert((await d.locator('[data-testid="test-result"]').innerText()).includes('refused the credentials'), await d.locator('[data-testid="test-result"]').innerText());
  await d.locator('input[aria-label="API key"]').fill('SYNTHETIC-KEY');
  await d.locator('button[type="submit"]').click();
  await d.locator('[data-testid="allow-plaintext"]').waitFor();
  assert(await d.locator('button[type="submit"]').isDisabled(), 'save blocked until consent');
  await d.locator('[data-testid="allow-plaintext"]').check();
  await d.locator('button[type="submit"]').click();
  await toastHas('plaintext file');
  await waitState('Octo Shelf', 'idle');
  await waitText('.ou-statusbar', 'Credentials stored unencrypted');
});

await check('PrusaLink with digest login; Bambu Lab is listed as unsupported with the reason', async () => {
  const d = await addPrinter({ name: 'Prusa Lab', kind: 'bambu', url: 'http://127.0.0.1:1' });
  assert((await d.innerText()).includes('publishes no documented local printer API'), 'bambu reason');
  assert(await d.locator('button[type="submit"]').isDisabled(), 'bambu cannot be saved');
  await d.locator('select[aria-label="Printer API"]').selectOption('prusalink');
  await d.locator('input[aria-label="Address"]').fill(urls.prusalink);
  await d.locator('input[aria-label="User name"]').fill('maker');
  await d.locator('input[aria-label="Password"]').fill('synthetic-pass');
  await d.locator('button[type="submit"]').click();
  await d.locator('[data-testid="allow-plaintext"]').check();
  await d.locator('button[type="submit"]').click();
  await waitState('Prusa Lab', 'idle');
  await waitText('.ou-statusbar', '3 printers');
});

await check('unreachable printer shows offline with the reason and can be removed', async () => {
  const d = await addPrinter({ name: 'Spare Unit', kind: 'moonraker', url: 'http://127.0.0.1:47699' });
  await d.locator('button[type="submit"]').click();
  await waitState('Spare Unit', 'offline');
  assert((await prow('Spare Unit').innerText()).includes('Not reachable'), await prow('Spare Unit').innerText());
  await prow('Spare Unit').click();
  await detail().locator('[data-testid="problem"]').waitFor();
  await detail().locator('.op-foot button', { hasText: 'Remove' }).click();
  await confirmDlg().locator('button', { hasText: 'Remove' }).click();
  await page.waitForFunction(() => ![...document.querySelectorAll('.op-printers tbody tr')].some((r) => r.innerText.includes('Spare Unit')));
});

await check('temperature set-points are clamped to the profile limit and need confirmation above the threshold', async () => {
  await prow('Voron Bench').click();
  await waitText('[data-testid="limits"]', 'Firmware (Klipper configfile max_temp) reports 285 °C');
  assert((await detail().locator('[data-testid="limits"]').innerText()).includes('nozzle 260 °C'), await detail().locator('[data-testid="limits"]').innerText());
  const input = detail().locator('tr[data-heater="tool0"] input');
  await input.fill('300');
  await detail().locator('tr[data-heater="tool0"] button', { hasText: 'Set' }).click();
  await toastHas('300 °C is above the limit of 260 °C');
  assert(await input.inputValue() === '260', `clamped to ${await input.inputValue()}`);
  await input.fill('250');
  await detail().locator('tr[data-heater="tool0"] button', { hasText: 'Set' }).click();
  await confirmDlg().waitFor();
  assert((await confirmDlg().innerText()).includes('confirmation threshold of 240 °C'), await confirmDlg().innerText());
  assert((await control('moonraker')).scripts.length === 0, 'nothing sent before confirmation');
  await confirmDlg().locator('button', { hasText: 'Set temperature' }).click();
  await toastHas('Nozzle target set to 250 °C');
  const s = await control('moonraker');
  assert(s.scripts.join() === 'SET_HEATER_TEMPERATURE HEATER=extruder TARGET=250', s.scripts.join());
  await page.waitForFunction(() => document.querySelector('tr[data-heater="tool0"] td:nth-child(3)')?.innerText === '250 °C');
  await detail().locator('tr[data-heater="tool0"] button', { hasText: 'Off' }).click();
  await page.waitForFunction(() => document.querySelector('tr[data-heater="tool0"] td:nth-child(3)')?.innerText === '0 °C');
});

await check('camera snapshot and stream address come from the printer API', async () => {
  await detail().locator('img[data-testid="snapshot"]').waitFor();
  const w = await detail().locator('img[data-testid="snapshot"]').evaluate((i) => i.naturalWidth);
  assert(w === 160, `snapshot width ${w}`);
  assert((await detail().locator('.op-stream').innerText()).includes('/webcam/?action=stream'), await detail().locator('.op-stream').innerText());
  await detail().locator('polyline.op-tool0').first().waitFor({ state: 'attached' });
});

await check('PrusaLink: no temperature control or emergency stop offered, with the reason', async () => {
  await prow('Prusa Lab').click();
  await waitText('.op-detail-body', 'not offered by API');
  assert(await detail().locator('.op-estop').isDisabled(), 'estop disabled');
  assert((await detail().innerText()).includes('has no emergency stop'), 'estop reason');
});

await check('filament spool is added and loaded on a printer', async () => {
  await nav('Filament').click();
  await page.locator('.op-head .ou-btn', { hasText: 'Add spool' }).click();
  const d = dialog('spool');
  await d.locator('input[aria-label="Name"]').fill('Galaxy Black');
  await d.locator('input[aria-label="Net weight (g)"]').fill('1000');
  await d.locator('input[aria-label="Remaining (g)"]').fill('1200');
  await d.locator('button[type="submit"]').click();
  await d.locator('[role="alert"]').waitFor();
  await d.locator('input[aria-label="Remaining (g)"]').fill('1000');
  await d.locator('button[type="submit"]').click();
  await page.locator('.op-spools tbody tr', { hasText: 'Galaxy Black' }).waitFor();
  await nav('Printers').click();
  await prow('Voron Bench').click();
  await detail().locator('select[aria-label="Loaded spool"]').selectOption({ label: 'Galaxy Black · PLA · 1.00 kg' });
  await toastHas('Spool changed');
  await nav('Filament').click();
  await page.waitForFunction(() => document.querySelector('.op-spools tbody tr')?.innerText.includes('Voron Bench'));
});

await check('unsafe G-code is blocked with line numbers and needs an explicit per-file override', async () => {
  await nav('Queue').click();
  await page.locator('.op-head .ou-btn', { hasText: 'Add G-code' }).click();
  const d = dialog('job');
  await d.locator('[data-testid="job-path"]').fill(unsafe);
  await d.locator('button', { hasText: 'Check file' }).click();
  await d.locator('[data-testid="check-result"]').waitFor();
  const lines = await d.locator('.op-findings tbody tr').evaluateAll((rs) => rs.map((r) => r.getAttribute('data-line')));
  assert(lines.join() === '3,4,5', lines.join());
  const txt = await d.locator('.op-findings').innerText();
  assert(txt.includes('300 °C is above the limit of 260 °C') && txt.includes('Writes settings to the firmware') && txt.includes('Switches soft endstops off'), txt);
  assert(await d.locator('button[type="submit"]').isDisabled(), 'add disabled before override');
  await d.locator('button', { hasText: 'Cancel' }).click();
  await page.waitForFunction(() => !document.querySelector('dialog[data-dialog="job"]'));
  assert(await page.locator('.op-queue tbody tr').count() === 0, 'nothing queued');
});

await check('safe G-code is queued with slicer metadata', async () => {
  for (const p of [cube, benchy]) {
    await page.keyboard.press('Control+o');
    const d = dialog('job');
    await d.locator('[data-testid="job-path"]').fill(p);
    await d.locator('button', { hasText: 'Check file' }).click();
    await d.locator('[data-testid="check-result"] .ou-ok').waitFor();
    await d.locator('button[type="submit"]').click();
    await page.waitForFunction(() => !document.querySelector('dialog[data-dialog="job"]'));
  }
  await page.waitForFunction(() => document.querySelectorAll('.op-queue tbody tr').length === 2);
  let r;
  await eventually(async () => { r = await page.locator('.op-queue tbody tr', { hasText: 'cube.gcode' }).innerText(); return r.includes('1 h 02 min') && r.includes('9.6 g') && r.includes('PLA'); }, async () => r);
  await page.locator('.op-queue tbody tr', { hasText: 'bracket.gcode' }).click();
  await detail().locator('button[aria-label="Move up"]').click();
  await page.waitForFunction(() => document.querySelector('.op-queue tbody tr')?.innerText.includes('bracket.gcode'));
  await detail().locator('button[aria-label="Move down"]').click();
  await page.waitForFunction(() => document.querySelector('.op-queue tbody tr')?.innerText.includes('cube.gcode'));
});

await check('a print starts only after the bed-clear confirmation and finishes into history and filament', async () => {
  await page.locator('.op-queue tbody tr', { hasText: 'cube.gcode' }).click();
  await detail().locator('button', { hasText: 'Start…' }).click();
  const d = dialog('start');
  await d.locator('select[aria-label="Printer"]').selectOption({ label: 'Voron Bench · Ready' });
  assert(await d.locator('[data-testid="start-confirm"]').isDisabled(), 'start disabled before bed-clear');
  assert(!(await control('moonraker')).files.includes('cube.gcode'), 'nothing uploaded yet');
  await d.locator('[data-testid="bed-clear"]').check();
  await d.locator('[data-testid="start-confirm"]').click();
  await toastHas('cube.gcode started');
  const s = await control('moonraker');
  assert(s.state === 'printing' && s.file === 'cube.gcode', JSON.stringify(s.state));
  await nav('Printers').click();
  await waitState('Voron Bench', 'printing');
  await waitState('Voron Bench', 'finished');
  await toastHas('Voron Bench: print finished');
  await nav('History').click();
  await page.waitForFunction(() => document.querySelector('.op-history tbody tr')?.innerText.includes('Finished'));
  let h;
  await eventually(async () => { h = await page.locator('.op-history tbody tr').first().innerText(); return h.includes('cube.gcode') && h.includes('Voron Bench') && h.includes('OpenPrint'); }, async () => h);
  await nav('Filament').click();
  let rem;
  await eventually(async () => { rem = await page.locator('.op-spools [data-testid="remaining"]').innerText(); return !rem.startsWith('1.00 kg /'); }, async () => `spool deducted: ${rem}`);
  await nav('Notifications').click();
  await page.waitForFunction(() => document.querySelectorAll('.op-events tbody tr').length === 2);
  await page.locator('.op-head .ou-btn', { hasText: 'Mark all read' }).click();
  await page.waitForFunction(() => document.querySelectorAll('.op-events tr.op-unread').length === 0);
});

await check('files stored on the printer are listed', async () => {
  await nav('Printer files').click();
  await page.locator('.op-head select[aria-label="Printer"]').selectOption({ label: 'Voron Bench' });
  await page.locator('.op-files tbody td:first-child', { hasText: /^cube\.gcode$/ }).waitFor();
  await page.locator('.op-files tbody td:first-child', { hasText: /^calibration-cube\.gcode$/ }).waitFor();
});

await check('auto-start offers the next job with bed-clear confirmation and "Not now" leaves the printer alone', async () => {
  await nav('Printers').click();
  await prow('Voron Bench').click();
  await detail().locator('.op-auto input').check();
  await page.locator('.op-dhead .ou-badge', { hasText: 'Auto-start next' }).waitFor();
  const d = dialog('start');
  await d.waitFor();
  assert((await d.innerText()).includes('Start the next job on Voron Bench?') && (await d.innerText()).includes('bracket.gcode'), await d.innerText());
  assert(await d.locator('[data-testid="start-confirm"]').isDisabled(), 'needs bed clear');
  await d.locator('button', { hasText: 'Not now' }).click();
  await page.waitForFunction(() => !document.querySelector('dialog[data-dialog="start"]'));
  const polls = async () => (await control('moonraker')).log.filter((l) => l.startsWith('GET /printer/objects/query')).length;
  const before = await polls();
  await until(async () => (await polls()) >= before + 4, 'four more status polls');
  const s = await control('moonraker');
  assert(s.state === 'finished', `printer untouched: ${s.state}`);
  assert(await dialog('start').count() === 0, 'not offered again');
  await detail().locator('.op-auto input').uncheck();
});

await check('pause, resume and cancel on OctoPrint (cancel needs confirmation)', async () => {
  await control('octoprint', { step: 0.01 });
  await nav('Queue').click();
  await page.locator('.op-queue tbody tr', { hasText: 'bracket.gcode' }).click();
  await detail().locator('button', { hasText: 'Start…' }).click();
  const d = dialog('start');
  await d.locator('select[aria-label="Printer"]').selectOption({ label: 'Octo Shelf · Ready' });
  await d.locator('[data-testid="bed-clear"]').check();
  await d.locator('[data-testid="start-confirm"]').click();
  await toastHas('bracket.gcode started');
  await nav('Printers').click();
  await waitState('Octo Shelf', 'printing');
  await prow('Octo Shelf').click();
  await detail().locator('button', { hasText: 'Pause' }).click();
  await waitState('Octo Shelf', 'paused');
  await toastHas('Octo Shelf: print paused');
  await detail().locator('button', { hasText: 'Resume' }).click();
  await waitState('Octo Shelf', 'printing');
  await detail().locator('button', { hasText: 'Cancel print' }).click();
  await confirmDlg().locator('button', { hasText: 'Cancel print' }).click();
  await waitState('Octo Shelf', 'idle');
  await nav('History').click();
  await page.locator('.op-head select[aria-label="Filter by result"]').selectOption('cancelled');
  await page.waitForFunction(() => document.querySelectorAll('.op-history tbody tr').length === 1 && document.querySelector('.op-history tbody tr').innerText.includes('bracket.gcode'));
  await page.locator('.op-head select[aria-label="Filter by result"]').selectOption('');
});

await check('emergency stop uses the documented API call after confirmation', async () => {
  await nav('Printers').click();
  await prow('Octo Shelf').click();
  await detail().locator('.op-estop').click();
  await eventually(async () => (await confirmDlg().innerText()).includes('M112'), async () => await confirmDlg().innerText());
  assert(!(await control('octoprint')).emergency, 'not sent before confirmation');
  await confirmDlg().locator('button', { hasText: 'Emergency stop' }).click();
  await toastHas('Emergency stop sent to Octo Shelf');
  const s = await control('octoprint');
  assert(s.emergency && s.commands.includes('M112'), JSON.stringify(s.commands));
  await control('octoprint', { state: 'idle', emergency: false });
});

await check('maintenance tasks per printer; mark one as done', async () => {
  await nav('Maintenance').click();
  await page.waitForFunction(() => document.querySelectorAll('.op-tasks tbody tr').length === 9);
  const r = page.locator('.op-tasks tbody tr', { hasText: 'Voron Bench' }).filter({ hasText: 'Nozzle' });
  await r.click();
  await page.locator('.op-head .ou-btn', { hasText: 'Mark done' }).click();
  await dialog('done').locator('input[aria-label="Note (optional)"]').fill('Swapped 0.4 brass nozzle');
  await dialog('done').locator('button[type="submit"]').click();
  await toastHas('marked as done');
  await page.waitForFunction(() => [...document.querySelectorAll('.op-tasks tbody tr')].some((x) => x.innerText.includes('Voron Bench') && x.innerText.includes('Nozzle') && /\d{2}\/\d{2}\/\d{4}/.test(x.innerText)));
});

await check('printer profile validation keeps the confirmation threshold below the maximum', async () => {
  await nav('Printer profiles').click();
  await page.locator('.op-head .ou-btn', { hasText: 'Add profile' }).click();
  const d = dialog('profile');
  await d.locator('input[aria-label="Name"]').fill('High temp');
  await d.locator('input[aria-label="Nozzle max (°C)"]').fill('300');
  await d.locator('input[aria-label="Confirm nozzle above (°C)"]').fill('320');
  await d.locator('button[type="submit"]').click();
  await d.locator('.ou-error-text').waitFor();
  await d.locator('input[aria-label="Confirm nozzle above (°C)"]').fill('280');
  await d.locator('button[type="submit"]').click();
  await page.waitForFunction(() => document.querySelectorAll('.op-profiles tbody tr').length === 2);
});

await check('search, keyboard shortcuts and visible focus', async () => {
  await page.keyboard.press('Control+1');
  await waitText('.op-head-text', 'Printers');
  await page.keyboard.press('Control+f');
  await page.keyboard.type('octo');
  await page.waitForFunction(() => document.querySelectorAll('.op-printers tbody tr').length === 1);
  await page.keyboard.press('Escape');
  await page.waitForFunction(() => document.querySelectorAll('.op-printers tbody tr').length === 3);
  await page.keyboard.press('Control+2');
  await waitText('.op-head-text', 'Queue');
  await page.keyboard.press('Control+1');
});

async function queueFile(path, printer) {
  await page.keyboard.press('Control+o');
  const d = dialog('job');
  await d.locator('[data-testid="job-path"]').fill(path);
  if (printer) await d.locator('select[aria-label="Check against the limits of"]').selectOption({ label: printer });
  await d.locator('button', { hasText: 'Check file' }).click();
  await d.locator('[data-testid="check-result"] .ou-ok').waitFor();
  return d;
}
const textOf = async (loc, ...want) => { let r = ''; await eventually(async () => { r = await loc.innerText(); return want.every((w) => r.includes(w)); }, () => `${want} not in: ${r}`); };
const editSpool = async (fields) => {
  await nav('Filament').click();
  await page.locator('.op-spools tbody tr', { hasText: 'Galaxy Black' }).dblclick();
  for (const [k, v] of Object.entries(fields)) await dialog('spool').locator(`input[aria-label="${k}"]`).fill(v);
  await dialog('spool').locator('button[type="submit"]').click();
  await dialog('spool').waitFor({ state: 'detached' });
};

await check('costs: a print without prices is "not known"; prices are entered and checked', async () => {
  await nav('History').click();
  await page.locator('.op-history tbody tr', { hasText: 'cube.gcode' }).click();
  await textOf(detail().locator('[data-testid="cost"]'), 'not known', 'no spool with a price', 'no power set');
  await page.locator('.ou-toolbar button[aria-label="Settings"]').click();
  const s = dialog('settings');
  await eventually(async () => await s.locator('input[aria-label="Currency"]').inputValue() === 'CHF', 'CHF by default');
  await s.locator('input[aria-label="Electricity price per kWh (CHF)"]').fill('abc');
  await s.locator('button[type="submit"]').click();
  await textOf(s.locator('[role="alert"]'), 'Electricity price');
  await s.locator('input[aria-label="Electricity price per kWh (CHF)"]').fill('0,30');
  await s.locator('button[type="submit"]').click();
  await s.waitFor({ state: 'detached' });
  await editSpool({ 'Price of the spool (CHF)': '25', 'Net weight (g)': '1000', 'Remaining (g)': '900' });
  await nav('Printers').click();
  await prow('Voron Bench').click();
  await detail().locator('.op-foot button', { hasText: 'Edit' }).click();
  await dialog('printer').locator('input[aria-label="Average power (W)"]').fill('150');
  await dialog('printer').locator('input[aria-label="Wear per print hour (CHF)"]').fill('0.5');
  await dialog('printer').locator('button[type="submit"]').click();
  await dialog('printer').waitFor({ state: 'detached' });
});

await check('preview: the slicer thumbnail and layer height are shown, SVG is never used', async () => {
  let d = await queueFile(svg);
  await d.locator('[data-testid="preview-none"]').waitFor();
  await d.locator('button', { hasText: 'Cancel' }).click();
  await d.waitFor({ state: 'detached' });
  assert(await page.evaluate(() => window.pwned === undefined), 'nothing ran');
  d = await queueFile(priced, 'Voron Bench · Generic FDM');
  await eventually(async () => await d.locator('img[data-testid="preview"]').evaluate((i) => i.naturalWidth) === 160, 'thumbnail decoded');
  await textOf(d, 'Layer height', '0.20 mm');
  await d.locator('button[type="submit"]').click();
  await d.waitFor({ state: 'detached' });
  await detail().locator('img[data-testid="preview"]').waitFor();
});

await check('expected cost and filament check in the queue and start dialog; a short spool warns but does not block', async () => {
  const cost = detail().locator('[data-testid="cost"]');
  await textOf(cost, 'CHF 0.24', 'CHF 0.05', 'CHF 0.52', 'CHF 0.80', '9.6 g × CHF 0.025/g');
  await eventually(async () => await detail().locator('[data-testid="supply"]').getAttribute('data-supply') === 'ok', 'spool is enough');
  await editSpool({ 'Remaining (g)': '5' });
  await nav('Queue').click();
  const row = page.locator('.op-queue tbody tr', { hasText: 'priced.gcode' });
  await row.locator('[data-testid="supply-mark"]').waitFor({ state: 'attached' });
  await row.click();
  await detail().locator('button', { hasText: 'Start…' }).click();
  const d = dialog('start');
  await d.locator('img[data-testid="preview"]').waitFor();
  await textOf(d.locator('[data-testid="supply"]'), 'likely not to be enough', '5.0 g');
  await textOf(d.locator('[data-testid="cost"]'), 'CHF 0.80');
  assert(await d.locator('[data-testid="start-confirm"]').isDisabled(), 'bed-clear is still needed');
  await d.locator('[data-testid="bed-clear"]').check();
  await eventually(async () => !(await d.locator('[data-testid="start-confirm"]').isDisabled()), 'a warning, not a block');
  if (shots) await page.screenshot({ path: join(shots, 'new-start-light-1280.png') });
  await d.locator('button', { hasText: 'Cancel' }).click();
  await editSpool({ 'Remaining (g)': '900' });
});

await check('the finished print keeps its cost when prices change later', async () => {
  await nav('Queue').click();
  await page.locator('.op-queue tbody tr', { hasText: 'priced.gcode' }).click();
  await detail().locator('button', { hasText: 'Start…' }).click();
  await dialog('start').locator('[data-testid="bed-clear"]').check();
  await dialog('start').locator('[data-testid="start-confirm"]').click();
  await toastHas('priced.gcode started');
  await nav('History').click();
  const row = page.locator('.op-history tbody tr', { hasText: 'priced.gcode' });
  await until(async () => (await row.innerText()).includes('Finished'), 'print finished', 60_000);
  await row.click();
  await detail().locator('img[data-testid="preview"]').waitFor();
  const cost = detail().locator('[data-testid="cost"]');
  await textOf(cost, 'Total', '150 W', 'CHF 0.30/kWh');
  const before = await cost.innerText();
  await editSpool({ 'Price of the spool (CHF)': '99' });
  await nav('History').click();
  await row.click();
  await textOf(cost, before);
});

await check('statistics: totals, period, printer filter, table view and CSV export without overwriting', async () => {
  await page.keyboard.press('Control+9');
  await textOf(page.locator('[data-testid="stat-prints"]'), '3', '1 cancelled, 0 failed');
  await textOf(page.locator('[data-testid="stat-success"]'), '67 %', '2 of 3 finished');
  await textOf(page.locator('[data-testid="stat-cost"]'), 'CHF', 'incomplete for 2 prints');
  await textOf(page.locator('.op-st-printers'), 'Voron Bench', 'Octo Shelf');
  assert(await page.locator('.op-col').count() >= 30, 'one column per day');
  await page.locator('.op-head select[aria-label="Period"]').selectOption('1y');
  await page.locator('.op-stats[data-period="1y"]').waitFor();
  await page.locator('.op-head select[aria-label="Printer"]').selectOption({ label: 'Octo Shelf' });
  await textOf(page.locator('[data-testid="stat-success"]'), '0 of 1 finished');
  await page.locator('.op-head button', { hasText: 'As table' }).click();
  await textOf(page.locator('.op-st-time tbody'), new Date().getFullYear().toString());
  assert(await page.locator('.op-col').count() === 0, 'charts replaced');
  await page.locator('.op-head button', { hasText: 'As table' }).click();
  await page.locator('.op-head select[aria-label="Printer"]').selectOption('');
  await textOf(page.locator('[data-testid="stat-prints"]'), '3');
  for (const n of [1, 2]) {
    await page.locator('.op-head button', { hasText: 'Export CSV' }).click();
    await dialog('export').locator('input[aria-label="Folder"]').fill(exports);
    await dialog('export').locator('button[type="submit"]').click();
    await dialog('export').waitFor({ state: 'detached' });
    await eventually(() => readdirSync(exports).length === n, `${n} files`);
  }
  const text = readFileSync(join(exports, readdirSync(exports)[0]), 'utf8');
  assert(text.trim().split('\r\n').length === 4 && text.includes('priced.gcode'), text);
});

await check('German at 960 px: new pages fit', async () => {
  await page.setViewportSize({ width: 960, height: 620 });
  await page.evaluate(() => { localStorage.setItem('openprint.lang', 'de'); localStorage.setItem('openprint.theme', 'dark'); });
  await page.reload();
  await waitText('.ou-nav', 'Warteschlange');
  await page.locator('.op-printers tbody tr').first().waitFor();
  const fits = (sel) => page.locator(sel).evaluate((e) => e.scrollWidth <= e.clientWidth + 1);
  for (const [n, name] of [[9, 'Statistik'], [4, 'Verlauf'], [2, 'Warteschlange']]) {
    await page.keyboard.press(`Control+${n}`);
    await waitText('.op-head-text', name);
    if (n === 9) await page.locator('.op-stats').waitFor();
    else await page.locator('.op-tablewrap tbody tr').first().click();
    for (const s of ['.op-toolbar', '.ou-statusbar', '.op-head', '.op-tablewrap']) await eventually(() => fits(s), `${name}: ${s} overflows`);
    if (n !== 9) await eventually(() => fits('.op-details-scroll'), `${name}: details overflow`);
    if (shots) await page.screenshot({ path: join(shots, `new-960-${n}.png`) });
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  if (shots) for (const [n, name] of [[9, 'statistics'], [4, 'history'], [2, 'queue-cost']]) {
    await page.keyboard.press(`Control+${n}`);
    if (n === 9) await page.locator('.op-stats').waitFor();
    else await page.locator('.op-tablewrap tbody tr', { hasText: 'priced.gcode' }).click();
    if (n !== 9) await page.locator('img[data-testid="preview"]').waitFor();
    await page.screenshot({ path: join(shots, `openprint-${name}-de-dark-1280.png`) });
  }
  await page.evaluate(() => { localStorage.setItem('openprint.lang', 'en'); localStorage.setItem('openprint.theme', 'system'); });
  await page.reload();
  await waitText('.ou-nav', 'Queue');
  await waitText('.ou-statusbar', '3 printers');
});

await check('German with de-CH number formats', async () => {
  await page.locator('.ou-toolbar button[aria-label="Settings"]').click();
  await dialog('settings').locator('select[aria-label="Language"]').selectOption('de');
  await dialog('settings').locator('button', { hasText: 'Schliessen' }).click();
  await waitText('.ou-nav', 'Warteschlange');
  await waitText('.ou-statusbar', '3 Drucker');
  await nav('Filament').click();
  await page.locator('.op-spools tbody tr').first().waitFor();
  let r;
  await eventually(async () => { r = await page.locator('.op-spools tbody tr').first().innerText(); return /\d\.\d g|kg/.test(r) && r.includes('1.75 mm'); }, async () => r);
  await nav('Wartung').click();
  await page.waitForFunction(() => /\d{2}\.\d{2}\.\d{4}/.test(document.querySelector('.op-tasks')?.innerText ?? ''));
  await nav('Drucker').click();
  await prow('Voron Bench').click();
  await waitText('.op-detail-body', 'Temperaturen');
  while (await page.locator('.ou-toast button').count()) await page.locator('.ou-toast button').first().click();
  await page.waitForFunction(() => !document.querySelector('.ou-toast'));
  if (shots) await page.screenshot({ path: join(shots, 'openprint-de-light-1280.png') });
  await page.locator('.ou-toolbar button[aria-label="Einstellungen"]').click();
  await dialog('settings').locator('select[aria-label="Sprache"]').selectOption('en');
  await dialog('settings').locator('button', { hasText: 'Close' }).click();
  await waitText('.ou-nav', 'Queue');
});

await check('no console errors', async () => {
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) await check('screenshots', async () => {
  await control('moonraker', { step: 0.004 });
  await page.keyboard.press('Control+o');
  const d = dialog('job');
  await d.locator('[data-testid="job-path"]').fill(long);
  await d.locator('button', { hasText: 'Check file' }).click();
  await d.locator('[data-testid="check-result"] .ou-ok').waitFor();
  await d.locator('button[type="submit"]').click();
  await page.waitForFunction(() => !document.querySelector('dialog[open]'));
  await page.locator('.op-queue tbody tr', { hasText: 'long-part.gcode' }).click();
  await detail().locator('button', { hasText: 'Start…' }).click();
  await dialog('start').locator('select[aria-label="Printer"]').selectOption({ label: 'Voron Bench · Finished' });
  await dialog('start').locator('[data-testid="bed-clear"]').check();
  await dialog('start').locator('[data-testid="start-confirm"]').click();
  await page.waitForFunction(() => !document.querySelector('dialog[open]'));
  await page.keyboard.press('Control+o');
  await dialog('job').locator('[data-testid="job-path"]').fill(cube);
  await dialog('job').locator('button', { hasText: 'Check file' }).click();
  await dialog('job').locator('[data-testid="check-result"] .ou-ok').waitFor();
  await dialog('job').locator('button[type="submit"]').click();
  await page.waitForFunction(() => !document.querySelector('dialog[open]'));
  await page.keyboard.press('Control+1');
  await waitState('Voron Bench', 'printing');
  await prow('Voron Bench').click();
  await page.waitForFunction(() => document.querySelectorAll('.op-detail-body polyline.op-tool0').length > 0 && document.querySelector('img[data-testid="snapshot"]'));
  await page.evaluate(() => { localStorage.setItem('openprint.theme', 'light'); });
  await page.reload();
  await prow('Voron Bench').click();
  await page.locator('img[data-testid="snapshot"]').waitFor();
  await page.screenshot({ path: join(shots, 'openprint-light-1280.png') });
  await page.keyboard.press('Control+o');
  await dialog('job').locator('[data-testid="job-path"]').fill(unsafe);
  await dialog('job').locator('button', { hasText: 'Check file' }).click();
  await dialog('job').locator('.op-findings').waitFor();
  await page.screenshot({ path: join(shots, 'openprint-gcode-check-light-1280.png') });
  await dialog('job').locator('button', { hasText: 'Cancel' }).click();
  await page.evaluate(() => { localStorage.setItem('openprint.theme', 'dark'); });
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await prow('Voron Bench').click();
    await page.locator('img[data-testid="snapshot"]').waitFor();
    await page.waitForFunction(() => document.querySelectorAll('.op-detail-body polyline').length > 0);
    await page.screenshot({ path: join(shots, `openprint-dark-${w}.png`) });
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.reload();
  await nav('Queue').click();
  await page.locator('.op-queue tbody tr').first().click();
  await page.screenshot({ path: join(shots, 'openprint-queue-dark-1280.png') });
  await nav('Maintenance').click();
  await page.locator('.op-tasks tbody tr').first().click();
  await page.screenshot({ path: join(shots, 'openprint-maintenance-dark-1280.png') });
});

await browser.close();
await server.close();
fakes.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
