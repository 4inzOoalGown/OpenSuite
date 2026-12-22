import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openschema-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openschema-native-'));
const file = join(dir, 'native.oschema');
process.env.OPENSCHEMA_DATA = join(dir, 'data');
const driver = await startDriver({ port: 4560 });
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
const statusHas = (x, timeout) => waitFor(`return (document.querySelector('.os-status')?.innerText ?? '').includes(${JSON.stringify(x)})`, timeout);
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
const menu = async (id, label) => {
  await s.exec(`document.querySelector('[data-menu="${id}"]').click(); return null`);
  await waitFor(`return !!document.querySelector('.ou-menu')`);
  await s.exec(`const b = [...document.querySelectorAll('.ou-menu [role="menuitem"]')].find((x) => x.innerText.includes(${JSON.stringify(label)})); b.click(); return !!b`);
};
const pathDialog = async (kind, p) => {
  await waitFor(`return !!document.querySelector('dialog[open][data-dialog="path-${kind}"]')`);
  await setValue(`dialog[open] [data-testid="path-input"]`, p);
  await s.exec(`document.querySelector('dialog[open] button[type="submit"]').click(); return null`);
  await waitFor(`return !document.querySelector('dialog[open]')`);
};

await check('native window starts with Tauri IPC and an empty project', async () => {
  await s.find('.os-toolbar', 30000);
  await s.exec('window.__reloading = 1; localStorage.clear(); setTimeout(() => location.reload(), 0); return null');
  await waitForReload();
  await statusHas('0 symbols · 0 wires', 60000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  assert((await text('.os-status')).includes('Desktop'), await text('.os-status'));
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('sample project is analysed by the native core', async () => {
  await menu('file', 'Open sample project');
  await statusHas('36 symbols · 35 wires · 17 potentials · 9 devices');
  await statusHas('0 errors · 0 warnings');
  await statusHas('29 of 29 wires numbered');
});

await check('wire numbers are removed and assigned again through the native command', async () => {
  await menu('project', 'Remove wire numbers');
  await statusHas('0 of 29 wires numbered');
  await s.exec(`document.querySelector('[data-action="number"]').click(); return null`);
  await waitFor(`return !!document.querySelector('dialog[open][data-dialog="number"]')`);
  await s.exec(`document.querySelector('dialog[open] button[type="submit"]').click(); return null`);
  await statusHas('29 of 29 wires numbered');
});

await check('project is saved atomically with a backup and opened again', async () => {
  await menu('file', 'Save as');
  await pathDialog('save', file);
  await waitFor(`return document.querySelector('.os-doc')?.innerText.startsWith('native.oschema')`);
  assert(JSON.parse(readFileSync(file, 'utf8')).pages.length === 5, 'saved project');
  await menu('file', 'Save');
  const end = Date.now() + 10000;
  while (!existsSync(`${file}.bak`) && Date.now() < end) await new Promise((r) => setTimeout(r, 200));
  assert(existsSync(`${file}.bak`), 'backup written');
  await menu('file', 'New project');
  await statusHas('0 symbols');
  await menu('file', 'Open…');
  await pathDialog('open', file);
  await statusHas('36 symbols');
});

await check('PDF and DXF are exported through the native commands', async () => {
  const pdf = join(dir, 'native.pdf');
  await s.exec(`document.querySelector('[data-action="pdf"]').click(); return null`);
  await pathDialog('pdf', pdf);
  await waitFor(`return [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes('PDF with 5 pages written'))`);
  assert(readFileSync(pdf).subarray(0, 8).toString() === '%PDF-1.4', 'pdf header');
  const out = join(dir, 'dxf');
  mkdirSync(out);
  await s.exec(`document.querySelector('[data-action="dxf"]').click(); return null`);
  await pathDialog('dxf', out);
  await waitFor(`return [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes('5 DXF files written'))`);
  const files = readdirSync(out);
  assert(files.length === 5 && files.every((f) => readFileSync(join(out, f), 'latin1').includes('AC1009')), files.join());
});

await check('a check row jumps to the faulty symbol', async () => {
  await s.exec(`document.querySelectorAll('.os-pages [data-page]')[2].click(); return null`);
  await waitFor(`return !!document.querySelector('.os-symbols [data-symbol="coil"]')`);
  await (await s.find('.os-symbols [data-symbol="coil"] .os-hit')).click();
  await waitFor(`return !!document.querySelector('[data-testid="inspector-symbol"]')`);
  await s.exec(`document.querySelector('[aria-label="Delete"]').click(); return null`);
  await waitFor(`return document.querySelectorAll('[data-testid="checks"] tr[data-code="contact_without_main"]').length >= 2`);
  await s.exec(`document.querySelector('[data-testid="checks"] tr[data-code="contact_without_main"]').click(); return null`);
  await waitFor(`return !!document.querySelector('[data-testid="inspector-symbol"]') && !!document.querySelector('.os-flash')`);
  await s.exec(`document.querySelector('[aria-label="Undo"]').click(); return null`);
  await statusHas('0 errors · 0 warnings');
});

await check('blocks are listed, saved and deleted, and a state is frozen through the native core', async () => {
  const click = (css) => s.exec(`const e = document.querySelector(${JSON.stringify(css)}); e.scrollIntoView({ block: 'center' }); e.click(); return true`);
  await click('[data-lib="blocks"]');
  await waitFor(`return document.querySelectorAll('[data-block^="builtin-"]').length === 4`);
  await click('[data-block="builtin-star-delta"]');
  await waitFor(`return (document.querySelector('[data-testid="block-renamed"]')?.innerText ?? '').includes('-K2')`);
  await click('dialog[open] footer button:not([data-action]):not([type="submit"])');
  await waitFor(`return !document.querySelector('dialog[open]')`);
  await click('.os-pages [data-page]');
  await menu('edit', 'Select all');
  await waitFor(`return !!document.querySelector('[data-testid="inspector-multi"]')`);
  await click('[data-action="block-save"]');
  await waitFor(`return !!document.querySelector('dialog[open][data-dialog="block-save"]')`);
  await setValue('dialog[open] input', 'Native block');
  await waitFor(`return !document.querySelector('dialog[open] button[type="submit"]').disabled`);
  await click('dialog[open] button[type="submit"]');
  await waitFor(`return [...document.querySelectorAll('.os-blockname')].some((e) => e.innerText.trim() === 'Native block')`);
  assert(readdirSync(join(dir, 'data', 'blocks')).length === 1, 'one block file');
  await click('[data-block^="block-"]');
  await waitFor(`return !!document.querySelector('dialog[open] [data-action="block-delete"]')`);
  await click('[data-action="block-delete"]');
  await waitFor(`return !!document.querySelector('dialog[open]:not([data-dialog]) .ou-danger')`);
  await click('dialog[open]:not([data-dialog]) .ou-danger');
  await waitFor(`return !document.querySelector('[data-block^="block-"]')`);
  assert(readdirSync(join(dir, 'data', 'blocks')).length === 0, 'block file removed');
  await menu('project', 'Revisions');
  await waitFor(`return !!document.querySelector('dialog[open] [data-action="freeze"]')`);
  await click('[data-action="freeze"]');
  await waitFor(`return !!document.querySelector('[data-revision="A"]')`);
  await click('dialog[open] footer button');
  await waitFor(`return !document.querySelector('dialog[open]')`);
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `openschema-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openschema-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
