import { createServer } from 'vite';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENPRIVACY_BIN ?? resolve(process.env.CARGO_TARGET_DIR ?? resolve(app, '../target'), `debug/openprivacy${exe}`);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build -p openprivacy-cli), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openprivacy-e2e-'));
const data = join(dir, 'data');
const cfg = join(dir, 'config');
mkdirSync(join(cfg, 'autostart'), { recursive: true });
mkdirSync(join(dir, 'xdg', 'autostart'), { recursive: true });
writeFileSync(join(cfg, 'autostart', 'fixture-sync.desktop'), '[Desktop Entry]\nType=Application\nName=Fixture Sync\nExec=/opt/fixture/sync --tray\n');
writeFileSync(join(cfg, 'autostart', 'fixture-updater.desktop'), '[Desktop Entry]\nName=Fixture Updater\nExec=/opt/fixture/updater\nHidden=true\n');
writeFileSync(join(cfg, 'mimeapps.list'), '[Default Applications]\nx-scheme-handler/https=fixture-browser.desktop\n');
process.env.OPENPRIVACY_BIN = bin;
process.env.OPENPRIVACY_BRIDGE_DATA = data;
process.env.XDG_CONFIG_HOME = cfg;
process.env.XDG_CONFIG_DIRS = join(dir, 'xdg');
process.env.XDG_DATA_HOME = join(dir, 'share');

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5206, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${String(e.message).replace(/\s+/g, ' ').slice(0, 400)}`); }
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
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB', timezoneId: 'Europe/Zurich' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error' && !m.text().includes('Failed to load resource')) errors.push(m.text()); });

const rows = () => page.locator('.op-itemtable tbody tr[data-id]');
const entryRows = () => page.locator('.op-entrytable tbody tr[data-id]');
const menu = async (top, id) => {
  await page.locator('.ou-menubar > button', { hasText: top }).dispatchEvent('mousedown');
  await page.locator(`.ou-menu [data-id="${id}"]`).click();
};
const select = (id) => page.locator(`.op-itemtable tr[data-id="${id}"] td`).first().click();

await page.goto('http://localhost:5206/');

await check('Linux shows the Windows-only notice, the read-only statement and labelled Linux items', async () => {
  await page.locator('[data-banner="notice"]').waitFor();
  let notice;
  await eventually(async () => { notice = await page.locator('[data-banner="notice"]').innerText(); return notice.includes('Windows-only inventory; on Linux these checks are not available'); }, async () => notice);
  const ro = await page.locator('[data-banner="read-only"]').innerText();
  assert(ro.includes('changes nothing') && ro.includes('never touches antivirus, firewall, Windows Update'), ro);
  assert(await rows().count() === 2, `rows ${await rows().count()}`);
  const t = await page.locator('.op-itemtable').innerText();
  assert(t.includes('Autostart entries (Linux, XDG)') && t.includes('Linux') && t.includes('fixture-browser.desktop'), t);
  await select('lx_autostart');
  await entryRows().first().waitFor();
  let e;
  await eventually(async () => { e = await page.locator('.op-entrytable').innerText(); return e.includes('Fixture Sync') && e.includes('/opt/fixture/sync --tray') && e.includes('Fixture Updater') && e.includes('Disabled'); }, async () => e);
  const sb = await page.locator('.ou-statusbar').innerText();
  assert(sb.includes('Platform: Linux') && sb.includes('Data: this computer'), sb);
  if (shots) await page.screenshot({ path: join(shots, 'openprivacy-browser-linux-light-1280.png') });
});

await check('the synthetic Windows example is clearly labelled as fixture data', async () => {
  await page.locator('[data-act="show-example"]').click();
  await page.locator('[data-banner="fixture"]').waitFor();
  let b;
  await eventually(async () => { b = await page.locator('[data-banner="fixture"]').innerText(); return b.includes('Fixture') && b.includes('synthetic Windows 11 example') && b.includes('not read from a real computer'); }, async () => b);
  await page.waitForFunction(() => document.querySelectorAll('.op-itemtable tbody tr[data-id]').length === 15);
  let sb;
  await eventually(async () => { sb = await page.locator('.ou-statusbar').innerText(); return sb.includes('Platform: Windows') && sb.includes('fixture (synthetic)'); }, async () => sb);
  assert(await page.locator('[data-banner="notice"]').count() === 0, 'no Linux notice for the Windows example');
});

await check('each item shows where it was read, the raw value, the meaning and how to change it', async () => {
  await select('telemetry');
  const row = await page.locator('.op-itemtable tr[data-id="telemetry"]').innerText();
  assert(row.includes('Limited') && row.includes('Required (1), set by policy') && row.includes('DataCollection\\AllowTelemetry'), row);
  const ins = await page.locator('.op-insp').innerText();
  assert(ins.includes('HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection\\AllowTelemetry') && ins.includes('1 (REG_DWORD 0x00000001)'), ins);
  assert(ins.includes('Security (0) is only honoured on Enterprise'), 'meaning');
  assert(ins.includes('Settings > Privacy & security > Diagnostics & feedback'), 'change text');
  assert(ins.includes('The maximum allowed level (MaxTelemetryAllowed) is Optional (3).'), 'note');
});

await check('startup entries list Run keys, StartupApproved state and the Startup folder', async () => {
  await select('startup');
  await page.waitForFunction(() => document.querySelectorAll('.op-entrytable tbody tr[data-id]').length === 6);
  let e;
  await eventually(async () => { e = await page.locator('.op-entrytable').innerText(); return e.includes('ExampleChat') && e.includes('Disabled') && e.includes('Example Notes.lnk') && e.includes('Runs once at the next sign-in'); }, async () => e);
  await page.locator('.op-entryfilter').fill('updater');
  await page.waitForFunction(() => document.querySelectorAll('.op-entrytable tbody tr[data-id]').length === 1);
  await page.locator('.op-entryfilter').fill('');
  await page.waitForFunction(() => !document.querySelector('.ou-toasts')?.children.length, null, { timeout: 15000 });
  if (shots) await page.screenshot({ path: join(shots, 'openprivacy-browser-light-1280.png') });
});

await check('camera permissions show desktop apps with their last use', async () => {
  await select('webcam');
  await entryRows().first().waitFor();
  let e;
  await eventually(async () => { e = await page.locator('.op-entrytable').innerText(); return e.includes('C:\\Program Files\\Example Meet\\meet.exe') && e.includes('No end time recorded') && e.includes('02/12/2026 08:45'); }, async () => e);
});

await check('categories, search, state filter and keyboard navigation', async () => {
  await page.locator('.op-nav button[data-cat="permissions"]').click();
  await eventually(async () => await rows().count() === 3, 'three permission items');
  await page.keyboard.press('Control+0');
  await eventually(async () => await rows().count() === 15, 'all items again');
  await page.keyboard.press('Control+8');
  assert(JSON.stringify(await rows().evaluateAll((r) => r.map((x) => x.dataset.id))) === JSON.stringify(['language_list', 'app_launches', 'online_speech']), 'general category');
  await page.keyboard.press('Control+0');
  await page.locator('.op-search input').fill('meet.exe');
  await page.waitForFunction(() => document.querySelectorAll('.op-itemtable tbody tr[data-id]').length === 1);
  await page.locator('.op-search input').fill('');
  await page.locator('.op-statefilter').selectOption('off');
  const ids = await rows().evaluateAll((r) => r.map((x) => x.dataset.id));
  assert(JSON.stringify(ids) === JSON.stringify(['tailored', 'microphone', 'activity']), ids.join(','));
  await page.locator('.op-statefilter').selectOption('all');
  await select('telemetry');
  await page.locator('.op-itemtable').focus();
  await page.keyboard.press('ArrowDown');
  await eventually(async () => await page.locator('.op-itemtable tr[aria-selected="true"]').getAttribute('data-id') === 'diagtrack', 'arrow down');
});

await check('change controls exist only for supported per-user items and are disabled for fixture data', async () => {
  assert(await page.locator('[data-act="row-change"]').count() === 4, 'four row buttons');
  assert(await page.locator('[data-act="row-change"]:not([disabled])').count() === 0, 'disabled on fixture data');
  const ids = await page.locator('[data-act="row-change"]').evaluateAll((b) => b.map((x) => x.closest('tr').dataset.id));
  assert(JSON.stringify(ids) === JSON.stringify(['language_list', 'app_launches', 'online_speech', 'start_recommendations']), ids.join(','));
  assert(await page.locator('[data-act="changed"]').isDisabled(), 'no comparison for fixture data');
  await select('app_launches');
  const reason = await page.locator('[data-section="change"] [data-reason]').innerText();
  assert(reason.includes('only possible on this computer, not on fixture data'), reason);
  await select('telemetry');
  assert(await page.locator('[data-section="change"]').count() === 0, 'no change section for read-only items');
  const labels = await page.locator('button, [role="menuitem"]').evaluateAll((b) => b.filter((x) => x.dataset.act !== 'row-change').map((x) => x.textContent.trim()));
  await page.locator('.ou-menubar > button', { hasText: 'File' }).dispatchEvent('mousedown');
  const menuLabels = await page.locator('.ou-menu [role="menuitem"]').evaluateAll((b) => b.map((x) => x.textContent.trim()));
  await page.keyboard.press('Escape');
  for (const l of [...labels, ...menuLabels]) assert(!/\b(fix|repair|apply|disable|enable|turn off|delete|remove|block)\b/i.test(l), `control: ${l}`);
});

await check('HTML and JSON reports are exported without overwriting', async () => {
  await menu('File', 'export-html');
  const p = await page.locator('#exp-path').inputValue();
  assert(p.startsWith(join(data, 'exports')) && p.endsWith('.html'), p);
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  await page.locator('.op-export-path').waitFor();
  const written = (await page.locator('.op-export-path').innerText()).trim();
  const html = readFileSync(written, 'utf8');
  assert(html.includes('Fixture data: synthetic Windows 11 example') && html.includes('never touches antivirus') && html.includes('ExampleChat'), 'html content');
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  await menu('File', 'export-json');
  await page.locator('[data-dialog="export"] input[value="html"]').check();
  await eventually(async () => (await page.locator('#exp-path').inputValue()).endsWith('.html'), 'extension follows the format');
  await page.locator('[data-dialog="export"] input[value="json"]').check();
  await eventually(async () => (await page.locator('#exp-path').inputValue()).endsWith('.json'), 'extension follows the format');
  await page.locator('#exp-path').fill(written);
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  await page.locator('[data-dialog="export"] [role="alert"]').waitFor();
  assert((await page.locator('[data-dialog="export"] [role="alert"]').innerText()).includes('file exists already'), 'refuses to overwrite');
  await page.locator('#exp-path').fill(join(dir, 'report.json'));
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  await page.locator('.op-export-path').waitFor();
  const j = JSON.parse(readFileSync(join(dir, 'report.json'), 'utf8'));
  assert(j.origin === 'fixture' && j.items.length === 15 && j.items[0].sources[0].raw === '1 (REG_DWORD 0x00000001)', 'json content');
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  assert(readdirSync(join(data, 'exports')).length === 1, 'one file in exports');
});

await check('German texts and de-CH formats', async () => {
  if (await page.locator('dialog[open]').count()) await page.keyboard.press('Escape');
  await menu('View', 'lang-de');
  await page.locator('.ou-menubar > button', { hasText: 'Ansicht' }).waitFor();
  await page.waitForFunction(() => document.querySelector('.op-itemtable tr[data-id="telemetry"]')?.textContent.includes('Erforderlich (1), durch Richtlinie gesetzt'));
  await select('webcam');
  const e = await page.locator('.op-entrytable').innerText();
  assert(e.includes('02.12.2026 08:45') && e.includes('Erlaubt'), e);
  const ins = await page.locator('.op-insp').innerText();
  assert(ins.includes('So ändern Sie es in den Windows-Einstellungen') && ins.includes('Einstellungen > Datenschutz und Sicherheit > Kamera'), ins);
  const sb = await page.locator('.ou-statusbar').innerText();
  assert(/Gelesen am \d\d\.\d\d\.\d{4} \d\d:\d\d/.test(sb) && sb.includes('Änderungen nur mit Bestätigung'), sb);
  assert((await page.locator('.op-nav button[data-cat="general"]').innerText()).includes('Allgemein und Spracherkennung'), 'general category in German');
  assert((await page.locator('.op-itemtable tr[data-id="app_launches"] [data-act="row-change"]').innerText()).includes('Ändern…'), 'change button in German');
  await page.waitForFunction(() => !document.querySelector('.ou-toasts')?.children.length, null, { timeout: 15000 });
  if (shots) await page.screenshot({ path: join(shots, 'openprivacy-browser-de-light-1280.png') });
  await menu('Ansicht', 'lang-en');
  await page.locator('.ou-menubar > button', { hasText: 'View' }).waitFor();
});

await check('no layout overflow and no console errors', async () => {
  const w = await page.evaluate(() => [document.documentElement.scrollWidth, window.innerWidth]);
  assert(w[0] <= w[1], `page wider than window: ${w}`);
  assert(errors.length === 0, errors.join('\n'));
});

await check('screenshots in dark at several sizes', async () => {
  await menu('View', 'theme-dark');
  assert(await page.evaluate(() => document.documentElement.dataset.theme === 'dark'), 'dark theme applied');
  const sizes = [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]];
  for (const [w, h] of sizes) {
    await page.setViewportSize({ width: w, height: h });
    await select(w === 1280 ? 'startup' : w === 1920 ? 'location' : w === 2560 ? 'tasks' : w === 3440 ? 'webcam' : 'telemetry');
    await page.waitForFunction(() => !document.querySelector('.ou-toasts')?.children.length, null, { timeout: 15000 });
    const o = await page.evaluate(() => [document.documentElement.scrollWidth, window.innerWidth, document.documentElement.scrollHeight, window.innerHeight]);
    assert(o[0] <= o[1] && o[2] <= o[3], `overflow at ${w}x${h}: ${o}`);
    if (shots) await page.screenshot({ path: join(shots, `openprivacy-browser-dark-${w}.png`) });
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await menu('View', 'theme-light');
  assert(errors.length === 0, errors.join('\n'));
});

const fakeFile = join(dir, 'fake-registry.json');
const journalFile = join(data, 'changes', 'journal.json');
const K = {
  intl: 'HKCU\\Control Panel\\International\\User Profile',
  adv: 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced',
  speech: 'HKCU\\Software\\Microsoft\\Speech_OneCore\\Settings\\OnlineSpeechPrivacy',
  speechPolicy: 'HKLM\\SOFTWARE\\Policies\\Microsoft\\InputPersonalization',
};
const dw = (n) => ({ type: 4, data: Buffer.from(Uint32Array.of(n).buffer).toString('hex') });
const readFake = () => JSON.parse(readFileSync(fakeFile, 'utf8'));
const editFake = (f) => { const v = readFake(); f(v); writeFileSync(fakeFile, JSON.stringify(v, null, 2)); };
const fakeVal = (k, n) => readFake().keys[k]?.[n] ?? null;
const journal = () => JSON.parse(readFileSync(journalFile, 'utf8')).entries;
const openChangeFor = async (id) => {
  await select(id);
  await page.locator(`.op-itemtable tr[data-id="${id}"] [data-act="row-change"]`).click();
  await page.locator('[data-dialog="change"] [data-plan-id]').waitFor();
};
const closeDialog = async (id) => {
  await page.locator(`[data-dialog="${id}"] footer button`, { hasText: 'Close' }).click();
  await page.locator(`[data-dialog="${id}"]`).waitFor({ state: 'detached' });
};

await check('fake-registry mode: the simulated Windows registry is labelled and offers Change', async () => {
  if (await page.locator('dialog[open]').count()) await page.keyboard.press('Escape');
  writeFileSync(fakeFile, JSON.stringify({
    description: 'simulated registry for the browser e2e',
    keys: { [K.adv]: { Start_TrackProgs: dw(1) }, [K.speech]: { HasAccepted: dw(1) }, [K.speechPolicy]: { AllowInputPersonalization: dw(0) } },
  }, null, 2));
  process.env.OPENPRIVACY_FAKE_REGISTRY = fakeFile;
  await page.locator('.op-data select').selectOption('live');
  await page.locator('[data-banner="notice"]', { hasText: 'Test mode: simulated Windows registry' }).waitFor();
  await page.waitForFunction(() => document.querySelectorAll('.op-itemtable tbody tr[data-id]').length === 15);
  let sb;
  await eventually(async () => { sb = await page.locator('.ou-statusbar').innerText(); return sb.includes('simulated registry (test mode)') && sb.includes('Journal: 0'); }, async () => sb);
  assert(await page.locator('[data-act="row-change"]:not([disabled])').count() === 3, 'three enabled change buttons');
  const row = await page.locator('.op-itemtable tr[data-id="start_recommendations"]').innerText();
  assert(row.includes('Not available: Windows 11 only'), row);
  assert(await page.locator('[data-act="show-example"]').count() === 0, 'no example button in test mode');
});

await check('plan, explicit approval, apply, verify: the simulated registry and journal change', async () => {
  await openChangeFor('app_launches');
  const dlg = page.locator('[data-dialog="change"]');
  const body = await dlg.innerText();
  assert(/Current\s+On/.test(body), body.slice(0, 400));
  assert(/Proposed\s+Off/.test(body), 'proposed off');
  const write = await dlg.locator('[data-row="write"] code').innerText();
  assert(write === 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\\Start_TrackProgs = REG_DWORD 0x00000000 (0)', write);
  assert(body.includes('NoInstrumentation') && body.includes('Not set: no policy'), 'policy shown');
  assert(body.includes('per-user preference, not a security hardening tool') && body.includes('may need to be restarted'), 'per-user note');
  assert(await dlg.locator('[data-act="apply"]').isDisabled(), 'apply needs approval');
  if (shots) await page.screenshot({ path: join(shots, 'openprivacy-browser-change-light-1280.png') });
  await dlg.locator('[data-act="approve-check"]').check();
  await dlg.locator('[data-act="apply"]').click();
  await dlg.locator('[data-result="applied"]').waitFor();
  let msg;
  await eventually(async () => { msg = await dlg.locator('[data-result]').innerText(); return msg.includes('Changed and verified by reading back'); }, async () => msg);
  assert(JSON.stringify(fakeVal(K.adv, 'Start_TrackProgs')) === JSON.stringify(dw(0)), 'registry value written');
  const e = journal()[0];
  assert(e.state === 'applied' && e.verified === true && e.original.existed && e.original.data === '01000000' && e.written.data === '00000000', JSON.stringify(e));
  await closeDialog('change');
  await page.waitForFunction(() => document.querySelector('.op-itemtable tr[data-id="app_launches"]')?.textContent.includes('Off'));
  await page.locator('.ou-statusbar', { hasText: 'Journal: 1' }).waitFor();
});

await check('a setting managed by policy shows the source and is refused', async () => {
  await select('online_speech');
  const row = await page.locator('.op-itemtable tr[data-id="online_speech"]').innerText();
  assert(row.includes('On, managed by your organisation'), row);
  await openChangeFor('online_speech');
  const dlg = page.locator('[data-dialog="change"]');
  const b = await dlg.locator('[data-blocked="policy_managed"]').innerText();
  assert(b.includes('Managed by your organisation: HKLM\\SOFTWARE\\Policies\\Microsoft\\InputPersonalization\\AllowInputPersonalization = 0'), b);
  assert(await dlg.locator('[data-act="apply"]').count() === 0, 'no apply button');
  await page.keyboard.press('Escape');
  await dlg.waitFor({ state: 'detached' });
  assert(JSON.stringify(fakeVal(K.speech, 'HasAccepted')) === JSON.stringify(dw(1)), 'unchanged');
  assert(journal().length === 1, 'no journal entry');
});

await check('a stale plan is refused after the value changed outside OpenPrivacy', async () => {
  await openChangeFor('language_list');
  const dlg = page.locator('[data-dialog="change"]');
  assert((await dlg.locator('[data-row="current"]').innerText()).includes('not present'), 'absent');
  editFake((v) => { v.keys[K.intl] = { HttpAcceptLanguageOptOut: dw(0) }; });
  await dlg.locator('[data-act="approve-check"]').check();
  await dlg.locator('[data-act="apply"]').click();
  await dlg.locator('[data-result="stale_plan"]').waitFor();
  assert((await dlg.locator('[data-result]').innerText()).includes('no longer matches the current state'), 'stale message');
  assert(JSON.stringify(fakeVal(K.intl, 'HttpAcceptLanguageOptOut')) === JSON.stringify(dw(0)), 'not written');
  assert(journal().length === 1, 'no journal entry for a refused plan');
  await closeDialog('change');
  editFake((v) => { delete v.keys[K.intl]; });
});

await check('apply on an absent value, then restore deletes it again', async () => {
  await openChangeFor('language_list');
  const dlg = page.locator('[data-dialog="change"]');
  await dlg.locator('[data-act="approve-check"]').check();
  await dlg.locator('[data-act="apply"]').click();
  await dlg.locator('[data-result="applied"]').waitFor();
  assert(JSON.stringify(fakeVal(K.intl, 'HttpAcceptLanguageOptOut')) === JSON.stringify(dw(1)), 'written');
  await dlg.locator('[data-act="open-journal"]').click();
  const jd = page.locator('[data-dialog="journal"]');
  await jd.locator('.op-jtable tbody tr[data-id]').nth(1).waitFor();
  const first = await jd.locator('.op-jtable tbody tr[data-id]').first().getAttribute('data-id');
  assert(first.endsWith('language_list'), first);
  await jd.locator(`.op-jtable tr[data-id="${first}"]`).click();
  await jd.locator('[data-act="restore"]').click();
  let step;
  await eventually(async () => { step = await jd.locator('[data-restore="delete"]').innerText(); return step.includes('Delete the value HKCU\\Control Panel\\International\\User Profile\\HttpAcceptLanguageOptOut'); }, async () => step);
  if (shots) await page.screenshot({ path: join(shots, 'openprivacy-browser-journal-light-1280.png') });
  await jd.locator('[data-act="restore-confirm"]').click();
  await jd.locator('[data-result="restored"]').waitFor();
  assert(fakeVal(K.intl, 'HttpAcceptLanguageOptOut') === null, 'value deleted again');
  assert(await jd.locator(`.op-jtable tr[data-id="${first}"] [data-jstate]`).getAttribute('data-jstate') === 'restored', 'journal row restored');
  assert(journal().find((e) => e.id === first).state === 'restored', 'journal file restored');
  await closeDialog('journal');
});

await check('restore refuses a value changed by someone else until the overwrite is confirmed', async () => {
  editFake((v) => { v.keys[K.adv].Start_TrackProgs = dw(2); });
  await page.keyboard.press('Control+j');
  const jd = page.locator('[data-dialog="journal"]');
  await jd.locator('.op-jtable tbody tr[data-id]').nth(1).waitFor();
  const id = journal().find((e) => e.setting === 'app_launches').id;
  await jd.locator(`.op-jtable tr[data-id="${id}"]`).click();
  await jd.locator('[data-act="restore"]').click();
  await jd.locator('[data-act="restore-confirm"]').click();
  await jd.locator('[data-result="conflict"]').waitFor();
  assert((await jd.locator('[data-result]').innerText()).includes('changed by someone else'), 'conflict message');
  assert(await jd.locator('[data-act="restore-confirm"]').isDisabled(), 'needs confirmation');
  assert(JSON.stringify(fakeVal(K.adv, 'Start_TrackProgs')) === JSON.stringify(dw(2)), 'not overwritten');
  await jd.locator('[data-act="force"]').check();
  await jd.locator('[data-act="restore-confirm"]').click();
  await jd.locator('[data-result="restored"]').waitFor();
  assert(JSON.stringify(fakeVal(K.adv, 'Start_TrackProgs')) === JSON.stringify(dw(1)), 'original value');
  const e = journal().find((x) => x.id === id);
  assert(e.state === 'restored' && e.restore.forced === true, JSON.stringify(e.restore));
  await closeDialog('journal');
});

await check('a failed verification is reported and not claimed as success', async () => {
  editFake((v) => { v.corrupt_writes = true; });
  await openChangeFor('language_list');
  const dlg = page.locator('[data-dialog="change"]');
  await dlg.locator('[data-act="approve-check"]').check();
  await dlg.locator('[data-act="apply"]').click();
  await dlg.locator('[data-result="verify_failed"]').waitFor();
  let m;
  await eventually(async () => { m = await dlg.locator('[data-result]').innerText(); return m.includes('Verification failed') && !m.includes('Changed and verified'); }, async () => m);
  assert(journal()[journal().length - 1].state === 'verify_failed', 'journal state');
  await closeDialog('change');
  editFake((v) => { v.corrupt_writes = false; });
  await page.keyboard.press('Control+j');
  const jd = page.locator('[data-dialog="journal"]');
  const id = journal()[journal().length - 1].id;
  await jd.locator(`.op-jtable tr[data-id="${id}"] [data-jstate="verify_failed"]`).waitFor();
  await jd.locator(`.op-jtable tr[data-id="${id}"]`).click();
  await jd.locator('[data-act="restore"]').click();
  await jd.locator('[data-act="restore-confirm"]').click();
  await jd.locator('[data-result="restored"]').waitFor();
  assert(fakeVal(K.intl, 'HttpAcceptLanguageOptOut') === null, 'deleted');
  await closeDialog('journal');
  assert(errors.length === 0, errors.join('\n'));
  delete process.env.OPENPRIVACY_FAKE_REGISTRY;
});

const snapDir = () => {
  const store = readdirSync(join(data, 'snapshots')).find((n) => n.startsWith('simulated-'));
  return store ? join(data, 'snapshots', store) : null;
};
const snaps = () => { const s = existsSync(join(data, 'snapshots')) && snapDir(); return s ? readdirSync(s).map((n) => n.replace('.json', '')).sort() : []; };
const start = async () => {
  const done = page.waitForResponse((r) => r.url().endsWith('/snapshot_check'));
  await page.reload();
  await done;
  await page.waitForFunction(() => document.querySelectorAll('.op-itemtable tbody tr[data-id]').length === 15);
};
const banner = page.locator('[data-banner="changed"]');
const cd = page.locator('[data-dialog="changed"]');
const changedRows = () => cd.locator('.op-changed-table tbody tr[data-id]');
const flags = () => cd.locator('.op-changed-table [data-by-app]').evaluateAll((l) => l.map((x) => x.dataset.byApp).join());

await check('the first start saves a snapshot, an own change is recorded and causes no banner', async () => {
  rmSync(join(data, 'snapshots'), { recursive: true, force: true });
  process.env.OPENPRIVACY_FAKE_REGISTRY = fakeFile;
  editFake((v) => {
    v.keys['HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion'] = { CurrentBuildNumber: { type: 1, data: Buffer.from('26200\0', 'utf16le').toString('hex') } };
    v.keys[K.adv].Start_IrisRecommendations = dw(1);
  });
  await start();
  await eventually(() => snaps().length === 1, 'first snapshot');
  assert(await banner.count() === 0, 'no banner at the first start');
  await openChangeFor('start_recommendations');
  const dlg = page.locator('[data-dialog="change"]');
  const write = await dlg.locator('[data-row="write"] code').innerText();
  assert(write === `${K.adv}\\Start_IrisRecommendations = REG_DWORD 0x00000000 (0)`, write);
  await dlg.locator('[data-act="approve-check"]').check();
  await dlg.locator('[data-act="apply"]').click();
  await dlg.locator('[data-result="applied"]').waitFor();
  assert(JSON.stringify(fakeVal(K.adv, 'Start_IrisRecommendations')) === JSON.stringify(dw(0)), 'written');
  assert(snaps().length === 2, `snapshots ${snaps()}`);
  await closeDialog('change');
  await start();
  assert(await banner.count() === 0, 'no banner after an own change');
});

await check('a setting switched back outside the app shows the banner and the comparison', async () => {
  editFake((v) => { v.keys[K.adv].Start_IrisRecommendations = dw(1); v.keys[K.speech].HasAccepted = dw(0); });
  await start();
  await banner.waitFor();
  const b = await banner.innerText();
  assert(/^2 settings have changed since \d\d\/\d\d\/\d{4} \d\d:\d\d:\d\d\./.test(b), b);
  await page.locator('[data-act="show-changed"]').click();
  await eventually(async () => await changedRows().count() === 2, 'two changes');
  assert(await flags() === 'false,false', await flags());
  await cd.locator('tr[data-id="start_recommendations"]').click();
  let text;
  await eventually(async () => { text = await cd.locator('[data-change-detail="start_recommendations"]').innerText(); return text.includes('0 (REG_DWORD 0x00000000) → 1 (REG_DWORD 0x00000001)'); }, async () => text);
  const [first, second] = snaps();
  await cd.locator('[data-side="after"]').selectOption(second);
  await cd.locator('[data-side="before"]').selectOption(first);
  await eventually(async () => await flags() === 'true', async () => `own change: ${await flags()}`);
  await eventually(async () => { text = await cd.locator('[data-change-detail]').innerText(); return text.includes('Journal entry') && text.includes('start_recommendations'); }, async () => text);
  await cd.locator('[data-side="before"]').selectOption('now');
  await cd.locator('[data-msg="reversed"]').waitFor();
  assert(await flags() === 'null,null', await flags());
  await closeDialog('changed');
});

await check('a damaged snapshot is listed and the rest still works, in German and dark', async () => {
  writeFileSync(join(snapDir(), '20200101-000000.json'), '{ damaged');
  await menu('View', 'theme-dark');
  await menu('View', 'lang-de');
  let b;
  await eventually(async () => { b = await banner.innerText(); return b.startsWith('2 Einstellungen haben sich seit'); }, async () => b);
  await page.waitForFunction(() => document.querySelector('.op-itemtable tr[data-id="start_recommendations"]')?.textContent.includes('Startmenü'));
  await page.waitForFunction(() => !document.querySelector('.ou-toasts')?.children.length, null, { timeout: 15000 });
  const o = await page.evaluate(() => [document.documentElement.scrollWidth, window.innerWidth, document.querySelector('.op-toolbar').scrollWidth, document.querySelector('.op-toolbar').clientWidth]);
  assert(o[0] <= o[1] && o[2] <= o[3], `overflow: ${o}`);
  if (shots) await page.screenshot({ path: join(shots, 'openprivacy-browser-banner-de-dark-1280.png') });
  await page.locator('[data-act="show-changed"]').click();
  await eventually(async () => await changedRows().count() === 2, 'two changes');
  const bad = cd.locator('[data-side="before"] option[value="20200101-000000"]');
  assert((await bad.textContent()).includes('(beschädigt)') && await bad.evaluate((x) => x.disabled), 'damaged one is disabled');
  if (shots) await page.screenshot({ path: join(shots, 'openprivacy-browser-changed-de-dark-1280.png') });
  await page.keyboard.press('Escape');
  await cd.waitFor({ state: 'detached' });
  await page.locator('[data-act="hide-changed"]').click();
  await banner.waitFor({ state: 'detached' });
  await menu('Datei', 'changed');
  await eventually(async () => await cd.locator('[data-side="after"]').inputValue() === 'now' && await changedRows().count() === 2, 'previous snapshot and now');
  if (shots) {
    await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
    await page.screenshot({ path: join(shots, 'openprivacy-browser-changed-de-light-1280.png') });
  }
  assert(errors.length === 0, errors.join('\n'));
  delete process.env.OPENPRIVACY_FAKE_REGISTRY;
});

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
