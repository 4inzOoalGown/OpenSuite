import { createServer } from 'vite';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENMONITOR_BIN ?? resolve(app, '../target/debug/openmonitor' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const data = mkdtempSync(join(tmpdir(), 'openmonitor-e2e-'));
process.env.OPENMONITOR_BIN = bin;
process.env.OPENMONITOR_BRIDGE_DATA = data;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5197, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`); }
}
const assert = (c, m) => { if (!c) throw new Error(m); };

async function eventually(cond, msg, ms = 10000) {
  const end = Date.now() + ms;
  for (;;) {
    if (await cond()) return;
    if (Date.now() > end) return assert(false, typeof msg === 'function' ? await msg() : msg ?? 'condition not met');
    await new Promise((r) => setTimeout(r, 100));
  }
}
const num = (s) => Number(String(s).replace(/[’'\s]/g, '').replace(/[^\d.-]/g, ''));
const bytes = (s) => { const m = String(s).replace(/[’']/g, '').match(/([\d.]+)\s*(B|kB|MB|GB|TB)/); return m ? Number(m[1]) * { B: 1, kB: 1e3, MB: 1e6, GB: 1e9, TB: 1e12 }[m[2]] : NaN; };

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB', acceptDownloads: true });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.addInitScript(() => { if (!localStorage.getItem('openmonitor.interval')) localStorage.setItem('openmonitor.interval', '500'); });
await page.goto('http://localhost:5197/');
const count = async () => Number(((await page.locator('.ou-statusbar').innerText()).match(/([\d,'’]+) (samples|Messwerte)/)?.[1] ?? '0').replace(/\D/g, ''));
const waitCount = async (n, ms = 15000) => {
  const end = Date.now() + ms;
  while (Date.now() < end) { if ((await count()) >= n) return; await page.waitForTimeout(100); }
  throw new Error(`expected ${n} samples, have ${await count()}`);
};
const review = shots && process.env.REVIEW;
const go = async (v) => {
  if (review) await page.screenshot({ path: join(shots, `review-${await page.locator('nav [aria-current="page"]').getAttribute('data-view')}-${Date.now()}.png`) });
  await page.click(`nav button[data-view="${v}"]`);
  await page.locator(`nav button[data-view="${v}"][aria-current="page"]`).waitFor();
};
const fits = async () => {
  const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
  assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
  for (const c of await page.locator('.om-card').all()) {
    const r = await c.evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth, id: e.getAttribute('aria-labelledby') }));
    assert(r.s <= r.c + 1, `card overflows ${JSON.stringify(r)}`);
  }
  const tb = await page.locator('.ou-toolbar').evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
  assert(tb.s <= tb.c, `toolbar overflows: ${JSON.stringify(tb)}`);
};

const burn = spawn(process.execPath, ['-e', 'const e=Date.now()+5000; while(Date.now()<e){}']);

await check('samples arrive and the four charts draw lines', async () => {
  await waitCount(4);
  for (const id of ['cpu', 'mem', 'disk', 'net']) {
    const d = await page.locator(`section[aria-labelledby="${id}-t"] path.om-line`).first().getAttribute('d');
    assert(d && d.split('L').length >= 3, `${id} line ${d}`);
  }
});

await check('processor load is measured', async () => {
  await waitCount(8);
  const cpu = await page.locator('section[aria-labelledby="cpu-t"] .om-val').innerText();
  const v = num(cpu);
  assert(v > 5 && v <= 100, `cpu ${cpu} while a core is busy`);
  assert(await page.locator('.om-bar').count() >= 1, 'core bars');
});

await check('memory shows used of total', async () => {
  const t = await page.locator('section[aria-labelledby="mem-t"] .om-val').first().innerText();
  assert(/GB of [\d.]+ GB/.test(t), t);
});

await check('missing sensors and GPU are stated, not invented', async () => {
  const s = await page.locator('.om-sensors').innerText();
  assert(s.includes('°C') || s.includes('No temperature sensor'), s);
  const g = page.locator('[data-chart="gpu"]');
  const text = await g.innerText();
  const drawn = await g.locator('path.om-line').count();
  assert(drawn > 0 || /Unavailable[\s\S]*(not found|No supported|No graphics)/.test(text), text);
});

await check('statusbar shows OpenMonitor overhead', async () => {
  const o = await page.locator('.om-overhead').innerText();
  assert(/OpenMonitor: [\d.]+ % CPU, [\d.]+ ms per sample, [\d.]+ MB/.test(o), o);
});

await check('pause stops sampling and resume restarts it', async () => {
  await page.click('button:has-text("Pause")');
  await page.locator('.ou-statusbar:has-text("Paused")').waitFor();
  await page.waitForTimeout(1200);
  await page.click('button:has-text("Resume")');
  await waitCount(2);
});

await check('interval change restarts the series', async () => {
  await page.selectOption('select[aria-label="Refresh interval"]', '1000');
  await waitCount(2);
  const first = await page.evaluate(() => localStorage.getItem('openmonitor.interval'));
  assert(first === '1000', `stored ${first}`);
});

await check('CSV export keeps the old columns first and adds per-device columns', async () => {
  const n = await count();
  const [dl] = await Promise.all([page.waitForEvent('download'), page.click('button:has-text("Export CSV")')]);
  const text = readFileSync(await dl.path(), 'utf8').trim().split('\n');
  const old = 'time_ms,cpu_percent,mem_used_bytes,mem_total_bytes,swap_used_bytes,disk_read_bytes_per_s,disk_write_bytes_per_s,net_rx_bytes_per_s,net_tx_bytes_per_s,temp_max_c,openmonitor_cpu_percent';
  assert(text[0].startsWith(`${old},unix_time_ms,cpu_mhz_avg,`), text[0].slice(0, 200));
  assert(text[0].includes(',core0_percent,') && text[0].includes('_read_bytes_per_s') && /,net\[[^\]]+\]_rx_bytes_per_s/.test(text[0]), text[0]);
  assert(text.length - 1 >= n && text[1].split(',').length === text[0].split(',').length, `${text.length} lines for ${n} samples`);
  assert(dl.suggestedFilename().endsWith('.csv'), dl.suggestedFilename());
});

await check('graph visibility is a setting', async () => {
  await page.click('button[aria-label="Settings"]');
  await page.locator('dialog[open] label:has-text("Network") input').uncheck();
  await page.locator('dialog[open] label:has-text("Cores") input').uncheck();
  await page.keyboard.press('Escape');
  await eventually(async () => await page.locator('section[data-chart="net"]').count() === 0, 'network chart hidden');
  assert(await page.locator('.om-cores').count() === 0, 'cores hidden');
  assert(await page.evaluate(() => localStorage.getItem('openmonitor.charts')) === 'cpu,mem,disk,gpu,sensors', 'stored');
  await page.click('button[aria-label="Settings"]');
  await page.locator('dialog[open] label:has-text("Network") input').check();
  await page.locator('dialog[open] label:has-text("Cores") input').check();
  await page.keyboard.press('Escape');
  await eventually(async () => await page.locator('section[data-chart="net"]').count() === 1, 'network chart shown again');
});

const bridge = (cmd, args = {}) => page.evaluate(async ([c, a]) => (await (await fetch(`/__bridge/${c}`, { method: 'POST', body: JSON.stringify(a) })).json()).ok, [cmd, args]);

await check('history length is a setting with its memory cost', async () => {
  await page.click('button[aria-label="Settings"]');
  await page.selectOption('dialog[open] select[aria-label="History length"]', '600');
  await page.locator('dialog[open] [data-testid="history-hint"]').filter({ hasText: /10 min\b.*about [\d.]+ (kB|MB)/ }).waitFor({ timeout: 5000 });
  assert((await bridge('history_info')).cap === 600, 'service history cap');
  assert(await page.evaluate(() => localStorage.getItem('openmonitor.history')) === '600', 'stored');
  await page.selectOption('dialog[open] select[aria-label="History length"]', '3600');
  await page.keyboard.press('Escape');
  assert((await bridge('history_info')).cap === 3600, 'service history cap restored');
});

await check('a hidden page stops polling and the service samples slower', async () => {
  const setVis = (v) => page.evaluate((state) => { Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => state }); document.dispatchEvent(new Event('visibilitychange')); }, v);
  await setVis('hidden');
  let t;
  for (let i = 0; i < 50 && !(t = await bridge('throttle')).background; i++) await page.waitForTimeout(100);
  assert(t.background && t.sample_ms === 5000, JSON.stringify(t));
  const n = await count();
  await page.waitForTimeout(2500);
  assert((await count()) === n, 'samples were polled while hidden');
  await setVis('visible');
  for (let i = 0; i < 50 && (t = await bridge('throttle')).background; i++) await page.waitForTimeout(100);
  assert(!t.background && t.sample_ms === 1000, JSON.stringify(t));
  await waitCount(n + 2);
});

await page.selectOption('select[aria-label="Refresh interval"]', '500');
const burn2 = spawn(process.execPath, ['-e', 'const e=Date.now()+9000; while(Date.now()<e){}']);
await page.waitForTimeout(4000);
const burn3 = spawn(process.execPath, ['-e', 'const e=Date.now()+5000; while(Date.now()<e){}']);
await waitCount(30, 30000);
burn2.kill();
burn3.kill();
if (shots) await page.screenshot({ path: join(shots, 'openmonitor-light-1280.png') });

await check('processor view: model, cores, clock', async () => {
  await go('cpu');
  const props = await page.locator('[aria-labelledby="cpuinfo-t"]').innerText();
  assert(/Model\s+\S/.test(props) && /Logical processors\s+\d/.test(props), props);
  assert(/Clock\s+([\d.]+ (GHz|MHz)|Unavailable)/.test(props), props);
  assert(/Power\s+([\d.]+ W|Unavailable · .+)/.test(props), props);
  const logical = num(props.match(/Logical processors\s+([\d’',]+)/)[1]);
  assert(await page.locator('.om-cores .om-bar').count() === logical, 'one bar per logical processor');
  assert(await page.locator('[data-chart="cpufreq"] path.om-line').count() === 1, 'clock chart');
  await fits();
});

await check('memory view: totals and load', async () => {
  await go('memory');
  const props = await page.locator('[aria-labelledby="meminfo-t"]').innerText();
  assert(/Total\s+[\d.]+ GB/.test(props) && /Available\s+[\d.]+ (GB|MB)/.test(props), props);
  await fits();
});

await check('disks view: per-disk table and chart', async () => {
  await go('disks');
  const rows = page.locator('table[aria-label="Disks"] tbody tr');
  assert(await rows.count() >= 1, 'disk rows');
  const name = await rows.first().locator('td').first().innerText();
  await rows.first().click();
  await eventually(async () => (await page.locator('[data-chart="diskone"]').innerText()).includes(name), 'chart for the selected disk');
  await fits();
});

await check('network view: per-interface table and chart', async () => {
  await go('network');
  const rows = page.locator('table[aria-label="Network"] tbody tr');
  assert(await rows.count() >= 1, 'interface rows');
  assert(!(await page.locator('table[aria-label="Network"]').innerText()).match(/^lo\s/m), 'loopback excluded');
  assert(await page.locator('[data-chart="netone"] path.om-line').count() === 2, 'interface chart');
  await fits();
});

await check('graphics view: values or reasons from every source', async () => {
  await go('gpu');
  const src = await page.locator('table[aria-label="Sources"]').innerText();
  assert(src.includes('NVML'), src);
  if (process.platform === 'linux') assert(src.includes('amdgpu sysfs') && src.includes('i915/xe sysfs'), src);
  const head = await page.locator('main').innerText();
  assert(/No graphics adapter could be read|Utilisation/.test(head), head.slice(0, 300));
  if (!head.includes('Utilisation')) assert(/NVIDIA driver library (was )?not found/i.test(head), head.slice(0, 400));
  await fits();
  if (shots) await page.screenshot({ path: join(shots, 'openmonitor-gpu-1280.png') });
});

await check('processes view: list, sorting, filter, virtual rows', async () => {
  await go('processes');
  const rows = page.locator('table[aria-label="Processes"] tbody tr:not(.om-spacer)');
  await rows.first().waitFor({ timeout: 15000 });
  const total = num((await page.locator('.om-subbar').first().innerText()).match(/([\d’',]+) processes/)[1]);
  assert(total > 3, `total ${total}`);
  const rendered = await rows.count();
  assert(rendered <= total, `${rendered} rows for ${total}`);
  if (total > 40) assert(rendered < total, `virtualised: ${rendered} of ${total}`);
  await page.click('table[aria-label="Processes"] th:has-text("Memory")');
  await page.locator('th[aria-sort="descending"]:has-text("Memory")').waitFor();
  await page.waitForTimeout(1300);
  const mem = await page.locator('table[aria-label="Processes"] tbody tr:not(.om-spacer) td:nth-child(4)').allInnerTexts();
  for (let i = 1; i < Math.min(mem.length, 10); i++) assert(bytes(mem[i - 1]) >= bytes(mem[i]), `memory order ${mem.slice(0, 10)}`);
  const sel = 'select[aria-label="Process list refresh"]';
  await page.selectOption(sel, '1000');
  await page.fill('input[aria-label="Filter by name"]', 'openmonitor');
  await page.waitForTimeout(300);
  const names = await page.locator('table[aria-label="Processes"] tbody tr:not(.om-spacer) td:first-child').allInnerTexts();
  assert(names.length >= 1 && names.every((n) => n.toLowerCase().includes('openmonitor')), names.join(','));
  await page.fill('input[aria-label="Filter by name"]', '');
  await page.click('table[aria-label="Processes"] th:has-text("CPU")');
  await page.waitForTimeout(2500);
  await fits();
  if (shots) await page.screenshot({ path: join(shots, 'openmonitor-processes-1280.png') });
});

await check('processes view stays bounded: rows, DOM nodes, JS heap and unchanged replies', async () => {
  await go('processes');
  await page.selectOption('select[aria-label="Process list refresh"]', '2000');
  const replies = [];
  const onResponse = async (r) => { if (r.url().endsWith('/__bridge/processes')) replies.push(await r.text().catch(() => '')); };
  page.on('response', onResponse);
  const cdp = await ctx.newCDPSession(page);
  const probe = async () => {
    await cdp.send('HeapProfiler.collectGarbage');
    return page.evaluate(() => ({ heap: performance.memory.usedJSHeapSize, dom: document.getElementsByTagName('*').length, rows: document.querySelectorAll('table[aria-label="Processes"] tbody tr:not(.om-spacer)').length, h: document.querySelector('.om-proc-scroll').clientHeight }));
  };
  await page.waitForTimeout(3000);
  const a = await probe();
  await page.waitForTimeout(20000);
  const b = await probe();
  page.off('response', onResponse);
  await cdp.detach();
  const bound = Math.ceil(b.h / 28) + 14;
  assert(b.rows > 0 && b.rows <= bound, `rows ${b.rows}, bound ${bound}`);
  assert(b.dom <= a.dom + 20, `DOM elements ${a.dom} -> ${b.dom}`);
  assert(b.heap - a.heap < 2e6, `JS heap after GC ${a.heap} -> ${b.heap}`);
  const parsed = replies.map((t) => ({ len: t.length, j: JSON.parse(t).ok }));
  const same = parsed.filter((x) => x.j.unchanged);
  const full = parsed.filter((x) => !x.j.unchanged);
  assert(same.length >= 3 && full.length >= 3, `unchanged ${same.length}, full ${full.length}`);
  assert(same.every((x) => x.j.rows.length === 0 && x.len < 200), `unchanged reply sizes ${same.map((x) => x.len)}`);
  console.log(`     ${replies.length} replies in 20 s: ${full.length} full (${Math.round(full.reduce((n, x) => n + x.len, 0) / full.length)} bytes avg), ${same.length} unchanged (${Math.max(...same.map((x) => x.len))} bytes max); DOM ${a.dom} -> ${b.dom}; heap after GC ${(a.heap / 1e6).toFixed(2)} -> ${(b.heap / 1e6).toFixed(2)} MB`);
});

const owned = [];
const own = (cmd, args) => { const c = spawn(cmd, args, { stdio: 'ignore' }); owned.push(c); return c; };
process.on('exit', () => owned.forEach((c) => c.kill('SIGKILL')));
const running = (c) => c.exitCode === null && c.signalCode === null;
const win = process.platform === 'win32';
const sleeper = () => (win ? own('ping', ['-n', '120', '127.0.0.1']) : own('sleep', ['120']));
const panel = page.locator('section[aria-label="Details"]');
const dialog = page.locator('dialog.om-end[open]');
const endButton = panel.locator('button:has-text("End process")');
const pickProcess = async (pid) => {
  await page.fill('input[aria-label="Filter by name"]', String(pid));
  await page.locator(`table[aria-label="Processes"] tbody tr:has(td:nth-child(2):text-is("${pid}"))`).click({ timeout: 15000 });
  await eventually(async () => (await panel.locator('.om-card-head b').innerText()).includes(`(PID ${pid})`) && await panel.locator('.om-props').count() === 2, `details of ${pid}`);
};

await check('process details show path, command line, parent, start, user, threads, memory and share', async () => {
  await go('processes');
  await page.selectOption('select[aria-label="Process list refresh"]', '1000');
  const c = sleeper();
  await pickProcess(c.pid);
  await eventually(async () => /CPU\s+[\d.]+ %/.test(await panel.innerText()), async () => `processor share ${await panel.innerText()}`);
  const text = await panel.innerText();
  assert(win ? /Path\s+.*ping/i.test(text) : /Path\s+\/\S+/.test(text), text);
  assert(/Command line\s+.*120/.test(text), text);
  assert(text.includes(`PID ${process.pid})`), `parent ${text}`);
  assert(/Started\s+\d\d\/\d\d\/\d{4}, \d\d:\d\d:\d\d/.test(text), text);
  assert(/User\s+\S/.test(text) && /Threads\s+\d/.test(text) && /Memory\s+[\d.]+ (B|kB|MB)/.test(text), text);
  assert(await endButton.isEnabled(), 'can be ended');
  await fits();
  if (shots) await page.screenshot({ path: join(shots, 'openmonitor-process-details-1280.png') });
  const r = await bridge('end_process', { pid: c.pid, key: 'x', force: win });
  assert(r.state === 'gone' && r.reason.code === 'proc.changed' && running(c), `other start time: ${JSON.stringify(r)}`);
  c.kill('SIGKILL');
  await eventually(async () => (await panel.innerText()).includes('no longer running') && await endButton.isDisabled(), 'ended process is marked');
});

await check('OpenMonitor refuses to end itself and says why', async () => {
  await go('processes');
  await page.fill('input[aria-label="Filter by name"]', 'openmonitor');
  const row = page.locator('table[aria-label="Processes"] tbody tr:not(.om-spacer)').first();
  let own;
  await eventually(async () => {
    for (const n of await page.locator('table[aria-label="Processes"] tbody tr:not(.om-spacer) td:nth-child(2)').allInnerTexts()) {
      if ((await bridge('process_details', { pid: num(n) }))?.blocked?.code === 'proc.own') { own = num(n); return true; }
    }
    return false;
  }, 'own process in the list');
  await row.waitFor();
  await pickProcess(own);
  assert((await panel.innerText()).includes('This is OpenMonitor itself.'), await panel.innerText());
  assert(await endButton.isDisabled(), 'button is off');
  const d = await bridge('process_details', { pid: own });
  for (const force of [false, true]) {
    const r = await bridge('end_process', { pid: own, key: d.key, force });
    assert(r.state === 'refused', JSON.stringify(r));
  }
  const parent = await bridge('process_details', { pid: process.pid });
  assert(parent.blocked.code === 'proc.own_parent', JSON.stringify(parent.blocked));
});

await check('ending a process needs the confirmation and ends only that one', async () => {
  const c = sleeper();
  const other = sleeper();
  await pickProcess(c.pid);
  await endButton.click();
  const text = await dialog.innerText();
  assert(text.includes(`(PID ${c.pid})`) && text.includes('Unsaved data is lost.'), text);
  assert(text.includes(win ? 'at once' : 'asked to quit first'), text);
  if (shots) await page.screenshot({ path: join(shots, 'openmonitor-end-process-1280.png') });
  await page.keyboard.press('Enter');
  await eventually(async () => await dialog.count() === 0, 'Enter cancels');
  assert(running(c), 'cancelled dialog ended the process');
  await endButton.click();
  await dialog.locator('button:has-text("End process")').click();
  await page.locator('.ou-toast:has-text("Process ended")').waitFor();
  await eventually(() => !running(c), 'process ended');
  assert(await dialog.count() === 0, 'dialog closed');
  assert(running(other), 'the other process still runs');
  other.kill('SIGKILL');
});

if (!win) await check('a program that ignores the request can be forced in a second step', async () => {
  const c = own('sh', ['-c', "trap '' TERM; while :; do sleep 0.2; done"]);
  await pickProcess(c.pid);
  await endButton.click();
  assert(await dialog.locator('button:has-text("Force end")').count() === 0, 'no force in the first step');
  await dialog.locator('button:has-text("End process")').click();
  await dialog.locator('text=is still running').waitFor();
  assert(running(c), 'still running');
  await dialog.locator('button:has-text("Force end")').click();
  await eventually(() => !running(c), 'process ended');
  await eventually(async () => await dialog.count() === 0, 'dialog closed');
  assert(c.signalCode === 'SIGKILL', `${c.signalCode}`);
  await panel.locator('button[aria-label="Close"]').click();
  assert(await panel.count() === 0, 'panel closed');
  await page.fill('input[aria-label="Filter by name"]', '');
});

await check('temperatures view: sensors with min/max/avg or a reason', async () => {
  await go('sensors');
  const ready = (t) => /Minimum[\s\S]*Average[\s\S]*Maximum/.test(t) || t.includes('No temperature sensor is exposed');
  let t = '';
  for (let i = 0; i < 50 && !ready(t); i++) {
    if (i) await page.waitForTimeout(100);
    t = await page.locator('main').innerText();
  }
  assert(/Minimum[\s\S]*Average[\s\S]*Maximum/.test(t) || t.includes('No temperature sensor is exposed'), t.slice(0, 300));
  await fits();
});

await check('statistics view: min ≤ average ≤ max', async () => {
  await go('stats');
  const row = page.locator('table[aria-label="Statistics"] tr[data-key="cpu"] td');
  await row.first().waitFor();
  const [, , min, avg, max, n] = (await row.allInnerTexts()).map(num);
  assert(min <= avg && avg <= max && n >= 10, `${min} ${avg} ${max} ${n}`);
  assert(await page.locator('table[aria-label="Statistics"] tr[data-key="mem_used"]').count() === 1, 'memory row');
  await page.selectOption('select[aria-label="Window"]', '120000');
  await fits();
});

await check('alerts: a rule fires, is listed, persists and is removed', async () => {
  await go('alerts');
  const before = await page.locator('table[aria-label="Rules"] tbody tr').count();
  await page.click('button:has-text("Add rule")');
  const row = page.locator('table[aria-label="Rules"] tbody tr').last();
  await row.locator('select[aria-label="Measurement"]').selectOption('cpu');
  await row.locator('input[aria-label="Threshold"]').fill('0');
  await row.locator('input[aria-label="Duration"]').fill('0');
  await page.locator('table[aria-label="Triggered alerts"] tbody tr:has-text("Processor load")').first().waitFor({ timeout: 10000 });
  assert(await page.locator('.ou-toast:has-text("Alert")').count() >= 1, 'toast');
  assert(existsSync(join(data, 'alerts.json')), 'saved in the data folder');
  await page.reload();
  await go('alerts');
  await page.locator('table[aria-label="Rules"] tbody tr').nth(before).waitFor();
  assert(await page.locator('table[aria-label="Rules"] tbody tr').count() === before + 1, 'rule persisted');
  await page.locator('table[aria-label="Rules"] tbody tr').last().locator('button[aria-label="Remove rule"]').click();
  await eventually(async () => await page.locator('table[aria-label="Rules"] tbody tr').count() === before, 'rule removed');
  await page.waitForTimeout(1200);
  await page.click('button:has-text("Clear list")');
  await page.locator('text=No alert has been triggered.').waitFor();
  await fits();
});

await check('system notifications are on by default and can be switched off', async () => {
  await go('alerts');
  const box = page.locator('label:has-text("Also show a system notification") input');
  assert(await box.isChecked(), 'on by default');
  const [off] = await Promise.all([page.waitForResponse((r) => r.url().endsWith('/__bridge/set_notify')), box.uncheck()]);
  assert((await off.json()).ok.enabled === false, 'service switched off');
  await page.reload();
  await go('alerts');
  await eventually(async () => !(await box.isChecked()), 'kept after a reload');
  const [on] = await Promise.all([page.waitForResponse((r) => r.url().endsWith('/__bridge/set_notify')), box.check()]);
  assert((await on.json()).ok.enabled === true, 'service switched on');
});

await check('recording writes rotating CSV files to the data folder', async () => {
  await go('overview');
  await page.click('button:has-text("Record")');
  await page.locator('.om-recstat').waitFor();
  await page.waitForTimeout(1500);
  await page.click('button:has-text("Stop recording")');
  await page.locator('.ou-toast:has-text("Recording stopped")').waitFor();
  const files = readdirSync(join(data, 'recordings'));
  assert(files.length === 1 && /^openmonitor-\d{8}-\d{6}Z\.csv$/.test(files[0]), files.join(','));
  const lines = readFileSync(join(data, 'recordings', files[0]), 'utf8').trim().split('\n');
  assert(lines.length >= 3 && lines[0].startsWith('time_ms,cpu_percent,'), `${lines.length} lines`);
});

await check('settings: German, dark theme', async () => {
  await page.click('button[aria-label="Settings"]');
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.selectOption('dialog[open] select[aria-label="Darstellung"]', 'dark');
  await page.keyboard.press('Escape');
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  await page.locator('b:has-text("Arbeitsspeicher")').waitFor();
  assert((await page.locator('nav').innerText()).includes('Übersicht'), 'German navigation');
  assert(/GB von/.test(await page.locator('section[aria-labelledby="mem-t"] .om-val').first().innerText()), 'German memory');
  await go('gpu');
  assert((await page.locator('table[aria-label="Quellen"]').innerText()).includes('NVML'), 'German sources');
  await go('alerts');
  await page.locator('text=Regel hinzufügen').waitFor();
  await go('processes');
  const c = sleeper();
  await page.fill('input[aria-label="Nach Namen filtern"]', String(c.pid));
  await page.locator(`table[aria-label="Prozesse"] tbody tr:has(td:nth-child(2):text-is("${c.pid}"))`).click({ timeout: 15000 });
  await panel.locator('button:has-text("Prozess beenden")').click();
  await dialog.locator('text=Nicht gespeicherte Daten gehen verloren.').waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'openmonitor-end-process-de-1280.png') });
  await dialog.locator('button:has-text("Abbrechen")').click();
  assert(running(c), 'cancelled');
  c.kill('SIGKILL');
  await go('overview');
});

const burn4 = spawn(process.execPath, ['-e', 'const e=Date.now()+6000; while(Date.now()<e){}']);
await waitCount(40, 40000);
burn4.kill();
for (const b of await page.locator('.ou-toast button[aria-label="Close"]').all()) await b.click();

for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(300);
    await fits();
    if (shots) await page.screenshot({ path: join(shots, `openmonitor-dark-${w}.png`) });
  });
}

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

burn.kill();
await browser.close();
await server.close();
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
