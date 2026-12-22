import { createServer } from 'vite';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const fixtures = resolve(app, '../crates/openaudit-core/tests/fixtures');
const bin = process.env.OPENAUDIT_BIN ?? resolve(app, '../target/debug/openaudit' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openaudit-e2e-'));
const host = join(dir, 'host');
const data = join(dir, 'data');
const out = join(dir, 'out');
const project = join(dir, 'rust-app');
mkdirSync(out);
cpSync(join(fixtures, 'hosts', 'linux-weak'), host, { recursive: true });
cpSync(join(fixtures, 'projects', 'rust-app'), project, { recursive: true });
const tree = (root) => readdirSync(root, { recursive: true }).sort().map((f) => { const p = join(root, f); try { return `${f}:${readFileSync(p).length}`; } catch { return f; } }).join('|');
const advBefore = tree(join(fixtures, 'advisories'));
process.env.OPENAUDIT_BIN = bin;
process.env.OPENAUDIT_BRIDGE_DATA = data;
process.env.OPENAUDIT_FIXTURE = host;

const port = Number(process.env.PORT ?? 5233);
const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`); }
}
const assert = (c, m) => { if (!c) throw new Error(m); };

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.addInitScript(() => { if (!localStorage.getItem('openaudit.theme')) localStorage.setItem('openaudit.theme', 'light'); });
await page.goto(`http://localhost:${port}/`);

const nav = (v) => page.locator(`.ou-nav button[data-view="${v}"]`);
const tid = (x) => page.getByTestId(x);
const text = async (l) => (await l.innerText()).replace(/\s+/g, ' ');
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s);
const dismiss = () => page.evaluate(() => document.querySelectorAll('.ou-toast button').forEach((b) => b.click()));
const finding = (rule) => page.locator(`[data-testid="findings-table"] tr[data-key="${rule}"]`);

await check('fixture mode is labelled and the empty state offers a read-only audit', async () => {
  await tid('fixture-banner').waitFor();
  assert((await text(tid('fixture-banner'))).includes('FIXTURE MODE') && (await text(tid('fixture-banner'))).includes(host), await text(tid('fixture-banner')));
  const ov = await text(tid('overview'));
  assert(ov.includes('No audit has been run yet') && ov.includes('changes nothing'), ov);
  assert((await text(page.locator('.ou-statusbar'))).includes('FIXTURE MODE'), 'status bar label');
});

await check('run audit shows score, counts, top priorities and what was not checked', async () => {
  await tid('run-audit').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="score"]')?.textContent === '32');
  const st = await text(tid('status-counts'));
  assert(st.includes('Failed 24') && st.includes('Not checked (needs administrator) 3') && st.includes('Passed 11'), st);
  const sv = await text(tid('severity-counts'));
  assert(sv.includes('Critical 3') && sv.includes('High 3'), sv);
  const top = await text(tid('top-findings'));
  assert(top.includes('OA-L-012') && top.includes('10.5') && top.includes('network, port is listening'), top);
  const nc = await text(tid('not-checked'));
  assert(nc.includes('needs administrator rights'), nc);
  assert((await text(nav('findings'))).includes('24'), await text(nav('findings')));
  assert((await text(page.locator('.ou-statusbar'))).includes('fixture-linux-01'), 'status bar host');
  await dismiss();
  if (shots) await page.screenshot({ path: join(shots, 'openaudit-browser-overview-light-1280.png') });
});

const todo = (rule) => page.locator(`[data-todo="${rule}"]`);
const eventually = async (l, want) => {
  let got = '';
  for (let i = 0; i < 100; i++) {
    got = await l.count() ? await text(l.first()) : '';
    if (want(got)) return got;
    await page.waitForTimeout(100);
  }
  throw new Error(`not reached: ${got.slice(0, 300)}`);
};
const sshdConfig = join(host, 'files/etc/ssh/sshd_config');
const sshdBefore = readFileSync(sshdConfig, 'utf8');

await check('to do: five findings in plain words, unchecked ones named, no settings button on Linux', async () => {
  const s = await eventually(tid('todo'), (x) => x.includes('To do'));
  assert(await page.locator('[data-todo]').count() === 5, 'five cards');
  assert(s.includes('How to fix it') && s.includes('can sign in over the network') && s.includes('3 checks could not be done and do not count as fine'), s);
  assert(await tid('open-page').count() === 0, 'no settings button');
  assert(await page.evaluate(() => !!(document.querySelector('[data-testid="todo"]').compareDocumentPosition(document.querySelector('[data-testid="score"]')) & Node.DOCUMENT_POSITION_FOLLOWING)), 'to do comes first');
  assert(await tid('since').count() === 0, 'no comparison on the first run');
});

await check('check again reads one finding and says whether it is fixed', async () => {
  await todo('OA-L-012').getByTestId('recheck').click();
  await eventually(todo('OA-L-012').getByTestId('recheck-result'), (x) => x.includes('Not fixed yet.') && x.includes('yes'));
  writeFileSync(sshdConfig, sshdBefore.replace(/PermitRootLogin yes/i, 'PermitRootLogin no'));
  await todo('OA-L-012').getByTestId('recheck').click();
  await eventually(todo('OA-L-012').getByTestId('recheck-result'), (x) => x.includes('Fixed.'));
  assert(await tid('score').innerText() === '32', 'stored run unchanged');
  writeFileSync(sshdConfig, sshdBefore);
  await todo('OA-L-012').getByTestId('recheck').click();
  await eventually(todo('OA-L-012').getByTestId('recheck-result'), (x) => x.includes('Not fixed yet.'));
});

await check('accept needs a reason and a date, leaves the to-do list, shows both scores and returns when the value changes', async () => {
  await todo('OA-L-012').getByTestId('accept').click();
  const ok = page.locator('dialog[open] footer .ou-primary');
  assert(await ok.isDisabled(), 'reason required');
  await page.fill('[data-testid="accept-reason"]', 'Only reachable at home');
  await page.fill('[data-testid="accept-until"]', '');
  assert(await ok.isDisabled(), 'date required');
  await page.fill('[data-testid="accept-until"]', '2099-01-01');
  await ok.click();
  await eventually(page.locator('dialog[open] [role="alert"]'), (x) => x.includes('one year'));
  const day = new Date(Date.now() + 30 * 86400000).toISOString().slice(0, 10);
  await page.fill('[data-testid="accept-until"]', day);
  await ok.click();
  await todo('OA-L-012').waitFor({ state: 'detached' });
  assert(await page.locator('[data-todo]').count() === 5, 'next finding moves up');
  const list = await eventually(tid('accepted'), (x) => x.includes('Only reachable at home'));
  assert(list.includes(day.split('-').reverse().join('/')) && list.includes('Accepted'), list);
  const alt = Number((await text(tid('score-without'))).match(/(\d+) \/ 100/)[1]);
  assert(await tid('score').innerText() === '32' && alt > 32, `scores ${alt}`);
  await dismiss();
  if (shots) await page.screenshot({ path: join(shots, 'openaudit-browser-todo-light-1280.png') });

  writeFileSync(sshdConfig, sshdBefore.replace(/PermitRootLogin yes/i, 'PermitRootLogin maybe'));
  await tid('run-audit').click();
  await eventually(todo('OA-L-012'), (x) => x.includes('the value has changed'));
  await eventually(tid('since'), (x) => x.includes('Nothing fixed and nothing new since'));
  assert(await tid('score-without').count() === 0, 'one score again');
  writeFileSync(sshdConfig, sshdBefore);
  await tid('revoke').click();
  await page.locator('dialog[open] footer .ou-danger').click();
  await tid('accepted').waitFor({ state: 'detached' });
  await nav('history').click();
  await page.locator('[data-testid="runs-table"] tbody tr').first().getByRole('button', { name: 'Delete run' }).click();
  await page.locator('dialog[open] footer .ou-danger').click();
  await page.waitForFunction(() => document.querySelectorAll('[data-testid="runs-table"] tbody tr').length === 1);
  await nav('overview').click();
  await eventually(tid('todo'), (x) => x.includes('To do'));
  await dismiss();
});

await check('finding detail shows source, raw value, priority reason and remediation without running it', async () => {
  await page.locator('[data-testid="top-findings"] tr[data-key="OA-L-012"]').click();
  await tid('finding-detail').waitFor();
  assert(await finding('OA-L-012').getAttribute('aria-selected') === 'true', 'row selected');
  const d = await text(tid('finding-detail'));
  assert(d.includes('file /etc/ssh/sshd_config') && d.includes('permitrootlogin yes'), d);
  assert(d.includes('severity weight 7 (High) × exposure factor 1.5 (network, port is listening) (0.0.0.0:22)'), d);
  assert(d.includes("Set 'PermitRootLogin no'") && d.includes('sudo sshd -t && sudo systemctl reload ssh') && d.includes('does not run this command'), d);
  assert(d.includes('Match blocks'), 'note shown');
  if (shots) await page.screenshot({ path: join(shots, 'openaudit-browser-findings-light-1280.png') });
});

await check('findings filter, search, sort and keyboard navigation', async () => {
  await page.selectOption('[data-testid="filter-status"]', 'needs_admin');
  await page.waitForFunction(() => document.querySelectorAll('[data-testid="findings-table"] tbody tr').length === 3);
  await finding('OA-L-023').click().catch(async () => { await page.locator('[data-testid="findings-table"] tbody tr').first().click(); });
  const r = await text(tid('reason'));
  assert(r.includes('administrator'), r);
  await page.selectOption('[data-testid="filter-status"]', '');
  await page.fill('[data-testid="search"]', 'sshd');
  await page.waitForFunction(() => { const n = document.querySelectorAll('[data-testid="findings-table"] tbody tr').length; return n > 0 && n < 10; });
  const rows = await page.locator('[data-testid="findings-table"] tbody tr').count();
  for (let i = 0; i < rows; i++) assert((await text(page.locator('[data-testid="findings-table"] tbody tr').nth(i))).match(/SSH|ssh/), 'search hit');
  await page.fill('[data-testid="search"]', '');
  await page.locator('[data-testid="findings-table"] th', { hasText: 'Rule' }).click();
  const first = await page.locator('[data-testid="findings-table"] tbody tr').first().getAttribute('data-key');
  assert(first === 'OA-L-001', `sorted first ${first}`);
  await page.locator('[data-testid="findings-table"] tbody tr').first().click();
  await page.keyboard.press('ArrowDown');
  const sel = await page.locator('[data-testid="findings-table"] tr[aria-selected="true"]').getAttribute('data-key');
  assert(sel === 'OA-L-002', `arrow moved to ${sel}`);
  await page.keyboard.press('Shift+F10');
  await page.locator('.oa-menu').waitFor();
  assert((await text(page.locator('.oa-menu'))).includes('Copy rule ID'), 'context menu');
  await page.keyboard.press('Escape');
  await page.locator('[data-testid="findings-table"] th', { hasText: 'Priority' }).click();
});

await check('software inventory lists the packages read from dpkg', async () => {
  await page.keyboard.press('Control+3');
  await tid('software-table').waitFor();
  const t = await text(tid('software-table'));
  assert(t.includes('fixture-openssh-server') && t.includes('fixture-bash') && !t.includes('fixture-removed'), t);
  assert((await text(page.locator('.oa-head'))).includes('/var/lib/dpkg/status'), 'source shown');
});

await check('dependency advisories: import offline DB, add project, matches with fixed versions', async () => {
  await nav('dependencies').click();
  assert((await text(page.locator('.oa-main'))).includes('No advisory database imported'), 'no db');
  await tid('import-advisories').click();
  await page.fill('[data-testid="advisories-path"]', 'relative/path');
  await page.locator('dialog[open] footer .ou-primary').click();
  await page.waitForFunction(() => document.querySelector('dialog[open] [role="alert"]')?.textContent.includes('Not an absolute path'));
  await page.fill('[data-testid="advisories-path"]', join(fixtures, 'advisories'));
  await page.locator('dialog[open] footer .ou-primary').click();
  await toastHas('6 advisories imported');
  await tid('add-project').click();
  await page.fill('[data-testid="project-path"]', project);
  await page.locator('dialog[open] footer .ou-primary').click();
  await tid('deps-table').waitFor();
  const t = await text(tid('deps-table'));
  assert(t.includes('TEST-OSV-2026-0001') && t.includes('fixture-http') && t.includes('1.0.2') && t.includes('RUSTSEC-0000-0001'), t);
  await page.locator('[data-testid="deps-table"] tbody tr').first().click();
  const d = await text(tid('dep-detail'));
  assert(d.includes('CVSS 9.8') && d.includes('CVSS:3.1/AV:N') && d.includes('1.0.3') && d.includes('Cargo.lock'), d);
  assert((await text(tid('projects'))).includes('Cargo.lock: 4 packages') || (await text(tid('projects'))).includes('Cargo.lock'), await text(tid('projects')));
  await dismiss();
  if (shots) await page.screenshot({ path: join(shots, 'openaudit-browser-dependencies-light-1280.png') });
});

await check('own baseline: duplicate, edit a rule, save, compare with the run and activate', async () => {
  await nav('baselines').click();
  await tid('rules-table').waitFor();
  assert((await text(page.locator('.oa-bl-bar').first())).includes('built-in, read-only'), 'builtin read-only');
  assert(await tid('rule-severity').isDisabled(), 'editor disabled for built-in');
  await tid('duplicate-baseline').click();
  await page.fill('[data-testid="duplicate-name"]', 'Server policy');
  await page.locator('dialog[open] footer .ou-primary').click();
  await toastHas('Server policy created');
  await page.locator('[data-testid="rules-table"] tr[data-key="OA-L-022"]').click();
  await page.selectOption('[data-testid="rule-severity"]', 'high');
  await page.fill('[data-testid="rule-expected"]', '100000');
  await page.locator('[data-testid="rules-table"] tr[data-key="OA-L-012"] input[type="checkbox"]').uncheck();
  assert(await tid('evaluate').isDisabled(), 'evaluate needs saved baseline');
  await page.keyboard.press('Control+s');
  await toastHas('Server policy saved');
  await tid('evaluate').click();
  const e = await text(tid('eval-result'));
  assert(/score \d+: 22 failed/.test(e), e);
  await tid('use-baseline').click();
  await toastHas('is now the active baseline');
  const list = await text(tid('baseline-list'));
  assert(list.includes('Server policy') && list.includes('74/75'), list);
  if (shots) await page.screenshot({ path: join(shots, 'openaudit-browser-baselines-light-1280.png') });
  await dismiss();
});

await check('history: second run after a fix, comparison shows fixed findings', async () => {
  writeFileSync(join(host, 'files/etc/passwd'), 'root:x:0:0:root:/root:/bin/bash\nalice:x:1000:1000::/home/alice:/bin/bash\nnobody:x:65534:65534::/:/usr/sbin/nologin\n');
  await tid('run-audit').click();
  await toastHas('Audit finished');
  const line = await eventually(tid('since'), (x) => / fixed, 0 new since /.test(x));
  assert(Number(line.match(/(\d+) fixed/)[1]) >= 2 && line.includes('other baseline'), line);
  await nav('history').click();
  await tid('runs-table').waitFor();
  assert(await page.locator('[data-testid="runs-table"] tbody tr').count() === 2, 'two runs');
  await tid('compare').click();
  await tid('changes-table').waitFor();
  const c = await text(tid('comparison'));
  assert(c.includes('fixed') && c.includes('The runs used different baselines'), c);
  const fixed = await page.locator('[data-testid="changes-table"] tr[data-kind="fixed"]').count();
  assert(fixed >= 2, `fixed ${fixed}`);
  assert((await text(tid('changes-table'))).includes('OA-L-019'), 'OA-L-019 fixed');
  await dismiss();
  if (shots) await page.screenshot({ path: join(shots, 'openaudit-browser-history-light-1280.png') });
});

await check('export dialog writes an HTML report without scripts and without the host name', async () => {
  await page.keyboard.press('Control+e');
  await page.locator('dialog[open][data-dialog="export"]').waitFor();
  await page.check('dialog[open] input[value="html"]');
  await page.check('[data-testid="hide-host"]');
  await page.fill('[data-testid="export-dir"]', out);
  await page.locator('dialog[open] footer .ou-primary').click();
  await toastHas('Exported');
  const files = readdirSync(out);
  assert(files.length === 1 && files[0].endsWith('.html') && !files[0].includes('fixture-linux-01'), files.join(','));
  const html = readFileSync(join(out, files[0]), 'utf8');
  assert(!html.toLowerCase().includes('<script') && !html.includes('fixture-linux-01') && html.includes('OA-L-022') && !html.includes('OA-L-012'), 'html content');
  await dismiss();
});

await check('German with Swiss formats', async () => {
  await tid('settings').click();
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.locator('dialog[open] footer button', { hasText: 'Schliessen' }).click();
  await nav('overview').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="status-counts"]')?.innerText.includes('Nicht bestanden'));
  const sb = await text(page.locator('.ou-statusbar'));
  assert(/\d\d\.\d\d\.\d{4}/.test(sb) && sb.includes('FIXTURE-MODUS'), sb);
  assert((await text(tid('status-counts'))).includes('Nicht geprüft (Administrator nötig)'), 'de status');
  if (shots) await page.screenshot({ path: join(shots, 'openaudit-browser-de-light-1280.png') });
  await eventually(tid('todo'), (x) => x.includes('Zu tun') && x.includes('So beheben Sie es'));
  const first = page.locator('[data-todo]').first();
  await first.getByTestId('accept').click();
  await page.fill('[data-testid="accept-reason"]', 'Testgerät ohne wichtige Daten');
  if (shots) await page.screenshot({ path: join(shots, 'openaudit-browser-accept-de-light-1280.png') });
  await page.locator('dialog[open] footer .ou-primary').click();
  await eventually(tid('accepted'), (x) => x.includes('Testgerät') && x.includes('Akzeptiert'));
  await eventually(tid('since'), (x) => x.includes(' behoben, 0 neu seit '));
  await dismiss();
  if (shots) {
    await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'dark'));
    await page.evaluate(() => { document.querySelector('[data-testid="overview"]').scrollTop = 0; });
    await page.screenshot({ path: join(shots, 'openaudit-browser-todo-de-dark-1280.png') });
    await tid('accepted').scrollIntoViewIfNeeded();
    await page.screenshot({ path: join(shots, 'openaudit-browser-accepted-de-dark-1280.png') });
    await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
  }
  await tid('settings').click();
  await page.selectOption('dialog[open] select[aria-label="Sprache"]', 'en');
  await page.locator('dialog[open] footer button', { hasText: 'Close' }).click();
});

await check('Windows: the settings button sends a name from the fixed list, never an address', async () => {
  const asked = [];
  const winData = join(dir, 'data-win');
  process.env.OPENAUDIT_FIXTURE = join(fixtures, 'hosts', 'windows-basic');
  process.env.OPENAUDIT_BRIDGE_DATA = winData;
  await page.route('**/__bridge/call', async (route) => {
    const b = JSON.parse(route.request().postData());
    if (b.cmd === 'open_settings_page') { asked.push(b.args.page); return route.fulfill({ json: { ok: null } }); }
    const res = await route.fetch();
    const j = await res.json();
    if (b.cmd === 'info') j.ok.can_open_settings = true;
    return route.fulfill({ response: res, json: j });
  });
  await page.reload();
  await tid('run-audit').click();
  await eventually(tid('todo'), (x) => x.includes('The Windows firewall is switched off for public networks'));
  await todo('OA-W-006').getByTestId('open-page').click();
  for (let i = 0; i < 50 && !asked.length; i++) await page.waitForTimeout(100);
  assert(asked.join() === 'firewall', `asked ${asked}`);
  await dismiss();
  if (shots) await page.screenshot({ path: join(shots, 'openaudit-browser-todo-windows-light-1280.png') });
  await page.unroute('**/__bridge/call');
  process.env.OPENAUDIT_FIXTURE = host;
  process.env.OPENAUDIT_BRIDGE_DATA = data;
});

await check('advisory sources were not modified and no console errors', async () => {
  assert(tree(join(fixtures, 'advisories')) === advBefore, 'advisory fixtures changed');
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) {
  await page.evaluate(() => localStorage.setItem('openaudit.theme', 'light'));
  await page.reload();
  await nav('findings').click();
  await page.locator('[data-testid="findings-table"] tbody tr').first().click();
  await tid('finding-detail').waitFor();
  await page.screenshot({ path: join(shots, 'openaudit-browser-light-1280.png') });
  await page.evaluate(() => localStorage.setItem('openaudit.theme', 'dark'));
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await nav('findings').click();
    await page.locator('[data-testid="findings-table"] tbody tr').first().click();
    await tid('finding-detail').waitFor();
    await page.screenshot({ path: join(shots, `openaudit-browser-dark-${w}.png`) });
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.evaluate(() => localStorage.setItem('openaudit.theme', 'light'));
}

if (!process.env.NO_REAL) {
  await check('real run on this computer (not a fixture): read-only, sources and timings shown', async () => {
    delete process.env.OPENAUDIT_FIXTURE;
    process.env.OPENAUDIT_BRIDGE_DATA = join(dir, 'data-real');
    await page.reload();
    await tid('run-audit').waitFor();
    assert(await tid('fixture-banner').count() === 0, 'no fixture banner in real mode');
    const t0 = Date.now();
    await tid('run-audit').click();
    await page.waitForFunction(() => /^\d+$/.test(document.querySelector('[data-testid="score"]')?.textContent ?? ''), null, { timeout: 120000 });
    console.log(`     real run in the browser took ${Date.now() - t0} ms (including the CLI bridge)`);
    const ov = await text(tid('overview'));
    assert(ov.includes(hostname()) || ov.includes(hostname().toUpperCase()), `host ${hostname()} not in overview`);
    assert(!ov.includes('fixture'), 'no fixture badge');
    await nav('findings').click();
    await page.locator('[data-testid="findings-table"] tbody tr').first().click();
    const d = await text(tid('finding-detail'));
    assert(/Read from (file|command|registry|directory|PowerShell|API)/i.test(d) || d.includes('Read from'), d.slice(0, 300));
  });
}

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
