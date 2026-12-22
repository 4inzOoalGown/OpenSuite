import { mkdtempSync, existsSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawn } from 'node:child_process';
import { setTimeout as sleep } from 'node:timers/promises';

const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? process.env.OPENMONITOR_APP ?? resolve(here, '../../target/debug/openmonitor-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();

const dir = mkdtempSync(join(tmpdir(), 'openmonitor-native-'));
const driver = await startDriver({ port: Number(process.env.WEBDRIVER_PORT ?? 4530), env: { OPENMONITOR_DATA: dir } });
const s = await openSession(driver, appBin);
const samples = () => s.exec("return Number((document.querySelector('.ou-statusbar').innerText.match(/([\\d,'’]+) samples/) || [0, '0'])[1].replace(/\\D/g, ''))");

await check('native window samples through Tauri IPC and draws the charts', async () => {
  await s.find('.ou-statusbar', 20000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  await (await s.find('nav button[data-view="overview"]')).click();
  for (let i = 0; i < 60 && (await samples()) < 4; i++) await sleep(250);
  assert((await samples()) >= 4, `samples ${await samples()}`);
  const line = () => s.exec("return document.querySelector('section[aria-labelledby=\"cpu-t\"] path.om-line')?.getAttribute('d') ?? ''");
  let d = await line();
  for (let i = 0; i < 40 && d.split('L').length < 3; i++) { await sleep(250); d = await line(); }
  assert(d.split('L').length >= 3, `cpu line ${d}`);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

if (shots) await s.screenshot(join(shots, `openmonitor-native-${process.platform === 'win32' ? 'windows' : 'linux'}-webdriver.png`));

await check('processes view lists real processes', async () => {
  await (await s.find('nav button[data-view="processes"]')).click();
  await s.find('table[aria-label="Processes"] tbody tr:not(.om-spacer)', 15000);
  await (await s.find('input[aria-label="Filter by name"]')).type('openmonitor');
  await s.findText('table[aria-label="Processes"] tbody tr:not(.om-spacer)', 'openmonitor', 15000).catch(() => undefined);
  const names = await s.exec("return [...document.querySelectorAll('table[aria-label=\"Processes\"] tbody tr:not(.om-spacer)')].map(e => e.innerText.replace(/\\s+/g, ' '))");
  assert(names.some((n) => /openmonitor/i.test(n)), `own process missing: ${names.slice(0, 15).join(', ')}`);
});

await check('processes view keeps rows and DOM nodes bounded while it refreshes', async () => {
  const sel = 'table[aria-label="Processes"] tbody tr:not(.om-spacer)';
  await s.exec("const i = document.querySelector('input[aria-label=\"Filter by name\"]'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, ''); i.dispatchEvent(new Event('input', { bubbles: true }));");
  for (let i = 0; i < 40 && (await s.count(sel)) < 2; i++) await sleep(250);
  const probe = () => s.exec(`return { dom: document.getElementsByTagName('*').length, rows: document.querySelectorAll('${sel}').length, h: document.querySelector('.om-proc-scroll').clientHeight, at: document.querySelector('.om-subbar').innerText }`);
  await sleep(2000);
  const a = await probe();
  const counts = [];
  for (let i = 0; i < 8; i++) { await sleep(2000); counts.push((await probe()).dom); }
  const b = await probe();
  const bound = Math.ceil(b.h / 28) + 14;
  assert(b.rows > 0 && b.rows <= bound, `rows ${b.rows}, bound ${bound}`);
  assert(Math.max(...counts) <= a.dom + 20, `DOM elements ${a.dom} -> ${counts.join(',')}`);
  const invoke = (cmd, args = {}) => s.exec('return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])', [cmd, args]);
  const full = await invoke('processes', { sort: 'cpu', desc: true });
  const same = await invoke('processes', { sort: 'cpu', desc: true, since: full.unix_ms });
  assert(full.rows.length > 0 && !full.unchanged, 'full process reply');
  assert(same.unix_ms !== full.unix_ms || (same.unchanged && same.rows.length === 0 && JSON.stringify(same).length < 200), JSON.stringify(same).slice(0, 200));
  console.log(`     rows ${b.rows} (bound ${bound}), DOM ${a.dom} -> ${b.dom} over 18 s; full reply ${JSON.stringify(full).length} bytes, unchanged reply ${JSON.stringify(same).length} bytes`);
});

await check('process details, refusal and ending a process reach the core through Tauri IPC', async () => {
  const invoke = (cmd, args = {}) => s.exec('return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])', [cmd, args]);
  const win = process.platform === 'win32';
  const c = win ? spawn('ping', ['-n', '60', '127.0.0.1'], { stdio: 'ignore' }) : spawn('sleep', ['60'], { stdio: 'ignore' });
  try {
    const d = await invoke('process_details', { pid: c.pid });
    assert(d.key && !d.blocked && d.polite === !win && d.path.state === 'available', JSON.stringify(d));
    const other = await invoke('end_process', { pid: c.pid, key: 'x', force: win });
    assert(other.state === 'gone' && c.exitCode === null && c.signalCode === null, JSON.stringify(other));
    const r = await invoke('end_process', { pid: c.pid, key: d.key, force: win });
    assert(r.state === 'ended', JSON.stringify(r));
    const list = await invoke('processes', { sort: 'cpu', desc: true });
    const blocked = [];
    for (const row of list.rows.filter((x) => /openmonitor|webkit|msedgewebview2/i.test(x.name))) blocked.push((await invoke('process_details', { pid: row.pid }))?.blocked?.code);
    assert(blocked.includes('proc.own') && blocked.includes('proc.own_view'), blocked.join(','));
  } finally { c.kill('SIGKILL'); }
});

await check('history size, background throttling and tray reach the service through Tauri IPC', async () => {
  const invoke = (cmd, args = {}) => s.exec('return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])', [cmd, args]);
  assert((await invoke('set_history', { samples: 600 })).cap === 600, 'history cap');
  let t = await invoke('set_hidden', { hidden: true });
  assert(t.background && t.sample_ms === 5000 && !t.processes_active, JSON.stringify(t));
  t = await invoke('set_hidden', { hidden: false });
  assert(!t.background && t.sample_ms === 1000, JSON.stringify(t));
  const on = await invoke('set_tray', { enabled: true, close_to_tray: true, labels: { show: 'Show', hide: 'Hide', quit: 'Quit' } });
  assert(on.tray ? on.close_to_tray : !!on.error, JSON.stringify(on));
  console.log(`     tray: ${on.tray ? 'created' : `not available (${on.error})`}`);
  const off = await invoke('set_tray', { enabled: false, close_to_tray: false });
  assert(!off.tray && !off.close_to_tray, JSON.stringify(off));
  assert((await invoke('set_history', { samples: 3600 })).cap === 3600, 'history cap restored');
});

if (shots && process.env.DISPLAY) screenGrab(join(shots, 'openmonitor-native-linux-xvfb.png'));

await s.close();
driver.stop();
process.exit(done() ? 0 : 1);
