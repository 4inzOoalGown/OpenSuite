import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, writeFileSync, truncateSync, utimesSync, readdirSync, readFileSync, linkSync, symlinkSync, lstatSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { randomBytes } from 'node:crypto';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENCLEAN_BIN ?? resolve(app, '../target/debug/openclean' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openclean-e2e-'));
const put = (rel, data, age = 0) => {
  const p = join(dir, rel);
  mkdirSync(join(p, '..'), { recursive: true });
  writeFileSync(p, typeof data === 'number' ? Buffer.alloc(data, 65) : data);
  if (age) { const t = Date.now() / 1000 - age * 86400; utimesSync(p, t, t); }
  return p;
};
const temp = join(dir, 'Temp');
const cache = join(dir, 'Cache');
const home = join(dir, 'Home');
put('Temp/old.log', 4000, 10);
put('Temp/session-1/a.tmp', 120_000, 5);
put('Temp/session-1/b.tmp', 80_000, 5);
put('Temp/export-1/report.docx', 30_000, 9);
put('Temp/export-1/x.bin', 1000, 9);
put('Temp/fresh.tmp', 500);
put('Cache/thumbnails/t1.bin', 640_000, 1);
put('Cache/thumbnails/t2.bin', 320_000, 1);
put('Cache/shader/s.bin', 2_200_000, 3);
put('Cache/.ssh/id_test', 'not a real key');
put('Cache/google/chrome/User Data/Default/Cookies', 100);
const setup = randomBytes(2 * 1024 * 1024);
put('Home/Downloads/setup-a.exe', setup, 10);
put('Home/Backup/setup-a.exe', setup, 50);
put('Home/Old/setup-a.exe', setup, 100);
const pdf = randomBytes(1_200_000);
put('Home/Downloads/Invoice.pdf', pdf, 5);
put('Home/Backup/Invoice.pdf', pdf, 30);
const movie = put('Home/Videos/movie.mkv', 1, 200);
truncateSync(movie, 300 * 1024 * 1024);
const data = join(dir, 'data');

process.env.OPENCLEAN_BIN = bin;
process.env.OPENCLEAN_BRIDGE_DATA = data;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5199, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
let step = '';
async function check(name, fn) {
  step = ''; try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}${step ? ` (at: ${step})` : ''}\n     ${e.message.split('\n')[0]}`); const shown = await page.locator('.ou-toast, dialog[open], .ou-statusbar').allInnerTexts().catch(() => []); if (shown.length) console.log(`     shown: ${shown.join(' | ').replace(/\s+/g, ' ').slice(0, 600)}`); }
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
const exact = (k, v, c) => (typeof v === 'number' && /^-?\d+$/.test(c?.source ?? '') ? JSON.rawJSON(c.source) : v);
const editJson = (path, edit) => {
  const before = readFileSync(path, 'utf8');
  const v = JSON.parse(before, exact);
  edit(v);
  const after = JSON.stringify(v);
  const ints = (t) => (t.match(/(?<=[:,\[]\s*)-?\d{16,}/g) ?? []).join();
  assert(ints(after) === ints(before), `large numbers changed while editing ${path}`);
  writeFileSync(path, after);
};
const attr = (s) => s.replace(/["\\]/g, '\\$&');

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
await ctx.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: 'http://localhost:5199' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5199/');

const rows = () => page.locator('.oc-items tbody tr');
const checked = () => page.$$eval('.oc-items tbody input:checked', (l) => l.map((i) => i.getAttribute('aria-label')));
const view = (name) => page.locator(`.oc-nav button:has-text("${name}")`).click();
const setList = async (label, paths) => {
  const list = page.locator(`.oc-list[aria-label="${label}"]`);
  while (await list.locator('li button').count()) await list.locator('li button').first().click();
  for (const p of paths) { await list.locator('input').fill(p); await list.locator('input').press('Enter'); }
};
const analyse = async () => {
  await page.locator('.ou-toolbar button:has-text("Analyse")').click();
  await page.locator('.ou-toolbar button:has-text("Analyse"):not([disabled])').waitFor();
  await page.locator('.oc-items').waitFor();
};

await check('starts empty and analyses nothing on its own', async () => {
  await page.locator('.ou-empty:has-text("No analysis yet")').waitFor();
  assert(!existsSync(join(data, 'analysis.json')), 'no analysis on start');
});

await check('scope is edited in the sidebar and kept', async () => {
  await setList('Temporary folders', [temp]);
  await setList('Cache folders', [cache]);
  await setList('Search for large files in', [home]);
  await setList('Search for duplicates in', [home]);
  await page.reload();
  await page.locator('.ou-empty:has-text("No analysis yet")').waitFor();
  const items = await page.locator('.oc-list[aria-label="Cache folders"] li').allInnerTexts();
  assert(items.length === 1 && items[0].includes('Cache'), items.join());
});

await check('several entries removed in one go are all removed', async () => {
  const list = page.locator('.oc-list[aria-label="Exclusions"]');
  const before = await list.locator('li').count();
  for (const p of ['*.one', '*.two', '*.three']) { await list.locator('input').fill(p); await list.locator('input').press('Enter'); }
  await list.locator('li').nth(before + 2).waitFor();
  await page.evaluate(() => document.querySelectorAll('.oc-list[aria-label="Exclusions"] li button[aria-label$=".one"], .oc-list[aria-label="Exclusions"] li button[aria-label$=".two"], .oc-list[aria-label="Exclusions"] li button[aria-label$=".three"]').forEach((b) => b.click()));
  await page.waitForTimeout(100);
  assert(await list.locator('li').count() === before, (await list.locator('li').allInnerTexts()).join());
});

await check('analysis finds temp, cache, large files and verified duplicates', async () => {
  await analyse();
  assert(await rows().count() === 11, `rows ${await rows().count()}`);
  const nav = await page.locator('.oc-nav').innerText();
  assert(/All findings\s*11/.test(nav), nav);
  await view('Duplicates');
  assert(await rows().count() === 5, 'five duplicate files');
  await view('Large files');
  assert((await rows().allInnerTexts()).join().includes('movie.mkv'), 'large file listed');
  await view('All findings');
});

await check('protected folders are never listed', async () => {
  const text = await page.locator('.oc-items').innerText();
  assert(!text.includes('.ssh') && !text.includes('Cookies') && !text.includes('chrome') && !text.includes('google'), 'protected item listed');
  assert(/Skipped: 3 protected/.test(await page.locator('.ou-statusbar').innerText()), (await page.locator('.ou-statusbar').innerText()).replace(/\n/g, ' | '));
});

await check('only safe temp and cache items are preselected', async () => {
  const on = (await checked()).map((p) => p.split(/[\\/]/).pop()).sort();
  assert(on.join() === 'old.log,session-1,thumbnails', on.join());
  const shader = page.locator('.oc-items tr:has-text("shader")');
  assert(await shader.locator('.ou-badge:has-text("Application data")').count() === 1, 'application data badge');
  const exp = page.locator('.oc-items tr:has-text("export-1")');
  assert(await exp.locator('.ou-badge:has-text("personal files: 1")').count() === 1, 'document badge');
});

await check('details show the duplicate group with its hash', async () => {
  await page.locator('.oc-items tr:has-text("setup-a.exe")').first().click();
  const d = page.locator('.oc-details');
  await d.locator('.oc-hash').waitFor();
  assert((await d.locator('.oc-hash').innerText()).length === 64, 'sha-256');
  assert(await d.locator('.oc-group li').count() === 3, 'three copies');
});

await check('selecting every copy of a group is blocked', async () => {
  for (const cb of await page.locator('.oc-details .oc-group input').all()) await cb.check();
  await page.locator('.oc-banner:has-text("Keep at least one copy")').waitFor();
  assert(await page.locator('.ou-toolbar button:has-text("Move to quarantine")').isDisabled(), 'button disabled');
});

await check('keep oldest leaves one copy per group', async () => {
  await page.click('button:has-text("Select copies, keep oldest")');
  await page.locator('.oc-banner').waitFor({ state: 'detached' });
  const on = await checked();
  assert(!on.some((p) => p.includes('Old')), 'oldest setup kept');
  assert(!on.some((p) => p.includes('Backup') && p.endsWith('Invoice.pdf')), 'oldest invoice kept');
  assert(on.length === 6, `selected ${on.length}`);
});

await check('confirmation warns about documents and cancel changes nothing', async () => {
  await page.click('.ou-toolbar button:has-text("Move to quarantine")');
  const dlg = page.locator('dialog[open].oc-confirm');
  await dlg.waitFor();
  let text;
  await eventually(async () => { text = await dlg.innerText(); return text.includes('Selected: 6 items') && text.includes('media or keys: 1') && text.includes('Nothing is deleted'); }, async () => text);
  assert(text.includes('does not free space yet'), 'space note');
  await dlg.locator('button:has-text("Cancel")').click();
  assert(existsSync(join(home, 'Downloads/setup-a.exe')) && existsSync(join(temp, 'old.log')), 'nothing moved');
});

await check('changed files are skipped, the rest moves to the quarantine', async () => {
  writeFileSync(join(temp, 'old.log'), 'written after the analysis');
  await page.click('.ou-toolbar button:has-text("Move to quarantine")');
  await page.locator('dialog[open].oc-confirm button.ou-primary').click();
  await page.locator('.ou-toast:has-text("quarantine: 5 (")').waitFor({ timeout: 15000 });
  await page.locator('.ou-toast:has-text("no space is freed until the batch is deleted")').waitFor();
  await page.locator('.ou-toast:has-text("protected: 1")').waitFor();
  assert(!existsSync(join(temp, 'session-1')) && !existsSync(join(home, 'Downloads/setup-a.exe')), 'moved');
  assert(existsSync(join(home, 'Old/setup-a.exe')) && existsSync(join(home, 'Backup/Invoice.pdf')), 'kept copies');
  assert(existsSync(join(temp, 'old.log')) && existsSync(join(temp, 'export-1/report.docx')), 'skipped and unselected stay');
  assert(await rows().count() === 6, `remaining rows ${await rows().count()}`);
});

await check('quarantine restores everything to its place', async () => {
  await view('Quarantine');
  assert(await page.locator('.oc-batches tbody tr').count() === 1, 'one batch');
  assert(await page.locator('.oc-batches th:has-text("Freed on deletion")').count() === 1, 'reclaim column');
  const head = await page.locator('.oc-usage').innerText();
  assert(head.includes('Quarantine: 5 items in 1 batches'), head);
  assert(/Free on the quarantine volume: [\d.,]+ [KMG]?B/.test(head) && head.includes('Limit: none') && head.includes('Free-space margin: 1.00 GB'), head);
  assert((await page.locator('.ou-statusbar').innerText()).includes('free'), 'status bar shows free space');
  if (shots) { await clearToasts(); await page.screenshot({ path: join(shots, 'openclean-quarantine-light-1280.png') }); }
  await page.click('.oc-batches button:has-text("Restore")');
  await page.locator('.ou-toast:has-text("Restored: 5")').waitFor();
  assert(existsSync(join(temp, 'session-1/a.tmp')) && existsSync(join(home, 'Downloads/setup-a.exe')) && existsSync(join(home, 'Backup/setup-a.exe')), 'restored');
  await page.locator('.ou-empty:has-text("The quarantine is empty")').waitFor();
});

await check('purging needs a second confirmation and is recorded', async () => {
  await view('All findings');
  await analyse();
  await page.click('button:has-text("Select none")');
  await page.locator(`.oc-items input[aria-label="${attr(join(cache, 'thumbnails'))}"]`).check();
  await page.click('.ou-toolbar button:has-text("Move to quarantine")');
  await page.locator('dialog[open].oc-confirm button.ou-primary').click();
  await page.locator('.ou-toast:has-text("quarantine: 1 (")').waitFor();
  await view('Quarantine');
  await page.click('.oc-batches button:has-text("Delete permanently")');
  await page.locator('dialog[open]:has-text("cannot be undone")').waitFor();
  await page.locator('dialog[open] button.ou-danger').click();
  await page.locator('.ou-toast:has-text("deleted permanently")').waitFor();
  assert(!existsSync(join(cache, 'thumbnails')), 'gone');
  assert(readdirSync(join(data, 'quarantine')).length === 0, 'quarantine empty');
  await view('History');
  const h = await page.locator('.oc-history tbody').innerText();
  for (const s of ['Moved to quarantine', 'Restored', 'Deleted permanently']) assert(h.includes(s), h);
  assert(await page.locator('.oc-history tbody tr').count() === 4, 'four history rows');
});

const batchDirs = () => readdirSync(join(data, 'quarantine')).filter((d) => existsSync(join(data, 'quarantine', d, 'manifest.json')));
const manifestOf = (id) => JSON.parse(readFileSync(join(data, 'quarantine', id, 'manifest.json'), 'utf8'));
const moveOnly = async (path) => {
  await clearToasts();
  await view('All findings');
  await page.click('button:has-text("Select none")');
  await page.locator(`.oc-items input[aria-label="${attr(path)}"]`).check();
  await page.click('.ou-toolbar button:has-text("Move to quarantine")');
  await page.locator('dialog[open].oc-confirm button.ou-primary').click();
  await page.locator('.ou-toast:has-text("quarantine: 1 (")').waitFor();
  await clearToasts();
};

await check('verify finds a copy changed in the quarantine and a delete asks again', async () => {
  await view('All findings');
  await analyse();
  await moveOnly(join(temp, 'session-1'));
  assert(!existsSync(join(temp, 'session-1')), 'moved');
  await view('Quarantine');
  await page.click('.oc-usage button:has-text("Verify")');
  await page.locator('.ou-toast:has-text("All 1 items match their record")').waitFor();
  await clearToasts();
  const [id] = batchDirs();
  const stored = join(data, manifestOf(id).entries[0].stored);
  writeFileSync(join(stored, 'a.tmp'), 'changed inside the quarantine');
  await page.click('.oc-usage button:has-text("Verify")');
  await page.locator('.ou-toast:has-text("Changed in the quarantine: 1")').waitFor();
  await clearToasts();
  await page.click('.oc-batches button:has-text("Delete permanently")');
  await page.locator('dialog[open] button.ou-danger').click();
  const again = page.locator('dialog[open]:has-text("changed in the quarantine")');
  await again.waitFor();
  assert(existsSync(stored), 'nothing deleted before the second confirmation');
  await again.locator('button:has-text("Delete anyway")').click();
  await page.locator('.ou-toast:has-text("deleted permanently")').waitFor();
  assert(!existsSync(stored) && batchDirs().length === 0, 'deleted');
});

await check('an interrupted restore is offered on start, resumed or undone', async () => {
  const shader = join(cache, 'shader');
  for (const action of ['Resume restore', 'Undo restore']) {
    await moveOnly(shader);
    const [id] = batchDirs();
    editJson(join(data, 'quarantine', id, 'manifest.json'), (m) => { m.restore = { started: Math.floor(Date.now() / 1000), targets: [0] }; });
    await page.reload();
    const banner = page.locator('.oc-interrupted');
    await banner.waitFor();
    let text;
    await eventually(async () => { text = await banner.innerText(); return text.includes('A restore was interrupted') && text.includes('1 are still in the quarantine'); }, async () => text);
    if (shots && action === 'Resume restore') await page.screenshot({ path: join(shots, 'openclean-interrupted-light-1280.png') });
    await banner.locator(`button:has-text("${action}")`).click();
    await banner.waitFor({ state: 'detached' });
    if (action === 'Resume restore') {
      await page.locator('.ou-toast:has-text("Restored: 1")').waitFor();
      assert(existsSync(join(shader, 's.bin')) && batchDirs().length === 0, 'resumed');
    } else {
      await page.locator('.ou-toast:has-text("Moved back into the quarantine: 0")').waitFor();
      assert(!existsSync(shader) && batchDirs().length === 1 && manifestOf(id).restore === undefined, 'undone');
      await view('Quarantine');
      await page.click('.oc-batches button:has-text("Restore")');
      await page.locator('.ou-toast:has-text("Restored: 1")').waitFor();
      assert(existsSync(join(shader, 's.bin')), 'restored afterwards');
    }
    await clearToasts();
    await view('All findings');
    await analyse();
  }
});

await check('items on a network file system need an explicit confirmation', async () => {
  editJson(join(data, 'analysis.json'), (a) => { for (const r of a.roots) if (r.path === home) r.volume = { fs_type: 'nfs', class: 'network', read_only: false }; });
  step = 'page.reload()';
  await page.reload();
  step = "page.locator('.oc-items').waitFor()";
  await page.locator('.oc-items').waitFor();
  await page.click('button:has-text("Select none")');
  const invoice = join(home, 'Downloads', 'Invoice.pdf');
  await page.locator(`.oc-items input[aria-label="${attr(invoice)}"]`).check();
  await page.click('.ou-toolbar button:has-text("Move to quarantine")');
  const conf = page.locator('dialog[open].oc-confirm');
  step = 'conf.locator(\'.oc-net:has-text("network (nfs)")\').waitFor()';
  await conf.locator('.oc-net:has-text("network (nfs)")').waitFor();
  assert(await conf.locator('button.ou-primary').isDisabled(), 'move allowed without confirmation');
  if (shots) await page.screenshot({ path: join(shots, 'openclean-network-light-1280.png') });
  await conf.locator('.oc-net input[type="checkbox"]').check();
  await conf.locator('button.ou-primary').click();
  step = "page.locator('.ou-toast').waitFor()";
  await page.locator('.ou-toast').first().waitFor();
  let result;
  await eventually(async () => { result = await page.locator('.ou-toast').first().innerText(); return result.includes('quarantine: 1 (') && !existsSync(invoice); }, async () => `not moved after the confirmation: ${result}`);
  await clearToasts();
  await view('Quarantine');
  await page.click('.oc-batches button:has-text("Restore")');
  step = 'page.locator(\'.ou-toast:has-text("Restored: 1")\').waitFor()';
  await page.locator('.ou-toast:has-text("Restored: 1")').waitFor();
  assert(existsSync(invoice), 'restored');
  await clearToasts();
  await view('All findings');
  step = 'analyse()';
  await analyse();
});

await check('a quarantine limit is saved, shown before a move and blocks a move above it', async () => {
  await page.click('button[aria-label="Settings"]');
  const dlg = page.locator('dialog[open]');
  await dlg.locator('input[aria-label="Quarantine limit"]').fill('-3');
  assert(await dlg.locator('button:has-text("OK")').isDisabled(), 'negative limit accepted');
  await dlg.locator('input[aria-label="Quarantine limit"]').fill('0,001');
  if (shots) await page.screenshot({ path: join(shots, 'openclean-settings-light-1280.png') });
  await dlg.locator('button:has-text("OK")').click();
  await page.locator('.ou-toast:has-text("Settings saved")').waitFor();
  const saved = JSON.parse(readFileSync(join(data, 'settings.json'), 'utf8'));
  assert(saved.quarantine_limit === Math.round(0.001 * 1024 ** 3), JSON.stringify(saved));
  await view('Large files');
  await page.click('button:has-text("Select none")');
  await page.locator(`.oc-items input[aria-label="${attr(join(home, 'Videos', 'movie.mkv'))}"]`).check();
  if (shots) await clearToasts();
  await page.click('.ou-toolbar button:has-text("Move to quarantine")');
  const conf = page.locator('dialog[open].oc-confirm');
  await conf.waitFor();
  let text;
  await eventually(async () => { text = await conf.innerText(); return text.includes('Quarantine after this move: 300.0 MB') && text.includes('more than the quarantine limit of 1.0 MB'); }, async () => text);
  assert(await conf.locator('button.ou-primary').isDisabled(), 'move above the limit allowed');
  if (shots) await page.screenshot({ path: join(shots, 'openclean-limit-light-1280.png') });
  await conf.locator('button:has-text("Cancel")').click();
  assert(existsSync(movie), 'movie untouched');
  await page.click('button[aria-label="Settings"]');
  await page.locator('dialog[open] input[aria-label="Quarantine limit"]').fill('');
  await page.locator('dialog[open] button:has-text("OK")').click();
  await page.locator('dialog[open]').waitFor({ state: 'detached' });
  assert(JSON.parse(readFileSync(join(data, 'settings.json'), 'utf8')).quarantine_limit === null, 'limit removed');
  await view('All findings');
  await page.click('button:has-text("Select recommended")');
});

const diskRow = (name) => page.locator(`.oc-disk tbody tr:has(td[title$="${name}"])`);
const crumbs = async () => (await page.locator('.oc-crumbs').innerText()).replace(/\s+/g, ' ');
const treeOf = (d) => readdirSync(d, { recursive: true, withFileTypes: true }).map((e) => { const p = join(e.parentPath, e.name); const st = lstatSync(p); return `${p} ${st.size} ${st.mtimeMs}`; }).sort().join('\n');

await check('disk usage measures a folder, largest first, and offers no action on files', async () => {
  linkSync(join(home, 'Videos', 'movie.mkv'), join(home, 'Videos', 'same-movie.mkv'));
  symlinkSync(cache, join(home, 'linked-cache'), 'junction');
  put('Home/.ssh/id_test', 300);
  const before = treeOf(home);
  const analysis = readFileSync(join(data, 'analysis.json'), 'utf8');
  await view('Disk usage');
  await page.locator('.ou-empty:has-text("Nothing measured yet")').waitFor();
  assert((await page.locator('.oc-disk-head').innerText()).includes('nothing can be selected, moved or deleted here'), 'read-only text');
  assert(await page.locator('.oc-disk-form button:has-text("Measure")').isDisabled(), 'measures without a folder');
  await page.locator('input[aria-label="Folder or drive to measure"]').fill(home);
  await page.keyboard.press('Enter');
  await page.locator('.oc-disk tbody tr').first().waitFor();
  let names;
  await eventually(async () => { names = await page.locator('.oc-disk .oc-link').allInnerTexts(); return names.join() === 'Videos,Backup,Downloads,Old,.ssh'; }, () => names.join());
  const sum = await page.locator('.oc-disk-sum').innerText();
  assert(/308\.\d MB in 7 files and 5 folders/.test(sum) && sum.includes('not the space occupied on the drive') && sum.includes('1 links'), sum);
  const first = await page.locator('.oc-disk tbody tr').first().innerText();
  assert(/300\.0 MB\s+97\.\d%\s+1\s/.test(first), first);
  const widths = await page.$$eval('.oc-disk .oc-bar > span', (l) => l.map((e) => e.getBoundingClientRect().width));
  assert(widths[0] > widths[1] * 10 && widths.every((w, i) => i === 0 || w <= widths[i - 1]), widths.join());
  assert(await page.locator('.oc-main input[type="checkbox"]').count() === 0, 'checkbox in the disk view');
  assert(await page.locator('button:has-text("Move to quarantine")').count() === 0, 'move button in the disk view');
  assert(!/move to|delete perm|quarantine/i.test(await page.locator('.oc-main').innerText()), 'clean wording in the disk view');
  assert(treeOf(home) === before, 'files changed');
  assert(readFileSync(join(data, 'analysis.json'), 'utf8') === analysis, 'analysis changed');
});

await check('disk usage goes into a folder and back', async () => {
  await page.locator('.oc-disk .oc-link:has-text("Videos")').click();
  await eventually(async () => /Home.*Videos/.test(await crumbs()), crumbs);
  await diskRow('same-movie.mkv').waitFor();
  assert(await page.locator('.oc-disk .ou-badge:has-text("hard link")').count() === 1, 'one counted name');
  assert((await crumbs()).includes('300.0 MB'), await crumbs());
  assert(await page.locator('.oc-disk-changed').count() === 0, 'reported as changed');
  put('Home/Videos/new.bin', 1000);
  await page.locator('.oc-crumbs .oc-link').first().click();
  await eventually(async () => !/Videos/.test(await crumbs()), crumbs);
  await page.locator('.oc-disk .oc-link:has-text("Videos")').click();
  await page.locator('.oc-disk-changed:has-text("Measure again")').waitFor();
  await page.keyboard.press('F5');
  await page.locator('.oc-disk-changed').waitFor({ state: 'detached' });
  await page.locator('.oc-disk-sum:has-text("8 files")').waitFor();
});

await check('disk usage lists the largest files and the file types', async () => {
  await page.locator('[role="tab"]:has-text("Largest files")').click();
  await page.locator('.oc-disk[aria-label="Largest files"]').waitFor();
  const files = await page.locator('.oc-disk .oc-base').allInnerTexts();
  assert(/movie\.mkv$/.test(files[0]) && files.length === 8 && files.filter((f) => f === 'setup-a.exe').length === 3, files.join());
  await page.locator('[role="tab"]:has-text("File types")').click();
  await page.locator('.oc-types').waitFor();
  const types = await page.locator('.oc-types tbody tr td:first-child').allInnerTexts();
  assert(types.join() === 'Videos,Programs,Documents,Other', types.join());
  await page.locator('[role="tab"]:has-text("Folders")').click();
});

await check('look for large files here only fills in the location', async () => {
  await clearToasts();
  await setList('Search for large files in', []);
  await page.locator(`button[aria-label="Look for large files here: ${attr(join(home, 'Videos'))}"]`).click();
  await page.locator('.ou-toast:has-text("Nothing is selected")').waitFor();
  const listed = page.locator('.oc-list[aria-label="Search for large files in"] li');
  await eventually(async () => (await listed.count()) === 1 && (await listed.first().innerText()).includes('Videos'));
  assert(await page.locator('.oc-disk').count() === 1, 'left the view');
  assert(await page.locator(`button[aria-label="Look for large files here: ${attr(join(home, '.ssh'))}"]`).isDisabled(), 'offered for a protected folder');
  assert(await page.locator('.oc-disk .ou-badge:has-text("protected")').count() === 1, 'protected badge');
  await clearToasts();
  await view('All findings');
  await analyse();
  assert(!(await checked()).some((p) => p.includes('Videos')), 'large file preselected');
  await setList('Search for large files in', [home]);
  await analyse();
});

await check('the last measurement is kept, a wrong folder is refused', async () => {
  await page.reload();
  await view('Disk usage');
  await page.locator('.oc-disk tbody tr').first().waitFor();
  const path = page.locator('input[aria-label="Folder or drive to measure"]');
  assert(await path.inputValue() === home, 'folder forgotten');
  for (const [p, why] of [['Downloads', 'not a full path'], [join(home, 'gone'), 'not found'], [movie, 'not a folder']]) {
    await path.fill(p);
    await path.press('Enter');
    await page.locator(`.ou-toast:has-text("${why}")`).waitFor();
    await clearToasts();
  }
  assert(await page.locator('.oc-disk tbody tr').count() > 0, 'old result dropped');
  await path.fill(home);
});

await check('measuring shows progress, can be stopped and opens the containing folder', async () => {
  const p2 = await ctx.newPage();
  p2.on('pageerror', (e) => errors.push(String(e)));
  await p2.addInitScript(() => {
    const cbs = new Map();
    let n = 0;
    window.__calls = [];
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
    window.__emit = (payload) => window.__listener({ event: 'progress', id: 1, payload });
    window.__TAURI_INTERNALS__ = {
      transformCallback: (f) => { cbs.set(++n, f); return n; },
      invoke: async (cmd, args) => {
        window.__calls.push([cmd, args]);
        if (cmd === 'plugin:event|listen') { window.__listener = cbs.get(args.handler); return 1; }
        if (cmd.startsWith('plugin:') || cmd === 'reveal_path') return null;
        if (cmd === 'pick_folder') return '/picked';
        if (cmd === 'disk_scan' && window.__hold) return new Promise((_, no) => { window.__stop = () => no('cancelled'); });
        if (cmd === 'cancel') return window.__stop?.();
        const r = await (await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args ?? {}) })).json();
        if ('err' in r) throw r.err;
        return r.ok;
      },
    };
  });
  await p2.goto('http://localhost:5199/');
  await p2.locator('.oc-nav button:has-text("Disk usage")').click();
  await p2.locator('.oc-disk tbody tr').first().waitFor();
  await p2.locator('.oc-disk button[aria-label^="Open containing folder"]').first().click();
  await eventually(() => p2.evaluate((v) => window.__calls.some(([c, a]) => c === 'reveal_path' && a.path === v), join(home, 'Videos')));
  await p2.evaluate(() => { window.__hold = true; });
  await p2.locator('.oc-disk-form button:has-text("Measure")').click();
  await p2.locator('.oc-disk-progress:has-text("Measuring…")').waitFor();
  await p2.evaluate(() => window.__emit({ phase: 'disk', count: 12345, bytes: 5 * 1024 ** 3 }));
  await p2.locator('.oc-disk-progress:has-text("Measuring: 12,345 files, 5.00 GB")').waitFor();
  assert(await p2.locator('.ou-toolbar button:has-text("Analyse")').isDisabled(), 'analysis offered while measuring');
  await p2.locator('.oc-disk-form button:has-text("Stop")').click();
  await p2.locator('.ou-toast:has-text("Measuring stopped")').waitFor();
  assert(await p2.locator('.oc-disk tbody tr').count() > 0, 'old result dropped after stop');
  await p2.locator('.oc-disk-form button:has-text("Browse")').click();
  await eventually(async () => (await p2.locator('input[aria-label="Folder or drive to measure"]').inputValue()) === '/picked');
  const cmds = await p2.evaluate(() => [...new Set(window.__calls.map(([c]) => c))]);
  assert(!cmds.some((c) => ['clean', 'purge', 'restore', 'rollback_restore', 'analyze'].includes(c)), cmds.join());
  await p2.close();
  await page.evaluate((v) => localStorage.setItem('openclean.diskRoot', v), home);
});

await check('unmeasured folders are listed with the reason', async () => {
  const file = join(data, 'disk-usage.json');
  const before = readFileSync(file, 'utf8');
  const notes = [{ kind: 'unreadable', path: join(home, 'Closed'), reason: 'permission denied (os error 13)' }, { kind: 'volume', path: join(home, 'Usb'), reason: 'another volume' }];
  editJson(file, (d) => { Object.assign(d.scan, { unreadable: 1, volumes: 2, notes }); d.folders[1][7] = 1; });
  await page.reload();
  await view('Disk usage');
  const box = page.locator('.oc-disk-missed');
  await box.waitFor();
  assert((await box.innerText()).includes('1 unreadable, 2 on other drives'), await box.innerText());
  await box.locator('button:has-text("Show list")').click();
  let text;
  await eventually(async () => { text = await box.innerText(); return text.includes('Closed – No permission') && text.includes('Usb – Another drive') && text.includes('and 1 more'); }, () => text);
  assert(await page.locator('.oc-disk .ou-badge:has-text("Not measured: 1")').count() === 1, 'badge on the folder');
  if (shots) await page.screenshot({ path: join(shots, 'openclean-disk-light-1280.png') });
  writeFileSync(file, before);
  await page.reload();
  await view('Disk usage');
  await page.locator('.oc-disk tbody tr').first().waitFor();
  await view('All findings');
});

async function clearToasts() {
  while (await page.locator('.ou-toast button').count()) await page.locator('.ou-toast button').first().click();
}

if (shots) {
  await clearToasts();
  await view('All findings');
  await page.locator('.oc-items tr:has-text("setup-a.exe")').first().click();
  await page.screenshot({ path: join(shots, 'openclean-light-1280.png') });
}

await check('settings: German, dark theme, Swiss numbers', async () => {
  await page.click('button[aria-label="Settings"]');
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.selectOption('dialog[open] select[aria-label="Darstellung"]', 'dark');
  await page.keyboard.press('Escape');
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  await view('Alle Funde');
  await clearToasts();
  const t = await page.locator('.oc-items').innerText();
  assert(/2\.0 MB/.test(t) && t.includes('Duplikate'), t.slice(0, 200));
  assert(await page.locator('button:has-text("In Quarantäne verschieben")').count() === 1, 'German toolbar');
  assert(/Quarantäne [\d.’]+ (B|KB|MB|GB) · [\d.’]+ (B|KB|MB|GB) frei/.test(await page.locator('.ou-statusbar').innerText()), await page.locator('.ou-statusbar').innerText());
});

await check('disk usage in German and dark fits at every size', async () => {
  await view('Speicherplatz');
  await page.locator('.oc-disk tbody tr').first().waitFor();
  const head = await page.locator('.oc-main').innerText();
  assert(head.includes('Hier lässt sich nichts auswählen, verschieben oder löschen') && head.includes('nicht der belegte Platz'), head.slice(0, 300));
  for (const [w, h] of [[960, 600], [1280, 720], [2560, 1440]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(150);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, iw: innerWidth, sh: document.documentElement.scrollHeight, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    const tw = await page.locator('.oc-tablewrap').evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth, h: e.clientHeight }));
    assert(tw.s <= tw.c && tw.h > 60, `table: ${JSON.stringify(tw)}`);
    const nameW = await page.locator('.oc-disk thead th').first().evaluate((e) => e.getBoundingClientRect().width);
    assert(nameW >= 150, `name column ${nameW} at ${w}`);
    if (shots) await page.screenshot({ path: join(shots, `openclean-disk-dark-${w}.png`) });
  }
  await view('Alle Funde');
});

for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(150);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    const tw = await page.locator('.oc-tablewrap').evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
    assert(tw.s <= tw.c, `table wider than its pane: ${JSON.stringify(tw)}`);
    const nameW = await page.locator('.oc-items thead th').nth(1).evaluate((e) => e.getBoundingClientRect().width);
    assert(nameW >= 180, `name column ${nameW}`);
    const side = await page.locator('.oc-side').evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
    assert(side.s <= side.c, `sidebar overflows: ${JSON.stringify(side)}`);
    const tb = await page.locator('.ou-toolbar').evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
    assert(tb.s <= tb.c, `toolbar overflows: ${JSON.stringify(tb)}`);
    if (shots) await page.screenshot({ path: join(shots, `openclean-dark-${w}.png`) });
  });
}

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
