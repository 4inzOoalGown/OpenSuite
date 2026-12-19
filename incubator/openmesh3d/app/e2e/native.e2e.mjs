import { mkdtempSync, existsSync, mkdirSync, readFileSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { writeFixtures } from './fixture.mjs';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openmesh3d-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openmesh3d-native-'));
const models = join(dir, 'models');
const out = join(dir, 'out');
mkdirSync(models);
mkdirSync(out);
const files = writeFixtures(models);
const before = readFileSync(files.holed);
const data = process.env.OPENMESH3D_DATA ?? join(dir, 'data');

const driver = await startDriver({ port: 4574, env: { OPENMESH3D_DATA: data } });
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
const tid = (id) => text(`[data-testid="${id}"]`);
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
const click = (css) => s.exec(`const b = document.querySelector(${JSON.stringify(css)}); b?.click(); return !!b`);
const select = (css, value) => s.exec(`const e = document.querySelector(${JSON.stringify(css)});
  Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(e, ${JSON.stringify(value)});
  e.dispatchEvent(new Event('change', { bubbles: true })); return e.value`);
const idle = () => waitFor("return !document.querySelector('[data-testid=\"sb-busy\"]')", 60000);
const tab = (k) => click(`[role="tab"][data-tab="${k}"]`);
const openFile = async (p) => {
  await click('[data-testid="open"]');
  await s.find('dialog[open][data-dialog="open"]');
  await setValue('[data-testid="open-path"]', p);
  await click('[data-testid="dlg-ok"]');
  await waitFor("return !document.querySelector('dialog[open]')");
};

await check('native window starts with Tauri IPC and an empty workspace', async () => {
  await s.find('.om-toolbar', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('openmesh3d.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor("return document.querySelector('.ou-statusbar')?.innerText.includes('0 objects')");
  await waitFor(`return document.querySelector('.ou-statusbar')?.innerText.includes(${JSON.stringify(data)})`);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const sb = await text('.ou-statusbar');
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes(data), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
  const gl = await s.exec("return document.querySelector('.om-gl-error') ? 'WebGL unavailable' : 'WebGL context created'");
  console.log(`     3D view: ${gl}`);
});

await check('opens a binary STL through the native command and receives the binary mesh buffer', async () => {
  await openFile(files.holed);
  await waitFor("return [...document.querySelectorAll('.om-row')].some((r) => r.innerText.includes('cube-open-top'))");
  await waitFor("return document.querySelector('[data-testid=\"obj-faces\"]')?.innerText === '10'");
  const gl = await s.exec("return !document.querySelector('.om-gl-error')");
  if (gl) await waitFor("return (document.querySelector('[data-testid=\"canvas\"]')?.getAttribute('data-meshes') ?? '').startsWith('1:')");
  else console.log('     mesh buffer not checked: no WebGL viewer');
});

await check('analysis and hole filling through native commands, then undo', async () => {
  await tab('analysis');
  await click('[data-testid="analyze"]');
  await idle();
  await waitFor("return document.querySelector('[data-testid=\"an-holes\"]')?.innerText.startsWith('1')");
  await tab('repair');
  await click('[data-testid="op-fill_holes"]');
  await idle();
  const rep = await tid('change-report');
  assert(rep.includes('1 hole filled'), rep);
  await tab('analysis');
  await click('[data-testid="analyze"]');
  await idle();
  await waitFor("return document.querySelector('[data-testid=\"an-closed\"]')?.innerText.includes('Yes')");
  assert((await tid('an-volume')).startsWith('1,000.00 mm³'), await tid('an-volume'));
  await click('[data-testid="undo"]');
  await idle();
  await tab('object');
  await waitFor("return document.querySelector('[data-testid=\"obj-faces\"]')?.innerText === '10'");
  await click('[data-testid="redo"]');
  await idle();
  await waitFor("return document.querySelector('[data-testid=\"obj-faces\"]')?.innerText === '12'");
});

await check('export 3MF through the native command writes a file and the input stays unchanged', async () => {
  const target = join(out, 'native.3mf');
  await click('[data-testid="export"]');
  await s.find('dialog[open][data-dialog="export"]');
  await select('[data-testid="export-format"]', '3mf');
  await setValue('[data-testid="export-path"]', target);
  await click('[data-testid="dlg-ok"]');
  await waitFor("return !document.querySelector('dialog[open]')");
  assert(existsSync(target) && statSync(target).size > 200, 'file written');
  assert(readFileSync(files.holed).equals(before), 'input unchanged');
  await openFile(target);
  await waitFor("return document.querySelectorAll('.om-row').length === 2");
});

await check('settings switch to German and dark theme', async () => {
  await click('[data-testid="settings"]');
  await s.find('dialog[open][data-dialog="settings"]');
  await select('[data-testid="set-lang"]', 'de');
  await select('[data-testid="set-theme"]', 'dark');
  await waitFor("return document.querySelector('[role=\"tab\"][data-tab=\"analysis\"]')?.innerText.includes('Analyse')");
  await click('dialog[open] footer button');
  await waitFor("return document.documentElement.getAttribute('data-theme') === 'dark'", 10000);
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `openmesh3d-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openmesh3d-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
