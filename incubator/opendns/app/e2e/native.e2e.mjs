import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { fakeUpstream, query } from './dns.mjs';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const exe = process.platform === 'win32' ? '.exe' : '';
const target = process.env.CARGO_TARGET_DIR ?? resolve(here, '../../target');
const appBin = process.env.NATIVE_APP ?? resolve(target, `debug/opendns-app${exe}`);
const cliBin = process.env.OPENDNS_BIN ?? resolve(target, `debug/opendns${exe}`);
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
if (!existsSync(cliBin)) throw new Error(`missing ${cliBin}: run "cargo build -p opendns-cli"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';
const PORT = Number(process.env.OPENDNS_NATIVE_PORT ?? 47432);

const dir = mkdtempSync(join(tmpdir(), 'opendns-native-'));
const data = join(dir, 'data');
const listFile = join(dir, 'synthetic-ads.txt');
writeFileSync(listFile, '0.0.0.0 ads.example.test\n');
const cli = (...a) => execFileSync(cliBin, ['--data', data, ...a], { encoding: 'utf8' });
const upstream = await fakeUpstream('192.0.2.7');
cli('listen', '127.0.0.1', String(PORT));
for (const id of JSON.parse(cli('config')).upstreams.map((u) => u.id)) cli('upstream-remove', id);
cli('upstream-add', 'local-test', '--kind', 'udp', '--address', `127.0.0.1:${upstream.port}`, '--name', 'Local test upstream');
cli('list-add', 'synthetic-ads', '--name', 'Synthetic ads', '--file', listFile);
cli('update');
cli('record-add', 'nas.home.arpa', 'a', '192.168.1.10');

const driver = await startDriver({ port: 4550, env: { OPENDNS_DATA: data } });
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
const until = async (fn, timeout = 15000, what = 'condition') => {
  const end = Date.now() + timeout;
  for (;;) {
    try { if (await fn()) return; } catch { /* retry */ }
    if (Date.now() > end) throw new Error(`timed out: ${what}`);
    await new Promise((r) => setTimeout(r, 200));
  }
};
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const click = (css) => s.exec(`const b = document.querySelector(${JSON.stringify(css)}); b?.click(); return !!b`);
const answer = async (name) => (await query(PORT, name)).answers.join(',');

await check('native window starts with Tauri IPC and the service stopped', async () => {
  await s.find('.od-toolbar', 20000);
  await s.exec('window.__reloading = 1; localStorage.clear(); location.hash = "#overview"; setTimeout(() => location.reload(), 0); return null');
  await waitForReload();
  await waitFor("return document.querySelector('[data-testid=\"state\"]')?.innerText === 'Stopped'");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const sb = await text('.ou-statusbar');
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes(data), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('start in the app answers DNS queries on loopback', async () => {
  assert(await click('[data-testid="start"]'), 'start button');
  await waitFor("return document.querySelector('[data-testid=\"state\"]')?.innerText === 'Running in this app'", 20000);
  await until(async () => (await answer('nas.home.arpa')) === '192.168.1.10', 15000, 'local record');
  assert(await answer('www.example.test') === '192.0.2.7', 'forwarded');
  assert(await answer('ads.example.test') === '0.0.0.0', 'blocked');
  assert(upstream.names.includes('www.example.test.'), upstream.names.join());
  const st = JSON.parse(readFileSync(join(data, 'status.json'), 'utf8'));
  assert(st.udp === `127.0.0.1:${PORT}`, JSON.stringify(st.udp));
});

await check('query log and blocking through the native commands', async () => {
  assert(await click('.ou-nav button[data-page="log"]'), 'log page');
  await waitFor("return [...document.querySelectorAll('.od-log tbody tr')].some((r) => r.innerText.includes('www.example.test'))", 15000);
  await s.exec("[...document.querySelectorAll('.od-log tbody tr')].find((r) => r.innerText.includes('www.example.test')).click(); return null");
  assert(await click('.od-details [data-testid="ask-block"]'), 'block button');
  await waitFor("return document.querySelector('[data-testid=\"rule-confirm\"]')?.disabled === false", 10000);
  assert(await click('[data-testid="rule-confirm"]'), 'confirm the preview');
  await until(async () => JSON.parse(cli('config')).rules.block.includes('www.example.test'), 10000, 'rule saved');
  await until(async () => (await answer('www.example.test')) === '0.0.0.0', 15000, 'blocked answer');
  await waitFor("return document.querySelector('[data-testid=\"log-explain\"]')?.innerText.includes('Own rules')", 10000);
  await waitFor("return document.querySelector('.ou-statusbar')?.innerText.includes('queries')");
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `opendns-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'opendns-native-linux-xvfb.png'));

await check('stop in the app closes the port', async () => {
  assert(await click('[data-testid="stop"]'), 'stop button');
  await waitFor("return document.querySelector('.ou-statusbar [data-testid=\"sb-state\"]')?.innerText.includes('Stopped')", 15000);
  let answered = true;
  try { await query(PORT, 'nas.home.arpa'); } catch { answered = false; }
  assert(!answered, 'no answer after stop');
  assert(!existsSync(join(data, 'status.json')), 'status file removed');
});

await s.close();
driver.stop();
upstream.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
