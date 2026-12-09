import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, writeFileSync, symlinkSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENDISK_BIN ?? resolve(app, '../target/debug/opendisk' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'opendisk-e2e-'));
const sys = join(dir, 'sysfs');
const put = (rel, data) => {
  const p = join(sys, rel);
  mkdirSync(join(p, '..'), { recursive: true });
  writeFileSync(p, typeof data === 'string' ? `${data}\n` : data);
};

const u128 = (b, o, v) => { let x = BigInt(v); for (let i = 0; i < 16; i++) { b[o + i] = Number(x & 0xffn); x >>= 8n; } };
const nvmeLog = () => {
  const b = Buffer.alloc(512);
  b[0] = 0; b.writeUInt16LE(314, 1); b[3] = 100; b[4] = 10; b[5] = 4;
  u128(b, 32, 41_234_567); u128(b, 48, 29_876_543); u128(b, 112, 1_482); u128(b, 128, 6_321);
  u128(b, 144, 37); u128(b, 160, 0); u128(b, 176, 12);
  return b;
};
const seal = (b) => { let s = 0; for (let i = 0; i < 511; i++) s = (s + b[i]) & 0xff; b[511] = (256 - s) & 0xff; return b; };
const smartAttrs = [
  [1, 0x000f, 117, 99, 120_000_000], [3, 0x0003, 91, 91, 0], [4, 0x0032, 100, 100, 211], [5, 0x0033, 100, 100, 0], [7, 0x000f, 86, 60, 412_000_000],
  [9, 0x0032, 61, 61, 34_512], [10, 0x0013, 100, 100, 0], [12, 0x0032, 100, 100, 214], [187, 0x0032, 100, 100, 0], [188, 0x0032, 100, 99, 0],
  [190, 0x0022, 64, 52, 36], [193, 0x0032, 98, 98, 4_802], [194, 0x0022, 36, 48, 36], [197, 0x0012, 100, 100, 0], [198, 0x0010, 100, 100, 0], [199, 0x003e, 200, 200, 0],
];
const smartData = () => {
  const b = Buffer.alloc(512); b[0] = 0x10;
  smartAttrs.forEach(([id, flags, cur, worst, raw], i) => {
    const o = 2 + i * 12; b[o] = id; b.writeUInt16LE(flags, o + 1); b[o + 3] = cur; b[o + 4] = worst; b.writeUIntLE(raw, o + 5, 6);
  });
  return seal(b);
};
const smartThresholds = () => {
  const t = { 1: 6, 3: 0, 4: 20, 5: 10, 7: 45, 9: 0, 10: 97, 12: 20, 187: 0, 188: 0, 190: 40, 193: 0, 194: 0, 197: 0, 198: 0, 199: 0 };
  const b = Buffer.alloc(512); b[0] = 0x10;
  Object.entries(t).forEach(([id, v], i) => { b[2 + i * 12] = Number(id); b[3 + i * 12] = v; });
  return seal(b);
};

const EFI = 'c12a7328-f81f-11d2-ba4b-00a0c93ec93b';
const MSR = 'e3c9e316-0b5c-4db8-817d-f92df00215ae';
const BASIC = 'ebd0a0a2-b9e5-4433-87c0-68b6b72699c7';
const LINUX = '0fc63daf-8483-4772-8e79-3d69d8477de4';
const disk = (name, devno, sectors, extra) => {
  put(`block/${name}/size`, String(sectors));
  put(`block/${name}/dev`, devno);
  for (const [k, v] of Object.entries(extra)) put(`block/${name}/${k}`, v);
};
const partition = (disk, name, n, devno, start, size, udev) => {
  put(`block/${disk}/${name}/partition`, String(n));
  put(`block/${disk}/${name}/start`, String(start));
  put(`block/${disk}/${name}/size`, String(size));
  put(`block/${disk}/${name}/dev`, devno);
  put(`udev/b${devno}`, Object.entries(udev).map(([k, v]) => `E:${k}=${v}`).join('\n'));
};

disk('nvme0n1', '259:0', 1953525168, { 'queue/rotational': '0', 'queue/logical_block_size': '512', removable: '0', ro: '0', 'device/model': 'Fixture NVMe SSD 1TB', 'device/serial': 'FX-NVME-0001', 'device/firmware_rev': '4B2QJXD7', 'device/nvme0/hwmon/hwmon2/temp1_input': '41850' });
put('udev/b259:0', 'E:ID_PART_TABLE_TYPE=gpt');
partition('nvme0n1', 'nvme0n1p1', 1, '259:1', 2048, 532480, { ID_PART_ENTRY_TYPE: EFI, ID_PART_ENTRY_NAME: 'EFI\\x20system\\x20partition', ID_FS_TYPE: 'vfat' });
partition('nvme0n1', 'nvme0n1p2', 2, '259:2', 534528, 32768, { ID_PART_ENTRY_TYPE: MSR, ID_PART_ENTRY_NAME: 'Microsoft\\x20reserved\\x20partition' });
partition('nvme0n1', 'nvme0n1p3', 3, '259:3', 567296, 1000000000, { ID_PART_ENTRY_TYPE: BASIC, ID_PART_ENTRY_NAME: 'Basic\\x20data\\x20partition', ID_FS_TYPE: 'ntfs' });
partition('nvme0n1', 'nvme0n1p4', 4, '259:4', 1100000000, 850000000, { ID_PART_ENTRY_TYPE: LINUX, ID_PART_ENTRY_NAME: 'root', ID_FS_TYPE: 'ext4' });
put('raw/nvme0n1/nvme-smart-log.bin', nvmeLog());

disk('sda', '8:0', 7814037168, { 'queue/rotational': '1', 'queue/logical_block_size': '512', removable: '0', ro: '0' });
put('udev/b8:0', 'E:ID_PART_TABLE_TYPE=gpt');
partition('sda', 'sda1', 1, '8:1', 2048, 7814033408, { ID_PART_ENTRY_TYPE: LINUX, ID_PART_ENTRY_NAME: 'data', ID_FS_TYPE: 'ext4' });
put('raw/sda/ata-smart-data.bin', smartData());
put('raw/sda/ata-smart-thresholds.bin', smartThresholds());

disk('sdb', '8:16', 60062500, { 'queue/rotational': '0', 'queue/logical_block_size': '512', removable: '1', ro: '0' });
put('udev/b8:16', 'E:ID_PART_TABLE_TYPE=dos');
partition('sdb', 'sdb1', 1, '8:17', 2048, 60060452, { ID_PART_ENTRY_TYPE: '0xc', ID_FS_TYPE: 'vfat' });
disk('loop0', '7:0', 2048, {});

const ATA = 'devices/pci0000:00/0000:00:17.0/ata1/host0/target0:0:0/0:0:0:0';
const USB = 'devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0/host6/target6:0:0/6:0:0:0';
for (const [target, k, v] of [[ATA, 'model', 'Fixture HDD 4TB'], [ATA, 'vendor', 'ATA'], [ATA, 'rev', 'SC60'], [ATA, 'serial', 'FX-HDD-0002'], [USB, 'model', 'Fixture USB Flash'], [USB, 'vendor', 'Generic']]) put(`${target}/${k}`, v);
symlinkSync(join(sys, ATA), join(sys, 'block/sda/device'));
symlinkSync(join(sys, USB), join(sys, 'block/sdb/device'));

const vol = (mount, name, fs, total, used, removable = false) => ({ mount, name, file_system: fs, total, available: total - used, used, kind: removable ? 'hdd' : 'ssd', removable, read_only: false });
writeFileSync(join(sys, 'volumes.json'), JSON.stringify([
  vol('/', '/dev/nvme0n1p4', 'ext4', 428_000_000_000, 161_000_000_000),
  vol('/boot/efi', '/dev/nvme0n1p1', 'vfat', 272_000_000, 61_000_000),
  vol('/data', '/dev/sda1', 'ext4', 3_940_000_000_000, 3_610_000_000_000),
  vol('/media/usb', '/dev/sdb1', 'vfat', 30_740_000_000, 4_200_000_000, true),
  vol('/mnt/windows', '/dev/nvme0n1p3', 'ntfs', 511_990_000_000, 287_400_000_000),
]));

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
