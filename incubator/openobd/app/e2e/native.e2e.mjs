import { mkdtempSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const exe = process.platform === 'win32' ? '.exe' : '';
const appBin = process.env.NATIVE_APP ?? resolve(here, `../../target/debug/openobd-app${exe}`);
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const cliBin = [process.env.OPENOBD_BIN, join(dirname(appBin), `openobd${exe}`), resolve(here, `../../target/debug/openobd${exe}`)].find((p) => p && existsSync(p));
if (!cliBin) console.log('     note: openobd CLI not found, the TCP and serial simulator checks are skipped');
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openobd-native-'));
const out = join(dir, 'out');
mkdirSync(out);
const data = process.env.OPENOBD_DATA ?? join(dir, 'data');
const sims = [];

function simulate(args) {
  const p = spawn(cliBin, ['simulate', ...args], { stdio: ['pipe', 'pipe', 'inherit'] });
  sims.push(p);
  return new Promise((res, rej) => {
    createInterface({ input: p.stdout }).once('line', (l) => {
      const m = /listening on (\S+)/.exec(l);
      if (m) res(m[1]); else rej(new Error(l));
    });
    p.once('exit', (c) => rej(new Error(`simulate exited with ${c}`)));
  });
}

const driver = await startDriver({ port: 4554, env: { OPENOBD_DATA: data } });
const s = await openSession(driver, appBin);
const waitFor = async (script, timeout = 30000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) {
      const ui = await s.exec("return [...document.querySelectorAll('.ou-toast, [role=alert], [data-testid=statusbar], [data-testid=protocol], [data-testid=connect]')].map((e) => (e.disabled ? '[disabled] ' : '') + e.innerText.replace(/\\s+/g, ' ').slice(0, 300)).join(' | ')").catch((e) => String(e));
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
const click = (css) => s.exec(`const e = document.querySelector(${JSON.stringify(css)}); e.click(); return !!e`);
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  const proto = i instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : i instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event(i instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true })); return i.value`);
const nav = (v) => click(`.ou-nav button[data-view="${v}"]`);
const sb = () => text('[data-testid="statusbar"]');

async function disconnect() {
  await nav('connection');
  if (await s.exec("return !!document.querySelector('[data-testid=\"connect\"]')")) return;
  await s.exec("[...document.querySelectorAll('.ob-section button')].find((b) => b.innerText.includes('Disconnect')).click(); return null");
  await waitFor("return document.querySelector('[data-testid=\"statusbar\"]')?.innerText.includes('Not connected')");
}

await check('native window starts with Tauri IPC, disconnected, with the data folder in the status bar', async () => {
  await s.find('.ob-toolbar', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('openobd.lang', 'en'); localStorage.setItem('openobd.theme', 'light'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor("return document.querySelector('[data-testid=\"statusbar\"]')?.innerText.includes('Not connected')");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const t = await sb();
  assert(t.includes(data), t);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('built-in simulator through the native command: VIN, trouble codes and freeze frame', async () => {
  await setValue('select[aria-label="Connection"]', 'simulator');
  await setValue('select[aria-label="Simulated vehicle"]', 'can11');
  await click('[data-testid="connect"]');
  await waitFor("return document.querySelector('[data-testid=\"protocol\"]')?.innerText.includes('11 bit')");
  await nav('vehicle');
  await waitFor("return /^1X9TSTV0.T5000001$/.test(document.querySelector('[data-testid=\"vin\"]')?.innerText ?? '')");
  await nav('dtcs');
  await waitFor("return document.querySelectorAll('[data-testid=\"dtc-table\"] tbody tr').length === 5");
  assert(await s.exec("return document.querySelector('[data-testid=\"clear-codes\"]').disabled"), 'clearing is off by default');
  await click('tr[data-code="P0133"]');
  await waitFor("return document.querySelector('[data-testid=\"freeze\"]')?.innerText.includes('2,140 rpm')");
});

await check('live data, recording and CSV export through the native commands', async () => {
  await nav('live');
  await click('[data-testid="live-toggle"]');
  await waitFor("return /^[0-9,]+$/.test(document.querySelector('tr[data-ch=\"0C\"] .ob-value')?.textContent ?? '')", 15000);
  await click('[data-testid="record"]');
  await waitFor("return /Recording: ([3-9]|\\d{2,}) rows/.test(document.querySelector('[data-testid=\"statusbar\"]')?.innerText ?? '')", 20000);
  await click('[data-testid="record"]');
  await click('[data-testid="live-toggle"]');
  await nav('logs');
  await waitFor("return document.querySelectorAll('[data-testid=\"log-table\"] tbody tr').length === 1");
  await click('[data-testid="log-table"] tbody tr');
  await waitFor("return !!document.querySelector('[data-testid=\"log-details\"]')");
  await s.exec("[...document.querySelectorAll('[data-testid=\"log-details\"] button')].find((b) => b.innerText.includes('Export CSV')).click(); return null");
  await s.find('dialog[open][data-dialog="export"]');
  await setValue('[data-testid="export-dir"]', out);
  await click('dialog[open] button[type="submit"]');
  await waitFor("return !document.querySelector('dialog[open]')");
  const f = readdirSync(out).filter((x) => x.endsWith('.csv'));
  assert(f.length === 1, readdirSync(out).join());
  const lines = readFileSync(join(out, f[0]), 'utf8').trim().split('\n');
  assert(lines[0].includes('Engine speed [rpm]') && lines.length >= 4, lines[0]);
});

await check('report created and exported as HTML, Markdown and JSON through the native commands', async () => {
  await s.exec("[...document.querySelectorAll('.ob-toolbar button')].find((b) => b.innerText.includes('Create report') || b.title === 'Create report').click(); return null");
  await s.find('dialog[open][data-dialog="report"]');
  await setValue('textarea[aria-label="Notes"]', 'Native synthetic note');
  await click('dialog[open] button[type="submit"]');
  await waitFor("return document.querySelector('[data-testid=\"report-details\"]')?.innerText.includes('Native synthetic note')", 20000);
  await s.exec("[...document.querySelectorAll('[data-testid=\"report-details\"] button')].find((b) => b.innerText.includes('Export')).click(); return null");
  await s.find('dialog[open][data-dialog="export"]');
  await setValue('[data-testid="export-dir"]', out);
  await click('dialog[open] button[type="submit"]');
  await waitFor("return !document.querySelector('dialog[open]')");
  const f = readdirSync(out).filter((x) => x.startsWith('openobd-report'));
  assert(f.length === 3, f.join());
  assert(readFileSync(join(out, f.find((x) => x.endsWith('.html'))), 'utf8').includes('SIMULATOR'), 'html labels the simulator');
});

if (cliBin) await check('Wi-Fi path: TCP loopback simulator is read as an external adapter marked not verified', async () => {
  const addr = await simulate(['--scenario', 'can29', '--tcp', '127.0.0.1:0']);
  await disconnect();
  await setValue('select[aria-label="Connection"]', 'tcp');
  await setValue('input[aria-label="Address"]', addr);
  await click('[data-testid="connect"]');
  await waitFor("return document.querySelector('[data-testid=\"protocol\"]')?.innerText.includes('29 bit')", 20000);
  const t = await sb();
  assert(t.includes(`TCP ${addr}`) && t.includes('Real adapter: not verified'), t);
  await nav('vehicle');
  await waitFor("return document.querySelector('[data-testid=\"vin\"]')?.innerText === 'VX9DSL00055000042'");
});

if (cliBin && os === 'linux') {
  await check('serial path (Linux): simulator on a pseudo-terminal opened as a serial port', async () => {
    const pty = await simulate(['--scenario', 'iso9141', '--pty']);
    await disconnect();
    await setValue('select[aria-label="Connection"]', 'serial');
    await setValue('input[aria-label="Serial port"]', pty);
    await waitFor(`return document.querySelector('input[aria-label="Serial port"]')?.value === ${JSON.stringify(pty)} && document.querySelector('select[aria-label="Connection"]')?.value === 'serial'`, 5000);
    await click('[data-testid="connect"]');
    await waitFor("return document.querySelector('[data-testid=\"protocol\"]')?.innerText.includes('9141')", 30000);
    const t = await sb();
    assert(t.includes(`Serial ${pty} at 38,400 baud`) && t.includes('Real adapter: not verified'), t);
    await nav('dtcs');
    await waitFor("return !!document.querySelector('tr[data-code=\"P0171\"]')", 20000);
  });
}

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `openobd-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openobd-native-linux-xvfb.png'));
await s.close();
driver.stop();
for (const p of sims) p.stdin.end();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
