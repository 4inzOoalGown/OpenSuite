import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openfps-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openfps-native-'));
const out = join(dir, 'out');
mkdirSync(out);
const capture = join(dir, 'presentmon-2x.csv');
copyFileSync(resolve(here, '../../crates/openfps-core/tests/fixtures/presentmon-2x.csv'), capture);
const data = process.env.OPENFPS_DATA ?? join(dir, 'data');

const driver = await startDriver({ port: 4552, env: { OPENFPS_DATA: data, OPENFPS_SYNTHETIC: '1' } });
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
const setSelect = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('change', { bubbles: true })); return i.value`);
const clickText = (css, label) => s.exec(`const b = [...document.querySelectorAll(${JSON.stringify(css)})].find((x) => x.innerText.includes(${JSON.stringify(label)})); b?.click(); return !!b`);
const click = (css) => s.exec(`const b = document.querySelector(${JSON.stringify(css)}); b?.click(); return !!b`);

await check('native main window starts with Tauri IPC and an empty history', async () => {
  await s.find('.of-toolbar', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('openfps.lang', 'en'); localStorage.setItem('openfps.theme', 'light'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor("return document.querySelector('[data-testid=\"sb-sessions\"]')?.innerText.includes('0 sessions')");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const sb = await text('.ou-statusbar');
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes(data) && sb.includes('Synthetic source enabled'), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('imports a PresentMon CSV through the native command', async () => {
  await click('.of-toolbar button[aria-label="Import"]');
  await s.find('dialog[open][data-dialog="import"]');
  await setValue('[data-testid="import-path"]', capture);
  await clickText('dialog[open] button', 'Check file');
  await waitFor("return document.querySelector('[data-testid=\"import-format\"]')?.innerText.includes('PresentMon 2')");
  await click('[data-testid="import-commit"]');
  await waitFor("return !document.querySelector('dialog[open]') && document.querySelector('.of-details-body .of-dhead')?.innerText.includes('Synthetic Racer.exe')");
  const avg = await text('.of-details-body tr[data-stat="avg_fps"] td.ou-num');
  assert(avg === '121.4', avg);
});

await check('records a timed synthetic benchmark with live telemetry', async () => {
  await clickText('.ou-nav button', 'Live monitor');
  await setSelect('select[aria-label="Frame source"]', 'synthetic');
  await click('[data-testid="capture-start"]');
  await waitFor("return /^\\d+$/.test(document.querySelector('[data-testid=\"live-fps\"]')?.innerText ?? '')", 15000);
  await waitFor("return /%/.test(document.querySelector('tr[data-metric=\"cpu\"] td.ou-num')?.innerText ?? '')", 15000);
  const gpu = await text('tr[data-metric="gpu_util"]');
  console.log(`     gpu row: ${gpu.replace(/\s+/g, ' ')}`);
  await setValue('input[aria-label="Name"]', 'Native timed');
  await click('input[aria-label="Stop after"]');
  await setValue('input[aria-label="Duration"]', '2');
  await click('[data-testid="rec-start"]');
  await waitFor("return document.querySelector('[data-testid=\"last-saved\"]')?.innerText.includes('Native timed')", 20000);
  await click('[data-testid="capture-stop"]');
  await waitFor("return document.querySelector('[data-testid=\"sb-sessions\"]')?.innerText.includes('2 sessions')");
});

await check('the overlay is a separate always-on-top, click-through window', async () => {
  await clickText('.ou-nav button', 'Overlay');
  await waitFor("return !!document.querySelector('[data-testid=\"capture-start\"]')");
  await click('[data-testid="capture-start"]');
  await waitFor("return document.querySelector('[data-testid=\"sb-status\"]')?.innerText.includes('Capturing')");
  await click('[data-testid="overlay-toggle"]');
  await waitFor("return document.querySelector('[data-testid=\"overlay-state\"]')?.innerText.includes('Shown')", 20000);
  const st = await text('[data-testid="overlay-state"]');
  console.log(`     overlay: ${st.replace(/\s+/g, ' ')}`);
  assert(/Click-through\s+yes/i.test(st), st);
  if (os !== 'linux') assert(/Always on top\s+yes/i.test(st), st);
  const labels = await s.exec("return window.__TAURI_INTERNALS__.invoke('plugin:window|get_all_windows').then((w) => w.join(','), (e) => 'error: ' + e)");
  console.log(`     windows: ${labels}`);
  assert(String(labels).split(',').includes('overlay') && String(labels).split(',').includes('main'), labels);
  await clickText('.of-details-body button', 'Move');
  await waitFor("return /Click-through\\s+no/i.test(document.querySelector('[data-testid=\"overlay-state\"]')?.innerText ?? '')");
  await clickText('.of-details-body button', 'Keep this position');
  await waitFor("return /Click-through\\s+yes/i.test(document.querySelector('[data-testid=\"overlay-state\"]')?.innerText ?? '')");
  await waitFor("return document.querySelector('select[aria-label=\"Position\"]')?.value === 'custom'");
  await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
  await new Promise((r) => setTimeout(r, 1500));
  if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openfps-native-linux-xvfb.png'));
});

await check('hiding the overlay closes its window', async () => {
  await click('[data-testid="overlay-toggle"]');
  await waitFor("return document.querySelector('[data-testid=\"overlay-state\"]')?.innerText.includes('Not shown')", 15000);
  await click('[data-testid="capture-stop"]');
});

await check('exports a comparison report through the native command', async () => {
  await clickText('.ou-nav button', 'Compare runs');
  await waitFor("return !!document.querySelector('[data-testid=\"deltas\"] tr[data-delta=\"avg_fps\"]')");
  await click('.of-toolbar button[aria-label="Export"]');
  await s.find('dialog[open][data-dialog="export"]');
  await setValue('[data-testid="export-dir"]', out);
  await click('dialog[open] button[type="submit"]');
  await waitFor("return !document.querySelector('dialog[open]')");
  const f = readdirSync(out).sort();
  assert(f.length === 2 && f[0].endsWith('.html') && f[1].endsWith('.md'), f.join());
  const md = readFileSync(join(out, f[1]), 'utf8');
  assert(md.includes('Native timed') && md.includes('Synthetic Racer.exe'), md.slice(0, 300));
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `openfps-native-${os}-webdriver.png`));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
