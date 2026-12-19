import { mkdtempSync, existsSync, mkdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startFakes, writeGcode, SLICED } from './fakes.mjs';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openprint-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openprint-native-'));
const data = process.env.OPENPRINT_DATA ?? join(dir, 'data');
const fakes = await startFakes(0.25);
const { urls, control } = fakes;
const cube = writeGcode(dir, 'cube.gcode', SLICED);

const driver = await startDriver({ port: 4556, env: { OPENPRINT_DATA: data, OPENPRINT_NO_KEYCHAIN: '1' } });
const s = await openSession(driver, appBin);
const waitFor = async (script, timeout = 30000) => {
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
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
const clickText = (css, label) => s.exec(`const b = [...document.querySelectorAll(${JSON.stringify(css)})].find((x) => x.innerText.includes(${JSON.stringify(label)})); b.click(); return !!b`);
const rowState = (name) => `return [...document.querySelectorAll('.op-printers tbody tr')].find((r) => r.innerText.includes(${JSON.stringify(name)}))?.querySelector('.op-state')?.getAttribute('data-state')`;

await check('native window starts with Tauri IPC and an empty printer list', async () => {
  await s.find('.op-toolbar', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('openprint.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor("return document.querySelector('.op-tablewrap')?.innerText.includes('No printers yet')");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  await waitFor(`return document.querySelector('.ou-statusbar')?.innerText.includes(${JSON.stringify(data)})`);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('a Moonraker printer is added through the native command and reaches Ready', async () => {
  await (await s.find('.op-toolbar button[aria-label="Add printer"]')).click();
  await s.find('dialog[open][data-dialog="printer"]');
  await setValue('dialog[open] input[aria-label="Name"]', 'Voron Bench');
  await setValue('dialog[open] input[aria-label="Address"]', urls.moonraker);
  await (await s.find('dialog[open] button[type="submit"]')).click();
  await waitFor(`${rowState('Voron Bench')} === 'idle'`);
  await s.exec("[...document.querySelectorAll('.op-printers tbody tr')].find((r) => r.innerText.includes('Voron Bench')).click(); return null");
  await waitFor("return document.querySelector('[data-testid=\"limits\"]')?.innerText.includes('285')");
});

await check('temperature above the confirmation threshold is sent only after confirming', async () => {
  await setValue('tr[data-heater="tool0"] input', '250');
  await clickText('tr[data-heater="tool0"] button', 'Set');
  await s.find('dialog[open]');
  assert((await control('moonraker')).scripts.length === 0, 'nothing sent before confirmation');
  await clickText('dialog[open] button', 'Set temperature');
  const end = Date.now() + 10000;
  while (!(await control('moonraker')).scripts.length && Date.now() < end) await new Promise((r) => setTimeout(r, 200));
  const sc = (await control('moonraker')).scripts;
  assert(sc.join() === 'SET_HEATER_TEMPERATURE HEATER=extruder TARGET=250', sc.join());
});

await check('camera snapshot is shown in the native webview (CSP allows data: images)', async () => {
  await waitFor("return document.querySelector('img[data-testid=\"snapshot\"]')?.naturalWidth === 160");
});

await check('a checked G-code is queued, started after bed-clear confirmation and recorded in history', async () => {
  await (await s.find('.op-toolbar button[aria-label="Add G-code"]')).click();
  await s.find('dialog[open][data-dialog="job"]');
  assert(await s.exec("return [...document.querySelectorAll('dialog[open] button')].some((b) => b.innerText.includes('Browse'))"), 'native file picker offered');
  await setValue('[data-testid="job-path"]', cube);
  await clickText('dialog[open] footer button', 'Check file');
  await waitFor("return document.querySelector('[data-testid=\"check-result\"] .ou-ok')");
  await (await s.find('dialog[open] button[type="submit"]')).click();
  await waitFor("return !document.querySelector('dialog[open]') && document.querySelector('.op-queue tbody tr')");
  await s.exec("document.querySelector('.op-queue tbody tr').click(); return null");
  await clickText('.op-detail-body button', 'Start');
  await s.find('dialog[open][data-dialog="start"]');
  assert(await s.exec("return document.querySelector('[data-testid=\"start-confirm\"]').disabled"), 'start needs bed-clear');
  await (await s.find('[data-testid="bed-clear"]')).click();
  await (await s.find('[data-testid="start-confirm"]')).click();
  await waitFor("return !document.querySelector('dialog[open]')");
  const st = await control('moonraker');
  assert(st.state === 'printing' || st.state === 'finished', st.state);
  await clickText('.ou-nav > button', 'History');
  await waitFor("return document.querySelector('.op-history tbody tr')?.innerText.includes('Finished')", 60000);
  assert((await text('.op-history tbody tr')).includes('cube.gcode'), await text('.op-history tbody tr'));
});

await check('desktop notification command reaches the notification plugin', async () => {
  const r = await s.exec("return window.__TAURI_INTERNALS__.invoke('notify', { title: 'OpenPrint: test', body: 'native e2e' })");
  assert(r === true, JSON.stringify(r));
});

await clickText('.ou-nav > button', 'Printers');
await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `openprint-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openprint-native-linux-xvfb.png'));
await s.close();
driver.stop();
fakes.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
