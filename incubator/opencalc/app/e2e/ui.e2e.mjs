import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENCALC_BIN ?? resolve(app, '../target/debug/opencalc' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'opencalc-e2e-'));
const data = join(dir, 'data');
const exportDir = join(dir, 'export');
mkdirSync(exportDir);
process.env.OPENCALC_BIN = bin;
process.env.OPENCALC_BRIDGE_DATA = data;
process.env.OPENCALC_BRIDGE_EXPORT = exportDir;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5204, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name);
    console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`);
    if (shots) await page.screenshot({ path: join(shots, `fail-${failures.length}.png`) }).catch(() => {});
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
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });

await page.goto('http://localhost:5204/');

const input = (key) => page.locator(`.oc-inputs input[data-key="${key}"]`);
const unit = (sym) => page.locator(`.oc-inputs select[aria-label="Unit ${sym}"]`);
const results = () => page.locator('.oc-results').innerText();
const waitText = (sel, text, timeout = 10000) => page.waitForFunction(([s, t]) => document.querySelector(s)?.innerText.includes(t), [sel, text], { timeout });
const entries = () => page.locator('.oc-entries tbody tr');
const status = () => page.locator('.ou-statusbar').innerText();
const pick = (id) => page.click(`.oc-catalog button[data-calc="${id}"]`);
const pdfText = (path) => {
  try { return execFileSync('pdftotext', [path, '-'], { encoding: 'utf8' }).replace(/\s+/g, ''); } catch { return null; }
};

await check('catalogue is grouped, lists 14 calculations and marks unavailable features', async () => {
  await page.locator('.oc-catalog button[data-calc]').first().waitFor();
  const groups = await page.locator('.oc-catalog [role="group"] h4').allInnerTexts();
  assert(groups.join('|').toUpperCase() === 'BASICS|AC CIRCUITS|INSTALLATION|ENERGY AND COST', groups.join('|'));
  assert(await page.locator('.oc-catalog button[data-calc]').count() === 14, 'calc count');
  const na = await page.locator('.oc-na').innerText();
  assert(na.includes('Not available in this version') && na.includes('Cable sizing') && na.includes('Protective device coordination'), na);
  const d = await page.locator('.oc-disclaimer').innerText();
  assert(d.includes('does not check compliance with NIN (SN 411000)') && d.includes('qualified person'), d);
  assert((await status()).includes('14 calculations available'), 'status count');
});

await check('search filters the catalogue and Enter opens the first match', async () => {
  await page.keyboard.press('Control+k');
  await eventually(async () => await page.evaluate(() => document.activeElement?.getAttribute('type')) === 'search', 'search focused');
  await page.keyboard.type('drop');
  await eventually(async () => await page.locator('.oc-catalog button[data-calc]').count() === 1, 'one match');
  await page.keyboard.press('Enter');
  await page.locator('.oc-form h2:has-text("Voltage drop")').waitFor();
  await page.keyboard.press('Escape');
  await eventually(async () => await page.locator('.oc-catalog button[data-calc]').count() === 14, 'cleared');
  await page.fill('.oc-search-wrap input', 'zzzz');
  await eventually(async () => (await page.locator('.oc-catalog').innerText()).includes('No calculation matches'), 'no match note');
  await page.fill('.oc-search-wrap input', '');
});

await check('empty form explains what is missing; example values give the full step list', async () => {
  await pick('ohm');
  await page.locator('.oc-empty-result').waitFor();
  await page.click('.oc-example');
  await waitText('.oc-results', '48.94 mA');
  const given = await page.locator('.oc-given').innerText();
  assert(given.includes('230 V') && given.includes('4.7 kΩ'), given);
  assert((await page.locator('.oc-wanted').innerText()).includes('I (Current)'), 'wanted');
  assert((await page.locator('.oc-conversions').innerText()).includes('R = 4.7 kΩ = 4,700 Ω'), 'conversion');
  const st = await page.locator('.oc-steps').innerText();
  assert(st.includes('I = U / R') && st.includes('I = 230 V / 4,700 Ω') && st.includes('I ≈ 0.0489362 A'), st);
  const r = await results();
  assert(r.includes('I ≈ 48.94 mA') && r.includes('rounded to 4 significant digits'), r);
  assert((await page.locator('.oc-result').innerText()).includes('64-bit floating-point'), 'precision note');
});

await check('changing the unit converts before calculating', async () => {
  await unit('R').selectOption('Ω');
  await input('R').fill('4700');
  await page.waitForFunction(() => !document.querySelector('.oc-conversions') && document.querySelector('.oc-results')?.innerText.includes('48.94 mA'));
  await unit('U').selectOption('kV');
  await input('U').fill('0.4');
  await waitText('.oc-results', '85.11 mA');
  assert((await page.locator('.oc-conversions').innerText()).includes('U = 0.4 kV = 400 V'), 'kV conversion');
});

await check('zero, negative and malformed values are rejected at the field', async () => {
  await input('R').fill('-5');
  await page.locator('.oc-field-errors').waitFor();
  assert(await input('R').getAttribute('aria-invalid') === 'true', 'marked invalid');
  assert(await page.locator('.oc-steps').count() === 0 && await page.locator('.oc-results').count() === 0, 'no results for invalid input');
  assert((await page.locator('.oc-field-errors').innerText()).toLowerCase().includes('greater than 0'), await page.locator('.oc-field-errors').innerText());
  await input('R').fill('0');
  await page.waitForFunction(() => document.querySelector('.oc-field-errors')?.innerText.toLowerCase().includes('greater than 0'));
  await input('R').fill('1,2,3');
  await page.waitForFunction(() => document.querySelector('[data-key="R"]')?.getAttribute('aria-invalid') === 'true' && !document.querySelector('.oc-results'));
  await input('R').fill('4700');
  await waitText('.oc-results', '85.11 mA');
});

await check('mode switch: voltage from R and I', async () => {
  await page.click('.oc-modes [role="radio"]:has-text("Voltage U")');
  await eventually(async () => await input('U').count() === 0, 'U is no longer an input');
  await input('I').fill('2.5');
  await unit('R').selectOption('Ω');
  await input('R').fill('10');
  await waitText('.oc-results', '25.00 V');
  assert((await page.locator('.oc-steps').innerText()).includes('U = 10 Ω · 2.5 A'), await page.locator('.oc-steps').innerText());
});

await check('parallel resistors: list values with add and remove', async () => {
  await pick('resistors');
  await page.click('.oc-modes [role="radio"]:has-text("Parallel")');
  await page.click('.oc-example');
  await page.click('.oc-add-row button');
  await input('R.3').fill('1');
  await unit('R4').selectOption('kΩ');
  await waitText('.oc-results', '53.83 Ω');
  const fit = await page.evaluate(() => {
    const g = document.querySelector('.oc-inputs').getBoundingClientRect();
    return [...document.querySelectorAll('.oc-inputs .oc-row-btn, .oc-inputs select, .oc-inputs input')].every((e) => e.getBoundingClientRect().right <= g.right + 0.5);
  });
  assert(fit, 'list controls are clipped');
  await page.click('button[aria-label="Remove value 4"]');
  await waitText('.oc-results', '56.90 Ω');
  assert(await page.locator('button[aria-label="Remove value 1"]').isDisabled() === false, 'remove enabled with 3');
});

await check('three-phase gives √3 times the single-phase power and phase values', async () => {
  await pick('ac3');
  await page.click('.oc-example');
  await waitText('.oc-results', 'kW');
  const r = await results();
  assert(r.includes('11.09 kVA') && r.includes('9.422 kW') && r.includes('5.839 kvar'), r);
  await page.selectOption('.oc-inputs select[data-key="connection"]', 'delta');
  await waitText('.oc-results', '9.238 A');
  assert((await page.locator('.oc-steps').innerText()).includes('√3'), 'sqrt3 in steps');
});

await check('saving without a project asks for a project and stores the entry', async () => {
  await pick('ohm');
  await page.click('.oc-modes [role="radio"]:has-text("Current I")');
  await unit('U').selectOption('V');
  await input('U').fill('230');
  await unit('R').selectOption('kΩ');
  await input('R').fill('4.7');
  await waitText('.oc-results', '48.94 mA');
  await page.fill('.oc-name', 'Heater circuit');
  await page.fill('.oc-notes', 'Synthetic test entry');
  assert((await status()).includes('Not saved in a project'), 'not saved state');
  await page.keyboard.press('Control+s');
  await page.locator('dialog[open] input').fill('Workshop');
  await page.click('dialog[open] button[type="submit"]');
  await page.locator('.oc-entries tbody tr').first().waitFor();
  assert(await entries().count() === 1, 'one entry');
  assert((await entries().first().innerText()).includes('Heater circuit'), 'entry name');
  await page.waitForFunction(() => document.querySelector('.oc-sb-state')?.innerText === 'Saved');
  const files = readdirSync(join(data, 'projects'));
  assert(files.length === 1 && files[0].endsWith('.json'), files.join());
  const p = JSON.parse(readFileSync(join(data, 'projects', files[0]), 'utf8'));
  assert(p.name === 'Workshop' && p.entries[0].inputs.R.unit === 'kΩ' && p.entries[0].notes === 'Synthetic test entry', JSON.stringify(p.entries[0]));
  assert(!readdirSync(join(data, 'projects')).some((f) => f.includes('.tmp')), 'no temp files');
});

await check('editing marks unsaved; save updates, save as new adds', async () => {
  await input('U').fill('400');
  await page.waitForFunction(() => document.querySelector('.oc-sb-state')?.innerText === 'Unsaved changes');
  await page.click('.oc-save');
  await page.waitForFunction(() => document.querySelector('.oc-sb-state')?.innerText === 'Saved');
  assert(await entries().count() === 1, 'still one entry');
  await page.fill('.oc-name', 'Heater circuit 400 V');
  await page.keyboard.press('Control+Shift+s');
  await page.waitForFunction(() => document.querySelectorAll('.oc-entries tbody tr').length === 2);
  await pick('vdrop');
  await page.click('.oc-example');
  await waitText('.oc-results', '%');
  await page.keyboard.press('Control+s');
  await page.waitForFunction(() => document.querySelectorAll('.oc-entries tbody tr').length === 3);
  assert((await entries().nth(2).innerText()).includes('Voltage drop'), 'default name is the calculation title');
});

await check('reopen restores calculation, mode, values and notes', async () => {
  await entries().first().click();
  await page.locator('.oc-form h2:has-text("Ohm")').waitFor();
  assert(await input('U').inputValue() === '400' && await input('R').inputValue() === '4.7', 'values');
  assert(await unit('R').inputValue() === 'kΩ', 'unit');
  assert(await page.locator('.oc-notes').inputValue() === 'Synthetic test entry', 'notes');
  await waitText('.oc-results', '85.11 mA');
  assert(await entries().first().getAttribute('aria-selected') === 'true', 'selected row');
});

await check('unsaved changes are guarded when opening another entry', async () => {
  await input('U').fill('231');
  await entries().nth(2).click();
  await page.locator('dialog[open]:has-text("Discard changes?")').waitFor();
  await page.click('dialog[open] button:has-text("Cancel")');
  await eventually(async () => await input('U').inputValue() === '231', 'kept');
  await input('U').fill('400');
  await page.waitForFunction(() => document.querySelector('.oc-sb-state')?.innerText === 'Saved');
});

await check('duplicate from the context menu and with Ctrl+D', async () => {
  await entries().first().click({ button: 'right' });
  await page.click('.ou-menu button:has-text("Duplicate")');
  await page.waitForFunction(() => document.querySelectorAll('.oc-entries tbody tr').length === 4);
  assert((await entries().nth(1).innerText()).includes('Heater circuit (copy)'), await entries().nth(1).innerText());
  assert(await page.locator('.oc-name').inputValue() === 'Heater circuit (copy)', 'copy opened');
  await page.keyboard.press('Control+d');
  await page.waitForFunction(() => document.querySelectorAll('.oc-entries tbody tr').length === 5);
});

await check('delete an entry with the Delete key after confirmation', async () => {
  await entries().first().click();
  await page.waitForFunction(() => document.querySelector('.oc-sb-state')?.innerText === 'Saved');
  await entries().nth(2).focus();
  await page.keyboard.press('Delete');
  await page.locator('dialog[open]:has-text("Delete")').waitFor();
  await page.click('dialog[open] .ou-danger, dialog[open] button:has-text("Delete")');
  await page.waitForFunction(() => document.querySelectorAll('.oc-entries tbody tr').length === 4);
});

let pdfPath = '';
await check('PDF export of the whole project contains every step', async () => {
  await page.keyboard.press('Control+e');
  await page.locator('dialog[open].oc-export').waitFor();
  await page.click('dialog[open] input[name="scope"] >> nth=0');
  await page.waitForFunction(() => document.querySelector('.oc-export-path')?.value.endsWith('Workshop.pdf'));
  pdfPath = await page.locator('.oc-export-path').inputValue();
  assert(pdfPath.startsWith(exportDir) && pdfPath.endsWith('Workshop.pdf'), pdfPath);
  await page.click('.oc-do-export');
  await page.locator('.ou-toast:has-text("PDF exported")').waitFor();
  const b = readFileSync(pdfPath);
  assert(b.subarray(0, 5).toString() === '%PDF-', 'pdf header');
  const pages = (b.toString('latin1').match(/\/Type\s*\/Page[^s]/g) ?? []).length;
  assert(pages >= 5, `pages ${pages}`);
  const txt = pdfText(pdfPath);
  if (txt === null) console.log('     pdftotext not installed: PDF text not verified here (covered by the Rust integration tests)');
  else {
    for (const s of ['Workshop', 'Heater circuit', 'R = 4.7 kΩ = 4,700 Ω', 'I = U / R', '85.11 mA', 'Voltage drop', 'does not check compliance with NIN']) assert(txt.includes(s.replace(/\s+/g, '')), `missing "${s}"`);
  }
});

await check('exporting to an existing file asks before replacing it', async () => {
  await page.keyboard.press('Control+e');
  await page.locator('dialog[open].oc-export').waitFor();
  await page.click('dialog[open] input[name="scope"] >> nth=0');
  await page.waitForFunction(() => document.querySelector('.oc-export-path')?.value.endsWith('Workshop.pdf'));
  await page.locator('.oc-export-path').fill(pdfPath);
  await page.click('.oc-do-export');
  await page.locator('dialog[open]:has-text("Replace file?")').waitFor();
  await page.click('dialog[open] button:has-text("Replace")');
  await page.locator('.ou-toast:has-text("PDF exported")').nth(0).waitFor();
  await page.waitForFunction(() => !document.querySelector('dialog[open]'));
});

await check('single-calculation PDF in German', async () => {
  await entries().first().click();
  await page.locator('.oc-form h2:has-text("Ohm")').waitFor();
  await page.keyboard.press('Control+e');
  await page.locator('dialog[open].oc-export').waitFor();
  assert(await page.locator('dialog[open] input[name="scope"] >> nth=1').isChecked(), 'entry scope preselected');
  await page.selectOption('dialog[open] select[aria-label="Language of the PDF"]', 'de');
  await page.waitForFunction(() => document.querySelector('.oc-export-path')?.value.endsWith('Workshop - Heater circuit.pdf'));
  const p = await page.locator('.oc-export-path').inputValue();
  await page.click('.oc-do-export');
  await page.waitForFunction(() => !document.querySelector('dialog[open]'));
  assert(existsSync(p), 'exported');
  const txt = pdfText(p);
  if (txt !== null) for (const s of ['Gegebene Werte', 'Rechenweg', '4’700 Ω', '85.11 mA', 'Seite 1 von 1']) assert(txt.includes(s.replace(/\s+/g, '')), `missing "${s}"`);
});

await check('keyboard: Alt+arrows move through the catalogue, F1 lists shortcuts', async () => {
  await page.locator('.oc-result').click({ position: { x: 5, y: 5 } });
  await pick('frequency');
  await page.keyboard.press('Alt+ArrowDown');
  await page.locator('.oc-form h2:has-text("Single-phase AC power")').waitFor();
  await page.keyboard.press('Alt+ArrowUp');
  await page.locator('.oc-form h2:has-text("Frequency")').waitFor();
  await page.keyboard.press('F1');
  let h;
  await eventually(async () => { h = await page.locator('dialog[open].oc-help').innerText(); return h.includes('Ctrl+S') && h.includes('Ctrl+E') && h.includes('Alt+↑'); }, async () => h);
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+Shift+b');
  await eventually(async () => await page.locator('.oc-project').count() === 0, 'panel hidden');
  await page.keyboard.press('Control+Shift+b');
  await page.locator('.oc-project').waitFor();
});

await check('project and entries are restored after a reload', async () => {
  await page.reload();
  await page.locator('.oc-entries tbody tr').first().waitFor();
  assert(await entries().count() === 4, 'entries');
  assert((await status()).includes('Project: Workshop'), await status());
});

await check('project notes, rename and duplicate', async () => {
  await page.fill('.oc-pnotes textarea', 'Synthetic project notes');
  await page.locator('.oc-pnotes textarea').blur();
  await page.click('button[aria-label="Rename project"]');
  await page.locator('dialog[open] input').fill('Workshop A');
  await page.click('dialog[open] button[type="submit"]');
  await page.waitForFunction(() => document.querySelector('.oc-sb-project')?.innerText.includes('Workshop A'));
  await page.click('button[aria-label="Duplicate project"]');
  await page.click('dialog[open] button[type="submit"]');
  await page.waitForFunction(() => document.querySelector('.oc-sb-project')?.innerText.includes('Workshop A (copy)'));
  assert(await entries().count() === 4, 'entries copied');
  assert(await page.locator('.oc-pnotes textarea').inputValue() === 'Synthetic project notes', 'notes copied');
  assert(readdirSync(join(data, 'projects')).length === 2, 'two files');
});

await entries().first().click();
await page.locator('.oc-results').waitFor().catch(() => {});
if (shots) {
  await page.locator('.ou-toast').first().waitFor({ state: 'detached', timeout: 12000 }).catch(() => {});
  await page.screenshot({ path: join(shots, 'opencalc-light-1280.png') });
}

await check('German: labels, de-CH numbers and dates, decimal comma input', async () => {
  await page.click('button[aria-label="Settings"]');
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.selectOption('dialog[open] select[aria-label="Darstellung"]', 'dark');
  await page.keyboard.press('Escape');
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  await page.locator('.oc-given h3:has-text("Gegebene Werte")').waitFor();
  assert((await page.locator('.oc-conversions').innerText()).includes('R = 4.7 kΩ = 4’700 Ω'), 'de grouping');
  assert((await page.locator('.oc-steps').innerText()).includes('Rechenweg'), 'de steps');
  assert(/\d{2}\.\d{2}\.\d{4}/.test(await entries().first().innerText()), 'de date');
  assert((await page.locator('.oc-disclaimer').innerText()).includes('NIN (SN 411000)'), 'de disclaimer');
  await input('U').fill('230,5');
  await waitText('.oc-results', '49.04 mA');
  await input('U').fill('400');
  await eventually(async () => (await page.locator('.oc-na').innerText()).includes('Leiterdimensionierung'), 'de not-available');
});

for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(200);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    for (const sel of ['.oc-toolbar', '.oc-catalog .ou-panel-body', '.oc-form .ou-panel-body', '.oc-result-scroll', '.oc-project .ou-panel-body', '.ou-statusbar']) {
      const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(o.s <= o.c, `${sel} overflows: ${JSON.stringify(o)}`);
    }
    const tb = await page.locator('.oc-toolbar').evaluate((e) => e.getBoundingClientRect().height);
    assert(tb < 48, `toolbar wraps: ${tb}`);
    if (shots) await page.screenshot({ path: join(shots, `opencalc-dark-${w}.png`) });
  });
}

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
