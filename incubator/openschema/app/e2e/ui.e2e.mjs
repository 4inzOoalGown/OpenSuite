import { createServer } from 'vite';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENSCHEMA_BIN ?? resolve(app, '..', process.env.CARGO_TARGET_DIR ?? 'target', 'debug', `openschema${exe}`);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build -p openschema-cli), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openschema-e2e-'));
process.env.OPENSCHEMA_BIN = bin;
process.env.OPENSCHEMA_BRIDGE = '1';
const port = Number(process.env.PORT ?? 5230);
const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port, strictPort: true }, logLevel: 'error' });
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
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto(`http://localhost:${port}/`);

const sb = (id) => page.locator(`[data-testid="sb-${id}"]`);
const sbHas = (id, s) => page.waitForFunction(([i, x]) => document.querySelector(`[data-testid="sb-${i}"]`)?.textContent.includes(x), [id, s], { timeout: 30000 });
const statusHas = (s) => page.waitForFunction((x) => document.querySelector('.os-status')?.textContent.includes(x), s, { timeout: 30000 });
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.textContent.includes(x)), s, { timeout: 30000 });
const mm = (x, y) => page.evaluate(([x, y]) => {
  const s = document.querySelector('.os-canvas svg');
  const p = s.createSVGPoint();
  p.x = x; p.y = y;
  const q = p.matrixTransform(s.getScreenCTM());
  return [q.x, q.y];
}, [x, y]);
const clickMm = async (x, y) => { const [a, b] = await mm(x, y); await page.mouse.click(a, b); };
const menu = async (id, label) => {
  await page.locator(`[data-menu="${id}"]`).click();
  await page.locator('.ou-menu [role="menuitem"]', { hasText: label }).first().click();
};
const dialog = (name) => page.locator(`dialog[data-dialog="${name}"]`);
const confirmBtn = (label) => page.locator('dialog.ou-dialog[open] footer button', { hasText: label });
const pathDialog = async (kind, p) => {
  await dialog(`path-${kind}`).waitFor();
  await dialog(`path-${kind}`).locator('[data-testid="path-input"]').fill(p);
  await dialog(`path-${kind}`).locator('button[type="submit"]').click();
};
const checkCodes = () => page.$$eval('[data-testid="checks"] tbody tr[data-code]', (r) => r.map((x) => x.getAttribute('data-code')));

await check('starts with an empty circuit page and a clean status bar', async () => {
  await page.waitForFunction(() => document.querySelector('[data-testid="sb-checks"]')?.textContent, null, { timeout: 90000 });
  await sbHas('page', 'Page 1 (1/1)');
  await sbHas('counts', '0 symbols · 0 wires');
  await sbHas('checks', '0 errors · 0 warnings');
  assert(await page.locator('.os-canvashead').innerText().then((s) => s.includes('Circuit diagram')), 'page type shown');
});

await check('places symbols from the library on the grid and draws a wire between pins', async () => {
  await page.locator('[data-symbol="coil"].os-libitem').click();
  await clickMm(101, 99);
  await page.locator('[data-symbol="contact_no"].os-libitem').click();
  await clickMm(99, 61);
  await page.keyboard.press('Escape');
  await sbHas('counts', '2 symbols · 0 wires');
  await page.keyboard.press('w');
  await page.locator('[data-tool="wire"][aria-pressed="true"]').waitFor();
  await clickMm(100, 70);
  await clickMm(100, 90);
  await sbHas('counts', '2 symbols · 1 wires · 1 potentials');
  await page.keyboard.press('Escape');
  const codes = await checkCodes();
  assert(codes.filter((c) => c === 'no_device').length === 2, codes.join());
  assert(codes.filter((c) => c === 'unconnected_pin').length === 2, codes.join());
});

await check('a device links coil and contact; cross-reference is computed from the model', async () => {
  await clickMm(100, 100);
  await page.locator('[data-testid="inspector-symbol"]').waitFor();
  await page.locator('[data-testid="inspector-symbol"] button[aria-label="New device…"]').click();
  const d = dialog('device');
  await d.waitFor();
  assert(await d.getByLabel('Product (-)').inputValue() === 'K1', 'suggested K1');
  await d.getByLabel('Component').selectOption('gen-ct-3p-1no');
  await d.locator('button[type="submit"]').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="sym-device"]')?.selectedOptions[0]?.textContent.endsWith('-K1'));
  const dev = await page.locator('[data-testid="sym-device"]').inputValue();
  await clickMm(100, 60);
  await page.locator('[data-testid="sym-device"]').selectOption(dev);
  await page.waitForFunction(() => [...document.querySelectorAll('.os-xref')].some((x) => x.textContent.includes('/1.3')));
  const codes = await checkCodes();
  assert(!codes.includes('no_device') && !codes.includes('contact_without_main'), codes.join());
  await clickMm(100, 100);
  await page.waitForFunction(() => [...document.querySelectorAll('.os-xref')].some((x) => x.textContent.includes('NO contact') && x.textContent.includes('/1.3')));
});

await check('numbers wires from the connectivity model, then undo and redo', async () => {
  await page.keyboard.press('F9');
  await dialog('number').waitFor();
  await dialog('number').locator('button[type="submit"]').click();
  await toastHas('Wires numbered');
  await statusHas('1 of 1 wires numbered');
  await clickMm(100, 80);
  await page.locator('[data-testid="inspector-wire"]').waitFor();
  assert(await page.locator('[data-testid="wire-number"]').inputValue() === '1', 'wire number 1');
  await page.locator('.os-canvas svg').focus().catch(() => {});
  await page.keyboard.press('Control+z');
  await statusHas('0 of 1 wires numbered');
  await page.keyboard.press('Control+y');
  await statusHas('1 of 1 wires numbered');
});

await check('rotating and deleting a symbol leaves a free wire end that the check reports', async () => {
  await clickMm(100, 100);
  await page.keyboard.press('r');
  await page.waitForFunction(() => document.querySelector('[aria-label="Rotation"]')?.value === '90');
  await page.keyboard.press('Delete');
  await sbHas('counts', '1 symbols · 1 wires');
  await page.waitForFunction(() => document.querySelector('[data-testid="checks"] tr[data-code="dangling_wire"]'));
  await page.keyboard.press('Control+z');
  await page.keyboard.press('Control+z');
  await sbHas('counts', '2 symbols · 1 wires');
  await page.waitForFunction(() => !document.querySelector('[data-testid="checks"] tr[data-code="dangling_wire"]'));
});

await check('opens the sample project after confirming to discard changes', async () => {
  await menu('file', 'Open sample project');
  await confirmBtn('Discard').click();
  await sbHas('counts', '36 symbols · 35 wires · 17 potentials · 9 devices');
  await sbHas('checks', '0 errors · 0 warnings');
  await statusHas('29 of 29 wires numbered');
  assert(await page.locator('.os-pages [data-page]').count() === 5, 'five pages');
});

await check('deleting the coil gives located errors; a check row jumps to its place', async () => {
  await page.locator('.os-pages [data-page]').nth(2).click();
  await sbHas('page', 'Page 3 (3/5)');
  await page.locator('.os-symbols [data-symbol="coil"]').first().click();
  await page.locator('[data-testid="inspector-symbol"]').waitFor();
  await page.keyboard.press('Delete');
  await page.waitForFunction(() => document.querySelectorAll('[data-testid="checks"] tr[data-code="contact_without_main"]').length >= 2);
  const codes = await checkCodes();
  assert(codes.includes('dangling_wire'), codes.join());
  assert(!(await sb('checks').innerText()).startsWith('0 errors'), await sb('checks').innerText());
  const row = page.locator('[data-testid="checks"] tr[data-code="contact_without_main"]').first();
  const pg = (await row.locator('td').nth(2).innerText()).trim();
  const at = (await row.locator('td').nth(3).innerText()).trim();
  assert(new RegExp(`^/${pg}\\.\\d+$`).test(at), `${pg} ${at}`);
  await page.locator('.os-pages [data-page]').nth(0).click();
  await row.click();
  await sbHas('page', `Page ${pg} (${pg}/5)`);
  await page.locator('[data-testid="inspector-symbol"]').waitFor();
  await page.locator('.os-flash').waitFor({ state: 'attached' });
  await page.locator('.os-canvas svg').focus().catch(() => {});
  await page.keyboard.press('Control+z');
  await sbHas('checks', '0 errors · 0 warnings');
});

await check('reports list wires, terminals, cables, material and potentials from the model', async () => {
  for (const [tab, min, text] of [['wires', 29, 'L1'], ['terminals', 3, 'X1'], ['cables', 3, 'BN'], ['bom', 4, 'GENERIC-'], ['nets', 17, 'N1']]) {
    await page.locator(`[data-tab="${tab}"]`).click();
    await page.locator(`[data-testid="report-${tab}"]`).waitFor();
    let n;
    await eventually(async () => { n = await page.locator(`[data-testid="report-${tab}"] tbody tr`).count(); return n >= min; }, async () => `${tab}: ${n} rows`);
    assert((await page.locator(`[data-testid="report-${tab}"]`).innerText()).includes(text), `${tab} has ${text}`);
  }
});

const file = join(dir, 'plan.oschema');
await check('saves atomically and keeps the previous version as .bak', async () => {
  await page.keyboard.press('Control+s');
  await pathDialog('save', file);
  await toastHas('Saved');
  const j = JSON.parse(readFileSync(file, 'utf8'));
  assert(j.format === 'openschema-project' && j.version === 1 && j.pages.length === 5, 'project json');
  assert(!existsSync(`${file}.bak`), 'no backup on first save');
  await page.locator('.os-pages [data-page]').nth(1).click();
  await page.locator('[data-testid="page-title"]').fill('Power circuit edited');
  await page.locator('.os-doc').click();
  await page.keyboard.press('Control+s');
  await toastHas('previous version kept as .bak');
  assert(JSON.parse(readFileSync(file, 'utf8')).pages[1].title === 'Power circuit edited', 'new title saved');
  assert(JSON.parse(readFileSync(`${file}.bak`, 'utf8')).pages[1].title === 'Power circuit', 'old title in backup');
  assert(readdirSync(dir).every((f) => !f.includes('.tmp')), readdirSync(dir).join());
});

await check('exports a vector PDF and asks before replacing it', async () => {
  const pdf = join(dir, 'plan.pdf');
  await page.locator('[data-action="pdf"]').click();
  await pathDialog('pdf', pdf);
  await toastHas('PDF with 5 pages written');
  const b = readFileSync(pdf);
  assert(b.subarray(0, 8).toString() === '%PDF-1.4', 'pdf header');
  assert(b.toString('latin1').includes('Power circuit edited'), 'title in pdf');
  await page.locator('[data-action="pdf"]').click();
  await pathDialog('pdf', pdf);
  await confirmBtn('Replace').click();
  await page.waitForFunction(() => [...document.querySelectorAll('.ou-toast')].filter((t) => t.textContent.includes('PDF with 5 pages written')).length >= 1);
});

await check('exports one DXF R12 file per page into a folder', async () => {
  const out = join(dir, 'dxf');
  mkdirSync(out);
  await page.locator('[data-action="dxf"]').click();
  await pathDialog('dxf', out);
  await toastHas('5 DXF files written');
  const files = readdirSync(out).filter((f) => f.endsWith('.dxf'));
  assert(files.length === 5, files.join());
  for (const f of files) assert(readFileSync(join(out, f), 'latin1').includes('AC1009'), f);
});

await check('exports the selected report as CSV', async () => {
  const csv = join(dir, 'wires.csv');
  await page.locator('[data-tab="wires"]').click();
  await page.locator('.os-bottom button', { hasText: 'Export CSV…' }).click();
  await pathDialog('csv', csv);
  await toastHas('CSV with');
  const s = readFileSync(csv, 'utf8');
  assert(s.startsWith('number,at,from,to,'), s.slice(0, 40));
  assert(s.split('\r\n').length > 29, 'rows');
});

await check('opens a saved project and rejects a relative path with a translated message', async () => {
  await menu('file', 'New project');
  await sbHas('counts', '0 symbols');
  await page.keyboard.press('Control+o');
  await pathDialog('open', 'plan.oschema');
  await dialog('path-open').locator('[role="alert"]', { hasText: 'Not an absolute path' }).waitFor();
  await dialog('path-open').locator('[data-testid="path-input"]').fill(file);
  await dialog('path-open').locator('button[type="submit"]').click();
  await toastHas('Opened');
  await sbHas('counts', '36 symbols');
  assert((await page.locator('.os-doc').innerText()).startsWith('plan.oschema'), await page.locator('.os-doc').innerText());
});

await check('switches to German with de-CH formats and back', async () => {
  await menu('file', 'Settings');
  await dialog('settings').getByLabel('Language').selectOption('de');
  await dialog('settings').locator('footer button').click();
  await sbHas('counts', '36 Symbole · 35 Drähte');
  assert(await page.locator('[data-menu="file"]').innerText() === 'Datei', 'menu in German');
  assert((await page.locator('[data-tab="bom"]').innerText()).includes('Stückliste'), 'tab in German');
  await page.locator('.os-pages [data-page]').nth(1).click();
  await page.waitForFunction(() => [...document.querySelectorAll('.os-decor text')].some((t) => t.textContent === 'Stromlaufplan'));
  if (shots) await page.screenshot({ path: join(shots, 'openschema-de-light-1280.png') });
  await menu('file', 'Einstellungen');
  await dialog('settings').getByLabel('Sprache').selectOption('en');
  await dialog('settings').locator('footer button').click();
  await sbHas('counts', '36 symbols');
});

await check('no console errors', async () => {
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) {
  const prep = async () => {
    await page.reload();
    await menu('file', 'Open sample project');
    await sbHas('counts', '36 symbols');
    await page.locator('.os-pages [data-page]').nth(2).click();
    await page.locator('.os-symbols [data-symbol="coil"]').first().click();
    await page.waitForFunction(() => document.querySelectorAll('.os-xref').length >= 3);
    await page.locator('.os-canvas').hover();
    await page.mouse.move(0, 0);
  };
  await page.evaluate(() => { localStorage.clear(); localStorage.setItem('openschema.theme', 'light'); });
  await prep();
  await page.screenshot({ path: join(shots, 'openschema-light-1280.png') });
  await page.evaluate(() => { localStorage.clear(); localStorage.setItem('openschema.theme', 'dark'); });
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.evaluate(() => localStorage.removeItem('openschema.bottomHeight'));
    await prep();
    await page.screenshot({ path: join(shots, `openschema-dark-${w}.png`) });
  }
}

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
