import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { gunzipSync } from 'node:zlib';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { makeImage, makeMedia, makeSparse, sha256 } from './fixture.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENRECOVER_BIN ?? resolve(app, '../target/debug/openrecover' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openrecover-e2e-'));
const out = join(dir, 'out');
mkdirSync(out);
const data = join(dir, 'data');
process.env.OPENRECOVER_BIN = bin;
process.env.OPENRECOVER_BRIDGE_DATA = data;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5196, strictPort: true }, logLevel: 'error' });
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
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });

const jpeg = Buffer.from(await page.evaluate(async () => {
  const c = new OffscreenCanvas(80, 60);
  const g = c.getContext('2d');
  const grad = g.createLinearGradient(0, 0, 80, 60);
  grad.addColorStop(0, '#2f6f5f'); grad.addColorStop(1, '#f0c040');
  g.fillStyle = grad; g.fillRect(0, 0, 80, 60);
  g.fillStyle = '#fff'; g.fillRect(20, 15, 40, 30);
  return [...new Uint8Array(await (await c.convertToBlob({ type: 'image/jpeg', quality: 0.9 })).arrayBuffer())];
}));
const fx = makeImage(dir, jpeg);
const imgStat = statSync(fx.path);
const imgHash = sha256(readFileSync(fx.path));

await page.goto('http://localhost:5196/');

const field = (label) => page.locator(`.or-toolbar input[aria-label="${label}"]`);
const rows = () => page.locator('.or-results tbody tr');
const setPath = async (label, value) => { await field(label).fill(value); await field(label).blur(); };

await check('start screen explains the safety model and Start is disabled', async () => {
  await page.locator('.or-intro').waitFor();
  let s;
  await eventually(async () => { s = await page.locator('.or-safety').innerText(); return s.includes('only read') && s.includes('Make an image first') && s.includes('never overwritten'); }, async () => s);
  assert(await page.locator('.or-scan').isDisabled() && await page.locator('.or-action').isDisabled(), 'both start buttons disabled');
  assert((await page.locator('.or-kinds input:checked').count()) === 15, 'all types checked');
});

await check('a raw device path is refused with a clear message', async () => {
  await setPath('Image', '/dev/sda');
  const m = await page.locator('.or-msg').innerText();
  assert(m.includes('raw device') && m.includes('Make an image first with a separate tool'), m);
  assert(await field('Image').getAttribute('aria-invalid') === 'true', 'field marked invalid');
});

await check('image and output folder are validated', async () => {
  await setPath('Image', fx.path);
  await setPath('Output', out);
  await page.waitForFunction(() => !document.querySelector('.or-msg'));
  let sb;
  await eventually(async () => { sb = await page.locator('.ou-statusbar').innerText(); return sb.includes(`Image: ${fx.path}`) && sb.includes('MiB') && sb.includes(`Output: ${out}`) && sb.includes('free'); }, async () => sb);
  assert(!(await page.locator('.or-scan').isDisabled()) && !(await page.locator('.or-action').isDisabled()), 'start enabled');
});

let report;
await check('recovery lists every embedded file with status, end and hash', async () => {
  await page.click('.or-action');
  await page.locator('.ou-toast:has-text("Recovery finished")').waitFor({ timeout: 30000 });
  assert(await rows().count() === fx.placed.length, `rows ${await rows().count()}`);
  const runs = readdirSync(out);
  assert(runs.length === 1 && runs[0].startsWith('recovered-'), runs.join());
  report = JSON.parse(readFileSync(join(out, runs[0], 'manifest.json'), 'utf8'));
  for (const p of fx.placed) {
    const f = report.files.find((x) => x.offset === p.offset);
    assert(f && f.type === p.type && f.status === p.status, `${p.type} at ${p.offset}: ${JSON.stringify(f)}`);
    if (p.sha256) assert(f.sha256 === p.sha256 && f.length === p.length, `${p.type} hash/length`);
    const disk = readFileSync(join(out, runs[0], f.file));
    assert(sha256(disk) === f.sha256, `${f.file} on disk`);
  }
  const csv = readFileSync(join(out, runs[0], 'manifest.csv'), 'utf8').trim().split('\n');
  assert(csv.length === fx.placed.length + 1 && csv[0].startsWith('offset,offset_hex,length,type,status,end,sha256'), csv[0]);
  const first = await rows().first().innerText();
  const jf = report.files[0];
  assert(first.includes(`0x${jf.offset.toString(16).padStart(12, '0')}`) && first.includes('JPEG') && first.includes('Complete') && first.includes('End marker') && first.includes(jf.sha256.slice(0, 12)), first);
  const sb = await page.locator('.ou-statusbar').innerText();
  assert(sb.includes('8 found · 7 complete · 1 truncated') && sb.includes('Completed'), sb);
  assert((await page.locator('.or-ptext').innerText()).includes('scanned in'), 'final progress text');
  assert(!readdirSync(join(out, runs[0])).some((n) => n.endsWith('.part')), 'no .part');
});

await check('filters by type and status', async () => {
  await page.selectOption('select[aria-label="Filter by type"]', 'png');
  await eventually(async () => await rows().count() === 2, async () => `png rows ${await rows().count()}`);
  await page.selectOption('select[aria-label="Filter by status"]', 'truncated');
  await eventually(async () => await rows().count() === 1, 'truncated png');
  assert((await rows().first().innerText()).includes('Truncated'), 'status label');
  await rows().first().click();
  await eventually(async () => (await page.locator('.or-props').innerText()).includes('Truncated / unverified'), 'full status label in details');
  await page.selectOption('select[aria-label="Filter by type"]', 'gif');
  await eventually(async () => (await page.locator('.or-tablewrap .ou-empty').innerText()).includes('No files match'), 'empty filter');
  await page.selectOption('select[aria-label="Filter by type"]', 'all');
  await page.selectOption('select[aria-label="Filter by status"]', 'all');
  await eventually(async () => await rows().count() === 8, 'all rows back');
});

const pick = (type) => rows().filter({ hasText: type }).first().click();
const thumbWidth = () => page.locator('.or-thumb img').evaluate((i) => (i.complete ? i.naturalWidth : -1));

await check('details: hex preview from the image and thumbnails from the recovered files', async () => {
  await pick('PNG');
  await page.locator('.or-hex div').first().waitFor();
  let hex;
  await eventually(async () => { hex = await page.locator('.or-hex').innerText(); return hex.includes('89 50 4e 47 0d 0a 1a 0a') && hex.includes('.PNG'); }, async () => hex.slice(0, 120));
  assert((await page.locator('.or-hex div').count()) === 32, `rows ${await page.locator('.or-hex div').count()}`);
  await page.waitForFunction(() => document.querySelector('.or-thumb img')?.naturalWidth > 0);
  assert(await thumbWidth() === 96, 'png thumbnail');
  const props = await page.locator('.or-props').innerText();
  assert(props.includes('End marker') && props.includes('.png'), props);
  assert((await page.locator('.or-hash code').innerText()) === fx.placed[1].sha256, 'full hash');
  await pick('JPEG');
  await page.waitForFunction(() => document.querySelector('.or-thumb img')?.naturalWidth === 80);
  await pick('GIF');
  await page.waitForFunction(() => document.querySelector('.or-thumb img')?.naturalWidth === 48);
  await pick('PDF');
  await page.waitForFunction(() => document.querySelector('.or-hex')?.innerText.includes('%PDF-1.4'));
  assert(await page.locator('.or-thumb').count() === 0, 'no thumbnail for pdf');
  await rows().first().click();
  await page.keyboard.press('ArrowDown');
  await eventually(async () => (await page.locator('.or-results tr[aria-selected="true"]').innerText()).includes('PNG'), 'arrow key selection');
});

const setOthers = async (on) => {
  for (const l of await page.locator('.or-kinds label').filter({ hasNotText: 'PNG' }).all()) await l.locator('input').setChecked(on);
};

await check('a second run and the history of runs', async () => {
  await setOthers(false);
  await page.click('.or-action');
  await page.locator('.ou-toast:has-text("Recovery finished")').nth(1).waitFor({ timeout: 30000 });
  assert(await rows().count() === 2, `png only: ${await rows().count()}`);
  assert(readdirSync(out).length === 2, 'second run folder');
  const runs = page.locator('.or-run');
  assert(await runs.count() === 2, 'two runs listed');
  await runs.nth(1).click();
  await page.waitForFunction(() => document.querySelectorAll('.or-results tbody tr').length === 8);
  assert((await runs.nth(1).getAttribute('aria-current')) === 'page', 'selected run');
  await setOthers(true);
});

await check('cancel stops a long scan and leaves no partial file', async () => {
  const big = makeSparse(dir, 40 * 1024 ** 3);
  await setPath('Image', big);
  await page.click('.or-action');
  await page.locator('button:has-text("Cancel")').waitFor();
  await page.waitForFunction(() => Number(document.querySelector('.or-bar')?.getAttribute('aria-valuenow')) >= 1, null, { timeout: 30000 });
  assert(await page.locator('.or-intro .ou-spinner').count() === 1, 'scanning state shown');
  assert(/MiB\/s|GiB\/s/.test(await page.locator('.or-ptext').innerText()), 'speed shown');
  await page.click('button:has-text("Cancel")');
  await page.locator('.ou-toast:has-text("Recovery cancelled")').waitFor({ timeout: 30000 });
  await eventually(async () => (await page.locator('.ou-statusbar').innerText()).includes('Cancelled'), 'statusbar outcome');
  const runs = readdirSync(out);
  assert(runs.length === 3, runs.join());
  for (const r of runs) assert(!readdirSync(join(out, r)).some((n) => n.endsWith('.part')), `.part in ${r}`);
  assert((await page.locator('.or-run .ou-dot.ou-warn').count()) === 1, 'cancelled run marked');
  await setPath('Image', fx.path);
  await page.locator('.or-run').nth(2).click();
  await page.waitForFunction(() => document.querySelectorAll('.or-results tbody tr').length === 8);
  await pick('PNG');
  await page.waitForFunction(() => document.querySelector('.or-thumb img')?.naturalWidth === 96);
});

await check('the image was not modified', async () => {
  const s = statSync(fx.path);
  assert(s.mtimeMs === imgStat.mtimeMs && s.size === imgStat.size, 'mtime/size');
  assert(sha256(readFileSync(fx.path)) === imgHash, 'hash');
});

const media = makeMedia(dir, jpeg);
const mediaHash = sha256(readFileSync(media.path));
const pickOut = join(dir, 'pick-out');
mkdirSync(pickOut);
const selText = () => page.locator('.or-seltext').innerText();
const preview = page.locator('.or-preview');

await check('search first: files are listed, nothing is written and no run is recorded', async () => {
  const runs = await page.locator('.or-run').count();
  await setPath('Output', '');
  await setPath('Image', media.path);
  await page.click('.or-scan');
  await page.locator('.ou-toast:has-text("Search finished")').waitFor({ timeout: 30000 });
  await eventually(async () => await rows().count() === 4, async () => `rows ${await rows().count()}`);
  const text = await rows().allInnerTexts();
  for (const [i, k] of ['JPEG', 'MP4/MOV', 'DOCX', 'PNG'].entries()) assert(text[i].includes(k), text[i]);
  assert(await page.locator('.or-run').count() === runs, 'no run recorded');
  assert(readdirSync(pickOut).length === 0, 'nothing written');
  assert((await selText()).includes('Choose an output folder'), await selText());
  assert(await page.locator('button.or-recover').isDisabled(), 'recover needs a folder');
});

await check('preview from the image: picture, video facts, document content and integrity', async () => {
  await pick('PNG');
  await page.waitForFunction(() => document.querySelector('.or-thumb img')?.naturalWidth === 200);
  let t;
  await eventually(async () => { t = await preview.innerText(); return t.includes('Verified') && t.includes('200 × 100'); }, async () => t);
  await pick('MP4');
  await eventually(async () => { t = await preview.innerText(); return t.includes('Structure valid') && t.includes('1:05') && t.includes('mp42'); }, async () => t);
  await eventually(async () => await page.locator('.or-thumb').count() === 0, 'no picture for a video');
  await pick('DOCX');
  await eventually(async () => { t = await preview.innerText(); return t.includes('word/document.xml') && t.includes('Files inside'); }, async () => t);
  await eventually(async () => (await page.locator('.or-hex').innerText()).includes('50 4b 03 04'), 'hex');
  assert(readdirSync(pickOut).length === 0, 'preview writes nothing');
});

await check('filter, tick and recover only the chosen files into folders by type', async () => {
  await setPath('Output', pickOut);
  await eventually(async () => (await selText()).includes('free'), selText);
  await page.selectOption('select[aria-label="Filter by size"]', 'small');
  await eventually(async () => await rows().count() === 1 && (await rows().first().innerText()).includes('MP4'), 'size filter');
  await page.locator('input[aria-label="Select all shown files"]').check();
  await page.selectOption('select[aria-label="Filter by size"]', 'all');
  await page.selectOption('select[aria-label="Filter by integrity"]', 'verified');
  await eventually(async () => await rows().count() === 1 && (await rows().first().innerText()).includes('PNG'), 'integrity filter');
  await page.selectOption('select[aria-label="Filter by integrity"]', 'all');
  await rows().filter({ hasText: 'DOCX' }).locator('input').check();
  const want = media.files.filter((f) => f.type === 'mp4' || f.type === 'docx');
  let s;
  await eventually(async () => { s = await selText(); return s.includes('2 selected') && s.includes('KiB') && s.includes('free'); }, async () => s);
  await page.locator('.or-selbar label', { hasText: 'Folders by type' }).locator('input').check();
  await page.click('button.or-recover');
  await page.locator('.or-back').waitFor({ timeout: 30000 });
  await eventually(async () => await rows().count() === 2, 'only two rows in the run');
  const run = join(pickOut, readdirSync(pickOut)[0]);
  assert(readdirSync(run).sort().join() === 'docx,manifest.csv,manifest.json,mp4', readdirSync(run).join());
  const m = JSON.parse(readFileSync(join(run, 'manifest.json'), 'utf8'));
  assert(m.selection.files === 2 && m.selection.by_type && m.selection.items.length === 2, JSON.stringify(m.selection));
  for (const w of want) {
    const f = m.files.find((x) => x.offset === w.offset);
    assert(f.type === w.type && sha256(readFileSync(join(run, f.file))) === w.sha256, `${w.type} content`);
  }
  await eventually(async () => (await page.locator('.or-ptext').innerText()).includes('written in'), 'final text');
  await page.click('.or-back');
  await eventually(async () => await rows().count() === 4 && (await selText()).includes('2 selected'), 'found files and ticks are kept');
  assert(sha256(readFileSync(media.path)) === mediaHash, 'image unchanged');
});

await check('found files appear while the search is still running and survive a cancel', async () => {
  const big = makeMedia(dir, jpeg, 40 * 1024 ** 3);
  await setPath('Image', big.path);
  await page.click('.or-scan');
  await eventually(async () => await rows().count() === 4 && await page.locator('button:has-text("Cancel")').count() === 1, 'live rows', 30000);
  await rows().filter({ hasText: 'JPEG' }).click();
  await page.waitForFunction(() => document.querySelector('.or-thumb img')?.naturalWidth === 80);
  await rows().filter({ hasText: 'JPEG' }).locator('input').check();
  assert(await page.locator('button.or-recover').isDisabled(), 'no recovery during the search');
  await page.click('button:has-text("Cancel")');
  await page.locator('.ou-toast:has-text("Search cancelled")').waitFor({ timeout: 30000 });
  await eventually(async () => await rows().count() === 4 && (await selText()).includes('1 selected'), 'rows and tick stay');
  await setPath('Image', fx.path);
  await setPath('Output', out);
  await page.locator('.or-run').nth(3).click();
  await eventually(async () => await rows().count() === 8, 'first run again');
});

const imagesDir = resolve(app, '../crates/openrecover-core/tests/images');
const fsImage = (name) => { const p = join(dir, name); writeFileSync(p, gunzipSync(readFileSync(join(imagesDir, `${name}.gz`)))); return p; };
const expectedFs = readFileSync(join(imagesDir, 'expected.tsv'), 'utf8').trim().split('\n').slice(1).map((l) => l.split('\t'));
const ntfsImg = fsImage('gpt-ntfs.img');
const fatImg = fsImage('mbr-fat.img');
const fsBefore = { ntfs: sha256(readFileSync(ntfsImg)), fat: sha256(readFileSync(fatImg)) };
const fsRows = () => page.locator('.or-fs-table tbody tr');
const fsOut = join(dir, 'fs-out');
mkdirSync(fsOut);

await check('file system view: intro, partitions of a GPT image and deleted NTFS files', async () => {
  await page.click('[role="tab"]:has-text("File system")');
  let intro;
  await eventually(async () => { intro = await page.locator('.or-intro').innerText(); return intro.includes('Recover deleted files through the file system') && intro.includes('TRIM'); }, async () => intro);
  await setPath('Image', ntfsImg);
  await setPath('Output', fsOut);
  await page.click('button.or-analyse');
  await page.locator('.or-fs-table').waitFor({ timeout: 30000 });
  let parts;
  await eventually(async () => { parts = await page.locator('.or-parts').innerText(); return parts.includes('Partition table: GPT') && parts.includes('#1 NTFS · OR-NTFS') && parts.includes('#2 FAT16 · EFI') && parts.includes('6 deleted'); }, async () => parts);
  assert(await fsRows().count() === 6, `rows ${await fsRows().count()}`);
  const head = await page.locator('.or-head').innerText();
  assert(head.includes('6 of 8 entries'), head);
  await page.locator('.or-folders input').check();
  await eventually(async () => await fsRows().count() === 8, 'folders shown');
  await page.locator('.or-folders input').uncheck();
});

await check('file system view: details with data runs, timestamps and hex of a fragmented file', async () => {
  await page.fill('input[aria-label="Search name or path"]', 'frag');
  await eventually(async () => await fsRows().count() === 1, 'search');
  const row = await fsRows().first().innerText();
  assert(row.includes('frag.txt') && row.includes('High') && row.includes('Not allocated') && row.includes('2 runs'), row);
  await fsRows().first().click();
  await page.waitForFunction(() => document.querySelector('.or-hex')?.innerText.includes('6e 66 72 61 67'));
  let props;
  await eventually(async () => { props = await page.locator('.or-props').innerText(); return props.includes('MFT record 70') && props.includes('/frag.txt') && props.includes('File system metadata (NTFS)') && props.includes('No cluster is in use'); }, async () => props);
  assert(/\d\d\/\d\d\/20\d\d/.test(props), `timestamps: ${props}`);
  assert(await page.locator('.or-runs-table tbody tr').count() === 2, 'two runs');
  await page.fill('input[aria-label="Search name or path"]', '');
  await page.selectOption('select[aria-label="Filter by overwrite state"]', 'full');
  await eventually(async () => await fsRows().count() === 1 && (await fsRows().first().innerText()).includes('victim.txt'), 'overwritten filter');
  await fsRows().first().click();
  await eventually(async () => (await page.locator('.or-props').innerText()).includes('All 17 clusters are now in use by another file'), 'overwrite detail');
  await page.selectOption('select[aria-label="Filter by overwrite state"]', 'all');
  await page.selectOption('select[aria-label="Filter by confidence"]', 'high');
  await eventually(async () => await fsRows().count() === 5, 'high confidence');
  await page.selectOption('select[aria-label="Filter by confidence"]', 'all');
});

await check('file system view: recovery of the selected files writes the original content', async () => {
  await page.locator('input[aria-label="Select all shown files"]').check();
  await eventually(async () => (await page.locator('button.or-recover').innerText()).includes('(6)'), 'six selected');
  await page.click('button.or-recover');
  await page.locator('.ou-toast:has-text("Files recovered")').waitFor({ timeout: 30000 });
  await eventually(async () => await page.locator('.or-fsrun-table tbody tr').count() === 6, 'run table');
  const runs = readdirSync(fsOut);
  assert(runs.length === 1, runs.join());
  const m = JSON.parse(readFileSync(join(fsOut, runs[0], 'manifest.json'), 'utf8'));
  assert(m.mode === 'filesystem' && m.files.length === 6, 'manifest');
  for (const [img, , path, size, hash, state] of expectedFs.filter((x) => x[0] === 'gpt-ntfs.img' && x[5] !== 'live')) {
    const f = m.files.find((x) => x.path === path);
    assert(f && f.method === 'filesystem', `${path} listed`);
    const b = readFileSync(join(fsOut, runs[0], f.file));
    assert(sha256(b) === f.sha256 && b.length === Number(size), `${path} on disk`);
    assert((sha256(b) === hash) === (state === 'intact'), `${img} ${path} ${state}`);
  }
  assert(!readdirSync(join(fsOut, runs[0])).some((n) => n.endsWith('.part')), 'no .part');
  await eventually(async () => (await page.locator('.or-fsrun').count()) === 1, 'run listed');
  assert((await page.locator('.ou-statusbar').innerText()).includes('6 of 6 files written'), 'status bar');
});

await check('file system view: text preview and filters by type, size, integrity and date', async () => {
  await page.click('button:has-text("Back to deleted files")');
  await fsRows().filter({ hasText: 'frag.txt' }).click();
  let t;
  await eventually(async () => { t = await preview.innerText(); return t.includes('nfrag') && t.includes('UTF-8') && t.includes('Unverified'); }, async () => t.slice(0, 200));
  await page.selectOption('select[aria-label="Filter by integrity"]', 'partial');
  await eventually(async () => await fsRows().count() === 1 && (await fsRows().first().innerText()).includes('victim.txt'), 'integrity filter');
  await page.selectOption('select[aria-label="Filter by integrity"]', 'all');
  const types = await page.locator('select[aria-label="Filter by file type"]').innerText();
  assert(types.includes('.txt ('), types);
  await page.selectOption('select[aria-label="Filter by file type"]', 'txt');
  await eventually(async () => (await fsRows().allInnerTexts()).every((r) => r.includes('.txt')), 'type filter');
  await page.getByLabel('Modified from').fill('2099-01-01');
  await eventually(async () => await fsRows().count() === 0, 'date filter');
  await page.getByLabel('Modified from').fill('');
  await page.selectOption('select[aria-label="Filter by file type"]', 'all');
  await eventually(async () => await fsRows().count() === 6, 'all rows');
  await eventually(async () => (await selText()).includes('6 selected') && (await selText()).includes('free'), selText);
});

await check('file system view: MBR with FAT32 and a logical FAT16 partition', async () => {
  await setPath('Image', fatImg);
  await page.click('button.or-analyse');
  await page.waitForFunction(() => document.querySelector('.or-parts')?.innerText.includes('OR-FAT32'), null, { timeout: 30000 });
  let parts;
  await eventually(async () => { parts = await page.locator('.or-parts').innerText(); return parts.includes('Partition table: MBR') && parts.includes('#5 FAT16 · OR-FAT16'); }, async () => parts);
  await fsRows().filter({ hasText: 'Résumé final 2026.txt' }).click();
  let d;
  await eventually(async () => { d = await page.locator('.or-details').innerText(); return d.includes('assumed to be contiguous') && d.includes('local time of the device') && d.includes('Medium'); }, async () => d);
  await fsRows().filter({ hasText: '_rag.txt' }).click();
  await eventually(async () => (await page.locator('.or-props').innerText()).includes('4 of 12 clusters are now in use'), 'partial overwrite');
  await page.locator('.or-parts button:not(.or-fsrun)', { hasText: '#5' }).click();
  await eventually(async () => await fsRows().count() === 2, 'logical partition rows');
  await page.locator('.or-fsrun').click();
  await page.locator('.or-fsrun-table').waitFor();
  assert(sha256(readFileSync(ntfsImg)) === fsBefore.ntfs && sha256(readFileSync(fatImg)) === fsBefore.fat, 'images unchanged');
});

if (shots) {
  await page.locator('.or-parts button:not(.or-fsrun)', { hasText: '#1' }).click();
  await fsRows().filter({ hasText: 'Résumé final 2026.txt' }).click();
  await page.locator('.ou-toast').first().waitFor({ state: 'detached', timeout: 12000 }).catch(() => {});
  await page.screenshot({ path: join(shots, 'openrecover-fs-light-1280.png') });
}
const expectedMore = readFileSync(join(imagesDir, 'expected-more.tsv'), 'utf8').trim().split('\n').slice(1).map((l) => l.split('\t'));
const exfatImg = fsImage('exfat.img');
const mixedImg = fsImage('mbr-mixed.img');
const moreBefore = { exfat: sha256(readFileSync(exfatImg)), mixed: sha256(readFileSync(mixedImg)) };

await check('exFAT: deleted files, a lost cluster chain and integrity levels after recovery', async () => {
  await setPath('Image', exfatImg);
  await page.click('button.or-analyse');
  await page.waitForFunction(() => document.querySelector('.or-parts')?.innerText.includes('OR-EXFAT'), null, { timeout: 30000 });
  assert((await page.locator('.or-parts').innerText()).includes('#1 exFAT · OR-EXFAT'), 'exfat partition');
  assert(await fsRows().count() === 7, `rows ${await fsRows().count()}`);
  await page.fill('input[aria-label="Search name or path"]', 'frag');
  const row = await fsRows().first().innerText();
  assert(row.includes('Cluster chain lost') && row.includes('Low'), row);
  assert(await fsRows().first().locator('input').isDisabled(), 'chain lost is not selectable');
  await fsRows().first().click();
  await eventually(async () => (await page.locator('.or-details').innerText()).includes('cluster chain was cleared on delete'), 'chain lost note');
  await page.fill('input[aria-label="Search name or path"]', 'Résumé');
  await fsRows().first().click();
  let d;
  await eventually(async () => { d = await page.locator('.or-props').innerText(); return d.includes('Directory entry set at 0x') && d.includes('File system metadata (exFAT)') && d.includes('Deleted'); }, async () => d);
  await page.fill('input[aria-label="Search name or path"]', '');
  await page.locator('input[aria-label="Select all shown files"]').check();
  await eventually(async () => (await page.locator('button.or-recover').innerText()).includes('(6)'), 'six selectable');
  await page.click('button.or-recover');
  await page.locator('.or-fsrun-table').waitFor({ timeout: 30000 });
  const run = readdirSync(fsOut).map((r) => join(fsOut, r)).find((r) => JSON.parse(readFileSync(join(r, 'manifest.json'), 'utf8')).fs === 'exfat');
  const m = JSON.parse(readFileSync(join(run, 'manifest.json'), 'utf8'));
  assert(m.files.length === 6, `files ${m.files.length}`);
  for (const [, , path, size, hash, state] of expectedMore.filter((x) => x[0] === 'exfat.img' && x[5] !== 'live' && x[5] !== 'chain_lost')) {
    const f = m.files.find((x) => x.path === path);
    assert(f, `${path} listed`);
    const b = readFileSync(join(run, f.file));
    assert(b.length === Number(size) && (sha256(b) === hash) === (state === 'intact'), `${path} ${state}`);
    assert(f.integrity === (state === 'intact' ? 'unverified' : 'partial'), `${path} integrity ${f.integrity}`);
    const ui = await page.locator('.or-fsrun-table tbody tr', { hasText: path }).locator('[data-integrity]').getAttribute('data-integrity');
    assert(ui === f.integrity, `${path} shown as ${ui}`);
  }
  assert((await page.locator('[data-integrity="verified"]').count()) === 0, 'nothing verified without a checksum');
  assert((await page.locator('.or-main').innerText()).includes('never makes a file "intact"'), 'integrity note');
  const csv = readFileSync(join(run, 'manifest.csv'), 'utf8').split('\n')[0];
  assert(csv.endsWith(',integrity,format,live'), csv);
});

await check('mixed MBR: exFAT, ext4 with live files and a partition beyond the image end', async () => {
  await setPath('Image', mixedImg);
  await page.click('button.or-analyse');
  await page.waitForFunction(() => document.querySelector('.or-parts')?.innerText.includes('OR-EXT4'), null, { timeout: 30000 });
  let parts;
  await eventually(async () => { parts = await page.locator('.or-parts').innerText(); return parts.includes('#1 exFAT · OR-MIXED') && parts.includes('#5 ext2/3/4 · OR-EXT4') && parts.includes('partition 3 extends 3145728 bytes beyond the end of the image'); }, async () => parts);
  await page.locator('.or-parts button:not(.or-fsrun)', { hasText: '#5' }).click();
  await eventually(async () => await fsRows().count() === 3, async () => `deleted rows ${await fsRows().count()}`);
  const live = page.locator('.or-live');
  assert((await live.innerText()).includes('Files in use (4)'), await live.innerText());
  await live.locator('input').check();
  await eventually(async () => await fsRows().count() === 7, async () => `with live ${await fsRows().count()}`);
  assert(await page.locator('.or-fs-table .or-live-badge').count() === 4, 'live badges');
  await fsRows().filter({ hasText: 'report.txt' }).click();
  await eventually(async () => (await page.locator('.or-props').innerText()).includes('Not deleted'), 'live detail');
  await live.locator('input').uncheck();
  await fsRows().filter({ hasText: 'alias.txt' }).click();
  await eventually(async () => (await page.locator('.or-details').innerText()).includes('the inode now belongs to another file'), 'inode reused note');
  assert((await fsRows().filter({ hasText: 'inode 18' }).innerText()).includes('?'), 'orphan without folder');
  await fsRows().filter({ hasText: 'sparse.bin' }).click();
  let d;
  await eventually(async () => { d = await page.locator('.or-props').innerText(); return d.includes('Inode') && d.includes('Metadata at 0x') && d.includes('ext2/3/4'); }, async () => d);
  assert(await page.locator('.or-runs-table tbody tr').count() > 1, 'extent runs');
  await fsRows().filter({ hasText: 'sparse.bin' }).locator('input').check();
  await page.click('button.or-recover');
  await page.locator('.or-fsrun-table').waitFor({ timeout: 30000 });
  const run = readdirSync(fsOut).map((r) => join(fsOut, r)).find((r) => JSON.parse(readFileSync(join(r, 'manifest.json'), 'utf8')).fs === 'ext');
  const f = JSON.parse(readFileSync(join(run, 'manifest.json'), 'utf8')).files[0];
  const want = expectedMore.find((x) => x[0] === 'mbr-mixed.img' && x[2] === '/sparse.bin');
  assert(sha256(readFileSync(join(run, f.file))) === want[4], 'sparse.bin content');
  assert(sha256(readFileSync(exfatImg)) === moreBefore.exfat && sha256(readFileSync(mixedImg)) === moreBefore.mixed, 'images unchanged');
});

const imgDest = join(dir, 'copy.img');
const toastText = (title) => page.locator(`.ou-toast:has-text("${title}")`).last().innerText();
await check('imaging: device imaging disabled with explanation, TRIM and encryption explained', async () => {
  await page.click('[role="tab"]:has-text("Disk imaging")');
  await page.locator('.or-img-form').waitFor();
  assert(await page.locator('.or-toolbar input').count() === 0, 'no recovery paths in imaging view');
  assert(await page.locator('.or-img-device input').isDisabled(), 'device option disabled');
  assert((await page.locator('.or-img-why').innerText()).includes('has not been verified yet') && (await page.locator('.or-img-why').innerText()).includes('ddrescue'), 'device explanation');
  const lim = await page.locator('.or-img-limits').innerText();
  assert(lim.includes('TRIM') && lim.includes('BitLocker') && lim.includes('read-only') && lim.includes('never overwritten'), lim);
  await page.fill('#img-src', '/dev/sda');
  await page.locator('#img-src').blur();
  await page.waitForFunction(() => document.querySelector('.or-img-srcinfo')?.innerText.includes('physical devices is disabled'));
  assert(await page.locator('#img-src').getAttribute('aria-invalid') === 'true', 'invalid source');
});

await check('imaging: copy, hash, verification and no overwrite', async () => {
  await page.fill('#img-src', fx.path);
  await page.locator('#img-src').blur();
  await page.waitForFunction(() => document.querySelector('.or-img-srcinfo')?.innerText.includes('MiB'));
  await page.fill('#img-dest', imgDest);
  await page.locator('#img-dest').blur();
  await page.click('button.or-img-start');
  await page.locator('.ou-toast:has-text("Image created")').waitFor({ timeout: 30000 });
  assert(sha256(readFileSync(imgDest)) === imgHash, 'image content');
  assert(readFileSync(`${imgDest}.sha256`, 'utf8') === `${imgHash}  copy.img\n`, 'hash file');
  const rep = JSON.parse(readFileSync(`${imgDest}.imaging.json`, 'utf8'));
  assert(rep.verified === true && rep.source_unchanged === true && rep.sha256 === imgHash && rep.bad.length === 0 && rep.size === imgStat.size, JSON.stringify(rep).slice(0, 200));
  assert((await page.locator('.or-img-sha').innerText()) === imgHash, 'hash shown');
  const r = await page.locator('.or-img-result').innerText();
  assert(r.includes('Completed') && r.includes('matches the data read') && r.includes('unchanged') && r.includes('No read errors'), r);
  assert(!existsSync(`${imgDest}.part`) && !existsSync(`${imgDest}.part.json`), 'no partial files left');
  const before = statSync(imgDest).mtimeMs;
  await page.click('button.or-img-start');
  await page.locator('.ou-toast:has-text("Action failed")').waitFor({ timeout: 30000 });
  assert((await toastText('Action failed')).includes('never overwrites'), 'overwrite refused');
  assert(statSync(imgDest).mtimeMs === before && sha256(readFileSync(imgDest)) === imgHash, 'existing image untouched');
  await page.fill('#img-dest', fx.path);
  await page.click('button.or-img-start');
  await page.waitForFunction(() => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes('is the source itself')), null, { timeout: 30000 });
});

await check('imaging: an interrupted image is detected and resumed', async () => {
  const dest = join(dir, 'resume.img');
  const id = await page.evaluate(async (s) => (await (await fetch('/__bridge/image_source', { method: 'POST', body: JSON.stringify({ source: s }) })).json()).ok, fx.path);
  const src = readFileSync(fx.path);
  const half = Math.floor(src.length / 2 / 512) * 512;
  writeFileSync(`${dest}.part`, src.subarray(0, half));
  const now = Math.floor(Date.now() / 1000);
  writeFileSync(`${dest}.part.json`, JSON.stringify({ source: id, destination: dest, chunk: 1048576, copied: half, bad: [], started: now, updated: now }));
  await page.fill('#img-dest', dest);
  await page.locator('#img-dest').blur();
  await page.locator('.or-img-pending').waitFor();
  assert(await page.locator('.or-img-resume input').isChecked(), 'resume preselected');
  await page.locator('.or-img-resume input').uncheck();
  await page.click('button.or-img-start');
  await page.waitForFunction(() => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes('an interrupted image')), null, { timeout: 30000 });
  await page.locator('.or-img-resume input').check();
  await page.click('button.or-img-start');
  await page.waitForFunction(() => document.querySelector('.or-img-result')?.innerText.includes('Resumed at'), null, { timeout: 30000 });
  assert(sha256(readFileSync(dest)) === imgHash, 'resumed image content');
  const rep = JSON.parse(readFileSync(`${dest}.imaging.json`, 'utf8'));
  assert(rep.resumed_from === half && rep.verified === true, JSON.stringify(rep).slice(0, 200));
  await page.waitForFunction(() => !document.querySelector('.or-img-pending'));
  for (const sel of ['.or-img-body', '.or-img-result', '.or-img-form']) {
    const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
    assert(o.s <= o.c, `${sel} overflows: ${JSON.stringify(o)}`);
  }
  assert(sha256(readFileSync(fx.path)) === imgHash, 'source unchanged');
  if (shots) {
    await page.locator('.ou-toast').first().waitFor({ state: 'detached', timeout: 12000 }).catch(() => {});
    await page.screenshot({ path: join(shots, 'openrecover-imaging-light-1280.png') });
  }
});

await page.click('[role="tab"]:has-text("Signature carving")');
await setPath('Image', fx.path);
await setPath('Output', out);

if (shots) {
  await page.locator('.ou-toast').first().waitFor({ state: 'detached', timeout: 12000 }).catch(() => {});
  await page.screenshot({ path: join(shots, 'openrecover-light-1280.png') });
}

await check('settings: German, dark theme and max sizes', async () => {
  await page.click('button[aria-label="Settings"]');
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.selectOption('dialog[open] select[aria-label="Darstellung"]', 'dark');
  await page.fill('dialog[open] input[aria-label="Höchstgrösse pro Typ JPEG"]', '2');
  await eventually(async () => (await page.locator('dialog[open] input[aria-label="Höchstgrösse pro Typ ZIP"]').inputValue()) === '256', 'default cap shown');
  if (shots) await page.screenshot({ path: join(shots, 'openrecover-settings-de.png') });
  await page.keyboard.press('Escape');
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  assert(await page.evaluate(() => JSON.parse(localStorage.getItem('openrecover.caps')).jpeg) === 2, 'cap stored');
  assert((await page.locator('.or-optbar').innerText()).includes('Dateitypen'), 'German labels');
  assert((await page.locator('.ou-statusbar').innerText()).includes('8 gefunden · 7 vollständig · 1 abgeschnitten'), 'German counts');
  assert((await page.locator('.or-results thead').innerText()).includes('Ende erkannt durch'), 'German header');
});

for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(200);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    for (const sel of ['.or-toolbar', '.or-optbar', '.ou-side .ou-panel-body', '.or-head', '.or-tablewrap', '.or-details .ou-panel-body', '.or-hex', '.or-props', '.ou-statusbar']) {
      const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(o.s <= o.c, `${sel} overflows: ${JSON.stringify(o)}`);
    }
    const tb = await page.locator('.or-toolbar').evaluate((e) => e.getBoundingClientRect().height);
    assert(tb < 48, `toolbar wraps: ${tb}`);
    if (shots) await page.screenshot({ path: join(shots, `openrecover-dark-${w}.png`) });
  });
}

await check('file system view in German at every size', async () => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.click('[role="tab"]:has-text("Dateisystem")');
  await setPath('Abbild', ntfsImg);
  await page.click('button.or-analyse');
  await page.locator('.or-fs-table').waitFor({ timeout: 30000 });
  await fsRows().filter({ hasText: 'frag.txt' }).click();
  await page.waitForFunction(() => document.querySelector('.or-hex')?.innerText.includes('6e 66'));
  let t;
  await eventually(async () => { t = await page.locator('.or-main').innerText(); return t.includes('Gelöschte Dateien') && t.includes('Sicherheit') && t.includes('Nicht belegt'); }, async () => t.slice(0, 200));
  assert((await page.locator('.or-props').innerText()).includes('MFT-Eintrag 70'), 'German details');
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(200);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows at ${w}: ${JSON.stringify(m)}`);
    for (const sel of ['.or-toolbar', '.or-fsbar', '.or-parts', '.or-head', '.or-tablewrap', '.or-details .ou-panel-body', '.or-props', '.or-hex', '.ou-statusbar']) {
      const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(o.s <= o.c, `${sel} overflows at ${w}: ${JSON.stringify(o)}`);
    }
    if (shots) await page.screenshot({ path: join(shots, `openrecover-fs-dark-${w}.png`) });
  }
  await page.setViewportSize({ width: 1280, height: 720 });
});

await check('imaging view in German at every size', async () => {
  await page.click('[role="tab"]:has-text("Abbild erstellen")');
  let t;
  await eventually(async () => { t = await page.locator('.ou-workspace').innerText(); return t.includes('Physischer Datenträger') && t.includes('Deaktiviert') && t.includes('TRIM') && t.includes('verschlüsselte Daten'); }, async () => t.slice(0, 300));
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(200);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows at ${w}: ${JSON.stringify(m)}`);
    for (const sel of ['.or-toolbar', '.or-imgbar', '.or-img-body', '.or-img-form', '.or-details .ou-panel-body', '.ou-statusbar']) {
      const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(o.s <= o.c, `${sel} overflows at ${w}: ${JSON.stringify(o)}`);
    }
    if (shots) await page.screenshot({ path: join(shots, `openrecover-imaging-dark-${w}.png`) });
  }
  await page.setViewportSize({ width: 1280, height: 720 });
});

await check('search and selection in German at 960 px and up', async () => {
  await page.click('[role="tab"]:has-text("Signatursuche")');
  await setPath('Abbild', media.path);
  await setPath('Ziel', pickOut);
  await page.click('.or-scan');
  await eventually(async () => await rows().count() === 4 && await page.locator('button.or-recover').count() === 1, 'found files');
  await rows().filter({ hasText: 'JPEG' }).click();
  await page.waitForFunction(() => document.querySelector('.or-thumb img')?.naturalWidth === 80);
  await page.locator('input[aria-label="Alle angezeigten Dateien wählen"]').check();
  for (const view of ['Signatursuche', 'Dateisystem']) {
    if (view === 'Dateisystem') {
      await page.click('[role="tab"]:has-text("Dateisystem")');
      await setPath('Abbild', ntfsImg);
      await page.click('button.or-analyse');
      await fsRows().filter({ hasText: 'frag.txt' }).click();
      await page.locator('.or-text').waitFor();
    }
    for (const [w, h] of [[960, 720], [1280, 720], [1920, 1080]]) {
      await page.setViewportSize({ width: w, height: h });
      await page.waitForTimeout(200);
      for (const sel of ['html', '.or-toolbar', '.or-optbar', '.or-head', '.or-filters', '.or-selbar', '.or-tablewrap', '.or-details .ou-panel-body', '.or-preview', '.ou-statusbar']) {
        const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
        assert(o.s <= o.c, `${view}: ${sel} overflows at ${w}: ${JSON.stringify(o)}`);
      }
      const tb = await page.locator('.or-toolbar').evaluate((e) => e.getBoundingClientRect().height);
      assert(tb < 48, `toolbar wraps at ${w}: ${tb}`);
      assert(await page.locator('.or-tablewrap').evaluate((e) => e.clientHeight) > 150, `${view}: table too low at ${w}`);
      const hidden = await page.evaluate(() => {
        const r = document.querySelector('button.or-recover').getBoundingClientRect();
        return !document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)?.closest('button.or-recover');
      });
      assert(!hidden, `${view}: recover button is covered at ${w}`);
      if (view === 'Signatursuche') {
        const cut = await rows().first().locator('td.ou-mono').first().evaluate((e) => e.scrollWidth > e.clientWidth);
        assert(!cut, `offset is cut at ${w}`);
      }
      if (shots) await page.screenshot({ path: join(shots, `openrecover-select-${view === 'Dateisystem' ? 'fs-' : ''}dark-${w}.png`) });
    }
  }
  await page.setViewportSize({ width: 1280, height: 720 });
});

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
