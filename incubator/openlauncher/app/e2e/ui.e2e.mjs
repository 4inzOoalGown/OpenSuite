import { createServer } from 'vite';
import { appendFileSync, mkdtempSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { makeRoot, historyExport, HIDDEN_SHORTCUT, SHORTCUTS, STEAM, fileBytes, shortcutUrl } from './fixture.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENLAUNCHER_BIN ?? resolve(app, '../target/debug/openlauncher' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openlauncher-e2e-'));
const root = join(dir, 'root');
const data = join(dir, 'data');
const out = join(dir, 'out');
mkdirSync(out);
makeRoot(root);
const storeFiles = () => readdirSync(root, { recursive: true }).sort().map((f) => { const p = join(root, f); try { return `${f}:${readFileSync(p).length}`; } catch { return f; } }).join('|');
const storeBefore = storeFiles();
process.env.OPENLAUNCHER_BIN = bin;
process.env.OPENLAUNCHER_BRIDGE_DATA = data;
process.env.OPENLAUNCHER_SCAN_ROOT = root;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5208, strictPort: true }, logLevel: 'error' });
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
await page.goto('http://localhost:5208/');

const rows = () => page.locator('.ol-games tbody tr');
const row = (name) => page.locator('.ol-games tbody tr', { hasText: name });
const nav = (label) => page.locator('.ou-nav button', { hasText: label }).first();
const details = () => page.locator('.ol-details-body');
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s);
const linux = process.platform === 'linux';
const steamGames = STEAM.length + SHORTCUTS.length;
const expected = steamGames + (linux ? 4 : process.platform === 'win32' ? 2 : 0);

await check('library lists the synthetic store games and the status bar counts them', async () => {
  await page.waitForFunction((n) => document.querySelectorAll('.ol-games tbody tr').length === n, expected);
  let sb;
  await eventually(async () => { sb = await page.locator('.ou-statusbar').innerText(); return sb.includes(`${expected} games`) && sb.includes('Test folder instead of this computer'); }, async () => sb);
  assert((await nav('Steam').innerText()).includes(String(steamGames)), await nav('Steam').innerText());
  await eventually(async () => await row('Northwind Rally').locator('.ou-badge', { hasText: 'Not fully installed' }).count() === 1, 'not fully installed badge');
  assert((await row('Hollow Keep').innerText()).includes('20.0 GiB'), await row('Hollow Keep').innerText());
});

await check('store detection lists searched paths, problems and stores not found', async () => {
  await nav('Store detection').click();
  await page.locator('.ol-stores tbody tr').first().waitFor();
  assert(await page.locator('.ol-stores tbody tr').count() === 5, 'five stores');
  const steamRow = await page.locator('.ol-stores tr[data-store="steam"]').innerText();
  assert(steamRow.includes('Found') && steamRow.includes(String(steamGames)), steamRow);
  await page.locator('.ol-stores tr[data-store="steam"]').click();
  let d;
  await eventually(async () => { d = await details().innerText(); return d.includes('libraryfolders.vdf') && d.includes('appmanifest_99.acf') && d.includes('unterminated'); }, async () => d);
  const epic = await page.locator('.ol-stores tr[data-store="epic"]').innerText();
  if (linux) {
    assert(epic.includes('Not found'), epic);
    await page.locator('.ol-stores tr[data-store="epic"]').click();
    await eventually(async () => (await details().innerText()).includes('no Linux version'), async () => await details().innerText());
  }
  if (shots) await page.screenshot({ path: join(shots, 'openlauncher-stores-light-1280.png') });
});

await check('search, store filter and sorting', async () => {
  await nav('All games').click();
  await page.fill('input[aria-label="Search"]', 'keep');
  await page.waitForFunction(() => document.querySelectorAll('.ol-games tbody tr').length === 1);
  await page.fill('input[aria-label="Search"]', '');
  await page.selectOption('select[aria-label="Filter by store"]', 'steam');
  await page.waitForFunction((n) => document.querySelectorAll('.ol-games tbody tr').length === n, steamGames);
  await page.locator('.ol-games th', { hasText: 'Size' }).click();
  let first;
  await eventually(async () => { first = await rows().first().innerText(); return first.includes('Northwind Rally'); }, async () => first);
  await page.locator('.ol-games th', { hasText: 'Name' }).click();
  await page.selectOption('select[aria-label="Filter by store"]', '');
});

await check('details show install folder, store size, launch URL; size is computed on demand', async () => {
  await row('Pixel Harbor').click();
  await page.waitForFunction(() => document.querySelector('.ol-details-body .ol-dhead')?.innerText.includes('Pixel Harbor'));
  let d;
  await eventually(async () => { d = await details().innerText(); return d.includes('steam://rungameid/1122010') && d.includes('Pixel Harbor') && d.includes('1.2 GiB') && d.includes('not computed'); }, async () => d);
  await details().locator('button', { hasText: 'Compute' }).click();
  const g = STEAM.find((x) => x.name === 'Pixel Harbor');
  const want = `${fileBytes(g).toLocaleString('en-US')} B`;
  await page.waitForFunction((w) => document.querySelector('.ol-size')?.innerText.includes(w), want);
  assert((await row('Pixel Harbor').locator('td').nth(3).innerText()).trim() === want, 'computed size replaces the reported one');
});

await check('games added to Steam by the user: marked, launch URL, hidden and broken entries are reported', async () => {
  const [comet, gearbox] = SHORTCUTS;
  await eventually(async () => await row(comet.name).locator('.ou-badge[title="You added this game to Steam yourself"]').isVisible(), 'badge');
  assert((await row(comet.name).innerText()).includes('Steam'), await row(comet.name).innerText());
  await row(comet.name).click();
  let d;
  await eventually(async () => { d = await details().innerText(); return d.includes(shortcutUrl(comet.appid)) && d.includes('Added by you') && d.includes('Added to Steam by you') && d.includes('shortcuts.vdf'); }, async () => d);
  if (shots) await page.screenshot({ path: join(shots, 'openlauncher-steam-own-light-1280.png') });
  await row(gearbox.name).click();
  await eventually(async () => { d = await details().innerText(); return d.includes(gearbox.name) && d.includes('has no ID for this entry'); }, async () => d);
  assert(await details().locator('button.ol-launch').isDisabled(), 'launch disabled');
  assert(await row(HIDDEN_SHORTCUT).count() === 0, 'hidden entry listed');
  await nav('Store detection').click();
  await page.locator('.ol-stores tr[data-store="steam"]').click();
  await eventually(async () => { d = await details().innerText(); return d.includes('1 entry is hidden in Steam') && /10002\S+shortcuts\.vdf\s+byte \d+: /.test(d); }, async () => d);
  assert(!d.includes(HIDDEN_SHORTCUT), 'hidden name shown');
  await nav('All games').click();
});

await check('favourites and tags', async () => {
  await row('Tiny Tactics').locator('button.ol-fav').click();
  await page.waitForFunction(() => document.querySelector('.ou-nav button:nth-of-type(2) .ou-count')?.innerText === '1');
  await row('Tiny Tactics').click();
  await page.fill('input[aria-label="Add tag"]', 'Strategy');
  await page.press('input[aria-label="Add tag"]', 'Enter');
  await page.locator('.ou-nav button', { hasText: 'Strategy' }).waitFor();
  await page.selectOption('select[aria-label="Filter by tag"]', 'Strategy');
  await page.waitForFunction(() => document.querySelectorAll('.ol-games tbody tr').length === 1);
  await page.selectOption('select[aria-label="Filter by tag"]', '');
  await nav('Favourites').click();
  await page.waitForFunction(() => document.querySelectorAll('.ol-games tbody tr').length === 1);
  await nav('All games').click();
});

const marker = join(dir, 'started.json');
const script = join(here, 'fake-game.mjs');
let manualKey = '';

await check('a manual entry asks for confirmation with the exact command; cancel starts nothing', async () => {
  await page.keyboard.press('Control+n');
  await page.locator('dialog[open][data-dialog="entry"]').waitFor();
  await page.fill('dialog[open] input[aria-label="Name"]', 'Synthetic Test Game');
  await page.fill('[data-testid="entry-program"]', process.execPath);
  await page.fill('dialog[open] input[aria-label="Arguments"]', `"${script}" "${marker}" 1200`);
  await page.fill('[data-testid="entry-cwd"]', dir);
  await page.fill('dialog[open] input[aria-label="Tags"]', 'Test, Retro');
  await page.locator('dialog[open] button[type="submit"]').click();
  await page.waitForFunction(() => !document.querySelector('dialog[open]'));
  await page.waitForFunction(() => document.querySelector('.ol-details-body .ol-dhead')?.innerText.includes('Synthetic Test Game'));
  manualKey = await page.locator('.ol-games tr[aria-selected="true"]').getAttribute('data-key');
  assert(manualKey.startsWith('manual:'), manualKey);
  assert((await details().innerText()).includes('you will be asked to confirm'), 'confirm note');
  await details().locator('button.ol-launch').click();
  await page.locator('dialog[open][data-dialog="launch"]').waitFor();
  const prog = await page.locator('[data-testid="confirm-program"]').innerText();
  const cmd = await page.locator('[data-testid="confirm-command"]').innerText();
  assert(prog === process.execPath, prog);
  assert(cmd.includes(script) && cmd.includes(marker) && cmd.endsWith('1200'), cmd);
  if (shots) await page.screenshot({ path: join(shots, 'openlauncher-confirm-light-1280.png') });
  await page.locator('dialog[open] button', { hasText: 'Cancel' }).click();
  await page.waitForTimeout(300);
  assert(!existsSync(marker), 'nothing was started');
});

await check('confirmed launch starts the program, waits for it and records the play time', async () => {
  await details().locator('button.ol-launch').click();
  await page.locator('dialog[open][data-dialog="launch"] button', { hasText: 'Start' }).click();
  await toastHas('Synthetic Test Game started');
  assert(existsSync(marker), 'program ran');
  const m = JSON.parse(readFileSync(marker, 'utf8'));
  assert(m.argv[0] === marker && m.argv[1] === '1200', JSON.stringify(m.argv));
  assert(resolve(m.cwd) === resolve(dir), m.cwd);
  await page.waitForFunction(() => document.querySelector('.ol-sessions tbody tr')?.innerText.includes('< 1 min'));
  let d;
  await eventually(async () => { d = await details().innerText(); return d.includes('You confirmed this command before') && /in 1 session(?!s)/.test(d); }, async () => d);
  const r = await page.locator('.ol-games tr[aria-selected="true"]').innerText();
  assert(r.includes('< 1 min'), r);
});

await check('second launch needs no dialog; a changed command needs a new confirmation', async () => {
  rmSync(marker);
  await details().locator('button.ol-launch').click();
  await page.waitForFunction(() => document.querySelectorAll('.ol-sessions tbody tr').length === 2, null, { timeout: 15000 });
  assert(existsSync(marker), 'started again');
  assert(await page.locator('dialog[open]').count() === 0, 'no dialog');
  await page.keyboard.press('F2');
  await page.locator('dialog[open][data-dialog="entry"]').waitFor();
  await page.fill('dialog[open] input[aria-label="Arguments"]', `"${script}" "${marker}" 300`);
  await page.locator('dialog[open] button[type="submit"]').click();
  await page.waitForFunction(() => !document.querySelector('dialog[open]'));
  await page.waitForFunction(() => document.querySelector('[data-testid="command"]')?.innerText.endsWith(' 300'));
  await details().locator('button.ol-launch').click();
  await page.locator('dialog[open][data-dialog="launch"]').waitFor();
  await page.locator('dialog[open] button', { hasText: 'Cancel' }).click();
});

await check('a session left open is closed at the next start with the last heartbeat (estimated end)', async () => {
  const now = Date.now();
  appendFileSync(join(data, 'plays.jsonl'), `${JSON.stringify({ t: 'start', session: 's-e2e-open', key: manualKey, at: now - 7_200_000, tracked: true, command: 'synthetic' })}\n`);
  mkdirSync(join(data, 'heartbeats'), { recursive: true });
  writeFileSync(join(data, 'heartbeats', 's-e2e-open.beat'), String(now - 7_140_000));
  execFileSync(bin, ['list', '--json'], { env: { ...process.env, OPENLAUNCHER_DATA: data, OPENLAUNCHER_SCAN_ROOT: root }, stdio: 'pipe' });
  const end = readFileSync(join(data, 'plays.jsonl'), 'utf8').split(/\r?\n/).filter((l) => l.includes('s-e2e-open') && l.includes('"end"'));
  assert(end.length === 1 && end[0].includes('"reason":"estimated"') && end[0].includes(`"at":${now - 7_140_000}`), end.join('|'));
  assert(!existsSync(join(data, 'heartbeats', 's-e2e-open.beat')), 'heartbeat removed');
  await page.reload();
  await row('Synthetic Test Game').click();
  await page.locator('.ol-sessions .ol-end[data-end="estimated"]').waitFor();
  assert((await page.locator('.ol-sessions .ol-end').innerText()) === '≥ 1 min', await page.locator('.ol-sessions .ol-end').innerText());
  assert((await page.locator('.ol-end-legend').innerText()).includes('estimated end: 1'), 'legend');
  const d = await details().innerText();
  assert(d.includes('1 without a recorded program end'), d);
  if (shots) { await page.locator('.ol-sessions').scrollIntoViewIfNeeded(); await page.screenshot({ path: join(shots, 'openlauncher-sessions-light-1280.png') }); }
});

await check('a game that cannot start on this system explains why', async () => {
  if (!linux) return;
  await row('Ember Vale').click();
  await page.waitForFunction(() => document.querySelector('.ol-details-body .ol-dhead')?.innerText.includes('Ember Vale'));
  let d;
  await eventually(async () => { d = await details().innerText(); return d.includes('heroic://launch?appName=1400000001&runner=gog'); }, async () => d);
  await page.fill('input[aria-label="Search"]', 'moss');
  await row('Moss Garden').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="command"]')?.innerText.includes('start.sh'));
  await page.fill('input[aria-label="Search"]', '');
});

const historyFile = join(dir, 'history.json');
await check('import checks the file first and merges favourites, tags and play history', async () => {
  writeFileSync(historyFile, JSON.stringify(historyExport(manualKey), null, 1));
  const bad = join(dir, 'bad.json');
  writeFileSync(bad, JSON.stringify({ format: 'openlauncher-export', version: 1, entries: [{ id: 'm1', name: '', program: '/x' }] }));
  await page.locator('.ol-toolbar button[aria-label="Import"]').click();
  await page.fill('[data-testid="import-path"]', bad);
  await page.locator('dialog[open] button', { hasText: 'Check file' }).click();
  await page.waitForFunction(() => document.querySelector('[data-testid="import-summary"]')?.innerText.includes('1 problems'));
  assert((await page.locator('.ol-issues').innerText()).includes('Name is required'), await page.locator('.ol-issues').innerText());
  assert(await page.locator('dialog[open] footer .ou-primary').isDisabled(), 'import disabled');
  await page.fill('[data-testid="import-path"]', historyFile);
  await page.locator('dialog[open] button', { hasText: 'Check file' }).click();
  await page.waitForFunction(() => document.querySelector('[data-testid="import-summary"]')?.innerText.includes('Ready'));
  let s;
  await eventually(async () => { s = await page.locator('[data-testid="import-summary"]').innerText(); return s.includes('2 favourite/tag changes') && s.includes('9 new play records'); }, async () => s);
  await page.locator('dialog[open] footer .ou-primary').click();
  await toastHas('Import finished');
  await page.waitForFunction(() => [...document.querySelectorAll('.ol-games tbody tr')].some((r) => r.innerText.includes('Synthetic Test Game') && r.innerText.includes('5 h')));
  assert((await nav('Favourites').innerText()).includes('3'), await nav('Favourites').innerText());
});

await check('play time: periods, split at local midnight, table, most played, back to the library', async () => {
  const c2 = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'de-CH', timezoneId: 'Europe/Zurich' });
  await c2.addInitScript(() => localStorage.setItem('openlauncher.theme', 'dark'));
  const p = await c2.newPage();
  p.on('pageerror', (e) => errors.push(String(e)));
  p.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  await p.goto('http://localhost:5208/');
  const days = await p.evaluate(() => [-5, -4, -3, -2, -1].map((n) => { const d = new Date(); d.setHours(0, 0, 0, 0); d.setDate(d.getDate() + n); return { ms: d.getTime(), date: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}` }; }));
  const min = 60_000;
  const add = (id, key, start, end, tracked = true) => appendFileSync(join(data, 'plays.jsonl'), [{ t: 'start', session: id, key, at: start, tracked, command: 'synthetic' }, ...(end ? [{ t: 'end', session: id, at: end, exit: 0 }] : [])].map((x) => `${JSON.stringify(x)}\n`).join(''));
  add('s-e2e-midnight', manualKey, days[2].ms - 30 * min, days[2].ms + 45 * min);
  add('s-e2e-evening', manualKey, days[0].ms + 19 * 60 * min, days[0].ms + 21 * 60 * min + 10 * min);
  add('s-e2e-gone', 'manual:gone', days[4].ms + 10 * 60 * min, days[4].ms + 11 * 60 * min);
  add('s-e2e-store', 'steam:1047120', days[3].ms + 60 * min, null, false);
  await p.locator('.ou-nav button', { hasText: 'Spielzeit' }).click();
  const ready = (period) => p.locator(`.ol-stats[data-period="${period}"]`).waitFor();
  const bar = (date) => p.locator(`.ol-bar[data-date="${date}"]`).getAttribute('data-ms');
  await ready('7d');
  assert(await p.locator('.ol-bar').count() === 7, 'seven days');
  assert(await bar(days[1].date) === String(30 * min) && await bar(days[2].date) === String(45 * min), `${await bar(days[1].date)} ${await bar(days[2].date)}`);
  assert((await p.locator('.ol-head').innerText()).includes('Nur aus OpenLauncher gestartete Spiele'), 'scope note');
  const tile = async (id) => (await p.locator(`[data-testid="stats-${id}"]`).innerText()).replace(/\s+/g, ' ');
  assert((await tile('time')).includes('4 h 2'), await tile('time'));
  assert((await tile('sessions')).includes('1 ohne gemessene Zeit'), await tile('sessions'));
  const first = p.locator('.ol-stats-games tbody tr').first();
  assert((await first.innerText()).includes('Synthetic Test Game'), await first.innerText());
  assert((await p.locator('.ol-stats-games tr[data-key="manual:gone"]').innerText()).includes('Nicht mehr in der Bibliothek'), 'gone');
  assert(await p.locator('.ol-stats-games tr[data-key="manual:gone"] button').count() === 0, 'gone is not a link');
  await p.locator(`.ol-bar[data-date="${days[2].date}"]`).hover();
  await eventually(async () => (await p.locator('.ol-tip').innerText()).includes('45 min'), 'tooltip');
  if (shots) await p.screenshot({ path: join(shots, 'openlauncher-playtime-de-dark-1280.png') });
  await p.locator('.ol-stats button', { hasText: 'Tabelle' }).click();
  await eventually(async () => (await p.locator(`.ol-stats-time tr[data-date="${days[2].date}"]`).innerText()).includes('45 min'), 'table');
  await p.locator('.ol-stats button', { hasText: 'Tabelle' }).click();
  await p.locator('.ol-seg button', { hasText: '30 Tage' }).click();
  await ready('30d');
  assert(await p.locator('.ol-bar').count() === 30, '30 days');
  await p.locator('.ol-seg button', { hasText: '12 Monate' }).click();
  await ready('12m');
  assert(await p.locator('.ol-bar').count() === 12, '12 months');
  await p.locator('.ol-seg button', { hasText: 'Gesamt' }).click();
  await ready('all');
  if (shots) {
    await p.locator('.ol-seg button', { hasText: '30 Tage' }).click();
    await ready('30d');
    await p.evaluate(() => { document.documentElement.setAttribute('data-theme', 'light'); });
    await p.screenshot({ path: join(shots, 'openlauncher-playtime-30d-light-1280.png') });
  }
  await p.fill('.ol-search input', 'zzz');
  await p.locator('.ou-nav button', { hasText: 'Spielzeit' }).click();
  await p.locator('.ol-stats-games button', { hasText: 'Hollow Keep' }).click();
  await eventually(async () => await p.locator('.ol-games tr[aria-selected="true"]').getAttribute('data-key').catch(() => '') === 'steam:1047120', 'selected in the library');
  assert(await p.locator('.ol-games tbody tr').count() === expected + 1, 'filters are cleared');
  await c2.close();
});

await check('export writes a new JSON file without confirmations', async () => {
  await page.locator('.ol-toolbar button[aria-label="Export"]').click();
  await page.fill('[data-testid="export-dir"]', out);
  await page.locator('dialog[open] footer .ou-primary').click();
  await toastHas('Exported: 1 entries');
  const files = readdirSync(out);
  assert(files.length === 1 && files[0].startsWith('openlauncher-library-') && files[0].endsWith('.json'), files.join());
  const j = JSON.parse(readFileSync(join(out, files[0]), 'utf8'));
  assert(j.format === 'openlauncher-export' && j.entries.length === 1 && !JSON.stringify(j).includes('confirmed'), 'export content');
});

await check('extra store folders: relative paths are refused, an added folder is scanned', async () => {
  const extra = join(dir, 'MoreGames');
  mkdirSync(join(extra, 'Lone Lighthouse'), { recursive: true });
  writeFileSync(join(extra, 'Lone Lighthouse', 'goggame-1500000002.info'), JSON.stringify({ _fixture: 'SYNTHETIC', gameId: '1500000002', name: 'Lone Lighthouse', playTasks: [] }));
  await page.locator('.ol-toolbar button[aria-label="Settings"]').click();
  await page.locator('dialog[open] textarea[aria-label="Folders for GOG"]').waitFor();
  await page.fill('dialog[open] textarea[aria-label="Folders for GOG"]', 'relative/folder');
  await page.locator('dialog[open] footer .ou-primary').click();
  await page.waitForFunction(() => document.querySelector('dialog[open] [role="alert"]')?.innerText.includes('Not an absolute path'));
  await page.fill('dialog[open] textarea[aria-label="Folders for GOG"]', extra);
  await page.locator('dialog[open] footer .ou-primary').click();
  await toastHas('Store folders saved');
  await row('Lone Lighthouse').waitFor();
  await nav('Store detection').click();
  await page.locator('.ol-stores tr[data-store="gog"]').click();
  await eventually(async () => (await details().innerText()).includes('added by you'), async () => await details().innerText());
  await nav('All games').click();
});

await check('German with Swiss formats', async () => {
  await page.locator('.ol-toolbar button[aria-label="Settings"]').click();
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.locator('dialog[open] footer button', { hasText: 'Schliessen' }).click();
  await page.waitForFunction(() => document.querySelector('.ou-statusbar')?.innerText.includes('Spiele'));
  let r;
  await eventually(async () => { r = await row('Synthetic Test Game').innerText(); return /\d\d\.\d\d\.\d{4}/.test(r); }, async () => r);
  await row('Pixel Harbor').click();
  await page.waitForFunction(() => document.querySelector('.ol-size')?.innerText.includes('1’010 B'));
  let d;
  await eventually(async () => { d = await details().innerText(); return d.includes('Installationsordner') && d.includes('Grösse auf dem Datenträger'); }, async () => d);
  await page.evaluate(() => document.querySelectorAll('.ou-toast button').forEach((b) => b.click()));
  if (shots) await page.screenshot({ path: join(shots, 'openlauncher-de-light-1280.png') });
  await page.locator('.ol-toolbar button[aria-label="Einstellungen"]').click();
  await page.selectOption('dialog[open] select[aria-label="Sprache"]', 'en');
  await page.locator('dialog[open] footer button', { hasText: 'Close' }).click();
});

await check('keyboard: arrows move the selection, Ctrl+D toggles the favourite', async () => {
  await row('Hollow Keep').click();
  await page.locator('.ol-tablewrap').focus();
  await page.keyboard.press('ArrowDown');
  let sel;
  await eventually(async () => { sel = await page.locator('.ol-games tr[aria-selected="true"]').innerText(); return !sel.includes('Hollow Keep'); }, async () => sel);
  const before = await page.locator('.ol-games tr[aria-selected="true"] button.ol-fav').getAttribute('aria-pressed');
  await page.keyboard.press('Control+d');
  await page.waitForFunction((b) => document.querySelector('.ol-games tr[aria-selected="true"] button.ol-fav')?.getAttribute('aria-pressed') !== b, before);
  await page.keyboard.press('Control+d');
});

await check('store files were not modified and no console errors', async () => {
  assert(storeFiles() === storeBefore, 'store files changed');
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) {
  await page.evaluate(() => { localStorage.setItem('openlauncher.theme', 'light'); });
  await page.reload();
  await row('Hollow Keep').click();
  await page.waitForFunction(() => document.querySelector('.ol-details-body .ol-dhead')?.innerText.includes('Hollow Keep'));
  await page.screenshot({ path: join(shots, 'openlauncher-light-1280.png') });
  await page.evaluate(() => { localStorage.setItem('openlauncher.theme', 'dark'); });
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await row('Synthetic Test Game').click();
    await page.waitForFunction(() => document.querySelector('.ol-sessions tbody tr'));
    await page.screenshot({ path: join(shots, `openlauncher-dark-${w}.png`) });
  }
}

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
