import { mkdtempSync, existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as sleep } from 'node:timers/promises';

const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? process.env.OPENSEARCH_APP ?? resolve(here, '../../target/debug/opensearch-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();

const dir = mkdtempSync(join(tmpdir(), 'opensearch-native-'));
const tree = join(dir, 'tree');
const put = (rel, body = 'x') => { const p = join(tree, rel); mkdirSync(join(p, '..'), { recursive: true }); writeFileSync(p, body); };
put('Finance/Invoice 0042.pdf');
put('Finance/Invoice 0043.pdf');
put('Projects/notes.md', 'Meeting notes');
for (let i = 0; i < 200; i++) put(`Archive/log-${String(i).padStart(4, '0')}.txt`);

const driver = await startDriver({ env: { OPENSEARCH_DATA: join(dir, 'data') } });
const s = await openSession(driver, appBin);
const rows = () => s.exec("return [...document.querySelectorAll('.os-body .os-row .os-name span')].map(e => e.innerText)");
const waitRows = async (pred, ms = 15000) => {
  for (const end = Date.now() + ms; Date.now() < end;) { const r = await rows(); if (pred(r)) return r; await sleep(150); }
  throw new Error(`rows: ${(await rows()).join(', ')}`);
};

await check('native window indexes a folder through Tauri IPC', async () => {
  await s.find('.ou-empty', 20000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  await (await s.find('input[aria-label="Folder path"]')).type(tree);
  await (await s.findText('.os-add button', 'Add')).click();
  await s.findText('.ou-toast', 'Index updated', 30000);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('search finds files by name', async () => {
  await (await s.find('.os-query input')).type('invoice');
  const r = await waitRows((r) => r.length === 2);
  assert(r.every((n) => n.startsWith('Invoice')), r.join());
  const [sw, cw] = await s.exec("const b = document.querySelector('.os-body'); return [b.scrollWidth, b.clientWidth]");
  assert(sw <= cw, `results overflow horizontally: ${sw} > ${cw}`);
});

if (shots) await s.screenshot(join(shots, `opensearch-native-${process.platform === 'win32' ? 'windows' : 'linux'}-webdriver.png`));

await check('the native watcher picks up a new file', async () => {
  await s.findText('.os-watch', 'Watching', 15000);
  put('Finance/Invoice 0044.pdf');
  const r = await waitRows((r) => r.length === 3, 20000);
  assert(r.includes('Invoice 0044.pdf'), r.join());
});

if (shots && process.env.DISPLAY) screenGrab(join(shots, 'opensearch-native-linux-xvfb.png'));

await s.close();
driver.stop();
process.exit(done() ? 0 : 1);
