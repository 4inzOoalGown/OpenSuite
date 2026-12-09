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
const select = (id) => page.locator(`.op-itemtable tr[data-id="${id}"]`).click();

await page.goto('http://localhost:5206/');

await check('Linux shows the Windows-only notice, the read-only statement and labelled Linux items', async () => {
  await page.locator('[data-banner="notice"]').waitFor();
  const notice = await page.locator('[data-banner="notice"]').innerText();
  assert(notice.includes('Windows-only inventory; on Linux these checks are not available'), notice);
  const ro = await page.locator('[data-banner="read-only"]').innerText();
  assert(ro.includes('changes nothing') && ro.includes('never touches antivirus, firewall, Windows Update'), ro);
  assert(await rows().count() === 2, `rows ${await rows().count()}`);
  const t = await page.locator('.op-itemtable').innerText();
  assert(t.includes('Autostart entries (Linux, XDG)') && t.includes('Linux') && t.includes('fixture-browser.desktop'), t);
  await select('lx_autostart');
  await entryRows().first().waitFor();
  const e = await page.locator('.op-entrytable').innerText();
  assert(e.includes('Fixture Sync') && e.includes('/opt/fixture/sync --tray') && e.includes('Fixture Updater') && e.includes('Disabled'), e);
  const sb = await page.locator('.ou-statusbar').innerText();
  assert(sb.includes('Platform: Linux') && sb.includes('Data: this computer'), sb);
  if (shots) await page.screenshot({ path: join(shots, 'openprivacy-browser-linux-light-1280.png') });
});

await check('the synthetic Windows example is clearly labelled as fixture data', async () => {
  await page.locator('[data-act="show-example"]').click();
  await page.locator('[data-banner="fixture"]').waitFor();
  const b = await page.locator('[data-banner="fixture"]').innerText();
  assert(b.includes('Fixture') && b.includes('synthetic Windows 11 example') && b.includes('not read from a real computer'), b);
  await page.waitForFunction(() => document.querySelectorAll('.op-itemtable tbody tr[data-id]').length === 11);
  const sb = await page.locator('.ou-statusbar').innerText();
  assert(sb.includes('Platform: Windows') && sb.includes('fixture (synthetic)'), sb);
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
  const e = await page.locator('.op-entrytable').innerText();
  assert(e.includes('ExampleChat') && e.includes('Disabled') && e.includes('Example Notes.lnk') && e.includes('Runs once at the next sign-in'), e);
  await page.locator('.op-entryfilter').fill('updater');
  await page.waitForFunction(() => document.querySelectorAll('.op-entrytable tbody tr[data-id]').length === 1);
  await page.locator('.op-entryfilter').fill('');
  await page.waitForFunction(() => !document.querySelector('.ou-toasts')?.children.length, null, { timeout: 15000 });
  if (shots) await page.screenshot({ path: join(shots, 'openprivacy-browser-light-1280.png') });
});

await check('camera permissions show desktop apps with their last use', async () => {
  await select('webcam');
  await entryRows().first().waitFor();
  const e = await page.locator('.op-entrytable').innerText();
  assert(e.includes('C:\\Program Files\\Example Meet\\meet.exe') && e.includes('No end time recorded') && e.includes('02/12/2026 08:45'), e);
});

await check('categories, search, state filter and keyboard navigation', async () => {
  await page.locator('.op-nav button[data-cat="permissions"]').click();
  assert(await rows().count() === 3, 'three permission items');
  await page.keyboard.press('Control+0');
  assert(await rows().count() === 11, 'all items again');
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
  assert(await page.locator('.op-itemtable tr[aria-selected="true"]').getAttribute('data-id') === 'diagtrack', 'arrow down');
});

await check('there are no buttons that change the system', async () => {
  const labels = await page.locator('button, [role="menuitem"]').evaluateAll((b) => b.map((x) => x.textContent.trim()));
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
  assert((await page.locator('#exp-path').inputValue()).endsWith('.html'), 'extension follows the format');
  await page.locator('[data-dialog="export"] input[value="json"]').check();
  assert((await page.locator('#exp-path').inputValue()).endsWith('.json'), 'extension follows the format');
  await page.locator('#exp-path').fill(written);
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  await page.locator('[data-dialog="export"] [role="alert"]').waitFor();
  assert((await page.locator('[data-dialog="export"] [role="alert"]').innerText()).includes('file exists already'), 'refuses to overwrite');
  await page.locator('#exp-path').fill(join(dir, 'report.json'));
  await page.locator('[data-dialog="export"] footer .ou-primary').click();
  await page.locator('.op-export-path').waitFor();
  const j = JSON.parse(readFileSync(join(dir, 'report.json'), 'utf8'));
  assert(j.origin === 'fixture' && j.items.length === 11 && j.items[0].sources[0].raw === '1 (REG_DWORD 0x00000001)', 'json content');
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
  assert(/Gelesen am \d\d\.\d\d\.\d{4} \d\d:\d\d/.test(sb) && sb.includes('Nur lesen'), sb);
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

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
