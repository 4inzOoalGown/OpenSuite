import { mkdtempSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { gunzipSync } from 'node:zlib';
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

const driver = await startDriver({ port: 4524, env: { OPENRECOVER_DATA: data } });
const s = await openSession(driver, appBin);
const field = (label) => s.find(`.or-toolbar input[aria-label="${label}"]`);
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

await check('native window starts with Tauri IPC and the safety notes', async () => {
  await s.find('.or-tabs', 20000);
  await s.exec('window.__reloading = 1; localStorage.clear(); setTimeout(() => location.reload(), 0); return null');
  await waitForReload();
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
  await waitFor("return !!document.querySelector('.or-sb-outcome') && document.querySelectorAll('.or-results tbody tr').length > 0");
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

await check('search, preview and recovery of one selected file through Tauri IPC', async () => {
  await (await s.find('button.or-scan')).click();
  await waitFor("return !!document.querySelector('.or-selbar') && !!document.querySelector('.or-sb-outcome')");
  assert(readdirSync(out).length === 1, 'the search writes nothing');
  await s.exec("[...document.querySelectorAll('.or-results tbody tr')].find((r) => r.innerText.includes('PNG')).click(); return null");
  await waitFor("return document.querySelector('.or-thumb img')?.naturalWidth === 96 && !!document.querySelector('.or-preview [data-integrity=verified]')");
  await s.exec("document.querySelector('.or-selbar input').click(); return null");
  await waitFor("return document.querySelector('.or-selbar input').checked && !document.querySelector('button.or-recover').disabled");
  await (await s.find('button.or-recover')).click();
  await waitFor("return !!document.querySelector('.or-back')");
  const run = join(out, readdirSync(out).sort().at(-1));
  assert(readdirSync(run).sort().join() === 'manifest.csv,manifest.json,png', readdirSync(run).join());
  const m = JSON.parse(readFileSync(join(run, 'manifest.json'), 'utf8'));
  assert(m.files.length === 1 && m.selection.by_type === true && sha256(readFileSync(join(run, m.files[0].file))) === fx.placed[1].sha256, JSON.stringify(m.selection));
  await s.exec("document.querySelector('.or-back').click(); return null");
  await waitFor("return !!document.querySelector('.or-selbar')");
  await s.exec("document.querySelector('.or-selbar input').click(); return null");
});

const ntfsImg = join(dir, 'gpt-ntfs.img');
writeFileSync(ntfsImg, gunzipSync(readFileSync(join(here, '../../crates/openrecover-core/tests/images/gpt-ntfs.img.gz'))));
const ntfsHash = sha256(readFileSync(ntfsImg));
const fsOut = join(dir, 'fs-out');
mkdirSync(fsOut);

await check('file system view: NTFS analysis and recovery through Tauri IPC', async () => {
  await s.exec("[...document.querySelectorAll('[role=tab]')][1].click(); return null");
  await waitFor("return !!document.querySelector('button.or-analyse')");
  const setField = (label, value) => s.exec(`const i = document.querySelector('.or-toolbar input[aria-label="${label}"]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, ${JSON.stringify(value)});
    i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
  assert(await setField('Image', ntfsImg) === ntfsImg, 'image path');
  assert(await setField('Output', fsOut) === fsOut, 'output path');
  await waitFor("return !document.querySelector('.or-msg') && !document.querySelector('button.or-analyse').disabled");
  await (await s.find('button.or-analyse')).click();
  try {
    await waitFor("return document.querySelectorAll('.or-fs-table tbody tr').length === 6");
  } catch (e) {
    throw new Error(`${e.message}: ${await s.exec("return (document.querySelector('.ou-toast') || document.querySelector('.or-msg') || document.body).innerText.slice(0, 300)")}`);
  }
  const parts = await s.exec("return document.querySelector('.or-parts').innerText");
  assert(parts.includes('#1 NTFS') && parts.includes('OR-NTFS'), parts);
  await s.exec("[...document.querySelectorAll('.or-fs-table tbody tr')].find((r) => r.innerText.includes('frag.txt')).click(); return null");
  await waitFor("return document.querySelector('.or-hex')?.innerText.includes('6e 66 72 61 67')");
  assert(await s.exec("return document.querySelectorAll('.or-runs-table tbody tr').length") === 2, 'two runs');
  await (await s.find('button.or-recover')).click();
  await waitFor("return document.querySelectorAll('.or-fsrun-table tbody tr').length === 1");
  const runs = readdirSync(fsOut);
  assert(runs.length === 1, runs.join());
  const m = JSON.parse(readFileSync(join(fsOut, runs[0], 'manifest.json'), 'utf8'));
  const f = m.files[0];
  assert(f.path === '/frag.txt' && f.confidence === 'high', JSON.stringify(f));
  assert(sha256(readFileSync(join(fsOut, runs[0], f.file))) === 'fb14b35223cedb70262620579f9f2dff4efc6f67f8b22cc33a9e569078027343', 'frag.txt content');
  assert(f.integrity === 'unverified', `integrity ${f.integrity}`);
  assert(await s.exec("return document.querySelector('.or-fsrun-table [data-integrity]').dataset.integrity") === 'unverified', 'integrity shown');
});

const imgDest = join(dir, 'native-copy.img');
await check('imaging through Tauri IPC: devices disabled, copy verified, source unchanged', async () => {
  await s.exec("[...document.querySelectorAll('[role=tab]')][2].click(); return null");
  await waitFor("return !!document.querySelector('.or-img-form')");
  assert(await s.exec("return document.querySelector('.or-img-device input').disabled"), 'device option disabled');
  const lim = await s.exec("return document.querySelector('.or-img-limits').innerText");
  assert(lim.includes('TRIM') && lim.includes('BitLocker'), lim);
  const setInput = (sel, value) => s.exec(`const i = document.querySelector(${JSON.stringify(sel)});
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, ${JSON.stringify(value)});
    i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new FocusEvent('focusout', { bubbles: true })); return i.value`);
  await setInput('#img-src', process.platform === 'win32' ? '\\\\.\\PhysicalDrive0' : '/dev/sda');
  await waitFor("return document.querySelector('.or-img-srcinfo')?.innerText.includes('physical devices is disabled')");
  await setInput('#img-src', fx.path);
  await waitFor("return document.querySelector('.or-img-srcinfo')?.innerText.includes('MiB')");
  await setInput('#img-dest', imgDest);
  await waitFor("return !document.querySelector('button.or-img-start').disabled");
  await (await s.find('button.or-img-start')).click();
  await waitFor("return !!document.querySelector('.or-img-sha')");
  assert(await s.exec("return document.querySelector('.or-img-sha').innerText") === before.hash, 'hash shown');
  assert(sha256(readFileSync(imgDest)) === before.hash, 'image content');
  assert(readFileSync(`${imgDest}.sha256`, 'utf8') === `${before.hash}  native-copy.img\n`, 'hash file');
  const rep = JSON.parse(readFileSync(`${imgDest}.imaging.json`, 'utf8'));
  assert(rep.verified === true && rep.source_unchanged === true && rep.bad.length === 0, JSON.stringify(rep).slice(0, 200));
});

await check('the images were not modified', async () => {
  assert(sha256(readFileSync(fx.path)) === before.hash && statSync(fx.path).mtimeMs === before.mtime, 'changed');
  assert(sha256(readFileSync(ntfsImg)) === ntfsHash, 'ntfs image changed');
});

if (shots) await s.screenshot(join(shots, `openrecover-native-${process.platform === 'win32' ? 'windows' : 'linux'}-webdriver.png`));
if (shots && process.env.DISPLAY) screenGrab(join(shots, 'openrecover-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
