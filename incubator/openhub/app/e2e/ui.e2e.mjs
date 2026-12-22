import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { makeFixture } from './fixture.mjs';
import { controlledCatalogue } from './controlled.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENHUB_BIN ?? resolve(app, '../target/debug/openhub' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openhub-e2e-'));
const fx = makeFixture(dir, bin);
process.env.OPENHUB_BIN = bin;
process.env.OPENHUB_BRIDGE_ROOT = join(dir, 'hub');

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5199, strictPort: true }, logLevel: 'error' });
await server.listen();
const url = 'http://localhost:5199/';

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name);
    console.log(`FAIL ${name}\n     ${(process.env.FAIL_SHOTS ? e.message : e.message.split('\n')[0])}`);
    if (process.env.FAIL_SHOTS) await page.screenshot({ path: join(process.env.FAIL_SHOTS, `${name.replace(/\W+/g, '-').slice(0, 60)}.png`) }).catch(() => {});
  }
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
const errors = [];
const page = await browser.newPage({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
const row = (name) => page.locator('.hub-table tbody tr', { hasText: name });
const toastText = () => page.locator('.ou-toast').allInnerTexts().then((l) => l.join(' | '));

await page.goto(url);
await page.waitForLoadState('networkidle');
await page.waitForTimeout(500);

await check('setup screen asks for a catalogue and a key', async () => {
  await page.waitForSelector('.hub-setup');
  await page.fill('#s-src', fx.source);
  await page.fill('#s-key-0', '{"key_id":"bad","public_key":"AAAA"}');
  await page.click('.hub-setup button.ou-primary');
  await page.waitForSelector('.hub-setup .ou-inline-msg.ou-error');
  await page.fill('#s-key-0', fx.publicKey);
  await page.click('.hub-setup button.ou-primary');
  await page.waitForSelector('.hub-table');
});

await check('library lists the verified catalogue', async () => {
  await page.waitForSelector('.hub-st-ok');
  let n;
  await eventually(async () => { n = await page.locator('.hub-table tbody tr').count(); return n === 5; }, async () => `expected 5 apps, got ${n}`);
  assert((await row('OpenVault').innerText()).includes('Experimental only'), 'experimental-only app is labelled on stable');
  assert(await row('OpenVault').locator('button').count() === 0, 'and cannot be installed on stable');
  assert((await page.locator('.ou-statusbar').innerText()).includes('sequence 1'), 'status shows sequence');
});

if (shots) await page.screenshot({ path: join(shots, 'openhub-library-empty-1280.png') });

await check('install a zip package', async () => {
  await row('OpenSearch').locator('button:has-text("Install")').click();
  await page.waitForSelector('.ou-toast.ou-ok');
  assert((await toastText()).includes('OpenSearch 0.3.0 installed'), await toastText());
  await row('OpenSearch').locator('.ou-badge.ou-ok').waitFor();
  assert(existsSync(join(dir, 'hub/apps/opensearch/0.3.0/bin/run.sh')), 'files on disk');
});

await check('installer package is only downloaded', async () => {
  await row('OpenDisk').click();
  await page.locator('.hub-details button:has-text("Install")').click();
  await page.waitForSelector('.ou-toast.ou-warn');
  assert((await toastText()).includes('Start it yourself'), await toastText());
  assert(/Publisher signature not checked|no publisher signature/.test(await toastText()), await toastText());
  assert(await row('OpenDisk').locator('.ou-badge.ou-ok').count() === 0, 'not marked installed');
});

await check('refresh finds an update and update all installs it', async () => {
  fx.publishUpdate();
  await page.click('button:has-text("Refresh")');
  await page.locator('button:has-text("Update all (1)")').waitFor();
  await page.locator('nav button:has-text("Updates")').click();
  await eventually(async () => await page.locator('.hub-table tbody tr').count() === 1, 'updates list has one row');
  await page.click('button:has-text("Update all (1)")');
  await page.locator('.ou-toast:has-text("OpenSearch 0.4.0 installed")').waitFor();
  await page.locator('nav button:has-text("All applications")').click();
  await row('OpenSearch').locator('td:nth-child(3):has-text("0.4.0")').waitFor();
});

if (shots) await page.screenshot({ path: join(shots, 'openhub-library-1280.png') });

await check('rollback asks first and goes back', async () => {
  await row('OpenSearch').click();
  await page.locator('.hub-details button:has-text("Previous version")').click();
  await page.locator('dialog[open]:has-text("Go back to OpenSearch 0.3.0?")').waitFor();
  await page.locator('dialog[open] button:has-text("Previous version")').click();
  await page.locator('.ou-toast:has-text("now runs 0.3.0")').waitFor();
});

await check('integrity tab separates installed and available package', async () => {
  await page.locator('.hub-details [role=tab]:has-text("Integrity")').click();
  const cells = async (label) => page.locator(`.hub-integrity tr:has(th:text-is("${label}")) td`).allInnerTexts();
  const [iv, av] = await cells('Version');
  assert(iv === '0.3.0' && av === '0.4.0', `versions ${iv} / ${av}`);
  const [ih, ah] = await cells('Checksum');
  assert(/^[0-9a-f]{64}$/.test(ih) && /^[0-9a-f]{64}$/.test(ah) && ih !== ah, `checksums ${ih} / ${ah}`);
  const [is, as] = await cells('Update metadata');
  assert(is === 'signed catalogue, sequence 1' && as === 'signed catalogue, sequence 2', `installed from sequence 1, catalogue at 2: ${is} / ${as}`);
  const [ist] = await cells('Package checksum');
  assert(ist === 'verified', ist);
  const [ix] = await cells('Executable signature (Authenticode)');
  assert(ix === 'not checked (no .exe file)', ix);
  assert((await page.locator('.hub-integrity tr.hub-diff').count()) >= 2, 'differences are marked');
  if (shots) await page.screenshot({ path: join(shots, 'openhub-integrity-1280.png') });
  await page.locator('.hub-details [role=tab]:has-text("Overview")').click();
});

await check('versions tab installs a chosen version', async () => {
  await page.locator('.hub-details [role=tab]:has-text("Versions")').click();
  await page.locator('.hub-details tr:has-text("0.4.0") button').click();
  await page.locator('.ou-toast:has-text("OpenSearch 0.4.0 installed")').last().waitFor();
  await page.locator('.hub-details tr:has-text("0.4.0") .ou-badge.ou-ok').waitFor();
});


await check('uninstall needs confirmation', async () => {
  await page.locator('.hub-details button:has-text("Uninstall")').click();
  await page.locator('dialog[open] button:has-text("Cancel")').click();
  assert(existsSync(join(dir, 'hub/apps/opensearch')), 'cancel keeps files');
  await page.locator('.hub-details button:has-text("Uninstall")').click();
  await page.locator('dialog[open] button.ou-danger').click();
  await page.locator('.ou-toast:has-text("OpenSearch uninstalled")').waitFor();
  assert(!existsSync(join(dir, 'hub/apps/opensearch')), 'files removed');
});

await check('tampered catalogue is refused and the verified one stays', async () => {
  fx.tamper();
  await page.click('button:has-text("Refresh")');
  await page.locator('.ou-toast.ou-error').waitFor();
  assert((await toastText()).toLowerCase().includes('signature'), await toastText());
  await page.locator('button:has-text("Refresh"):not([disabled])').waitFor();
  const ok = await page.locator('.hub-st-ok').waitFor({ timeout: 5000 }).then(() => true, () => false);
  assert(ok && await page.locator('.hub-st-ok').count() === 1 && await page.locator('.hub-st-bad').count() === 0, `cached verified catalogue still used: ${await page.locator('.ou-statusbar').innerText().catch((e) => String(e))}`);
});

await check('keyboard: arrows move the selection, Ctrl+F focuses search', async () => {
  await page.locator('.hub-table tbody').focus();
  const before = await page.locator('tr[aria-selected=true] .hub-name').innerText();
  await page.keyboard.press('ArrowDown');
  let after;
  await eventually(async () => { after = await page.locator('tr[aria-selected=true] .hub-name').innerText(); return before !== after; }, async () => 'selection moved');
  await page.keyboard.press('Control+f');
  await eventually(async () => await page.evaluate(() => document.activeElement?.getAttribute('aria-label')) === 'Search applications', 'search focused');
  await page.keyboard.type('calc');
  await eventually(async () => await page.locator('.hub-table tbody tr').count() === 1, 'filtered');
  await page.keyboard.press('Escape');
});

await check('history records every action', async () => {
  await page.locator('nav button:has-text("History")').click();
  await page.waitForSelector('.ou-table tbody tr');
  let n;
  await eventually(async () => { n = await page.locator('.ou-table tbody tr').count(); return n === 6; }, async () => `expected 6 history rows, got ${n}`);
});

await check('on this PC: only on Windows here; with test data it lists suite apps, refuses bad entries and starts nothing in the browser', async () => {
  await page.locator('nav button:has-text("On this PC")').click();
  await page.locator('[data-testid="local-unsupported"]').waitFor();
  assert((await page.locator('[data-testid="local-unsupported"]').innerText()).includes('only exists on Windows'), await page.locator('[data-testid="local-unsupported"]').innerText());
  const ldir = join(dir, 'local');
  mkdirSync(join(ldir, 'OpenCalc'), { recursive: true });
  writeFileSync(join(ldir, 'OpenCalc', 'opencalc-app.exe'), 'not a real program');
  const entry = (name, extra) => ({ key: name, display_name: name, version: '0.1.0', scope: 'user', ...extra });
  writeFileSync(join(ldir, 'fixture.json'), JSON.stringify([
    entry('OpenCalc', { location: join(ldir, 'OpenCalc'), icon: `"${join(ldir, 'OpenCalc', 'opencalc-app.exe')}",0` }),
    entry('OpenNet', { location: join(ldir, 'OpenNet'), icon: join(ldir, 'OpenCalc', 'opencalc-app.exe') }),
    entry('OpenHub', { location: join(ldir, 'OpenHub'), icon: join(ldir, 'OpenHub', 'openhub-app.exe') }),
    entry('Some Other App', { location: ldir, icon: join(ldir, 'x.exe') }),
  ]));
  process.env.OPENHUB_DEV_TOOLS = '1';
  process.env.OPENHUB_LOCAL_APPS_FIXTURE = join(ldir, 'fixture.json');
  try {
    await page.locator('.hub-local button:has-text("Reload")').click();
    await page.locator('[data-testid="local-test-data"]').waitFor();
    const cards = page.locator('.hub-local-card');
    await eventually(async () => (await cards.count()) === 1, async () => `cards: ${await cards.allInnerTexts()}`);
    const card = await cards.first().innerText();
    assert(card.includes('OpenCalc') && card.includes('0.1.0') && card.includes('Engineering') && card.includes(join(ldir, 'OpenCalc')), card);
    assert((await page.locator('nav button:has-text("On this PC") .ou-count').innerText()).trim() === '1', 'count in the navigation');
    await page.locator('[data-testid="local-skipped"] summary').click();
    await page.locator('[data-testid="local-skipped"] li').first().waitFor();
    let skipped;
    await eventually(async () => { skipped = await page.locator('[data-testid="local-skipped"]').innerText(); return skipped.includes('OpenNet') && skipped.includes('not directly in the install folder') && !skipped.includes('OpenHub'); }, async () => skipped);
    assert((await page.locator('.hub-local').innerText()).includes('not installed through OpenHub'), 'not-verified note');
    await page.locator('button[aria-label="Start OpenCalc"]').click();
    const refused = page.locator('.ou-toast.ou-error:has-text("only available in the desktop app")');
    await refused.waitFor();
    assert((await refused.innerText()).includes('OpenCalc could not start'), await refused.innerText());
    await page.getByLabel('Search applications').fill('net');
    await page.locator('.hub-local .ou-empty').waitFor();
    assert(await page.locator('.hub-local-card').count() === 0, 'search filters the cards');
    await page.getByLabel('Search applications').fill('');
    await eventually(async () => (await page.locator('.hub-local-card').count()) === 1, 'search cleared');
    if (shots) await page.screenshot({ path: join(shots, 'openhub-local-1280.png') });
  } finally {
    delete process.env.OPENHUB_DEV_TOOLS;
    delete process.env.OPENHUB_LOCAL_APPS_FIXTURE;
  }
  await page.locator('nav button:has-text("All applications")').click();
});

await check('ecosystem view shows the registry', async () => {
  await page.locator('nav button:has-text("Ecosystem")').click();
  let n;
  await eventually(async () => { n = await page.locator('.hub-eco-item').count(); return n === 65; }, async () => `expected 65 projects, got ${n}`);
  await page.locator('.hub-eco-item:has-text("OpenAIHub")').click();
  await eventually(async () => (await page.locator('.hub-eco-detail').innerText()).includes('trademark'), 'name check visible');
});

if (shots) await page.screenshot({ path: join(shots, 'openhub-ecosystem-1280.png') });

await check('settings: retention, trust keys and threshold', async () => {
  await page.locator('nav button:has-text("Settings")').click();
  const keep = page.locator('input[aria-label="Kept installers per application"]');
  await keep.fill('5');
  await keep.blur();
  await page.locator('.ou-toast:has-text("Settings saved")').waitFor();
  assert(JSON.parse(readFileSync(join(dir, 'hub/config.json'), 'utf8')).keep_installers === 5, 'keep_installers stored');
  await page.setInputFiles('label:has-text("Add key") input[type=file]', fx.secondKeyFile);
  await page.locator(`.ou-toast:has-text("Key ${fx.secondKeyId} added")`).waitFor();
  await eventually(async () => await page.locator('.hub-keys tbody tr').count() === 2, 'two keys listed');
  const opts = await page.locator('select[aria-label="Required signatures"] option').allInnerTexts();
  assert(opts.join() === '1 / 2,2 / 2', `threshold options ${opts}`);
  await page.locator(`.hub-keys tr:has-text("${fx.secondKeyId}") button`).click();
  await page.locator('dialog[open] button.ou-danger').click();
  await page.locator(`.ou-toast:has-text("Key ${fx.secondKeyId} removed")`).waitFor();
  await eventually(async () => await page.locator('.hub-keys tbody tr').count() === 1, 'one key left');
  assert(await page.locator('.hub-keys button').isDisabled(), 'the last key cannot be removed');
  const proxy = page.locator('select[aria-label="Proxy"]');
  assert(await proxy.inputValue() === 'system', 'proxy defaults to system');
  await proxy.selectOption('custom');
  const addr = page.locator('input[aria-label="Address"]');
  await addr.fill('ftp://nope');
  await addr.blur();
  await page.locator('.ou-toast.ou-error:has-text("proxy must be")').waitFor();
  await addr.fill('http://127.0.0.1:3128');
  await addr.blur();
  await page.locator('.ou-toast:has-text("Settings saved")').last().waitFor();
  const net = () => JSON.parse(readFileSync(join(dir, 'hub/config.json'), 'utf8')).network;
  assert(net().proxy === 'http://127.0.0.1:3128', JSON.stringify(net()));
  assert((await page.locator('.ou-setting:has-text("In use: http://127.0.0.1:3128")').count()) === 1, 'proxy in use shown');
  await proxy.selectOption('off');
  for (let i = 0; i < 50 && net().proxy !== 'off'; i++) await page.waitForTimeout(50);
  assert(net().proxy === 'off', JSON.stringify(net()));
  await addr.waitFor({ state: 'detached', timeout: 3000 });
  await page.locator('select[aria-label="Certificate authorities"]').selectOption('system');
  for (let i = 0; i < 50 && net().roots !== 'system'; i++) await page.waitForTimeout(50);
  assert(net().roots === 'system', JSON.stringify(net()));
  await page.locator('select[aria-label="Certificate authorities"]').selectOption('mozilla');
  for (let i = 0; i < 50 && net().roots !== 'mozilla'; i++) await page.waitForTimeout(50);
  assert(await page.locator('input[aria-label="Start menu entries"]').count() === 0, 'no Start menu option off Windows');
  while (await page.locator('.ou-toast button').count()) await page.locator('.ou-toast button').first().click();
  if (shots) await page.screenshot({ path: join(shots, 'openhub-settings-1280.png') });
});

await check('a running download can be stopped', async () => {
  fx.publishLarge();
  await page.locator('nav button:has-text("All applications")').click();
  await page.click('button:has-text("Refresh")');
  await row('OpenLarge').click();
  await page.locator('.hub-details button:has-text("Install")').click();
  await page.locator('.hub-progress button:has-text("Stop")').click();
  await page.locator('.ou-toast:has-text("Download stopped")').waitFor();
  assert(await row('OpenLarge').locator('.ou-badge.ou-ok').count() === 0, 'not installed');
  assert(!existsSync(join(dir, 'hub/apps/openlarge')), 'no app folder');
  assert(!existsSync(join(dir, 'hub/pending.json')), 'no pending operation');
});

let tuf;
await check('switch to a TUF repository accepted by the catalogue key', async () => {
  tuf = fx.tuf();
  await page.locator('nav button:has-text("Settings")').click();
  await eventually(async () => (await page.locator('.ou-setting:has-text("Update metadata")').first().innerText()).includes('Signed catalogue'), 'signed format shown');
  await page.fill('#tuf-src', tuf.source);
  await page.click('.hub-switch button.ou-primary');
  await page.locator('dialog[open]:has-text("Take update metadata from")').waitFor();
  await page.locator('dialog[open] button:has-text("Switch")').click();
  await page.locator('.ou-toast:has-text("Update metadata now comes from the TUF repository")').waitFor();
  assert(JSON.parse(readFileSync(join(dir, 'hub/config.json'), 'utf8')).format === 'tuf', 'format stored');
  const roles = await page.locator('.hub-roles tbody tr').allInnerTexts();
  assert(roles.length === 4 && roles[0].startsWith('Root') && roles[1].includes('2 of 3'), roles.join(' | '));
  assert(await page.locator('.ou-inline-msg.ou-warn:has-text("Test repository")').count() === 1, 'test repository warning');
  const src = await page.locator('.hub-sources tbody tr').allInnerTexts();
  assert(src.length === 1 && src[0].includes('OK') && src[0].includes('root 1 · timestamp 1 · snapshot 1 · targets 1'), src.join(' | '));
  const bar = await page.locator('.ou-statusbar').innerText();
  assert(bar.includes('Update metadata verified') && bar.includes('TUF root 1 · targets 1') && bar.includes('test repository'), bar);
  while (await page.locator('.ou-toast button').count()) await page.locator('.ou-toast button').first().click();
  if (shots) await page.screenshot({ path: join(shots, 'openhub-settings-tuf-1280.png') });
});

await check('install from TUF metadata keeps the four checks apart', async () => {
  await page.locator('nav button:has-text("All applications")').click();
  await row('OpenSearch').click();
  await page.locator('.hub-details [role=tab]:has-text("Overview")').click();
  await page.locator('.hub-details .hub-actions button.ou-primary').click();
  await page.locator('.ou-toast:has-text("OpenSearch 0.5.0 installed")').waitFor();
  await page.locator('.hub-details [role=tab]:has-text("Integrity")').click();
  const cells = async (label) => page.locator(`.hub-integrity tr:has(th:text-is("${label}")) td`).allInnerTexts();
  await page.locator('.hub-integrity tr:has(th:text-is("Update metadata")) td').first().filter({ hasText: 'TUF verified' }).waitFor();
  const [im, am] = await cells('Update metadata');
  assert(im === 'TUF verified (root 1 · timestamp 1 · snapshot 1 · targets 1)' && am === im, `${im} / ${am}`);
  assert((await cells('Package checksum'))[0] === 'verified', 'checksum');
  assert((await cells('Executable signature (Authenticode)'))[0] === 'not checked (no .exe file)', 'authenticode');
  assert((await cells('Trusted publisher'))[0] === 'none named in the catalogue', 'publisher');
  if (shots) await page.screenshot({ path: join(shots, 'openhub-integrity-tuf-1280.png') });
});

await check('broken metadata is reported per source and the last verified state stays', async () => {
  tuf.breakTimestamp();
  await page.click('button:has-text("Refresh")');
  await page.locator('.ou-toast.ou-error').waitFor();
  assert((await toastText()).includes('update metadata refused'), await toastText());
  assert(await page.locator('.hub-st-ok:has-text("TUF root 1")').count() === 1, 'last verified metadata still used');
  await page.locator('nav button:has-text("Settings")').click();
  await page.locator('.hub-sources tbody tr:has(.ou-badge.ou-error)').waitFor();
  let src;
  await eventually(async () => { src = await page.locator('.hub-sources tbody tr').innerText(); return src.includes('Error') && src.includes('timestamp'); }, async () => src);
  while (await page.locator('.ou-toast button').count()) await page.locator('.ou-toast button').first().click();
  const fit = await page.locator('.ou-settings').evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
  assert(fit.s <= fit.c, `settings wider than the panel: ${JSON.stringify(fit)}`);
  await page.locator('.hub-sources').scrollIntoViewIfNeeded();
  if (shots) await page.screenshot({ path: join(shots, 'openhub-settings-tuf-error-1280.png') });
  tuf.newTimestamp();
  await page.click('button:has-text("Refresh")');
  await page.locator('.ou-toast:has-text("Catalogue refreshed")').waitFor();
  await page.locator('.hub-sources tbody tr:has-text("timestamp 2")').waitFor();
  let ok;
  await eventually(async () => { ok = await page.locator('.hub-sources tbody tr').innerText(); return ok.includes('OK') && ok.includes('timestamp 2'); }, async () => ok);
});

await check('trusting a root file explicitly shows its SHA-256 first', async () => {
  await page.setInputFiles('input[aria-label="Trust another root file…"]', tuf.rootFile);
  const dlg = page.locator('dialog[open]:has-text("Trust root version 1 explicitly?")');
  await dlg.waitFor();
  assert(/SHA-256 [0-9a-f]{64}/.test(await dlg.innerText()), await dlg.innerText());
  await page.locator('dialog[open] button:has-text("Cancel")').click();
  await page.locator('nav button:has-text("History")').click();
  await page.locator('.ou-table tbody tr:has-text("Trust changed")').waitFor();
});

await check('German translation and dark theme', async () => {
  await page.locator('nav button:has-text("Settings")').click();
  await page.selectOption('select[aria-label="Language"]', 'de');
  await page.selectOption('select[aria-label="Darstellung"]', 'dark');
  await page.locator('nav button:has-text("Alle Programme")').click();
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  assert((await page.locator('.ou-statusbar').innerText()).includes('Update-Metadaten geprüft'), 'german status');
  await page.locator('nav button:has-text("Einstellungen")').click();
  await eventually(async () => (await page.locator('.hub-roles thead').innerText()).includes('Läuft ab'), 'german trust table');
  const exp = await page.locator('.hub-roles tbody tr').first().locator('td').nth(2).innerText();
  assert(/^\d{2}\.\d{2}\.\d{4}/.test(exp), `Swiss date: ${exp}`);
  while (await page.locator('.ou-toast button').count()) await page.locator('.ou-toast button').first().click();
  await page.locator('.hub-sources').scrollIntoViewIfNeeded();
  if (shots) await page.screenshot({ path: join(shots, 'openhub-settings-tuf-dark-de-1280.png') });
  await page.locator('nav button:has-text("Alle Programme")').click();
});

for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(100);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    const cols = await page.locator('.hub-table thead th').evaluateAll((l) => l.map((e) => Math.round(e.getBoundingClientRect().width)));
    assert(cols[0] >= 150, `name column too narrow: ${cols}`);
    const pane = await page.locator('.hub-table').evaluate((e) => ({ t: e.scrollWidth, p: e.parentElement.clientWidth }));
    if (process.env.SLACK) console.log(`     slack at ${w}: ${await page.locator('.hub-table').evaluate((e) => { const old = e.style.width; e.style.width = 'min-content'; const m = e.getBoundingClientRect().width; e.style.width = old; return e.parentElement.clientWidth - m; })}px`);
    assert(pane.t <= pane.p, `table wider than its pane: ${JSON.stringify(pane)}`);
    const cut = await page.locator('.hub-summary').evaluateAll((l) => l.filter((e) => e.scrollWidth > e.clientWidth + 1).map((e) => e.textContent));
    assert(cut.length === 0, `summaries truncated: ${cut}`);
    if (shots) await page.screenshot({ path: join(shots, `openhub-library-dark-${w}.png`) });
  });
}

await check('toasts stay inside the list panel', async () => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.click('button:has-text("Aktualisieren")');
  const t = await page.locator('.ou-toast').last().boundingBox();
  const main = await page.locator('main.hub-main').boundingBox();
  assert(t && t.x >= main.x && t.x + t.width <= main.x + main.width + 1, `toast ${JSON.stringify(t)} outside ${JSON.stringify(main)}`);
});

await check('pane sizes survive a reload', async () => {
  const sep = page.locator('[aria-label="Resize details"]');
  await sep.focus();
  for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowLeft');
  const w = await page.locator('aside.ou-panel').last().evaluate((e) => Math.round(e.getBoundingClientRect().width));
  await page.reload();
  await page.waitForSelector('.hub-table');
  const after = await page.locator('aside.ou-panel').last().evaluate((e) => Math.round(e.getBoundingClientRect().width));
  assert(after === w, `details pane ${w} -> ${after}`);
});

await check('interface size 150 % still fits at 1920x1080', async () => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.locator('nav button:has-text("Einstellungen")').click();
  await page.selectOption('select[aria-label="Grösse der Oberfläche"]', '150');
  await page.locator('nav button:has-text("Alle Programme")').click();
  await page.waitForTimeout(100);
  const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
  assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
  if (shots) await page.screenshot({ path: join(shots, 'openhub-scale150-1920.png') });
  await page.locator('nav button:has-text("Einstellungen")').click();
  await page.selectOption('select[aria-label="Grösse der Oberfläche"]', '100');
});

const ctl = controlledCatalogue(bin, dir);
const hub2 = join(dir, 'hub2');
const nav = (name) => page.locator(`nav button:has-text("${name}")`).click();
const closeToasts = async () => { while (await page.locator('.ou-toast .hub-toast-close').count()) await page.locator('.ou-toast .hub-toast-close').first().click(); };
const qrow = (name) => page.locator('.hub-queue-table tbody tr', { hasText: name });

await check('controlled test catalogue over HTTPS on 127.0.0.1 lists only test packages', async () => {
  const base = await ctl.serve();
  assert(base.startsWith('https://127.0.0.1:'), base);
  ctl.initHub(hub2);
  process.env.OPENHUB_BRIDGE_ROOT = hub2;
  await page.evaluate(() => { localStorage.setItem('openhub.lang', 'en'); localStorage.setItem('openhub.theme', 'light'); });
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: url.replace(/\/$/, '') });
  await page.reload();
  await page.waitForSelector('.hub-table');
  const names = await page.locator('.hub-table tbody .hub-name').allInnerTexts();
  assert(names.length === 5 && names.every((n) => n.startsWith('Sample')), names.join());
  assert((await page.locator('.ou-statusbar').innerText()).includes('test repository'), 'test repository label');
  assert((await page.locator('.hub-st-fresh').innerText()).startsWith('verified'), await page.locator('.hub-st-fresh').innerText());
});

await check('installed version and update availability with release information', async () => {
  await row('Sample Notes').click();
  await page.locator('.hub-details [role=tab]:has-text("Versions")').click();
  await page.locator('.hub-details tr:has-text("1.0.0") button').click();
  await page.locator('.ou-toast:has-text("Sample Notes 1.0.0 installed")').waitFor();
  await page.locator('.hub-details [role=tab]:has-text("Overview")').click();
  await row('Sample Notes').locator('.hub-update-badge').waitFor();
  assert((await row('Sample Notes').locator('.hub-update-badge').getAttribute('title')) === 'Update available: 1.0.0 → 1.1.0', 'badge title');
  assert((await page.locator('.hub-update-line').innerText()) === 'Update available: 1.0.0 → 1.1.0', await page.locator('.hub-update-line').innerText());
  assert((await page.locator('nav button:has-text("Updates") .ou-count').innerText()) === '1', 'updates count');
  const rel = await page.locator('.hub-release').innerText();
  assert(/1\.1\.0/.test(rel) && /[0-9a-f]{64}/.test(rel) && rel.includes('Signed by'), rel);
  await nav('Installed');
  const inst = await page.locator('.hub-table tbody .hub-name').allInnerTexts();
  assert(inst.length === 1 && inst[0] === 'Sample Notes', inst.join());
  const ext = await page.locator('.hub-external').innerText();
  if (process.platform === 'win32') assert(ext.includes('Windows uninstall list') || ext.includes('not installed by OpenHub') || ext.includes('No matching'), ext);
  else assert(ext.includes('not available') && ext.includes('only exists on Windows'), ext);
  await nav('All applications');
});

await check('details pane keeps package verification, catalogue trust and executable publisher trust apart', async () => {
  await row('Sample Notes').click();
  const items = page.locator('.hub-trust-item');
  assert(await items.count() === 3, 'three items');
  const txt = await items.allInnerTexts();
  assert(txt[0].startsWith('Package verification') && txt[0].includes('Size and SHA-256 matched'), txt[0]);
  assert(txt[1].startsWith('Catalogue trust') && txt[1].includes('TUF metadata verified'), txt[1]);
  assert(txt[2].startsWith('Executable publisher trust'), txt[2]);
  if (process.platform !== 'win32') assert(txt[2].includes('Not checked: Authenticode exists only on Windows.'), txt[2]);
  for (const t of txt) assert(t.includes('What it proves:') && t.includes('What it does not prove:'), t);
  await page.locator('.hub-trust').scrollIntoViewIfNeeded();
  if (shots) await page.screenshot({ path: join(shots, 'openhub-trust-1280.png') });
});

await check('installed files are checked against the integrity record', async () => {
  await page.locator('.hub-details [role=tab]:has-text("Integrity")').click();
  await page.locator('.hub-details button:has-text("Check installed files")').click();
  await page.locator('.ou-toast:has-text("All installed files of Sample Notes match")').waitFor();
  await eventually(async () => (await page.locator('.hub-files').innerText()).includes('files match their SHA-256 records'), async () => await page.locator('.hub-files').innerText());
  writeFileSync(join(hub2, 'apps/sample-notes/1.0.0/README.txt'), 'changed by the test');
  await page.locator('.hub-details button:has-text("Check installed files")').click();
  await page.locator('.ou-toast.ou-error:has-text("Installed files of Sample Notes differ")').waitFor();
  await page.locator('.hub-files-changed').waitFor();
  assert((await page.locator('.hub-files-list').innerText()).includes('README.txt'), await page.locator('.hub-files-list').innerText());
  await row('Sample Notes').locator('.hub-files-badge').waitFor();
  await closeToasts();
  await page.locator('.hub-details [role=tab]:has-text("Overview")').click();
});

await check('download queue: pause, add, cancel, failure with code, retry and clear', async () => {
  await nav('Downloads');
  await page.locator('.hub-queue .ou-empty').waitFor();
  await page.locator('.hub-q-pause').click();
  await page.locator('.hub-queue-paused').waitFor();
  await nav('All applications');
  for (const n of ['Sample Tools', 'Sample Tampered', 'Sample Notes']) {
    await row(n).click();
    await page.locator('.hub-details .hub-queue-btn').click();
    await page.locator(`.ou-toast:has-text("added to the download queue")`).last().waitFor();
  }
  await closeToasts();
  assert((await page.locator('nav button:has-text("Downloads") .ou-count').innerText()) === '3', 'three waiting');
  await nav('Downloads');
  await eventually(async () => await page.locator('.hub-queue-table tbody tr[data-state=queued]').count() === 3, 'three queued');
  await qrow('Sample Tools').locator('button:has-text("Cancel")').click();
  await qrow('Sample Tools').locator('.hub-q-cancelled').waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'openhub-queue-paused-1280.png') });
  await page.locator('.hub-q-start').click();
  await qrow('Sample Notes').locator('.hub-q-done').waitFor({ timeout: 30000 });
  await qrow('Sample Tampered').locator('.hub-q-failed').waitFor();
  assert((await qrow('Sample Tampered').innerText()).includes('OH-INTEGRITY'), await qrow('Sample Tampered').innerText());
  assert(!existsSync(join(hub2, 'apps/sample-tampered')), 'tampered package not installed');
  await page.locator('.ou-toast.ou-error:has-text("OH-INTEGRITY")').waitFor();
  await page.locator('.ou-toast.ou-error:has-text("OH-INTEGRITY") button:has-text("Details")').click();
  const dlg = page.locator('dialog.hub-errdlg[open]');
  await dlg.waitFor();
  assert((await dlg.locator('.hub-err-code').innerText()) === 'OH-INTEGRITY', 'code');
  assert((await dlg.innerText()).includes('does not match the size or SHA-256'), await dlg.innerText());
  await dlg.locator('button:has-text("Copy")').click();
  await dlg.locator('text=Copied to the clipboard').waitFor();
  const clip = await page.evaluate(() => navigator.clipboard.readText());
  assert(clip.includes('Code: OH-INTEGRITY') && clip.includes('OpenHub 0.3.0'), clip);
  if (shots) await page.screenshot({ path: join(shots, 'openhub-error-details-1280.png') });
  await dlg.locator('button:has-text("Close")').click();
  await qrow('Sample Tools').locator('button:has-text("Retry")').click();
  await qrow('Sample Tools').locator('.hub-q-done').waitFor({ timeout: 30000 });
  assert(existsSync(join(hub2, 'apps/sample-tools/0.2.0/README.txt')), 'retried item installed');
  assert(existsSync(join(hub2, 'apps/sample-notes/1.1.0/README.txt')), 'queued update installed');
  await closeToasts();
  if (shots) await page.screenshot({ path: join(shots, 'openhub-queue-1280.png') });
  await page.locator('.hub-queue-bar button:has-text("Clear finished")').click();
  await page.locator('.hub-queue .ou-empty').waitFor();
  await nav('All applications');
});

await check('installers are verified and only their folder can be opened, never started', async () => {
  await row('Sample Installer').click();
  await page.locator('.hub-details .hub-actions button.ou-primary').click();
  const toast = page.locator('.ou-toast.ou-warn:has-text("Start it yourself")');
  await toast.waitFor();
  assert(await toast.locator('button:has-text("Open folder")').count() === 1, 'open folder offered');
  assert(!existsSync(join(hub2, 'apps/sample-installer')), 'no app folder for installers');
  await closeToasts();
});

await check('sources: names, enabled flag, validation and connection test', async () => {
  await nav('Settings');
  const add = page.locator('.hub-src-add').first();
  await add.locator('input[aria-label="Name"]').fill('Plain');
  await add.locator('input[aria-label="Source address"]').fill('http://example.org/repo');
  await page.locator('.hub-src-problems:has-text("only https:// addresses or local paths")').waitFor();
  assert(await add.locator('button:has-text("Add source")').isDisabled(), 'add disabled');
  await add.locator('input[aria-label="Name"]').fill('Dead mirror');
  await add.locator('input[aria-label="Source address"]').fill('https://127.0.0.1:1/repo');
  await add.locator('button:has-text("Add source")').click();
  await page.locator('.hub-sources tbody tr:has-text("Dead mirror")').waitFor();
  const cfg = JSON.parse(readFileSync(join(hub2, 'config.json'), 'utf8'));
  assert(cfg.sources.length === 2 && cfg.sources[1].name === 'Dead mirror' && cfg.sources[1].enabled === true, JSON.stringify(cfg.sources));
  await page.locator('.hub-sources tr:has-text("Dead mirror") button:has-text("Test")').click();
  await page.locator('.hub-sources tr:has-text("Dead mirror") .hub-src-test:has-text("OH-NETWORK")').waitFor({ timeout: 30000 });
  await page.locator('.hub-sources tbody tr').first().locator('button:has-text("Test")').click();
  await page.locator('.hub-sources tbody tr').first().locator('.hub-test-ok').waitFor({ timeout: 30000 });
  await page.locator('input[aria-label="Active: Dead mirror"]').click();
  await page.locator('.hub-sources tr.hub-src-off:has-text("Dead mirror")').waitFor();
  assert(JSON.parse(readFileSync(join(hub2, 'config.json'), 'utf8')).sources[1].enabled === false, 'disabled stored');
  assert((await page.locator('.hub-anchor').innerText()).includes('root.json version 1'), await page.locator('.hub-anchor').innerText());
  await page.locator('.hub-sources').scrollIntoViewIfNeeded();
  await closeToasts();
  if (shots) await page.screenshot({ path: join(shots, 'openhub-sources-1280.png') });
});

await check('publisher key rules refuse releases signed by other keys', async () => {
  const form = page.locator('.hub-src-add').nth(1);
  await form.locator('select[aria-label="Application"]').selectOption('sample-viewer');
  await form.locator('input[aria-label="Allowed keys"]').fill('00112233445566778899aabbccddeeff');
  await form.locator('button:has-text("Add rule")').click();
  await page.locator('.hub-pk tbody tr:has-text("Sample Viewer")').waitFor();
  assert(JSON.parse(readFileSync(join(hub2, 'config.json'), 'utf8')).publisher_keys['sample-viewer'][0] === '00112233445566778899aabbccddeeff', 'rule stored');
  await nav('All applications');
  await row('Sample Viewer').click();
  await eventually(async () => (await page.locator('.hub-trust-catalogue').innerText()).includes('Refused: signed by'), async () => await page.locator('.hub-trust-catalogue').innerText());
  await page.locator('.hub-details .hub-actions button.ou-primary').click();
  await page.locator('.ou-toast.ou-error:has-text("OH-PUBLISHER")').waitFor();
  assert(!existsSync(join(hub2, 'apps/sample-viewer')), 'nothing installed');
  await closeToasts();
  await nav('Settings');
  await page.locator('.hub-pk tr:has-text("Sample Viewer") button').click();
  await page.locator('.hub-pk-none').waitFor();
  await nav('All applications');
});

await check('offline: the last verified catalogue stays usable and is labelled with age and expiry', async () => {
  await ctl.stop();
  await page.click('button:has-text("Refresh")');
  await page.locator('.hub-fresh-offline').waitFor({ timeout: 30000 });
  let b;
  await eventually(async () => { b = await page.locator('.hub-fresh-offline').innerText(); return b.startsWith('Offline: no source could be reached.') && b.includes('last verified') && b.includes('valid until'); }, async () => b);
  assert((await page.locator('.hub-st-fresh').innerText()).startsWith('offline · verified'), await page.locator('.hub-st-fresh').innerText());
  assert(await page.locator('.hub-table tbody tr').count() === 5, 'catalogue still listed');
  assert(await row('Sample Viewer').locator('button:has-text("Install")').isEnabled(), 'unexpired metadata still allows installs');
  await closeToasts();
  if (shots) await page.screenshot({ path: join(shots, 'openhub-offline-1280.png') });
});

await check('metadata that expires blocks installing and says why', async () => {
  const hub3 = join(dir, 'hub3');
  ctl.initLocal(hub3);
  const until = ctl.expireSoon(15);
  ctl.cli(hub3, ['refresh']);
  process.env.OPENHUB_BRIDGE_ROOT = hub3;
  await page.reload();
  await page.waitForSelector('.hub-table');
  await row('Sample Tools').locator('button:has-text("Install")').click();
  await page.locator('.ou-toast:has-text("Sample Tools 0.2.0 installed")').waitFor();
  await closeToasts();
  while (Date.now() <= until.getTime() + 1000) await page.waitForTimeout(250);
  await page.reload();
  await page.locator('.hub-fresh-expired').waitFor({ timeout: 30000 });
  let b;
  await eventually(async () => { b = await page.locator('.hub-fresh-expired').innerText(); return b.includes('The update metadata expired on') && b.includes('Installing and updating are blocked') && b.includes('never installs from expired metadata'); }, async () => b);
  assert((await page.locator('.hub-st-fresh').innerText()) === 'metadata expired', await page.locator('.hub-st-fresh').innerText());
  const names = await page.locator('.hub-table tbody .hub-name').allInnerTexts();
  assert(names.length === 1 && names[0] === 'Sample Tools', `only the installed app stays listed: ${names}`);
  assert(await page.locator('.hub-table tbody button:has-text("Install"), .hub-table tbody button:has-text("Update")').count() === 0, 'nothing installable');
  await page.locator('.hub-fresh-expired button:has-text("Details")').click();
  await eventually(async () => (await page.locator('dialog.hub-errdlg[open] .hub-err-code').innerText()) === 'OH-EXPIRED', 'expired code');
  await page.locator('dialog.hub-errdlg[open] button:has-text("Close")').click();
  await page.click('button:has-text("Refresh")');
  await page.locator('.ou-toast.ou-error:has-text("expired")').waitFor();
  await page.locator('.hub-fresh-expired').waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'openhub-expired-1280.png') });
});

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
await ctl.stop();
if (!process.env.KEEP) try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 }); } catch (e) { console.log(`     temp folder kept: ${e.message}`); }
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
