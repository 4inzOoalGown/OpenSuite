import { mkdtempSync, existsSync, mkdirSync, writeFileSync, utimesSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? process.env.OPENCLEAN_APP ?? resolve(here, '../../target/debug/openclean-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openclean-native-'));
const put = (rel, size, age) => {
  const p = join(dir, rel);
  mkdirSync(join(p, '..'), { recursive: true });
  writeFileSync(p, Buffer.alloc(size, 65));
  const t = Date.now() / 1000 - age * 86400;
  utimesSync(p, t, t);
};
put('Temp/old.log', 4000, 10);
put('Temp/session-1/a.tmp', 120_000, 5);
put('Temp/fresh.tmp', 500, 0);
put('Cache/thumbnails/t1.bin', 640_000, 1);
put('Cache/.ssh/id_test', 20, 1);
const temp = join(dir, 'Temp');
const cache = join(dir, 'Cache');

const driver = await startDriver({ env: { OPENCLEAN_DATA: join(dir, 'data') } });
const s = await openSession(driver, appBin);
const { check, assert, done } = harness();
const ENTER = '';
const addTo = async (label, path) => {
  const list = `.oc-list[aria-label="${label}"]`;
  await s.exec(`document.querySelectorAll(${JSON.stringify(list + ' li button')}).forEach(b => b.click())`);
  const input = await s.find(`${list} input`);
  await input.type(path + ENTER);
  await s.findText(`${list} li`, path.split(/[\\/]/).pop());
};
const checked = () => s.exec("return [...document.querySelectorAll('.oc-items tbody input:checked')].map(i => i.getAttribute('aria-label').split(/[\\\\/]/).pop()).sort()");

await check('native window starts without analysing anything', async () => {
  await s.findText('.ou-empty', 'No analysis yet');
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('scope is saved through Tauri IPC', async () => {
  for (const l of ['Search for large files in', 'Search for duplicates in']) await s.exec(`document.querySelectorAll('.oc-list[aria-label="${l}"] li button').forEach(b => b.click())`);
  await addTo('Temporary folders', temp);
  await addTo('Cache folders', cache);
  assert(existsSync(join(dir, 'data')), 'settings written to the data folder');
});

await check('analysis lists temp and cache items and keeps the protected folder out', async () => {
  await (await s.findText('.ou-toolbar button', 'Analyse')).click();
  await s.find('.oc-items tbody tr', 20000);
  const text = await s.exec("return document.querySelector('.oc-items').innerText");
  assert(!text.includes('.ssh'), 'protected folder listed');
  assert(!text.includes('fresh.tmp'), 'fresh file listed');
  const on = await checked();
  assert(on.join() === 'old.log,session-1,thumbnails', on.join());
});

if (shots) await s.screenshot(join(shots, `openclean-native-${process.platform === 'win32' ? 'windows' : 'linux'}-webdriver.png`));

await check('quarantine moves the selection and restore puts it back', async () => {
  await (await s.findText('.ou-toolbar button', 'Move to quarantine')).click();
  await (await s.find('dialog[open].oc-confirm button.ou-primary')).click();
  await s.findText('.ou-toast', 'quarantine: 3', 20000);
  assert(!existsSync(join(temp, 'old.log')) && existsSync(join(dir, 'Cache/.ssh/id_test')), 'moved, protected file untouched');
  await (await s.findText('.oc-nav button', 'Quarantine')).click();
  await (await s.findText('.oc-batches button', 'Restore')).click();
  await s.findText('.ou-toast', 'Restored: 3', 20000);
  assert(existsSync(join(temp, 'old.log')) && existsSync(join(temp, 'session-1/a.tmp')) && existsSync(join(cache, 'thumbnails/t1.bin')), 'restored');
});

if (shots && process.env.DISPLAY) screenGrab(join(shots, 'openclean-native-linux-xvfb.png'));

await s.close();
driver.stop();
process.exit(done() ? 0 : 1);
