import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { makeFixture } from './fixture.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENDISK_BIN ?? resolve(app, '../target/debug/opendisk' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'opendisk-e2e-'));
const sys = makeFixture(dir);

const data = join(dir, 'data');
process.env.OPENDISK_BIN = bin;
process.env.OPENDISK_BRIDGE_DATA = data;
process.env.OPENDISK_BRIDGE_FIXTURE = sys;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5198, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`); }
}
const assert = (c, m) => { if (!c) throw new Error(m); };

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB', acceptDownloads: true });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5198/');

const drive = (name) => page.locator(`.od-drive:has-text("${name}")`).click();
const tab = (name) => page.locator(`.ou-tabs [role="tab"]:has-text("${name}")`).click();
const healthRow = (label) => page.locator('.od-health tbody tr', { has: page.locator(`td:first-child:text-is("${label}")`) }).locator('td').nth(1);

await check('drive list shows the physical drives of the fixture', async () => {
  await page.locator('.od-drive').first().waitFor();
  const names = await page.locator('.od-drive').allInnerTexts();
  assert(names.length === 3, names.join(' | '));
  assert(names[0].includes('Fixture NVMe SSD 1TB') && names[0].includes('nvme0n1'), names[0]);
  assert(names[1].includes('Fixture HDD 4TB') && names[2].includes('Fixture USB Flash'), names.join(' | '));
  assert(!names.join().includes('loop0'), 'loop device listed');
});

await check('status bar names the fixture as source', async () => {
  const s = await page.locator('.ou-statusbar').innerText();
  assert(s.includes(`Fixture: ${sys}`) && s.includes('Last refresh') && s.includes('3 drives'), s);
  assert(await page.locator('.od-source.od-fixture').count() === 1, 'fixture highlighted');
});

await check('summary shows model, serial, firmware, bus and type', async () => {
  const p = await page.locator('.od-props').first().innerText();
  for (const s of ['Fixture NVMe SSD 1TB', 'FX-NVME-0001', '4B2QJXD7', 'NVMe', '1.00 TB', 'SSD (no seek penalty)']) assert(p.includes(s), `${s} missing in ${p}`);
  assert((await page.locator('.od-gauge-val').first().innerText()) === '41.9 °C', 'temperature');
});

await check('partition map shows partitions and unallocated space in proportion', async () => {
  const segs = page.locator('.od-map .od-seg');
  assert(await segs.count() === 6, `segments ${await segs.count()}`);
  assert(await page.locator('.od-map .od-seg-free').count() === 2, 'two unallocated areas');
  const w = await segs.evaluateAll((l) => l.map((e) => e.getBoundingClientRect().width));
  assert(w[2] > w[3] && w[4] > w[3] && w[2] > 8 * w[0], `widths ${w.map(Math.round).join(',')}`);
  const rows = await page.locator('.od-parts tbody tr').allInnerTexts();
  assert(rows.length === 6, `rows ${rows.length}`);
  assert(rows[0].includes('EFI system partition') && rows[0].includes('vfat') && rows[0].includes('/boot/efi'), rows[0]);
  assert(rows[1].includes('Microsoft reserved') && rows[1].includes('Not mounted'), rows[1]);
  assert(rows[3].includes('Unallocated') && rows[3].includes('50.9 GB'), rows[3]);
  assert(rows[4].includes('Linux file system') && rows[4].includes('ext4') && rows[4].includes('161.0 GB'), rows[4]);
  await segs.nth(4).click();
  assert(await page.locator('.od-parts tbody tr[aria-selected="true"]').innerText().then((t) => t.includes('root')), 'click selects row');
});

await check('NVMe health log values are shown as reported', async () => {
  await tab('Health');
  assert((await healthRow('Power-on hours').innerText()) === '6,321 h', await healthRow('Power-on hours').innerText());
  assert((await healthRow('Power cycles').innerText()) === '1,482', 'cycles');
  assert((await healthRow('Percentage used (endurance estimate)').innerText()) === '4 %', 'used');
  assert((await healthRow('Available spare').innerText()) === '100 %', 'spare');
  assert((await healthRow('Critical warning').innerText()) === 'None', 'warning');
  assert((await healthRow('Data written').innerText()) === '15.30 TB', await healthRow('Data written').innerText());
  assert((await healthRow('Warning limit').innerText()).startsWith('Unavailable — Not reported'), 'warning limit unavailable');
  const smart = await page.locator('.od-smart-na').innerText();
  assert(smart.includes('Unavailable — NVMe drives have no SMART attribute table'), smart);
  const all = await page.locator('.od-health').innerText();
  assert(!/score|health %/i.test(all), 'no computed score');
});

await check('SMART attribute table of the SATA disk', async () => {
  await drive('Fixture HDD 4TB');
  await tab('Health');
  const rows = page.locator('.od-smart tbody tr');
  assert(await rows.count() === 16, `rows ${await rows.count()}`);
  const r5 = await rows.nth(3).innerText();
  assert(r5.includes('Reallocated sectors count') && r5.includes('pre-failure') && r5.includes('OK'), r5);
  const r7 = await rows.nth(4).innerText();
  assert(r7.includes('Was at or below threshold') === false && r7.includes('OK'), r7);
  assert((await healthRow('Power-on hours').innerText()) === '34,512 h', 'poh from attribute 9');
  assert((await healthRow('Temperature').innerText()) === '36.0 °C', 'temperature from attribute 194');
  assert((await healthRow('Percentage used (endurance estimate)').innerText()) === 'Unavailable — Not an NVMe device', 'nvme row unavailable');
});

await check('USB stick reports unavailable health with reasons', async () => {
  await drive('Fixture USB Flash');
  await tab('Health');
  assert((await healthRow('Power-on hours').innerText()) === 'Unavailable — Not readable on Linux without root rights', await healthRow('Power-on hours').innerText());
  assert((await healthRow('Temperature').innerText()) === 'Unavailable — No temperature sensor exposed', 'temp reason');
  assert((await page.locator('.od-smart-na').innerText()).includes('Not readable on Linux without root rights'), 'smart reason');
  assert(await page.locator('.od-head .ou-badge:has-text("Removable")').count() === 1, 'removable badge');
  await tab('Overview');
  const rows = await page.locator('.od-parts tbody tr').allInnerTexts();
  assert(rows[0].includes('FAT32') && rows[0].includes('/media/usb'), rows[0]);
});

await check('device information grid', async () => {
  await tab('Device information');
  const g = await page.locator('.od-info').innerText();
  for (const s of ['sdb', 'Generic', 'USB', '512 bytes', 'MBR', '/media/usb', 'Yes']) assert(g.includes(s), `${s} missing`);
  assert(g.includes('Unavailable — Not reported by the device or operating system'), 'firmware unavailable');
});

await check('refresh with F5 records history', async () => {
  await drive('Fixture NVMe SSD 1TB');
  await tab('History');
  assert(await page.locator('.od-history tbody tr').count() === 1, 'one snapshot after start');
  await page.keyboard.press('F5');
  await page.locator('.od-history tbody tr:nth-child(2)').waitFor({ timeout: 10000 });
  const rows = await page.locator('.od-history tbody tr').allInnerTexts();
  assert(rows.length === 2 && rows[0].includes('41.9 °C') && rows[0].includes('6,321 h'), rows.join(' | '));
  assert(await page.locator('.od-chart path.od-line').count() === 2, 'two charts');
  const lines = readFileSync(join(data, 'history.jsonl'), 'utf8').trim().split('\n');
  assert(lines.length === 2 && JSON.parse(lines[1]).source === `fixture: ${sys}`, lines.length);
});

await check('volumes capacity overview', async () => {
  await page.locator('.od-nav button:has-text("Volume capacity")').click();
  const rows = page.locator('.od-volumes tbody tr');
  assert(await rows.count() === 5, `rows ${await rows.count()}`);
  const data = await rows.nth(2).innerText();
  assert(data.includes('/data') && data.includes('91.6 %'), data);
  assert(await page.locator('.od-volumes .od-usage-bar span.od-crit').count() === 1, 'full volume marked');
  assert((await page.locator('.od-head').innerText()).includes('Fixture data'), 'fixture note');
});

let firstReport = '';
await check('export report downloads text and HTML', async () => {
  await page.selectOption('select[aria-label="Report format"]', 'text');
  const [dl] = await Promise.all([page.waitForEvent('download'), page.click('button:has-text("Export report")')]);
  assert(/^opendisk-report-.*\.txt$/.test(dl.suggestedFilename()), dl.suggestedFilename());
  firstReport = readFileSync(await dl.path(), 'utf8');
  assert(firstReport.includes('OpenDisk report') && firstReport.includes('Source: fixture: ') && firstReport.includes('Fixture NVMe SSD 1TB'), firstReport.slice(0, 200));
  assert(firstReport.includes('unavailable (not an NVMe device)'), 'reasons in report');
  await page.selectOption('select[aria-label="Report format"]', 'html');
  const [dl2] = await Promise.all([page.waitForEvent('download'), page.click('button:has-text("Export report")')]);
  const html = readFileSync(await dl2.path(), 'utf8');
  assert(dl2.suggestedFilename().endsWith('.html') && html.includes('<h1>OpenDisk report</h1>') && html.includes('Reallocated sectors count'), 'html report');
  await page.locator('.ou-toast:has-text("Report downloaded")').first().waitFor();
});

const inspect = process.env.INSPECT;
if (inspect) {
  mkdirSync(inspect, { recursive: true });
  for (const [d, tb] of [['Fixture HDD 4TB', 'Health'], ['Fixture NVMe SSD 1TB', 'Health'], ['Fixture NVMe SSD 1TB', 'History'], ['Fixture USB Flash', 'Device information']]) {
    await drive(d); await tab(tb);
    await page.screenshot({ path: join(inspect, `${d.split(' ')[1]}-${tb.split(' ')[0]}.png`), fullPage: true });
  }
  await page.locator('.od-nav button:has-text("Volume capacity")').click();
  await page.screenshot({ path: join(inspect, 'volumes.png') });
}

if (shots) {
  await drive('Fixture NVMe SSD 1TB');
  await tab('Overview');
  await page.locator('.ou-toast').first().waitFor({ state: 'detached', timeout: 8000 }).catch(() => {});
  await page.screenshot({ path: join(shots, 'opendisk-light-1280.png') });
}

await check('settings: German, dark theme, Swiss numbers', async () => {
  await page.click('button[aria-label="Settings"]');
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.selectOption('dialog[open] select[aria-label="Darstellung"]', 'dark');
  await page.keyboard.press('Escape');
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  assert((await page.locator('.od-nav').innerText()).includes('PHYSISCHE LAUFWERKE') || (await page.locator('.od-nav').innerText()).includes('Physische Laufwerke'), 'German nav');
  await drive('Fixture NVMe SSD 1TB');
  await tab('Zustand');
  const poh = await healthRow('Betriebsstunden').innerText();
  assert(/^6['’]321 h$/.test(poh), poh);
  await drive('Fixture USB Flash');
  await tab('Zustand');
  assert((await healthRow('Betriebsstunden').innerText()) === 'Nicht verfügbar — Unter Linux ohne Root-Rechte nicht lesbar', 'German reason');
  assert((await page.locator('.ou-statusbar').innerText()).includes('Testdaten:'), 'German source');
  await drive('Fixture HDD 4TB');
  assert((await page.locator('.od-smart tbody').innerText()).includes('Neu zugewiesene Sektoren'), 'German SMART names');
  await drive('Fixture NVMe SSD 1TB');
  await tab('Übersicht');
});

for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(150);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    for (const sel of ['.od-tablewrap', '.ou-toolbar', '.od-side', '.od-map', '.od-head']) {
      const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(o.s <= o.c, `${sel} overflows: ${JSON.stringify(o)}`);
    }
    if (shots) await page.screenshot({ path: join(shots, `opendisk-dark-${w}.png`) });
  });
}

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
