import { mkdtempSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { makeRoot, SHORTCUTS, STEAM } from './fixture.mjs';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openlauncher-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openlauncher-native-'));
const root = join(dir, 'root');
const out = join(dir, 'out');
mkdirSync(out);
makeRoot(root);
const data = process.env.OPENLAUNCHER_DATA ?? join(dir, 'data');
const marker = join(dir, 'started.json');
const script = join(here, 'fake-game.mjs');
const steamGames = STEAM.length + SHORTCUTS.length;
const expected = steamGames + (os === 'linux' ? 4 : os === 'windows' ? 2 : 0);

const driver = await startDriver({ port: 4516, env: { OPENLAUNCHER_DATA: data, OPENLAUNCHER_SCAN_ROOT: root } });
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
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  const proto = i instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
const clickText = (css, label) => s.exec(`const b = [...document.querySelectorAll(${JSON.stringify(css)})].find((x) => x.innerText.includes(${JSON.stringify(label)})); b.click(); return !!b`);

await check('native window starts with Tauri IPC and lists the synthetic store games', async () => {
  await s.find('.ol-toolbar', 20000);
  await s.exec('window.__reloading = 1; localStorage.clear(); setTimeout(() => location.reload(), 0); return null');
  await waitForReload();
  await waitFor(`return document.querySelectorAll('.ol-games tbody tr').length === ${expected}`);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const sb = await text('.ou-statusbar');
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes(`${expected} games`) && sb.includes(data), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('store detection through the native command', async () => {
  await clickText('.ou-nav button', 'Store detection');
  await waitFor("return document.querySelectorAll('.ol-stores tbody tr').length === 5");
  const steam = await text('.ol-stores tr[data-store="steam"]');
  assert(steam.includes('Found') && steam.includes(String(steamGames)), steam);
  await s.exec("document.querySelector('.ol-stores tr[data-store=\"steam\"]').click(); return null");
  await waitFor("return document.querySelector('.ol-searched')?.innerText.includes('libraryfolders.vdf')");
  await clickText('.ou-nav button', 'All games');
});

await check('size of an install folder is computed through the native command', async () => {
  await s.exec("[...document.querySelectorAll('.ol-games tbody tr')].find((r) => r.innerText.includes('Pixel Harbor')).click(); return null");
  await waitFor("return document.querySelector('.ol-details-body .ol-dhead')?.innerText.includes('Pixel Harbor')");
  await clickText('.ol-size button', 'Compute');
  await waitFor("return document.querySelector('.ol-size')?.innerText.includes('1,010 B')");
});

await check('a manual entry is confirmed, started, waited for and its play time recorded', async () => {
  await (await s.find('.ol-toolbar button[aria-label="Add game"]')).click();
  await s.find('dialog[open][data-dialog="entry"]');
  await setValue('dialog[open] input[aria-label="Name"]', 'Synthetic Test Game');
  await setValue('[data-testid="entry-program"]', process.execPath);
  await setValue('dialog[open] input[aria-label="Arguments"]', `"${script}" "${marker}" 1500`);
  await setValue('[data-testid="entry-cwd"]', dir);
  await (await s.find('dialog[open] button[type="submit"]')).click();
  await waitFor("return !document.querySelector('dialog[open]') && document.querySelector('.ol-details-body .ol-dhead')?.innerText.includes('Synthetic Test Game')");
  await (await s.find('.ol-details-body button.ol-launch')).click();
  await s.find('dialog[open][data-dialog="launch"]');
  const cmd = await text('[data-testid="confirm-command"]');
  assert(cmd.includes('fake-game.mjs') && cmd.includes('started.json'), cmd);
  assert(!existsSync(marker), 'not started before confirmation');
  await clickText('dialog[open] footer button', 'Start');
  const end = Date.now() + 20000;
  while (!existsSync(marker) && Date.now() < end) await new Promise((r) => setTimeout(r, 200));
  assert(existsSync(marker), 'program ran');
  const m = JSON.parse(readFileSync(marker, 'utf8'));
  assert(m.argv[1] === '1500', JSON.stringify(m.argv));
  await waitFor("return document.querySelector('.ou-statusbar')?.innerText.includes('Running')", 10000);
  await waitFor("return document.querySelector('.ol-sessions tbody tr')?.innerText.includes('< 1 min')", 20000);
  const log = readFileSync(join(data, 'plays.jsonl'), 'utf8').trim().split('\n').map((l) => JSON.parse(l));
  assert(log.length === 2 && log[0].t === 'start' && log[1].t === 'end' && log[1].exit === 0, JSON.stringify(log));
});

await check('library export through the native command', async () => {
  await (await s.find('.ol-toolbar button[aria-label="Export"]')).click();
  await s.find('dialog[open][data-dialog="export"]');
  await setValue('[data-testid="export-dir"]', out);
  await (await s.find('dialog[open] footer .ou-primary')).click();
  await waitFor("return !document.querySelector('dialog[open]')");
  const f = readdirSync(out);
  assert(f.length === 1 && JSON.parse(readFileSync(join(out, f[0]), 'utf8')).entries.length === 1, f.join());
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `openlauncher-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openlauncher-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
