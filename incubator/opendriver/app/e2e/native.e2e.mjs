import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const win = process.platform === 'win32';
const exe = win ? '.exe' : '';
const target = process.env.CARGO_TARGET_DIR ?? resolve(here, '../../target');
const appBin = process.env.NATIVE_APP ?? resolve(target, `debug/opendriver-app${exe}`);
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const platform = win ? 'windows' : 'linux';
const { check, assert, done } = harness();

const dir = mkdtempSync(join(tmpdir(), 'opendriver-native-'));
const data = join(dir, 'data');
const driver = await startDriver({ port: 4514, env: { OPENDRIVER_DATA: data } });
const s = await openSession(driver, appBin);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const waitFor = async (script, timeout = 30000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) {
      const ui = await s.exec("return [...document.querySelectorAll('dialog[open], .ou-toast, [role=alert], .ou-statusbar, [data-testid=statusbar]')].map((e) => e.innerText.replace(/\\s+/g, ' ').slice(0, 300)).join(' | ')").catch((e) => String(e));
      console.log(`     ui: ${ui}`);
      throw new Error(`timed out: ${script}`);
    }
    await sleep(200);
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
const rowCount = () => s.exec("return document.querySelectorAll('.od-devtable tbody tr[data-id]').length");
const clickRow = (name) => s.exec(`const r = [...document.querySelectorAll('.od-devtable tbody tr[data-id]')].find((x) => x.innerText.includes(${JSON.stringify(name)})); r.click(); return null`);
const menu = async (top, id) => {
  await s.exec(`const b = [...document.querySelectorAll('.ou-menubar > button')].find((x) => x.innerText.trim() === ${JSON.stringify(top)}); b.dispatchEvent(new MouseEvent('mousedown', { bubbles: true })); return null`);
  await waitFor(`return !!document.querySelector('.ou-menu [data-id="${id}"]')`);
  await s.exec(`document.querySelector('.ou-menu [data-id="${id}"]').click(); return null`);
};

await check('native window starts with Tauri IPC and the read-only statement', async () => {
  await s.find('.ou-statusbar', 30000);
  await s.exec("window.__reloading = 1; localStorage.clear(); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await sleep(500);
  await waitFor("const p = document.querySelector('[data-sb=\"platform\"]')?.innerText ?? ''; return document.querySelector('.ou-statusbar')?.innerText.includes(' devices') && !document.querySelector('.od-sb-spin') && !/: (none|keine)$/.test(p.trim())", 60000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const ro = await text('[data-banner="read-only"]');
  assert(ro.includes('does not install, update, replace or download drivers'), ro);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('the live device inventory of this computer is read through the native commands', async () => {
  const sb = await text('.ou-statusbar');
  const n = await rowCount();
  console.log(`     live: ${n} devices; ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes('Data: this computer'), sb);
  assert(n > 0, 'at least one device');
  if (win) {
    assert(sb.includes('Platform: Windows') && sb.includes('Win32_PnPEntity'), sb);
    await s.exec("document.querySelector('.od-devtable tbody tr[data-id]').click(); return null");
    await waitFor("return !!document.querySelector('.od-insp')");
    const ins = await text('.od-insp');
    assert(ins.includes('Device ID'), ins.slice(0, 300));
  } else {
    assert(sb.includes('Platform: Linux') && sb.includes('Source: /sys'), sb);
    assert(!(await s.exec("return !!document.querySelector('[data-banner=\"fixture\"]')")), 'live data is not labelled as fixture');
  }
  if (shots) await s.screenshot(join(shots, `opendriver-native-${platform}-live.png`));
});

await check('the synthetic Windows example shows problem codes and unsigned drivers', async () => {
  await s.exec("const e = document.querySelector('.od-data select'); e.value = 'example'; e.dispatchEvent(new Event('change', { bubbles: true })); return null");
  await waitFor("return document.querySelector('[data-banner=\"fixture\"]')?.innerText.includes('not read from a real computer')");
  await waitFor("return document.querySelectorAll('.od-devtable tbody tr[data-id]').length === 25");
  await s.exec("document.querySelector('.od-nav button[data-view=\"problem\"]').click(); return null");
  await waitFor("return document.querySelectorAll('.od-devtable tbody tr[data-id]').length === 4");
  await clickRow('Realtek PCIe GbE');
  await waitFor("return document.querySelector('.od-insp')?.innerText.includes('Code 10: This device cannot start.')");
  await s.exec("document.querySelector('.od-nav button[data-view=\"unsigned\"]').click(); return null");
  await waitFor("return document.querySelectorAll('.od-devtable tbody tr[data-id]').length === 1");
  await s.exec("document.querySelector('.od-nav button[data-view=\"problem\"]').click(); return null");
  await clickRow('Realtek PCIe GbE');
  if (shots) await s.screenshot(join(shots, `opendriver-native-${platform}-example.png`));
});

await check('a CSV export is written into the exports folder', async () => {
  await menu('File', 'export-csv');
  await waitFor("return !!document.querySelector('#exp-path')?.value");
  await s.exec("document.querySelector('[data-dialog=\"export\"] footer .ou-primary').click(); return null");
  await waitFor("return !!document.querySelector('.od-export-path')");
  const p = (await text('.od-export-path')).trim();
  assert(p.startsWith(join(data, 'exports')) && existsSync(p), p);
  const csv = readFileSync(p, 'utf8');
  assert(csv.includes('Example Realtek PCIe GbE Family Controller') && csv.split('\r\n').filter(Boolean).length === 26, 'csv content');
  await s.exec("document.querySelector('[data-dialog=\"export\"] footer .ou-primary').click(); return null");
  assert(readdirSync(join(data, 'exports')).length === 1, 'one export');
});

await check('a snapshot is saved and compared, and this computer is shown', async () => {
  await s.exec("document.querySelector('.od-nav button[data-page=\"changes\"]').click(); return null");
  await waitFor("return !!document.querySelector('[data-empty=\"snapshots\"]')");
  await s.exec("document.querySelector('[data-act=\"save-snapshot\"]').click(); return null");
  await waitFor("return document.querySelector('.od-changetable')?.innerText.includes('No differences.')");
  const stores = readdirSync(join(data, 'snapshots'));
  assert(stores.includes('example') && stores.includes('live'), `example by hand, this computer automatically: ${stores}`);
  assert(readdirSync(join(data, 'snapshots', 'live')).length === 1, 'one automatic snapshot of this computer');
  await s.exec("document.querySelector('.od-nav button[data-page=\"computer\"]').click(); return null");
  await waitFor("return document.querySelector('.od-support')?.innerText.includes('ExampleBook 15 7530')");
  if (shots) await s.screenshot(join(shots, `opendriver-native-${platform}-computer.png`));
  await s.exec("document.querySelector('.od-nav button[data-view=\"problem\"]').click(); return null");
  await waitFor("return document.querySelectorAll('.od-devtable tbody tr[data-id]').length === 4");
  await clickRow('Realtek PCIe GbE');
});

await check('German texts in the native window', async () => {
  await menu('View', 'lang-de');
  await waitFor("return document.querySelector('.ou-statusbar')?.innerText.includes('Plattform: Windows')");
  await waitFor("return document.querySelector('.od-insp')?.innerText.includes('Das Gerät kann nicht gestartet werden.')");
  await menu('Ansicht', 'lang-en');
});

if (shots) await s.screenshot(join(shots, `opendriver-native-${platform}-webdriver.png`));
if (shots && !win && process.env.DISPLAY) screenGrab(join(shots, 'opendriver-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
