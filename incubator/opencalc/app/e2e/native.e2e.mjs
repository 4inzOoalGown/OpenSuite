import { mkdtempSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? process.env.OPENCALC_APP ?? resolve(here, '../../target/debug/opencalc-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();

const dir = mkdtempSync(join(tmpdir(), 'opencalc-native-'));
const data = process.env.OPENCALC_DATA ?? join(dir, 'data');
const exportDir = join(dir, 'export');
mkdirSync(exportDir);

const driver = await startDriver({ port: 4508, env: { OPENCALC_DATA: data, OPENCALC_EXPORT_DIR: exportDir } });
const s = await openSession(driver, appBin);
const waitFor = async (script, timeout = 20000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) {
      const ui = await s.exec("return [...document.querySelectorAll('dialog[open], .ou-toast, [role=alert], .ou-statusbar, [data-testid=statusbar]')].map((e) => e.innerText.replace(/\\s+/g, ' ').slice(0, 300)).join(' | ')").catch((e) => String(e));
      console.log(`     ui: ${ui}`);
      throw new Error(`timed out: ${script}`);
    }
    await new Promise((r) => setTimeout(r, 200));
  }
};
const waitForReload = async () => {
  const end = Date.now() + 30000;
  while (await s.exec('return window.__reloading === 1').catch(() => true)) {
    if (Date.now() > end) throw new Error('timed out: page reload');
    await new Promise((r) => setTimeout(r, 100));
  }
};
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const setValue = (css, value) => s.exec(`
  const e = document.querySelector(arguments[0]);
  const proto = e.tagName === 'SELECT' ? HTMLSelectElement.prototype : e.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(e, arguments[1]);
  e.dispatchEvent(new Event(e.tagName === 'SELECT' ? 'change' : 'input', { bubbles: true }));
  return null`, [css, value]);

await check('native window starts with Tauri IPC, the catalogue and the disclaimer', async () => {
  await s.find('.oc-catalog button[data-calc]', 30000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('opencalc.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await s.find('.oc-catalog button[data-calc]', 30000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  assert(await s.count('.oc-catalog button[data-calc]') === 23, 'calculations');
  const d = await text('.oc-disclaimer');
  assert(d.includes('NIN (SN 411000)') && d.includes('qualified person'), d);
  assert((await text('.oc-na')).includes('Cable sizing'), 'not available list');
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('Ohm example is calculated by the native command with all steps', async () => {
  await (await s.find('.oc-catalog button[data-calc="ohm"]')).click();
  await (await s.find('.oc-example')).click();
  await waitFor("return document.querySelector('.oc-results')?.innerText.includes('48.94 mA')");
  assert((await text('.oc-conversions')).includes('R = 4.7 kΩ = 4,700 Ω'), 'conversion');
  const st = await text('.oc-steps');
  assert(st.includes('I = U / R') && st.includes('I = 230 V / 4,700 Ω'), st);
});

await check('a negative resistance is rejected', async () => {
  await setValue('.oc-inputs input[data-key="R"]', '-5');
  await waitFor("return document.querySelector('.oc-inputs input[data-key=\"R\"]').getAttribute('aria-invalid') === 'true'");
  assert(await s.count('.oc-results') === 0, 'no results');
  await setValue('.oc-inputs input[data-key="R"]', '4.7');
  await waitFor("return document.querySelector('.oc-results')?.innerText.includes('48.94 mA')");
});

await check('three-phase voltage drop in a new project is saved to OPENCALC_DATA', async () => {
  await (await s.find('.oc-catalog button[data-calc="vdrop"]')).click();
  await (await s.find('.oc-example')).click();
  await setValue('.oc-inputs select[data-key="system"]', 'three');
  await setValue('.oc-inputs input[data-key="Un"]', '400');
  await waitFor("return document.querySelector('.oc-results')?.innerText.includes('0.7283 %')");
  await setValue('.oc-name', 'Feeder');
  await (await s.find('.oc-save')).click();
  await s.find('dialog[open] input');
  await setValue('dialog[open] input', 'Native project');
  await (await s.find('dialog[open] button[type="submit"]')).click();
  await waitFor("return document.querySelectorAll('.oc-entries tbody tr').length === 1");
  const files = readdirSync(join(data, 'projects'));
  assert(files.length === 1, files.join());
  const p = JSON.parse(readFileSync(join(data, 'projects', files[0]), 'utf8'));
  assert(p.name === 'Native project' && p.entries[0].name === 'Feeder' && p.entries[0].inputs.system === 'three', JSON.stringify(p.entries[0]));
});

await check('PDF export through the native command', async () => {
  await (await s.find('.oc-export-btn')).click();
  await s.find('dialog[open] .oc-export-path');
  await waitFor("return document.querySelector('.oc-export-path').value.endsWith('Native project - Feeder.pdf')");
  const path = await s.exec("return document.querySelector('.oc-export-path').value");
  assert(path.startsWith(exportDir), path);
  await (await s.find('.oc-do-export')).click();
  await waitFor("return !document.querySelector('dialog[open]')");
  const b = readFileSync(path);
  assert(b.subarray(0, 5).toString() === '%PDF-' && b.length > 10000, `pdf ${b.length}`);
  const sb = await text('.ou-statusbar');
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes('Native project') && sb.includes('Saved'), sb);
});

await check('German and dark theme', async () => {
  await (await s.find('button[aria-label="Settings"]')).click();
  await setValue('dialog[open] select[aria-label="Language"]', 'de');
  await waitFor(`return !!document.querySelector('dialog[open] select[aria-label="Darstellung"]')`);
  await setValue('dialog[open] select[aria-label="Darstellung"]', 'dark');
  await waitFor(`return document.querySelector('dialog[open] select[aria-label="Darstellung"]')?.value === 'dark'`);
  await (await s.find('dialog[open] footer button')).click();
  await waitFor("return document.querySelector('.oc-given h3')?.innerText.includes('Gegebene Werte')");
  await waitFor("return document.documentElement.dataset.theme === 'dark'", 10000);
  await waitFor("return (document.querySelector('.oc-conversions')?.innerText ?? '').includes('50 m = 0.05 km')", 10000);
});

if (shots) await s.screenshot(join(shots, `opencalc-native-${process.platform === 'win32' ? 'windows' : 'linux'}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'opencalc-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
