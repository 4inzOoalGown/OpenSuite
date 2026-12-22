import { existsSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { makeLibrary, snapshot, SUPPORTED } from './fixture.mjs';

const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openasset-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openasset-native-'));
const lib = join(dir, 'Library');
const data = join(dir, 'data');
makeLibrary(lib);
const before = snapshot(lib);

const driver = await startDriver({ port: 4542, env: { OPENASSET_DATA: data } });
let s = await openSession(driver, appBin);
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
const typeInto = async (css, value) => {
  const e = await s.find(css);
  await e.clear().catch(() => null);
  await e.type(value);
  const got = await s.exec(`return document.querySelector(${JSON.stringify(css)}).value`);
  if (got !== value) {
    console.log(`     typing gave ${JSON.stringify(got)}; value set through the input event instead`);
    await setValue(css, value);
  }
};
const clickTile = (name) => s.exec(`const t = [...document.querySelectorAll('.oa-tile')].find((x) => x.querySelector('.oa-tname')?.textContent === ${JSON.stringify(name)}); t?.click(); return !!t`);
const waitInspector = (name) => waitFor(`return document.querySelector('[data-testid="inspector"] .oa-ihead b')?.textContent === ${JSON.stringify(name)}`);
const countIs = (n) => waitFor(`return document.querySelector('[data-testid="count"]')?.textContent.startsWith('${n} asset')`);
const navClick = (label) => s.exec(`const b = [...document.querySelectorAll('.ou-nav > button')].find((x) => x.innerText.startsWith(${JSON.stringify(label)})); b?.click(); return !!b`);

await check('native window starts with Tauri IPC and an empty catalogue', async () => {
  await s.find('.oa-toolbar', 30000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('openasset.lang', 'en'); localStorage.setItem('openasset.theme', 'light'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor("return !!document.querySelector('[data-testid=\"empty-libraries\"]')");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
  await waitFor("return document.querySelector('.oa-sb-path')?.textContent.includes('openasset-native-')");
});

await check('add library folder and wait until indexing is finished in the status bar', async () => {
  await (await s.find('.oa-toolbar button[aria-label="Add folder"]')).click();
  await s.find('dialog[open][data-dialog="add-folder"]');
  await typeInto('[data-testid="folder-path"]', lib);
  await (await s.find('dialog[open] button[type="submit"]')).click();
  await waitFor("return document.querySelector('[data-testid=\"sb-scan\"]')?.textContent.startsWith('Indexing finished')", 60000);
  const sb = (await text('[data-testid="sb-scan"]')).trim();
  console.log(`     status: ${sb}`);
  assert(sb === `Indexing finished: ${SUPPORTED} new, 0 changed, 0 missing, 3 problems`, sb);
  await countIs(SUPPORTED);
});

await check('search finds an asset by name', async () => {
  await typeInto('input[aria-label="Search"]', 'harbour');
  await (await s.find('input[aria-label="Search"]')).type('\uE007');
  await countIs(2);
  await setValue('input[aria-label="Search"]', '');
  await countIs(SUPPORTED);
});

await check('tag an asset through the inspector', async () => {
  assert(await clickTile('panorama.png'), 'tile');
  await waitInspector('panorama.png');
  await typeInto('[data-testid="tag-input"]', 'skyline');
  await (await s.find('[data-testid="tag-input"]')).type('\uE007');
  await waitFor("return [...document.querySelectorAll('.oa-tagnav')].some((b) => b.innerText.includes('skyline'))");
});

await check('the tag persists after the app is restarted', async () => {
  await s.close();
  s = await openSession(driver, appBin);
  await s.find('.oa-toolbar', 30000);
  await countIs(SUPPORTED);
  await waitFor("return [...document.querySelectorAll('.oa-tagnav')].some((b) => b.innerText.includes('skyline'))");
  assert(await clickTile('panorama.png'), 'tile');
  await waitInspector('panorama.png');
  assert((await text('[data-testid="inspector"] .oa-tagedit')).includes('skyline'), 'tag in inspector');
  assert((await text('[data-testid="sb-scan"]')).startsWith('Last scan'), await text('[data-testid="sb-scan"]'));
});

await check('open the duplicate group and verify the content hash', async () => {
  assert(await navClick('Duplicates'), 'nav');
  await waitFor("return document.querySelectorAll('.oa-dups tbody tr').length === 1");
  await s.exec("document.querySelector('.oa-dups tbody tr').click(); return null");
  await countIs(2);
  await (await s.find('[data-testid="verify"]')).click();
  await waitFor("return document.querySelector('[data-testid=\"verify-result\"]')?.textContent.startsWith('All 2 files are identical')");
  await waitInspector('harbour copy.png');
  await waitFor("return !!document.querySelector('[data-testid=\"inspector\"] .oa-imgbox img')?.complete");
});

await check('library files were not modified', async () => {
  assert(JSON.stringify(snapshot(lib)) === JSON.stringify(before), 'library files changed');
});

if (shots) await s.screenshot(join(shots, `openasset-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openasset-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
