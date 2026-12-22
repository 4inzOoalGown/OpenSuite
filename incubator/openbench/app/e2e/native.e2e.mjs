import { mkdtempSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? process.env.OPENBENCH_APP ?? resolve(here, '../../target/debug/openbench-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();

const dir = mkdtempSync(join(tmpdir(), 'openbench-native-'));
const disk = join(dir, 'disk');
mkdirSync(disk);
const data = process.env.OPENBENCH_DATA ?? join(dir, 'data');
const TAB = '';
const os = process.platform === 'win32' ? 'windows' : 'linux';

const driver = await startDriver({ port: 4502, env: { OPENBENCH_DATA: data } });
const s = await openSession(driver, appBin);
const sel = (label) => `.ob-inspector input[aria-label="${label}"]`;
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
const setField = async (label, value) => {
  const f = await s.find(sel(label));
  await f.click();
  await s.exec('document.querySelector(arguments[0]).select(); return null', [sel(label)]);
  await f.type(`${value}${TAB}`);
  await waitFor(`return document.querySelector(${JSON.stringify(sel(label))}).value === ${JSON.stringify(String(value))}`, 5000);
};
const tick = async (id) => {
  const css = `.ob-tests tr[data-id="${id}"] input[type="checkbox"]`;
  const box = await s.find(css);
  await s.exec("document.querySelector(arguments[0]).scrollIntoView({ block: 'center', behavior: 'instant' }); return null", [css]);
  await box.click();
};
const nav = async (view) => (await s.find(`.ob-nav button[data-view="${view}"]`)).click();
const results = () => (existsSync(join(data, 'results')) ? readdirSync(join(data, 'results')) : []);

await check('native window starts with Tauri IPC, inventory and 25 tests', async () => {
  await s.find('.ob-tests', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('openbench.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await s.find('.ob-tests tr[data-id]', 20000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  assert(await s.count('.ob-tests tr[data-id]') === 25, 'rows');
  await waitFor("return document.querySelector('.ou-statusbar').innerText.includes('threads')");
  const sb = await s.exec("return document.querySelector('.ou-statusbar').innerText");
  assert(sb.includes('Methodology 1.1') && sb.includes('CPU temp.:'), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
});

await check('a raw device is refused through the native command', async () => {
  await setField('Folder', process.platform === 'win32' ? '\\\\.\\PhysicalDrive0' : '/dev');
  await waitFor("return !!document.querySelector('.ob-inspector .ob-msg')");
  const m = await s.exec("return document.querySelector('.ob-inspector .ob-msg').innerText");
  assert(m.includes('never opens raw devices'), m);
});

await check('a short run through Tauri IPC stores the result and deletes the test file', async () => {
  await setField('Folder', disk);
  await waitFor("return document.querySelector('.ob-inspector .ob-props')?.innerText.includes('I/O mode')");
  await (await s.findText('.ob-inspector button', 'Customise')).click();
  await setField('Repetitions', 2);
  await setField('Memory buffer', 16);
  await setField('Test file size', 16);
  await setField('Random I/O duration', 0.3);
  await (await s.findText('.ob-head button', 'None')).click();
  for (const id of ['cpu.integer.single', 'cpu.blake3.multi', 'memory.latency', 'storage.seq_write', 'storage.rand_read']) await tick(id);
  await (await s.findText('.ob-toolbar button', 'Start')).click();
  await waitFor("return !!document.querySelector('.ob-pbar')", 10000);
  await waitFor('return document.querySelectorAll(".ob-results tr[data-id]").length === 5', 180000);
  const runs = results();
  assert(runs.length === 1, runs.join());
  const r = JSON.parse(readFileSync(join(data, 'results', runs[0]), 'utf8'));
  assert(r.outcome === 'completed' && r.methodology_version === '1.1' && r.tests.every((t) => t.stats.n === 2), r.outcome);
  assert(r.storage.removed === true && readdirSync(disk).length === 0, `left: ${readdirSync(disk)}`);
  console.log(`     io: ${r.storage.io.mode} (${r.storage.io.method}), build ${r.build}, ${r.tests.length} tests in ${r.duration_ms} ms`);
  await (await s.find('.ob-results tr[data-id="storage.rand_read"] td')).click();
  await waitFor("return !!document.querySelector('.ob-lat')");
});

await check('cancel through the native command stops a storage test and deletes the file', async () => {
  await nav('setup');
  await (await s.findText('.ob-head button', 'None')).click();
  await tick('storage.rand_read');
  await setField('Random I/O duration', 20);
  await (await s.findText('.ob-toolbar button', 'Start')).click();
  await waitFor('return [...document.querySelectorAll(".ob-tests tr[data-id=\'storage.rand_read\'] .ou-badge")].some((b) => b.innerText.includes("Repetition"))', 60000);
  assert(readdirSync(disk).length === 1, `file during run: ${readdirSync(disk)}`);
  await (await s.findText('.ob-toolbar button', 'Cancel')).click();
  await waitFor('return document.querySelector(".ob-head")?.innerText.includes("Cancelled")', 30000);
  assert(readdirSync(disk).length === 0, `left: ${readdirSync(disk)}`);
  assert(results().length === 2, 'cancelled run stored');
});

await check('history lists both runs and opens a comparison', async () => {
  await nav('history');
  await waitFor('return document.querySelectorAll(".ob-history tbody tr").length === 2');
  await (await s.find('.ob-history tbody tr:nth-child(1) td')).click();
  await (await s.findText('.ob-head button', 'Use as base')).click();
  await nav('history');
  await (await s.find('.ob-history tbody tr:nth-child(2) td')).click();
  await (await s.findText('.ob-head button', 'Compare with base')).click();
  await waitFor('return document.querySelectorAll(".ob-compare tbody tr").length === 5');
  await waitFor('return !!document.querySelector(".ob-inspector")?.innerText.includes("at least 3 samples")');
  const w = await s.exec('return [...document.querySelectorAll(".ob-main .ob-msg")].map((e) => e.innerText).join("|")');
  assert(w.includes('Not all runs completed'), w);
  await nav('history');
  await (await s.find('.ob-history tbody tr:nth-child(2) td')).click();
  await (await s.findText('.ob-head button', 'Open')).click();
  await waitFor('return document.querySelectorAll(".ob-results tr[data-id]").length === 5');
  await (await s.find('.ob-results tr[data-id="storage.rand_read"] td')).click();
  await waitFor("return !!document.querySelector('.ob-lat')");
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `openbench-native-${os}-webdriver.png`));
if (shots && process.env.DISPLAY && process.platform === 'linux') screenGrab(join(shots, 'openbench-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
