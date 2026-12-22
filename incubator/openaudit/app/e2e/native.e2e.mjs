import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openaudit-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openaudit-native-'));
const host = join(dir, 'host');
const out = join(dir, 'out');
mkdirSync(out);
cpSync(resolve(here, '../../crates/openaudit-core/tests/fixtures/hosts/linux-weak'), host, { recursive: true });
const data = process.env.OPENAUDIT_DATA ?? join(dir, 'data');

const driver = await startDriver({ port: 4566, env: { OPENAUDIT_DATA: data, OPENAUDIT_FIXTURE: host } });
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
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
const click = (css) => s.exec(`const b = document.querySelector(${JSON.stringify(css)}); b.click(); return !!b`);

await check('native window starts with Tauri IPC and labels fixture mode', async () => {
  await s.find('.oa-toolbar', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('openaudit.lang', 'en'); localStorage.setItem('openaudit.theme', 'light'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor("return !!document.querySelector('[data-testid=\"fixture-banner\"]')");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const b = await text('[data-testid="fixture-banner"]');
  assert(b.includes('FIXTURE MODE'), b);
  const sb = await text('.ou-statusbar');
  assert(sb.includes(data) && sb.includes('No audit yet'), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('audit runs through the native command and the run is stored', async () => {
  await click('[data-testid="run-audit"]');
  await waitFor("return document.querySelector('[data-testid=\"score\"]')?.textContent === '32'");
  const st = await text('[data-testid="status-counts"]');
  assert(st.includes('Failed') && st.includes('24'), st);
  const runs = readdirSync(join(data, 'runs')).filter((f) => f.endsWith('.json') && !f.includes('summary'));
  assert(runs.length === 1, runs.join(','));
  const run = JSON.parse(readFileSync(join(data, 'runs', runs[0]), 'utf8'));
  assert(run.host.name === 'fixture-linux-01' && run.host.fixture, JSON.stringify(run.host));
});

await check('finding detail shows source and raw value', async () => {
  await click('[data-testid="top-findings"] tr[data-key="OA-L-012"]');
  await waitFor("return document.querySelector('[data-testid=\"finding-detail\"]')?.innerText.includes('/etc/ssh/sshd_config')");
  const raw = await text('[data-testid="raw"]');
  assert(raw.includes('permitrootlogin yes'), raw);
});

await check('report export through the native command', async () => {
  await click('[data-testid="export"]');
  await s.find('dialog[open][data-dialog="export"]');
  await click('dialog[open] input[value="md"]');
  await setValue('[data-testid="export-dir"]', out);
  await click('dialog[open] footer .ou-primary');
  await waitFor("return !document.querySelector('dialog[open]')");
  const f = readdirSync(out);
  assert(f.length === 1 && f[0].endsWith('.md'), f.join());
  const md = readFileSync(join(out, f[0]), 'utf8');
  assert(md.includes('OA-L-012') && md.includes('fixture-linux-01'), md.slice(0, 200));
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `openaudit-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openaudit-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
