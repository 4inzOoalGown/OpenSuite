import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, readFileSync, appendFileSync } from 'node:fs';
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

async function eventually(cond, msg, ms = 10000) {
  const end = Date.now() + ms;
  for (;;) {
    if (await cond()) return;
    if (Date.now() > end) return assert(false, typeof msg === 'function' ? await msg() : msg ?? 'condition not met');
    await new Promise((r) => setTimeout(r, 100));
  }
}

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
  assert(names.length === 5, names.join(' | '));
  assert(names[0].includes('Fixture NVMe SSD 1TB') && names[0].includes('nvme0n1'), names[0]);
  assert(names[1].includes('Fixture NVMe 2TB') && names[2].includes('Fixture HDD 4TB') && names[3].includes('Fixture USB Flash') && names[4].includes('Fixture SATA SSD 500GB'), names.join(' | '));
  assert(!names.join().includes('loop0'), 'loop device listed');
});

await check('status bar names the fixture as source', async () => {
  const s = await page.locator('.ou-statusbar').innerText();
  assert(s.includes(`Fixture: ${sys}`) && s.includes('Last refresh') && s.includes('5 drives'), s);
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
  await eventually(async () => await page.locator('.od-parts tbody tr[aria-selected="true"]').innerText().then((t) => t.includes('root')), 'click selects row');
});

await check('NVMe health log values are shown as reported', async () => {
  await tab('Health');
  assert((await healthRow('Power-on hours').innerText()) === '6,321 h', await healthRow('Power-on hours').innerText());
  assert((await healthRow('Power cycles').innerText()) === '1,482', 'cycles');
  assert((await healthRow('Percentage used (endurance estimate)').innerText()) === '4 %', 'used');
  assert((await healthRow('Available spare').innerText()) === '100 %', 'spare');
  assert((await healthRow('Critical warning').innerText()) === 'None', 'warning');
  assert((await healthRow('Data written').innerText()) === '15.30 TB', await healthRow('Data written').innerText());
  assert((await healthRow('Warning limit').innerText()) === '82.0 °C', await healthRow('Warning limit').innerText());
  assert((await healthRow('Critical limit').innerText()) === '85.0 °C', 'critical limit from hwmon');
  const origin = (label) => page.locator('.od-health tbody tr', { has: page.locator(`td:first-child:text-is("${label}")`) }).locator('td').nth(2).innerText();
  assert((await origin('Warning limit')) === 'hwmon sensor', await origin('Warning limit'));
  assert((await origin('Power-on hours')) === 'NVMe health log', await origin('Power-on hours'));
  assert((await healthRow('Highest reported temperature').innerText()).startsWith('Unavailable — Not reported'), 'highest unavailable');
  const sensors = await page.locator('.od-sensors tbody tr').allInnerTexts();
  assert(sensors.length === 2 && sensors[0].includes('nvme Composite') && sensors[1].includes('nvme Sensor 1') && sensors[1].includes('49.0 °C'), sensors.join(' | '));
  const src = await page.locator('.od-sources tbody tr').allInnerTexts();
  assert(src.some((r) => r.includes('NVMe health log') && r.includes('nvme-smart-log.bin')), src.join(' | '));
  assert(src.some((r) => r.startsWith('smartctl') && r.includes('Not reported')), src.join(' | '));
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
  await eventually(async () => await page.locator('.od-chart path.od-dot').count() === 5, 'one reading is a dot in five charts');
  await page.locator('.od-histbar button:text-is("Table")').click();
  await eventually(async () => await page.locator('.od-history tbody tr').count() === 1, 'one snapshot after start');
  await page.keyboard.press('F5');
  await page.locator('.od-history tbody tr:nth-child(2)').waitFor({ timeout: 10000 });
  let rows;
  await eventually(async () => { rows = await page.locator('.od-history tbody tr').allInnerTexts(); return rows.length === 2; }, () => rows.join(' | '));
  assert(rows.length === 2 && rows[0].includes('41.9 °C') && rows[0].includes('6,321 h'), rows.join(' | '));
  await page.locator('.od-histbar button:text-is("Charts")').click();
  await eventually(async () => await page.locator('.od-chart path.od-line').count() === 5, 'temperature, wear, spare, media errors and hours');
  const lines = readFileSync(join(data, 'history.jsonl'), 'utf8').trim().split('\n');
  assert(lines.length === 2 && JSON.parse(lines[1]).source === `fixture: ${sys}`, lines.length);
});

await check('health overview lists every drive with reported values only', async () => {
  await page.locator('.od-nav button:has-text("Health overview")').click();
  const rows = page.locator('.od-overview tbody tr');
  assert(await rows.count() === 5, `rows ${await rows.count()}`);
  const r = await rows.allInnerTexts();
  assert(r[1].includes('Fixture NVMe 2TB') && r[1].includes('Act now') && r[1].includes('Failed (drive self-assessment)') && r[1].includes('23 %') && r[1].includes('18,766 h'), r[1]);
  assert(r[0].includes('Unavailable') && r[0].includes('41.9 °C') && r[0].includes('4 %'), r[0]);
  assert(r[3].includes('Fixture USB Flash') && r[3].includes('Unavailable'), r[3]);
  assert(r[0].includes('Good') && r[2].includes('Good') && r[3].includes('Not assessable') && r[4].includes('Not assessable'), r.join(' | '));
  assert(!/score|health %/i.test(await page.locator('.od-overview').innerText()), 'no score');
  await rows.nth(4).click();
  let src;
  await eventually(async () => { src = await page.locator('.od-detail .od-sources').innerText(); return src.includes('smartctl') && src.includes('Access denied; needs administrator rights'); }, async () => src);
  await page.locator('.od-tablewrap[tabindex="0"]').focus();
  await page.keyboard.press('ArrowUp');
  await eventually(async () => (await page.locator('.od-overview tbody tr[aria-selected="true"]').innerText()).includes('Fixture USB Flash'), 'arrow up');
  await page.locator('input[aria-label="Filter"]').fill('2TB');
  await eventually(async () => await rows.count() === 1, 'filter');
  await page.locator('.od-overview tbody tr').first().dblclick();
  await eventually(async () => (await page.locator('[role=tab][aria-selected=true]').innerText()) === 'Health', 'opens health tab');
  assert((await healthRow('Media and data integrity errors').innerText()) === '3', 'media errors from smartctl');
  assert((await healthRow('Critical warning').innerText()).includes('Reliability degraded'), 'critical warning decoded');
  assert((await healthRow('Time above warning temperature').innerText()) === '12 min', 'warning time');
  const origin = await page.locator('.od-health tbody tr', { has: page.locator('td:first-child:text-is("Media and data integrity errors")') }).locator('td').nth(2).innerText();
  assert(origin === 'smartctl', origin);
});

await check('smartctl permission error is shown as needs administrator rights', async () => {
  await drive('Fixture SATA SSD 500GB');
  await tab('Health');
  assert((await healthRow('Power-on hours').innerText()) === 'Unavailable — Access denied; needs administrator rights', await healthRow('Power-on hours').innerText());
  assert((await healthRow('I/O errors counted by the kernel since boot').innerText()) === '0', 'ioerr_cnt');
  assert((await page.locator('.od-smart-na').innerText()).includes('needs administrator rights'), 'smart reason');
});

await check('temperatures view lists drive temperatures and every sensor', async () => {
  await page.locator('.od-nav button:has-text("Temperatures")').click();
  const rows = await page.locator('.od-temps tbody tr').allInnerTexts();
  assert(rows.length === 5, `rows ${rows.length}`);
  assert(rows[0].includes('41.9 °C') && rows[0].includes('82.0 °C') && rows[0].includes('85.0 °C') && rows[0].includes('hwmon sensor'), rows[0]);
  assert(rows[1].includes('47.0 °C') && rows[1].includes('smartctl'), rows[1]);
  assert(rows[2].includes('36.0 °C') && rows[2].includes('ATA SMART data'), rows[2]);
  assert(rows[3].includes('Unavailable'), rows[3]);
  const sensors = await page.locator('.od-sensors tbody tr').allInnerTexts();
  assert(sensors.length === 4 && sensors[2].includes('nvme1n1') && sensors[3].includes('55.0 °C'), sensors.join(' | '));
});

await check('all partitions view with filter', async () => {
  await page.locator('.od-nav button:has-text("All partitions")').click();
  const rows = page.locator('.od-allparts tbody tr');
  assert(await rows.count() === 6, `rows ${await rows.count()}`);
  await page.locator('input[aria-label="Filter"]').fill('ntfs');
  await eventually(async () => await rows.count() === 1 && (await rows.first().innerText()).includes('Basic data'), 'ntfs filter');
  await page.locator('input[aria-label="Filter"]').fill('');
  const all = await rows.allInnerTexts();
  assert(all[4].includes('sda') && all[4].includes('ext4') && all[4].includes('/data'), all[4]);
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
  assert(html.includes('@media print') && html.includes('<h2>Summary</h2>') && html.includes('Fixture data: these values come from test files'), 'printable html');
  await page.locator('.ou-toast:has-text("Report downloaded")').first().waitFor();
});

await check('CSV health report through Ctrl+E', async () => {
  await page.selectOption('select[aria-label="Report format"]', 'csv');
  const [dl] = await Promise.all([page.waitForEvent('download'), page.keyboard.press('Control+e')]);
  assert(dl.suggestedFilename().endsWith('.csv'), dl.suggestedFilename());
  const csv = readFileSync(await dl.path(), 'utf8');
  const lines = csv.split('\r\n');
  assert(lines[0] === 'source,collected_utc,device,model,serial,section,item,value,unit,state,reason_code,reason,origin,current,worst,threshold', lines[0]);
  assert(lines.some((l) => l.includes(',nvme1n1,Fixture NVMe 2TB,FX-SC-NVME-0002,health,reported_status,failed,,available,,,smartctl,,,')), 'status row');
  assert(lines.some((l) => l.includes(',sdc,Fixture SATA SSD 500GB,,health,power_on_hours,,h,unavailable,needs_admin,')), 'needs admin row');
  await page.selectOption('select[aria-label="Report format"]', 'html');
});

const card = () => page.locator('.od-assess').innerText();
const DAY = 86_400;
await check('assessment gives a level, reasons and what to do for every drive', async () => {
  await drive('Fixture NVMe SSD 1TB');
  await tab('Overview');
  let c;
  await eventually(async () => { c = await card(); return c.includes('Good') && c.includes('The values the drive reports show no problem.'); }, () => c);
  await drive('Fixture NVMe 2TB');
  await eventually(async () => { c = await card(); return c.includes('Act now') && c.includes('no longer reliable') && c.includes('Data errors counted by the drive: 3.') && c.includes('Back up your data soon and plan to replace the drive.'); }, () => c);
  assert(!c.includes('overall check'), `status repeated: ${c}`);
  await drive('Fixture USB Flash');
  await eventually(async () => { c = await card(); return c.includes('Not assessable') && c.includes('SMART data: Not readable on Linux without root rights'); }, () => c);
  await drive('Fixture SATA SSD 500GB');
  await eventually(async () => { c = await card(); return c.includes('Not assessable') && c.includes('needs administrator rights'); }, () => c);
  const side = await page.locator('.od-drive').allInnerTexts();
  assert(side[0].includes('Good') && side[1].includes('Act now') && side[3].includes('Not assessable'), side.join(' | '));
  assert(firstReport.includes('Assessment: Act now.') && firstReport.includes('What to do: Back up your data soon'), 'assessment in the report');
});

await check('history shows periods, gaps, daily writes and damaged lines', async () => {
  const lines = readFileSync(join(data, 'history.jsonl'), 'utf8').trim().split('\n');
  const last = JSON.parse(lines[lines.length - 1]);
  const old = [];
  for (let d = 400; d >= 1; d--) {
    if (d >= 12 && d <= 17) continue;
    const s = structuredClone(last);
    s.at = last.at - d * DAY;
    for (const x of s.devices) {
      for (const k of ['reallocated_sectors', 'pending_sectors', 'offline_uncorrectable', 'uncorrected_errors']) delete x[k];
      if (x.temperature_c !== null) x.temperature_c += Math.round(6 * Math.sin(d / 5));
      if (x.power_on_hours !== null) x.power_on_hours -= d * 9;
      if (x.data_written_bytes !== null) x.data_written_bytes -= d * 25_000_000_000 + (d % 3) * 6_000_000_000;
      if (x.percentage_used !== null) x.percentage_used = Math.max(0, x.percentage_used - Math.floor(d / 120));
      if (x.media_errors !== null) x.media_errors = Math.max(0, x.media_errors - (d > 9 ? 2 : 0));
    }
    old.push(JSON.stringify(s));
  }
  appendFileSync(join(data, 'history.jsonl'), Buffer.concat([Buffer.from(`${old.join('\n')}\n`), Buffer.from([0xff, 0xfe, 0x0a]), Buffer.from('{"at":5\n')]));
  await page.keyboard.press('F5');
  await drive('Fixture NVMe SSD 1TB');
  await tab('History');
  const count = async () => Number((await page.locator('.od-histbar .od-sub').innerText()).replace(/\D/g, ''));
  const period = (p) => page.locator(`.od-histbar button:text-is("${p}")`).click();
  await eventually(async () => await page.locator('.od-skipped').count() === 1 && (await page.locator('.od-skipped').innerText()).endsWith(': 2'), 'damaged lines counted');
  let n30;
  await eventually(async () => { n30 = await count(); return n30 >= 25 && n30 <= 32; }, () => `30 days: ${n30}`);
  await eventually(async () => await page.locator('.od-chart[aria-label="Temperature"] .od-gap').count() === 1 && await page.locator('.od-chart[aria-label="Temperature"] path.od-line').count() === 2, 'gap splits the line');
  await eventually(async () => await page.locator('.od-chart[aria-label="Data written per day"] rect.od-bar').count() >= 20, 'daily bars');
  let avg;
  await eventually(async () => { avg = await page.locator('.od-average').innerText(); return /2[45]\.\d GB/.test(avg) && avg.includes('measured over'); }, () => avg);
  let head;
  const temp = page.locator('.od-chart[aria-label="Temperature"]');
  await temp.locator('svg').hover();
  await eventually(async () => { head = await temp.locator('.od-chart-val').innerText(); return /\d{2}\/\d{2}\/2\d{3}.* · .*°C/.test(head); }, () => head);
  await period('7 days');
  let n7;
  await eventually(async () => { n7 = await count(); return n7 >= 7 && n7 < n30; }, () => `7 days: ${n7}`);
  await period('1 year');
  let ny;
  await eventually(async () => { ny = await count(); return ny > 340 && ny < 372; }, () => `1 year: ${ny}`);
  await period('All');
  await eventually(async () => await count() > ny, 'all');
  await page.locator('.od-histbar button:text-is("Table")').click();
  await eventually(async () => await page.locator('.od-history tbody tr').count() > 370, 'table rows');
  await page.locator('.od-histbar button:text-is("Charts")').click();
  const kept = readFileSync(join(data, 'history.jsonl'));
  assert(kept.includes(Buffer.from([0xff, 0xfe, 0x0a])), 'damaged line is still in the file');
  await drive('Fixture NVMe 2TB');
  await tab('Overview');
  let c;
  await eventually(async () => { c = await card(); return /increasing: 1 on \d{2}\/\d{2}\/\d{4}, now 3/.test(c); }, () => c);
  await page.selectOption('select[aria-label="Report format"]', 'text');
  const [dl] = await Promise.all([page.waitForEvent('download'), page.click('button:has-text("Export report")')]);
  const report = readFileSync(await dl.path(), 'utf8');
  assert(/Data errors on the drive are increasing: 1 on \d{4}-\d\d-\d\d, now 3\./.test(report), 'rising in the report');
  await page.selectOption('select[aria-label="Report format"]', 'html');
  await drive('Fixture USB Flash');
  await tab('History');
  await eventually(async () => (await page.locator('.od-missing').innerText()).includes('Not recorded for this drive: Temperature'), 'nothing recorded');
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
  await page.locator('.od-nav button:has-text("Health overview")').click();
  await page.locator('.od-overview tbody tr').nth(1).click();
  await page.screenshot({ path: join(shots, 'opendisk-health-light-1280.png') });
  await drive('Fixture NVMe 2TB');
  await tab('Health');
  await page.screenshot({ path: join(shots, 'opendisk-drive-health-light-1280.png') });
  await drive('Fixture NVMe SSD 1TB');
  await tab('History');
  await page.screenshot({ path: join(shots, 'opendisk-history-light-1280.png') });
  await page.locator('.od-nav button:has-text("Temperatures")').click();
  await page.screenshot({ path: join(shots, 'opendisk-temperatures-light-1280.png') });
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
  await page.locator('.od-nav button:has-text("Zustandsübersicht")').click();
  const r = await page.locator('.od-overview tbody tr').nth(1).innerText();
  assert(r.includes('Handeln') && r.includes('Nicht bestanden') && /18['’]766 h/.test(r), r);
  await drive('Fixture SATA SSD 500GB');
  await tab('Zustand');
  assert((await healthRow('Betriebsstunden').innerText()) === 'Nicht verfügbar — Zugriff verweigert; Administratorrechte nötig', 'German needs admin');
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

for (const [w, h] of [[1280, 720], [1920, 1080], [3840, 2160]]) {
  await check(`health overview fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.locator('.od-nav button:has-text("Zustandsübersicht")').click();
    await page.waitForTimeout(150);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    for (const sel of ['.od-tablewrap', '.od-head', '.ou-toolbar']) {
      const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(o.s <= o.c, `${sel} overflows: ${JSON.stringify(o)}`);
    }
    if (shots) await page.screenshot({ path: join(shots, `opendisk-health-dark-${w}.png`) });
  });
}

for (const [w, h] of [[1280, 720], [1920, 1080], [3840, 2160]]) {
  await check(`history and assessment fit at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await drive('Fixture NVMe 2TB');
    await tab('Verlauf');
    await page.locator('.od-charts').waitFor();
    await page.waitForTimeout(150);
    for (const sel of ['.od-charts', '.od-histbar', '.od-side', '.od-body']) {
      const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(o.s <= o.c, `${sel} overflows: ${JSON.stringify(o)}`);
    }
    if (shots) await page.screenshot({ path: join(shots, `opendisk-history-dark-${w}.png`) });
    await page.locator('.od-histbar button:text-is("Tabelle")').click();
    await page.locator('.od-history').waitFor();
    const o = await page.locator('.od-tablewrap').first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
    assert(o.s <= o.c, `table overflows: ${JSON.stringify(o)}`);
    if (inspect) await page.screenshot({ path: join(inspect, `history-table-dark-${w}.png`) });
    await tab('Übersicht');
    const c = await card();
    assert(c.includes('Handeln') && c.includes('Die Datenfehler nehmen zu: 1 am ') && c.includes('Sichern Sie Ihre Daten bald'), c);
    if (shots) await page.screenshot({ path: join(shots, `opendisk-assessment-dark-${w}.png`) });
  });
}

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
