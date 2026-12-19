import { mkdtempSync, existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/opencable-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const ifcFixture = resolve(here, '../../crates/opencable-core/tests/fixtures/sample-mm.ifc');
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'opencable-native-'));
const out = join(dir, 'out');
mkdirSync(out);
const data = process.env.OPENCABLE_DATA ?? join(dir, 'data');

const driver = await startDriver({ port: 4562, env: { OPENCABLE_DATA: data } });
const s = await openSession(driver, appBin);
const waitFor = async (script, timeout = 30000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) {
      const ui = await s.exec("const t = document.querySelector('.oc-main table'); return JSON.stringify({ view: document.querySelector('.oc-main')?.dataset.view, table: t?.className, rows: [...(t?.querySelectorAll('tbody tr[data-key]') ?? [])].slice(0, 5).map((r) => r.dataset.key), wrap: t?.parentElement?.clientHeight, size: [innerWidth, innerHeight], alert: document.querySelector('[role=alert], .ou-toast')?.innerText })").catch((e) => String(e));
      throw new Error(`timed out: ${script} ui: ${ui}`);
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
const waitFile = async (p, timeout = 20000) => {
  const end = Date.now() + timeout;
  while (!existsSync(p)) {
    if (Date.now() > end) throw new Error(`file not written: ${p}`);
    await new Promise((r) => setTimeout(r, 200));
  }
};
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const click = (css) => s.exec(`const e = document.querySelector(${JSON.stringify(css)}); if (e) e.click(); return !!e`);
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  const proto = i instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event(i instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true })); return i.value`);
const sbHas = (x) => waitFor(`return document.querySelector('.ou-statusbar')?.innerText.includes(${JSON.stringify(x)})`);
const openDialog = async (label, id) => {
  assert(await click(`.oc-toolbar button[aria-label="${label}"], .oc-toolbar button[title^="${label}"]`), `button ${label}`);
  await waitFor(`return !!document.querySelector('dialog[open][data-dialog="${id}"]')`);
};
const submit = () => click('dialog[open] button[type="submit"]');

await check('native window starts with Tauri IPC and an empty project', async () => {
  await s.find('.oc-toolbar', 30000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('opencable.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await s.find('.ou-statusbar', 30000);
  await sbHas('0 cables, 0 routed');
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('sample project is created and routed by the native core', async () => {
  await openDialog('New project', 'new');
  await click('[data-testid="with-sample"]');
  await waitFor("return document.querySelector('[data-testid=\"with-sample\"]').checked");
  await submit();
  await sbHas('48 cables, 47 routed');
  await waitFor("return document.querySelectorAll('[data-seg]').length === 13");
  console.log(`     status: ${(await text('.ou-statusbar')).replace(/\s+/g, ' ')}`);
});

await check('selecting a cable shows its route on the plan', async () => {
  await click('.ou-nav button[data-view="cables"]');
  await waitFor("return document.querySelectorAll('.oc-cables tbody tr[data-key]').length > 0");
  await waitFor(`const w = document.querySelector('.oc-cables');
    if (w.querySelector('tr[data-key="W1"]')) return true;
    w.scrollTop = w.scrollTop + w.clientHeight / 2 >= w.scrollHeight - w.clientHeight ? 0 : w.scrollTop + w.clientHeight / 2;
    w.dispatchEvent(new Event('scroll'));
    return false;`);
  await click('.oc-cables tr[data-key="W1"]');
  await waitFor("return document.querySelector('.oc-inspector')?.innerText.includes('Total length')");
  await s.exec("[...document.querySelectorAll('.oc-inspector button')].find((b) => b.innerText.includes('Show on plan')).click(); return null");
  await waitFor("return !!document.querySelector('.oc-route[data-route=\"W1\"] polyline')");
});

await check('project is saved through the native command with a backup on the second save', async () => {
  const path = join(out, 'native.json');
  await openDialog('Save as', 'saveas');
  await setValue('[data-testid="save-path"]', path);
  await submit();
  await waitFile(path);
  assert(JSON.parse(readFileSync(path, 'utf8')).cables.length === 48, 'saved project');
  await waitFor(`return !document.querySelector('.oc-dirty') && document.querySelector('.oc-sb-path')?.title === ${JSON.stringify(path)} && !document.querySelector('dialog[open]')`);
  await click('.oc-toolbar button[aria-label="Save"]');
  await waitFile(`${path}.bak`);
});

await check('XLSX export through the native command', async () => {
  const path = join(out, 'native.xlsx');
  await openDialog('Export', 'export');
  await setValue('[data-testid="export-kind"]', 'xlsx');
  await setValue('[data-testid="export-path"]', path);
  await submit();
  await waitFile(path);
  await waitFor("return !document.querySelector('dialog[open]')");
  const b = readFileSync(path);
  assert(b[0] === 0x50 && b[1] === 0x4b && b.length > 2000, `xlsx ${b.length}`);
});

await check('IFC import through the native command', async () => {
  await openDialog('New project', 'new');
  await submit();
  await sbHas('0 cables');
  await openDialog('Import IFC', 'ifc');
  await setValue('[data-testid="ifc-path"]', ifcFixture);
  await submit();
  await waitFor("return !!document.querySelector('[data-testid=\"ifc-preview\"]')");
  assert((await text('[data-testid="ifc-segments"]')).startsWith('3'), await text('[data-testid="ifc-segments"]'));
  await submit();
  await waitFor("return document.querySelectorAll('.oc-segments tbody tr[data-key]').length === 4");
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
await click('.ou-nav button[data-view="plan"]');
await new Promise((r) => setTimeout(r, 300));
if (shots) await s.screenshot(join(shots, `opencable-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'opencable-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
