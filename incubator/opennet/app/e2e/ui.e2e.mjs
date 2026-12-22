import { createServer } from 'vite';
import { createServer as tcpServer } from 'node:net';
import { createSocket } from 'node:dgram';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const target = process.env.CARGO_TARGET_DIR ?? resolve(app, '../target');
const bin = process.env.OPENNET_BIN ?? join(target, 'debug', 'opennet' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const linux = process.platform === 'linux';

const dir = mkdtempSync(join(tmpdir(), 'opennet-e2e-'));
const out = join(dir, 'out');
mkdirSync(out);
process.env.OPENNET_BIN = bin;
process.env.OPENNET_BRIDGE_DATA = join(dir, 'data');

const service = tcpServer((s) => s.end());
await new Promise((r) => service.listen(0, '127.0.0.1', r));
const servicePort = service.address().port;

function dnsAnswer(q) {
  const id = q.subarray(0, 2);
  let i = 12;
  while (q[i] !== 0) i += q[i] + 1;
  const question = q.subarray(12, i + 5);
  const nx = question.toString('latin1').includes('\x02nx');
  const head = Buffer.from([id[0], id[1], 0x85, nx ? 0x83 : 0x80, 0, 1, 0, nx ? 0 : 1, 0, 0, 0, 0]);
  if (nx) return Buffer.concat([head, question]);
  const ans = Buffer.from([0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0x0e, 0x10, 0, 4, 10, 0, 0, 7]);
  return Buffer.concat([head, question, ans]);
}
const dns = createSocket('udp4');
dns.on('message', (m, r) => dns.send(dnsAnswer(m), r.port, r.address));
await new Promise((r) => dns.bind(0, '127.0.0.1', r));
const dnsPort = dns.address().port;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5254, strictPort: true }, logLevel: 'error' });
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

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error' && !m.text().includes('favicon')) errors.push(m.text()); });
await page.goto('http://localhost:5254/');

const nav = (v) => page.locator(`.ou-nav button[data-nav="${v}"]`);
const details = () => page.locator('.on-details');
const sb = () => page.locator('.ou-statusbar').innerText();
const issued = async () => Number((await page.locator('[data-sb="issued"]').innerText()).replace(/[^0-9]/g, ''));
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s, { timeout: 15000 });
const errorHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('[data-error]')].some((t) => t.innerText.includes(x)), s, { timeout: 15000 });
const refreshInfo = async () => { await page.keyboard.press('F5'); };
const waitIssued = (op, v) => page.waitForFunction(([o, x]) => {
  const n = Number((document.querySelector('[data-sb="issued"]')?.textContent ?? '').replace(/[^0-9]/g, ''));
  return o === 'eq' ? n === x : n >= x;
}, [op, v], { timeout: 15000 });

await check('starts with an unconfirmed scope, a banner and no probes sent', async () => {
  await page.locator('[data-banner="scope"]').waitFor();
  await page.waitForFunction(() => document.querySelector('[data-sb="issued"]'));
  const s = await sb();
  assert(s.includes('Scope not confirmed') && s.includes('0 probes sent'), s);
  assert(s.includes(linux ? 'ICMP' : ''), s);
});

await check('adds a target with Ctrl+N and refuses to check it while the scope is unconfirmed', async () => {
  await page.locator('.on-tablewrap').click();
  await page.keyboard.press('Control+n');
  const d = page.locator('dialog[data-dialog="target"]');
  await d.waitFor();
  await d.locator('[data-field="name"]').fill('Loopback service');
  await d.locator('[data-field="address"]').fill('127.0.0.1');
  await d.locator('[data-field="ports"]').fill(`${servicePort}, 99999`);
  await d.locator('[data-field="interval"]').click();
  await eventually(async () => (await d.innerText()).includes('Ports must be numbers'), 'port validation');
  await d.locator('[data-field="ports"]').fill(String(servicePort));
  await d.locator('button[type="submit"]').click();
  await d.waitFor({ state: 'detached' });
  await page.locator('.on-targets tbody tr', { hasText: 'Loopback service' }).waitFor();
  await page.locator('.on-check-now').click();
  await toastHas('The scope is not confirmed. No probe was sent.');
  await refreshInfo();
  await waitIssued('eq', 0);
});

await check('scope editor refuses public ranges and unconfirmed public addresses', async () => {
  await page.locator('[data-banner="scope"] button').click();
  await page.locator('tr[data-net="127.0.0.0/8"]').waitFor();
  assert(await page.locator('[data-scope-table] tbody tr').count() === 6, 'six private defaults');
  await page.locator('.on-head button', { hasText: 'Add entry' }).click();
  await page.locator('[data-scope-table] tbody tr').last().locator('input').first().fill('8.8.8.0/24');
  await page.locator('[data-ack]').check();
  await page.locator('[data-confirm-scope]').click();
  await errorHas('contains public addresses');
  assert(await page.locator('.on-bad-row').count() === 1, 'bad row marked');
  await page.locator('[data-scope-table] tbody tr').last().locator('input').first().fill('8.8.8.8');
  await page.locator('[data-confirm-scope]').click();
  await errorHas('is a public address. Confirm it');
  await page.locator('[data-scope-table] tbody tr').last().locator('.ou-icon-btn').click();
  assert(!(await page.locator('[data-confirm-scope]').isDisabled()), 'confirm enabled with ack');
  await page.locator('[data-ack]').uncheck();
  assert(await page.locator('[data-confirm-scope]').isDisabled(), 'confirm needs the authorisation checkbox');
});

await check('confirms the private scope and the scope test refuses a public address without probing', async () => {
  await page.locator('[data-ack]').check();
  await page.locator('[data-confirm-scope]').click();
  await toastHas('Scope confirmed');
  await page.locator('[data-banner="scope"]').waitFor({ state: 'detached' });
  assert((await sb()).includes('Scope confirmed (6 entries)'), await sb());
  await details().locator('input').fill('8.8.8.8');
  await details().locator('button[type="submit"]').click();
  const r = page.locator('[data-scope-test] tr[data-allowed="false"]');
  await r.waitFor();
  assert((await r.innerText()).includes('outside the confirmed scope'), await r.innerText());
  await page.locator('[data-scope-test] tr').nth(0).waitFor();
  assert(await issued() === 0, 'scope test sent a probe');
});

await check('checks the in-scope target, counts the probe and shows the result in the details', async () => {
  await nav('targets').click();
  await page.locator('.on-targets tbody tr', { hasText: 'Loopback service' }).click();
  await page.locator('.on-check-now').click();
  await toastHas('Loopback service is reachable');
  const row = page.locator('.on-targets tbody tr', { hasText: 'Loopback service' });
  await page.waitForFunction(() => document.querySelector('.on-targets tbody tr')?.innerText.includes('100.0 %'));
  assert((await row.innerText()).includes('100.0 %'), await row.innerText());
  const d = await details().innerText();
  assert(d.includes(`TCP ${servicePort}`) && d.includes('open'), d);
  await waitIssued('ge', 1);
});

await check('latency and trace refuse an address outside the scope without sending anything', async () => {
  const before = await issued();
  await nav('latency').click();
  await page.locator('.on-addr').fill('8.8.8.8');
  await page.locator('.on-toolbar button[type="submit"]').click();
  await errorHas('8.8.8.8 is outside the confirmed scope');
  await nav('trace').click();
  await page.locator('.on-addr').fill('192.0.2.1');
  if (await page.locator('.on-toolbar button[type="submit"]').isEnabled()) {
    await page.locator('.on-toolbar button[type="submit"]').click();
    await errorHas('192.0.2.1 is outside the confirmed scope');
  }
  await nav('snmp').click();
  await page.locator('.on-form-grid input').first().fill('203.0.113.5');
  await page.locator('.on-form-grid input[type="password"]').fill('public');
  await page.locator('.on-form-grid button[type="submit"]').click();
  await errorHas('203.0.113.5 is outside the confirmed scope');
  await refreshInfo();
  await waitIssued('eq', before);
});

await check('measures latency to the loopback service and says which method was used', async () => {
  await nav('latency').click();
  await page.locator('.on-addr').fill('127.0.0.1');
  await page.locator('.on-toolbar input.on-num').first().fill('3');
  await page.locator('.on-toolbar input[placeholder="443"]').fill(String(servicePort));
  await page.locator('.on-toolbar button[type="submit"]').click();
  await page.locator('[data-result="latency"]').waitFor({ timeout: 20000 });
  const m = await page.locator('[data-method]').getAttribute('data-method');
  const icmp = (await sb()).includes('ICMP available');
  assert(m === (icmp ? 'icmp' : 'tcp'), `method ${m}, icmp ${icmp}`);
  const r = await page.locator('[data-result="latency"]').innerText();
  assert(r.includes('3 sent, 3 answered') && r.includes('0.0 %'), r);
  assert(await page.locator('.on-samples tbody tr').count() === 3, 'three samples');
  assert(await page.locator('.on-recent li').count() >= 1, 'recent run listed');
  if (shots) await page.screenshot({ path: join(shots, 'opennet-latency-light-1280.png') });
});

await check('traces the route to loopback or says why it is unavailable', async () => {
  await nav('trace').click();
  await page.locator('.on-addr').fill('127.0.0.1');
  const run = page.locator('.on-toolbar button[type="submit"]');
  if (!(await run.isEnabled())) {
    assert((await page.locator('.on-method-note').innerText()).includes('Unavailable'), 'unavailable reason shown');
    return;
  }
  await run.click();
  await page.locator('[data-result="trace"]').waitFor({ timeout: 20000 });
  if (linux) {
    await page.locator('[data-reached="true"]').waitFor();
    assert((await page.locator('.on-hops tbody tr').first().innerText()).includes('127.0.0.1'), 'hop 1 is loopback');
  }
});

await check('queries the local fake DNS server and shows answers and NXDOMAIN', async () => {
  await nav('dns').click();
  await page.locator('.on-toolbar input.on-addr').fill('host.opennet.test');
  await page.locator('.on-toolbar input.on-server').fill(`127.0.0.1:${dnsPort}`);
  await page.locator('.on-toolbar button[type="submit"]').click();
  await page.locator('[data-result="dns"]').waitFor();
  let r;
  await eventually(async () => { r = await page.locator('[data-result="dns"]').innerText(); return r.includes('NOERROR') && r.includes('10.0.0.7') && r.includes('1 answer'); }, async () => r.replace(/\n/g, ' | '));
  await page.locator('.on-toolbar input.on-addr').fill('nx.opennet.test');
  await page.locator('.on-toolbar button[type="submit"]').click();
  await page.locator('[data-rcode="NXDOMAIN"]').waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'opennet-dns-light-1280.png') });
});

await check('measures bandwidth between the built-in server and client on loopback and refuses a wrong code', async () => {
  await nav('bandwidth').click();
  const srv = page.locator('section').first();
  await srv.locator('input').nth(1).fill('47311');
  await srv.locator('button[type="submit"]').click();
  const codeEl = page.locator('[data-code]');
  await codeEl.waitFor();
  const code = await codeEl.getAttribute('data-code');
  assert(/^\d{6}$/.test(code), code);
  const cl = page.locator('section').nth(1);
  await cl.locator('input').nth(0).fill('127.0.0.1');
  await cl.locator('input').nth(1).fill('47311');
  await cl.locator('input').nth(2).fill(code === '000000' ? '111111' : '000000');
  await cl.locator('input').nth(3).fill('1');
  await cl.locator('button[type="submit"]').click();
  await errorHas('refused the test');
  await cl.locator('input').nth(2).fill(code);
  await cl.locator('button[type="submit"]').click();
  const res = page.locator('[data-result="bandwidth"]');
  await res.waitFor({ timeout: 20000 });
  const mbps = Number(await page.locator('[data-mbps]').getAttribute('data-mbps'));
  assert(mbps > 0, `mbps ${mbps}`);
  assert(/measured by (this computer|the server)/.test(await res.innerText()), await res.innerText());
  await page.waitForFunction(() => document.querySelector('[data-bw-server]')?.innerText.includes('completed'), null, { timeout: 10000 });
  if (shots) await page.screenshot({ path: join(shots, 'opennet-bandwidth-light-1280.png') });
  await srv.locator('button', { hasText: 'Stop server' }).click();
  await page.locator('[data-bw-server]').waitFor({ state: 'detached' });
});

await check('history, devices, interfaces and routes show stored and local data', async () => {
  await nav('history').click();
  await page.waitForFunction(() => document.querySelectorAll('.on-checks tbody tr').length >= 1);
  assert(await page.locator('.on-chart path.ou-series').count() === 1, 'latency chart');
  await page.locator('.on-checks tbody tr').first().click();
  await page.waitForFunction(() => document.querySelector('.on-details .on-probes'));
  await nav('devices').click();
  const dev = page.locator('.on-devices tr[data-ip="127.0.0.1"]');
  await dev.waitFor();
  assert((await dev.innerText()).includes('own check') && (await dev.innerText()).includes('in scope'), await dev.innerText());
  await nav('interfaces').click();
  await page.locator('.on-ifs tbody tr').first().waitFor();
  if (linux) assert(await page.locator('.on-ifs tr[data-if="lo"]').count() === 1, 'lo listed');
  await nav('routes').click();
  await page.waitForFunction(() => document.querySelector('.on-head-text span')?.textContent?.includes('routes'));
});

await check('topology is labelled as inferred and contains this computer and the target', async () => {
  await nav('topology').click();
  await page.locator('[data-inferred="true"]').waitFor();
  await page.waitForFunction(() => document.querySelectorAll('.on-node').length >= 2);
  assert(await page.locator('.on-node-host').count() === 1, 'host node');
  assert(await page.locator('.on-node', { hasText: 'Loopback service' }).count() >= 1, 'target node');
  await page.locator('.on-node-host').click();
  await eventually(async () => (await details().innerText()).includes('this computer'), async () => await details().innerText());
  if (shots) await page.screenshot({ path: join(shots, 'opennet-topology-light-1280.png') });
});

await check('exports a Markdown and JSON report into a new folder', async () => {
  await nav('reports').click();
  await page.locator('[data-report-table] tbody tr', { hasText: 'Loopback service' }).waitFor();
  await page.locator('.on-export input').fill('relative/path');
  await page.locator('[data-export]').click();
  await errorHas('Not an absolute path');
  await page.locator('.on-export input').fill(out);
  await page.locator('[data-export]').click();
  await page.locator('[data-exported]').waitFor();
  const files = readdirSync(out).sort();
  assert(files.length === 2 && files[0].endsWith('.json') && files[1].endsWith('.md'), files.join(','));
  const md = readFileSync(join(out, files[1]), 'utf8');
  assert(md.includes('Loopback service') && md.includes('127.0.0.1'), 'report content');
  const j = JSON.parse(readFileSync(join(out, files[0]), 'utf8'));
  assert(j.format === 'opennet-report' && j.targets.length === 1, 'json report');
});

await check('limits can be lowered but not raised above the caps', async () => {
  const wait = async (what, fn) => {
    try { await page.waitForFunction(fn); } catch {
      const ui = await page.evaluate(() => [...document.querySelectorAll('dialog[open], .ou-toast, [data-sb="limits"]')].map((e) => e.innerText.replace(/\s+/g, ' ').slice(0, 300)).join(' | '));
      throw new Error(`timed out: ${what}; ui: ${ui}`);
    }
  };
  await page.keyboard.press('Control+,');
  const d = page.locator('dialog[data-dialog="settings"]');
  await d.waitFor();
  await d.locator('[data-field="rate"]').fill('50');
  await d.locator('button[type="submit"]').click();
  await wait('rate 50 refused', () => document.querySelector('dialog[data-dialog="settings"] [data-error]')?.textContent.includes('between 1 and 10'));
  await d.locator('[data-field="rate"]').fill('3');
  await d.locator('button[type="submit"]').click();
  await d.waitFor({ state: 'detached' });
  await wait('status bar shows the lowered rate', () => document.querySelector('[data-sb="limits"]')?.textContent.includes('≤ 3/s'));
});

await check('switches to German with Swiss formats and back', async () => {
  await page.keyboard.press('Control+,');
  const d = page.locator('dialog[data-dialog="settings"]');
  await d.locator('[data-field="lang"]').selectOption('de');
  await d.locator('button', { hasText: 'Abbrechen' }).click();
  await nav('targets').click();
  await page.locator('.on-targets tbody tr').first().click();
  await page.waitForFunction(() => document.querySelector('.on-details')?.innerText.includes('Verfügbarkeit 24 h'));
  let d2;
  await eventually(async () => { d2 = await details().innerText(); return /\d\d\.\d\d\.\d{4}/.test(d2); }, async () => d2);
  assert((await sb()).includes('Bereich bestätigt'), await sb());
  if (shots) {
    await page.locator('.ou-toast button').evaluateAll((bs) => bs.forEach((b) => b.click()));
    await page.waitForFunction(() => !document.querySelector('.ou-toast'));
    await page.screenshot({ path: join(shots, 'opennet-de-light-1280.png') });
  }
  await page.keyboard.press('Control+,');
  await d.locator('[data-field="lang"]').selectOption('en');
  await d.locator('button', { hasText: 'Cancel' }).click();
  await nav('targets').waitFor();
  await page.waitForFunction(() => document.querySelector('.ou-nav')?.innerText.includes('Targets'));
});

await check('monitoring can be switched on and off from the toolbar', async () => {
  const b = page.locator('[data-monitor]');
  const was = await b.getAttribute('data-monitor');
  await b.click();
  await page.waitForFunction((w) => document.querySelector('[data-monitor]')?.getAttribute('data-monitor') !== w, was);
  await b.click();
  await page.waitForFunction((w) => document.querySelector('[data-monitor]')?.getAttribute('data-monitor') === w, was);
});

await check('no console errors', async () => {
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) {
  const sel = async () => {
    await nav('targets').click();
    await page.locator('.on-targets tbody tr', { hasText: 'Loopback service' }).click();
    await page.waitForFunction(() => document.querySelector('.on-details svg.on-chart'));
  };
  await page.evaluate(() => { localStorage.setItem('opennet.theme', 'light'); });
  await page.reload();
  await sel();
  await page.screenshot({ path: join(shots, 'opennet-light-1280.png') });
  await nav('scope').click();
  await page.locator('tr[data-net="127.0.0.0/8"]').waitFor();
  await page.screenshot({ path: join(shots, 'opennet-scope-light-1280.png') });
  for (const v of ['history', 'devices', 'interfaces', 'routes', 'snmp', 'reports']) {
    await nav(v).click();
    await page.waitForFunction(() => !document.querySelector('.on-head-text span')?.textContent?.includes('Loading'));
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    await page.screenshot({ path: join(shots, `opennet-${v}-light-1280.png`) });
  }
  await nav('targets').click();
  await page.keyboard.press('Control+n');
  await page.locator('dialog[data-dialog="target"]').waitFor();
  await page.screenshot({ path: join(shots, 'opennet-target-dialog-light-1280.png') });
  await page.keyboard.press('Escape');
  await page.evaluate(() => { localStorage.setItem('opennet.theme', 'dark'); });
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await sel();
    await page.screenshot({ path: join(shots, `opennet-dark-${w}.png`) });
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await nav('topology').click();
  await page.waitForFunction(() => document.querySelectorAll('.on-node').length >= 2);
  await page.screenshot({ path: join(shots, 'opennet-topology-dark-1280.png') });
}

await browser.close();
await server.close();
const { stop } = await import('./bridge.mjs');
stop();
service.close();
dns.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
