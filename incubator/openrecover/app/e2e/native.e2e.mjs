import { mkdtempSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { makeImage, sha256 } from './fixture.mjs';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? process.env.OPENRECOVER_APP ?? resolve(here, '../../target/debug/openrecover-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();

const dir = mkdtempSync(join(tmpdir(), 'openrecover-native-'));
const out = join(dir, 'out');
mkdirSync(out);
const data = process.env.OPENRECOVER_DATA ?? join(dir, 'data');
const fx = makeImage(dir);
const before = { hash: sha256(readFileSync(fx.path)), mtime: statSync(fx.path).mtimeMs };
const TAB = '';

const driver = await startDriver({ env: { OPENRECOVER_DATA: data } });
const s = await openSession(driver, appBin);
const field = (label) => s.find(`.or-toolbar input[aria-label="${label}"]`);
const waitFor = async (script, timeout = 30000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) throw new Error(`timed out: ${script}`);
    await new Promise((r) => setTimeout(r, 200));
  }
};

await check('native window starts with Tauri IPC and the safety notes', async () => {
  await s.find('.or-intro', 20000);
  await s.exec('localStorage.clear(); location.reload(); return null');
  await new Promise((r) => setTimeout(r, 500));
  await s.find('.or-intro', 20000);
  assert(await s.exec("return document.querySelector('.or-toolbar input').value") === '', 'fresh settings');
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const t = await s.exec("return document.querySelector('.or-safety').innerText");
  assert(t.includes('Make an image first'), t);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('a raw device is refused through the native command', async () => {
  const f = await field('Image');
  await f.type(`${process.platform === 'win32' ? '\\\\.\\PhysicalDrive0' : '/dev/sda'}${TAB}`);
  await waitFor("return !!document.querySelector('.or-msg')");
  const m = await s.exec("return document.querySelector('.or-msg').innerText");
  assert(m.includes('raw device') && m.includes('Make an image first'), m);
  await f.clear();
});

await check('recovery through Tauri IPC writes verified files', async () => {
  await (await field('Image')).type(`${fx.path}${TAB}`);
  await (await field('Output')).type(`${out}${TAB}`);
  await waitFor("return !document.querySelector('.or-msg') && !document.querySelector('.or-action').disabled");
  await (await s.find('button.or-action')).click();
  await waitFor("return document.querySelectorAll('.or-results tbody tr').length > 0");
  const n = await s.exec("return document.querySelectorAll('.or-results tbody tr').length");
  assert(n === fx.placed.length, `rows ${n}`);
  const runs = readdirSync(out);
  assert(runs.length === 1, runs.join());
  const m = JSON.parse(readFileSync(join(out, runs[0], 'manifest.json'), 'utf8'));
  assert(m.files.filter((f) => f.status === 'complete').length === 7, 'seven complete');
  for (const f of m.files) assert(sha256(readFileSync(join(out, runs[0], f.file))) === f.sha256, f.file);
  assert(!readdirSync(join(out, runs[0])).some((x) => x.endsWith('.part')), 'no .part');
  assert(existsSync(join(data, 'history.jsonl')), 'history in OPENRECOVER_DATA');
  const sb = await s.exec("return document.querySelector('.ou-statusbar').innerText");
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes('8 found') && sb.includes('7 complete'), sb);
});

await check('details show the hex preview and the PNG thumbnail', async () => {
  await s.exec("[...document.querySelectorAll('.or-results tbody tr')].find((r) => r.innerText.includes('PNG')).click(); return null");
  await waitFor("return document.querySelector('.or-hex')?.innerText.includes('89 50 4e 47')");
  await waitFor("return document.querySelector('.or-thumb img')?.naturalWidth === 96");
});

await check('the image was not modified', async () => {
  assert(sha256(readFileSync(fx.path)) === before.hash && statSync(fx.path).mtimeMs === before.mtime, 'changed');
});

if (shots) await s.screenshot(join(shots, `openrecover-native-${process.platform === 'win32' ? 'windows' : 'linux'}-webdriver.png`));
if (shots && process.env.DISPLAY) screenGrab(join(shots, 'openrecover-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true });

process.exit(done() ? 0 : 1);
