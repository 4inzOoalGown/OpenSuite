import { createServer } from 'vite';
import { spawn, execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { fakeUpstream, query } from './dns.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const target = process.env.CARGO_TARGET_DIR ?? resolve(app, '../target');
const bin = process.env.OPENDNS_BIN ?? resolve(target, `debug/opendns${exe}`);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build -p opendns-cli), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const PORT = Number(process.env.OPENDNS_E2E_PORT ?? 47431);

const dir = mkdtempSync(join(tmpdir(), 'opendns-e2e-'));
const data = join(dir, 'data');
const listFile = join(dir, 'synthetic-ads.txt');
writeFileSync(listFile, '# synthetic test list\n0.0.0.0 ads.example.test\n0.0.0.0 banner.example.test\n||metrics.example.test^\n');
const cli = (...a) => execFileSync(bin, ['--data', data, ...a], { encoding: 'utf8' });
const upstream = await fakeUpstream('192.0.2.1');
cli('listen', '127.0.0.1', String(PORT));
for (const id of JSON.parse(cli('config')).upstreams.map((u) => u.id)) cli('upstream-remove', id);
cli('upstream-add', 'local-test', '--kind', 'udp', '--address', `127.0.0.1:${upstream.port}`, '--name', 'Local test upstream');
cli('list-add', 'synthetic-ads', '--name', 'Synthetic ads', '--file', listFile, '--category', 'ads');
cli('update');
cli('record-add', 'nas.home.arpa', 'a', '192.168.1.10');

const serve = spawn(bin, ['--data', data, 'serve'], { stdio: ['ignore', 'pipe', 'pipe'] });
let serveOut = '';
serve.stdout.on('data', (d) => (serveOut += d));
serve.stderr.on('data', (d) => (serveOut += d));
const until = async (fn, ms = 15000, what = 'condition') => {
  const end = Date.now() + ms;
  for (;;) {
    try { const v = await fn(); if (v) return v; } catch { /* retry */ }
    if (Date.now() > end) throw new Error(`timeout waiting for ${what}`);
    await new Promise((r) => setTimeout(r, 150));
  }
};
await until(async () => (await query(PORT, 'nas.home.arpa')).answers[0] === '192.168.1.10', 20000, `opendns serve on ${PORT}: ${serveOut}`);

process.env.OPENDNS_BIN = bin;
process.env.OPENDNS_BRIDGE_DATA = data;
const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5255, strictPort: true }, logLevel: 'error' });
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
const answer = async (name) => (await query(PORT, name)).answers.join(',');

const browser = await chromium.launch();
const bctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
const page = await bctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5255/');

const nav = (p) => page.locator(`.ou-nav button[data-page="${p}"]`);
const details = () => page.locator('.od-details-body');
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s);
const logRow = (name) => page.locator('.od-log tbody tr', { hasText: name }).first();
const cfg = () => JSON.parse(cli('config'));

await check('overview shows the running headless service and its exposure', async () => {
  await page.waitForFunction(() => document.querySelector('[data-testid="state"]')?.textContent === 'Running (opendns serve)');
  let sb;
  await eventually(async () => { sb = await page.locator('.ou-statusbar').innerText(); return sb.includes(`127.0.0.1:${PORT}`) && sb.includes('Running (opendns serve)'); }, async () => sb);
  const ac = await page.locator('[data-testid="allowed-clients"]').innerText();
  assert(ac.includes('127.0.0.0/8') && ac.includes('this computer only'), ac);
  await page.waitForFunction(() => document.querySelector('.od-health')?.innerText.includes('Local test upstream'));
  assert(await page.locator('[data-testid="start"]').count() === 0, 'no start button in the browser bridge');
});

await check('queries sent over UDP appear in the query log with their result', async () => {
  assert(await answer('www.example.test') === '192.0.2.1', 'forwarded');
  assert(await answer('ads.example.test') === '0.0.0.0', 'blocked by the file list');
  assert(await answer('www.example.test') === '192.0.2.1', 'cached');
  await nav('log').click();
  await page.waitForFunction(() => document.querySelectorAll('.od-log tbody tr').length >= 4, null, { timeout: 15000 });
  const outcomes = await page.locator('.od-log tbody tr', { hasText: 'www.example.test' }).locator('[data-outcome]').evaluateAll((l) => l.map((e) => e.dataset.outcome));
  assert(outcomes.includes('forwarded') && outcomes.includes('cached'), outcomes.join());
  const ads = await logRow('ads.example.test').innerText();
  assert(ads.includes('Blocked') && ads.includes('synthetic-ads') && ads.includes('ads.example.test'), ads);
  assert((await logRow('nas.home.arpa').innerText()).includes('Local'), 'local record');
  assert((await logRow('www.example.test').innerText()).includes('127.0.0.0'), 'anonymised client in the log');
  assert(upstream.names.includes('www.example.test.') && !upstream.names.includes('ads.example.test.'), upstream.names.join());
  if (shots) {
    await logRow('ads.example.test').click();
    await page.locator('[data-testid="log-explain"]').waitFor();
    await page.screenshot({ path: join(shots, 'opendns-log-light-1280.png') });
  }
});

await check('blocking a domain from the log changes the answer of the running service', async () => {
  await page.locator('.od-log tbody tr', { hasText: 'www.example.test' }).first().click();
  await details().locator('[data-testid="ask-block"]').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="rule-preview"]')?.innerText.includes('www.example.test and all its subdomains'));
  assert(!cfg().rules.block.length, 'the preview changes nothing');
  await page.locator('[data-testid="rule-confirm"]').click();
  await toastHas('www.example.test is blocked');
  assert(cfg().rules.block.includes('www.example.test'), 'saved in the configuration');
  await until(async () => (await answer('www.example.test')) === '0.0.0.0', 15000, 'blocked answer');
  await page.waitForFunction(() => document.querySelector('[data-testid="log-explain"]')?.textContent.includes('Own rules'));
});

await check('own rules page removes the rule and the domain resolves again', async () => {
  await nav('rules').click();
  const r = page.locator('[data-testid="block-rules"] tr[data-rule="www.example.test"]');
  await r.waitFor();
  await r.locator('button').click();
  await toastHas('www.example.test removed');
  assert(!cfg().rules.block.includes('www.example.test'), 'rule removed from the configuration');
  await until(async () => (await answer('www.example.test')) === '192.0.2.1', 15000, 'forwarded answer');
  await page.locator('[data-testid="allow-rules"] input:not([type=search])').fill('not a domain');
  await page.locator('[data-testid="allow-rules"] button[type=submit]').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="allow-rules"] [role="alert"]')?.textContent.includes('Not a valid domain'));
  assert(cfg().rules.allow.length === 0, 'invalid rule not saved');
});

await check('domain test from the toolbar explains the decision and asks the running service', async () => {
  await page.locator('[data-testid="toolbar-test"]').fill('ads.example.test');
  await page.locator('[data-testid="toolbar-test"]').press('Enter');
  await page.waitForFunction(() => document.querySelector('[data-testid="explain-result"]')?.textContent.includes('Blocked for Default group by synthetic-ads'));
  await page.locator('[data-testid="ask-live"]').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="lookup-result"]')?.textContent.includes('0.0.0.0'));
});

const why = async (name) => {
  await page.locator('[data-testid="toolbar-test"]').fill(name);
  await page.locator('[data-testid="toolbar-test"]').press('Enter');
};
const paneHas = (testid, s) => page.waitForFunction(([id, x]) => document.querySelector(`[data-testid="${id}"]`)?.textContent.includes(x), [testid, s]);

await check('the check sends nothing upstream; a live query makes the CNAME target known', async () => {
  await why('cloaked.example.test');
  await paneHas('explain-result', 'No rule matches');
  await paneHas('explain-targets', 'not in the cache');
  await paneHas('explain-steps', 'Block list Synthetic ads: no match');
  assert(!upstream.names.includes('cloaked.example.test.'), upstream.names.join());
  await page.locator('[data-testid="ask-live"]').click();
  await paneHas('lookup-result', '0.0.0.0');
  await paneHas('explain-result', 'CNAME metrics.example.test');
  await paneHas('explain-steps', 'CNAME target metrics.example.test');
  assert(upstream.names.filter((n) => n === 'cloaked.example.test.').length === 1, upstream.names.join());
});

await check('recently blocked domain is allowed after a preview and undo restores it', async () => {
  await why('nothing.example.test');
  await page.locator('[data-testid="recent-blocked"] button[data-name="cloaked.example.test"]').click();
  await paneHas('explain-result', 'CNAME metrics.example.test');
  const form = page.locator('form[data-form="test"]');
  await form.locator('[data-testid="ask-allow"]').click();
  await paneHas('rule-preview', 'cloaked.example.test and all its subdomains');
  await paneHas('rule-preview', 'Allowed for Default group by Own rules');
  await page.locator('dialog[data-dialog="rule"]').getByRole('button', { name: 'Cancel' }).click();
  assert(cfg().rules.allow.length === 0, 'cancel saves nothing');
  await form.locator('[data-testid="ask-allow"]').click();
  await page.locator('[data-testid="rule-confirm"]').click();
  await toastHas('cloaked.example.test is allowed');
  await until(async () => (await answer('cloaked.example.test')) === '192.0.2.1', 15000, 'allowed answer');
  await paneHas('explain-result', 'Allowed for Default group');
  await page.locator('[data-testid="undo-rule"]').click();
  await eventually(() => cfg().rules.allow.length === 0, 'rule undone');
  await until(async () => (await answer('cloaked.example.test')) === '0.0.0.0', 15000, 'blocked again');
  await page.locator('[data-testid="undo-banner"]').waitFor({ state: 'detached' });
  await why('example.test');
  await paneHas('explain-result', 'No rule matches');
  await form.locator('[data-testid="ask-allow"]').click();
  await paneHas('rule-below', 'Also allows 3 blocked entries');
  await paneHas('rule-below', 'banner.example.test');
  await page.locator('dialog[data-dialog="rule"]').getByRole('button', { name: 'Cancel' }).click();
});

await check('pause for all devices shows a countdown, unblocks and ends with Resume now', async () => {
  assert(await answer('ads.example.test') === '0.0.0.0', 'blocked before');
  await page.locator('[data-testid="pause-open"]').click();
  const dlg = page.locator('dialog[data-dialog="pause"]');
  assert(await dlg.locator('[data-length]').count() === 4, 'four lengths, none unlimited');
  await dlg.locator('[data-length="5m"]').click();
  const banner = page.locator('[data-testid="pause-banner"]');
  await banner.waitFor();
  const first = await banner.locator('.od-countdown').innerText();
  assert(/^(5:00|4:5\d)$/.test(first), first);
  await eventually(async () => (await banner.locator('.od-countdown').innerText()) !== first, 'countdown runs');
  await until(async () => (await answer('ads.example.test')) === '192.0.2.1', 15000, 'unfiltered answer');
  assert(await answer('nas.home.arpa') === '192.168.1.10', 'local record');
  await why('ads.example.test');
  await paneHas('explain-result', 'Filtering is paused for Default group');
  await page.locator('[data-testid="pause-resume"]').click();
  await banner.waitFor({ state: 'detached' });
  await until(async () => (await answer('ads.example.test')) === '0.0.0.0', 15000, 'filtered again');
  await paneHas('explain-result', 'Blocked for Default group');
});

await check('local record added in the form is answered by the service; invalid values are refused', async () => {
  await nav('records').click();
  await page.getByRole('button', { name: 'Add record' }).first().click();
  const f = page.locator('form[data-form="record"]');
  await f.getByLabel('Name').fill('printer.home.arpa');
  await f.getByLabel('Value').fill('999.1.1.1');
  await f.getByRole('button', { name: 'Save' }).click();
  await page.waitForFunction(() => document.querySelector('form[data-form="record"] [role="alert"]')?.textContent.includes('Invalid value for Value'));
  assert(cfg().records.length === 1, 'invalid record not saved');
  await f.getByLabel('Value').fill('192.168.1.30');
  await f.getByRole('button', { name: 'Save' }).click();
  await toastHas('printer.home.arpa saved');
  await page.locator('.od-records tr[data-name="printer.home.arpa"]').waitFor();
  assert(cfg().records.some((r) => r.name === 'printer.home.arpa' && r.value === '192.168.1.30'), 'record saved');
  await until(async () => (await answer('printer.home.arpa')) === '192.168.1.30', 15000, 'local answer');
});

await check('a client group without filtering lets its clients resolve blocked domains', async () => {
  await nav('groups').click();
  await page.getByRole('button', { name: 'Add group' }).click();
  const f = page.locator('form[data-form="group"]');
  await f.getByLabel('Name').fill('Unfiltered test');
  await f.getByLabel('Clients').fill('127.0.0.1/32');
  await f.locator('[data-testid="group-blocking"]').uncheck();
  await f.getByRole('button', { name: 'Save' }).click();
  await toastHas('Unfiltered test saved');
  assert(cfg().groups.some((g) => g.id === 'unfiltered-test' && !g.blocking), 'group saved');
  await until(async () => (await answer('banner.example.test')) === '192.0.2.1', 15000, 'unfiltered answer');
  await page.locator('.od-groups tr[data-id="unfiltered-test"]').click();
  await page.getByRole('button', { name: 'Remove' }).click();
  await page.locator('dialog[open]').getByRole('button', { name: 'Remove' }).click();
  await toastHas('Unfiltered test removed');
  await until(async () => (await answer('banner.example.test')) === '0.0.0.0', 15000, 'filtered again');
});

await check('filter lists show entries; suggestions carry licences and none is active', async () => {
  await nav('lists').click();
  const r = page.locator('.od-lists tr[data-id="synthetic-ads"]');
  await r.waitFor();
  let t;
  await eventually(async () => { t = await r.innerText(); return t.includes('Synthetic ads') && t.includes('3') && t.includes('Active'); }, async () => t);
  await r.click();
  await page.waitForFunction(() => document.querySelector('form[data-form="list"]')?.innerText.includes('Last update'));
  await page.getByRole('button', { name: 'Suggested lists' }).first().click();
  const dlg = page.locator('dialog[data-dialog="presets"]');
  await dlg.waitFor();
  let text;
  await eventually(async () => { text = await dlg.innerText(); return text.includes('MIT') && text.includes('GPL-3.0') && text.includes('None is active by default'); }, async () => text.slice(0, 300));
  if (shots) await page.screenshot({ path: join(shots, 'opendns-presets-light-1280.png') });
  await dlg.getByRole('button', { name: 'Close' }).click();
  assert(cfg().lists.length === 1, 'no list was added');
  await page.getByRole('button', { name: 'Add list' }).first().click();
  const f = page.locator('form[data-form="list"]');
  await f.locator('.od-dhead', { hasText: 'New list' }).waitFor();
  await f.getByLabel('Name', { exact: true }).fill('Plain http list');
  await f.getByLabel('Address', { exact: true }).fill('http://lists.example.test/hosts.txt');
  await f.getByRole('button', { name: 'Save' }).click();
  await page.waitForFunction(() => document.querySelector('form[data-form="list"] [role="alert"]')?.textContent.includes('only https://'));
  assert(cfg().lists.length === 1, 'http list refused');
});

await check('settings refuse an open resolver and a public bind without confirmation', async () => {
  await nav('settings').click();
  await page.locator('[data-testid="allowed-clients-input"]').fill('127.0.0.0/8\n0.0.0.0/0');
  await page.locator('[data-testid="settings-save"]').click();
  await page.waitForFunction(() => document.querySelector('#set-exposure [role="alert"]')?.textContent.includes('An open resolver is never allowed'));
  await page.locator('[data-testid="allowed-clients-input"]').fill('127.0.0.0/8\n192.168.1.0/24');
  await page.locator('[data-testid="listen-address"]').fill('0.0.0.0');
  await page.locator('[data-testid="settings-save"]').click();
  await page.waitForFunction(() => document.querySelector('#set-listen [role="alert"]')?.textContent.includes('Confirm public exposure'));
  const c = cfg();
  assert(c.listen.address === '127.0.0.1' && c.exposure.allowed_clients.length === 2, JSON.stringify(c.exposure));
  await page.getByRole('button', { name: 'Revert' }).click();
});

await check('privacy setting off stops writing the query log', async () => {
  await page.locator('[data-testid="log-mode"]').selectOption('off');
  await page.locator('[data-testid="settings-save"]').click();
  await toastHas('Settings saved');
  assert(cfg().privacy.log_mode === 'off', 'saved');
  await new Promise((r) => setTimeout(r, 1500));
  await answer('after-off.example.test');
  await new Promise((r) => setTimeout(r, 1000));
  const log = JSON.parse(execFileSync(bin, ['--data', data, 'ipc', 'querylog', JSON.stringify({ filter: { q: 'after-off' } })], { encoding: 'utf8' })).ok;
  assert(log.rows.length === 0, `log rows ${log.rows.length}`);
  await nav('rules').click();
  await paneHas('recent-blocked', 'The query log is off');
  assert(await page.locator('[data-testid="recent-blocked"] li').count() === 0, 'no domain shown while the log is off');
  await nav('settings').click();
  await page.locator('[data-testid="log-mode"]').selectOption('anonymised');
  await page.locator('[data-testid="settings-save"]').click();
  await toastHas('Settings saved');
  const until = Date.now() + 10000;
  while (cfg().privacy.log_mode !== 'anonymised' && Date.now() < until) await new Promise((r) => setTimeout(r, 100));
  assert(cfg().privacy.log_mode === 'anonymised', 'restored');
});

await check('statistics count blocked domains', async () => {
  await nav('stats').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="top-blocked"]')?.innerText.includes('ads.example.test'));
  await page.waitForFunction(() => document.querySelector('[data-testid="by-outcome"]')?.innerText.includes('Blocked'));
});

await check('German with Swiss formats and dark theme', async () => {
  await nav('settings').click();
  await page.locator('[data-testid="lang"]').selectOption('de');
  await page.waitForFunction(() => document.querySelector('.ou-nav button[data-page="log"]')?.textContent.includes('Abfrageprotokoll'));
  await page.locator('.ou-nav button[data-page="log"]').click();
  await page.locator('.od-log tbody tr').first().click();
  let d;
  await eventually(async () => { d = await details().innerText(); return /\d\d\.\d\d\.\d{4}/.test(d); }, async () => d);
  assert((await page.locator('.ou-statusbar').innerText()).includes('Abfragen'), 'status bar in German');
  if (shots) await page.screenshot({ path: join(shots, 'opendns-de-light-1280.png') });
  await page.locator('.ou-nav button[data-page="settings"]').click();
  await page.locator('[data-testid="theme"]').selectOption('dark');
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark theme');
  const dismiss = () => page.locator('.ou-toast button').evaluateAll((l) => l.forEach((b) => b.click()));
  await why('cloaked.example.test');
  await paneHas('explain-steps', 'CNAME-Ziel');
  await dismiss();
  await page.locator('[data-testid="pause-open"]').click();
  await page.locator('dialog[data-dialog="pause"]').getByText('Filter pausieren').waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'opendns-pause-de-dark-1280.png') });
  await page.locator('[data-length="tomorrow"]').click();
  await page.locator('[data-testid="pause-banner"]', { hasText: 'Alle Geräte' }).waitFor();
  await page.locator('[data-testid="pause-resume"]').click();
  await paneHas('explain-result', 'blockiert');
  await page.locator('form[data-form="test"] [data-testid="ask-allow"]').click();
  await paneHas('rule-preview', 'alle Subdomains');
  await dismiss();
  if (shots) await page.screenshot({ path: join(shots, 'opendns-rule-de-dark-1280.png') });
  await page.locator('[data-testid="rule-confirm"]').click();
  await page.locator('[data-testid="undo-banner"]').waitFor();
  cli('pause', '30m');
  await page.locator('[data-testid="pause-banner"]').waitFor();
  await dismiss();
  if (shots) await page.screenshot({ path: join(shots, 'opendns-why-paused-de-dark-1280.png') });
  cli('resume');
  await page.locator('[data-testid="pause-banner"]').waitFor({ state: 'detached' });
  await paneHas('explain-result', 'erlaubt');
  await page.locator('[data-testid="undo-rule"]').click();
  await paneHas('explain-result', 'blockiert');
  await dismiss();
  if (shots) await page.screenshot({ path: join(shots, 'opendns-why-de-dark-1280.png') });
  await page.locator('.ou-nav button[data-page="settings"]').click();
  await page.locator('[data-testid="lang"]').selectOption('en');
  await page.locator('[data-testid="theme"]').selectOption('light');
});

await check('no console errors', async () => {
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) {
  await page.evaluate(() => { localStorage.setItem('opendns.theme', 'light'); location.hash = '#overview'; });
  await page.reload();
  await page.waitForFunction(() => document.querySelector('.od-health')?.innerText.includes('Local test upstream') && document.querySelector('.od-chart svg'));
  await page.screenshot({ path: join(shots, 'opendns-overview-light-1280.png') });
  await page.evaluate(() => { location.hash = '#lists'; });
  await page.reload();
  await page.locator('.od-lists tr[data-id="synthetic-ads"]').click();
  await page.waitForFunction(() => document.querySelector('form[data-form="list"]')?.innerText.includes('Last update'));
  await page.screenshot({ path: join(shots, 'opendns-lists-light-1280.png') });
  await page.evaluate(() => { location.hash = '#settings'; });
  await page.reload();
  await page.locator('#set-exposure').waitFor();
  await page.screenshot({ path: join(shots, 'opendns-settings-light-1280.png') });
  await page.evaluate(() => { localStorage.setItem('opendns.theme', 'dark'); });
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.evaluate(() => { location.hash = '#log'; });
    await page.reload();
    await logRow('ads.example.test').click();
    await page.locator('[data-testid="log-explain"]').waitFor();
    await page.screenshot({ path: join(shots, `opendns-dark-${w}.png`) });
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.evaluate(() => { location.hash = '#overview'; });
  await page.reload();
  await page.waitForFunction(() => document.querySelector('.od-chart svg'));
  await page.screenshot({ path: join(shots, 'opendns-overview-dark-1280.png') });
}

await browser.close();
await server.close();
serve.kill();
upstream.close();
await until(() => serve.exitCode !== null || serve.signalCode !== null, 10000, 'service exit');
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
