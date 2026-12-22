import { createServer } from 'vite';
import { spawn, execFileSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, unlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { createInterface } from 'node:readline';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENSYNC_BIN ?? resolve(process.env.CARGO_TARGET_DIR ?? resolve(app, '../target'), 'debug', `opensync${exe}`);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build -p opensync-cli), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'opensync-e2e-'));
const dataA = join(dir, 'data-a');
const dataB = join(dir, 'data-b');
const docsA = join(dir, 'a-docs');
const docsB = join(dir, 'b-docs');
const photosA = join(dir, 'a-photos');
const photosB = join(dir, 'b-photos');
const put = (root, rel, body) => { const p = join(root, rel); mkdirSync(dirname(p), { recursive: true }); writeFileSync(p, body); };
put(docsA, 'report.txt', 'quarterly report, first draft\n');
put(docsA, 'notes/readme.txt', 'shared notes\n');
put(docsA, 'big.bin', randomBytes(2 * 1024 * 1024 + 4321));
for (let i = 0; i < 20; i++) put(docsA, `bulk/item-${String(i).padStart(2, '0')}.txt`, `bulk item ${i}\n`);
put(photosB, 'holiday/pic-01.jpg', randomBytes(70_000));

const cli = (data, ...args) => execFileSync(bin, ['--data', data, ...args], { encoding: 'utf8' });
const idA = cli(dataA, 'id').split('\n')[0].trim();
const idB = cli(dataB, 'id').split('\n')[0].trim();
const plain = (s) => s.replaceAll('-', '');
const tree = (root) => {
  const out = {};
  const walk = (d, pre) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      if (e.name === '.opensync') continue;
      const rel = pre ? `${pre}/${e.name}` : e.name;
      if (e.isDirectory()) walk(join(d, e.name), rel);
      else out[rel] = createHash('sha256').update(readFileSync(join(d, e.name))).digest('hex');
    }
  };
  if (existsSync(root)) walk(root, '');
  return out;
};
const same = (a, b) => JSON.stringify(Object.entries(a).sort()) === JSON.stringify(Object.entries(b).sort());

const peer = spawn(bin, ['--data', dataB, 'serve', '--listen', '127.0.0.1:0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const addrB = await new Promise((res, rej) => {
  const rl = createInterface({ input: peer.stdout });
  rl.once('line', (l) => res(l.replace('listening on ', '').trim()));
  peer.once('exit', (c) => rej(new Error(`peer exited with ${c}`)));
});
cli(dataB, 'device', 'add', plain(idA), '--name', 'Laptop A');

process.env.OPENSYNC_BIN = bin;
process.env.OPENSYNC_BRIDGE_DATA = dataA;
const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5253, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name);
    console.log(`FAIL ${name}\n     ${String(e.message).split('\n')[0]}`);
    if (process.env.E2E_DEBUG) await page.screenshot({ path: join(process.env.E2E_DEBUG, `fail-${failures.length}.png`) });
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
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
await ctx.grantPermissions(['clipboard-read', 'clipboard-write']);
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5253/');

const nav = (label) => page.locator('.ou-nav button', { hasText: label }).first();
const rows = (cls) => page.locator(`.${cls} tbody tr`);
const details = () => page.locator('.os-details-scroll');
const toastHas = (s, timeout = 30000) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s, { timeout });
const dialog = () => page.locator('dialog[open]');
const until = async (what, fn, ms = 30000) => {
  const end = Date.now() + ms;
  while (!(await fn())) {
    if (Date.now() > end) throw new Error(`timed out: ${what}`);
    await page.waitForTimeout(150);
  }
};
const syncNow = async () => {
  await page.locator('[data-testid="sync-now"]').click();
  await page.waitForFunction(() => !document.querySelector('[data-testid="sync-now"]')?.hasAttribute('disabled'), null, { timeout: 60000 });
};
const shot = async (name) => { if (shots) await page.screenshot({ path: join(shots, `opensync-${name}.png`) }); };

await check('this device shows its device ID and that the browser preview does not listen', async () => {
  await page.locator('[data-testid="me-id"]').waitFor();
  assert((await page.locator('[data-testid="me-id"]').innerText()).trim() === idA, 'device id');
  const sb = await page.locator('.ou-statusbar').innerText();
  assert(sb.includes('Browser preview') && sb.includes('Not listening') && sb.includes('Devices: 0 · folders: 0'), sb);
});

await check('pairing dialog rejects a broken ID and pairs Peer B with the full ID', async () => {
  await page.keyboard.press('Control+Shift+N');
  await dialog().waitFor();
  assert((await dialog().locator('[data-testid="own-id"]').innerText()).trim() === idA, 'own id shown in dialog');
  await page.locator('[data-testid="device-id"]').fill('ABCD-EFGH');
  await eventually(async () => (await dialog().innerText()).includes('This is not a complete device ID'), 'invalid hint');
  assert(await dialog().locator('button[type="submit"]').isDisabled(), 'pair disabled');
  await page.locator('[data-testid="device-id"]').fill(idB.toLowerCase());
  await dialog().getByLabel('Name', { exact: true }).fill('Peer B');
  await page.locator('[data-testid="device-address"]').fill(addrB);
  await eventually(async () => (await page.locator('[data-testid="verify-id"]').innerText()).includes(idB), 'compare line shows normalised ID');
  await shot('pair-light-1280');
  await dialog().locator('button[type="submit"]').click();
  await toastHas('Peer B paired');
  await nav('Peer B').waitFor();
  const devices = JSON.parse(cli(dataA, 'ipc', 'overview', '{}')).ok.devices;
  assert(devices.length === 1 && devices[0].id === plain(idB) && devices[0].address === addrB, JSON.stringify(devices));
});

await check('adding a folder scans it and shares it with Peer B', async () => {
  await page.keyboard.press('Control+n');
  await dialog().waitFor();
  await page.locator('[data-testid="folder-path"]').fill(docsA);
  await dialog().getByLabel('Label', { exact: true }).fill('Docs');
  await page.locator('[data-testid="folder-id"]').fill('docs');
  await dialog().locator('label.ou-check', { hasText: 'Peer B' }).locator('input').check();
  await dialog().locator('button[type="submit"]').click();
  await toastHas('Docs added');
  await page.waitForFunction(() => document.querySelectorAll('.os-files tbody tr').length === 23);
  assert((await page.locator('[data-testid="folder-state"]').innerText()) === 'Not synced yet', await page.locator('[data-testid="folder-state"]').innerText());
  assert((await page.locator('.ou-statusbar').innerText()).includes('Devices: 1 · folders: 1'), 'status counts');
  assert(existsSync(join(docsA, '.opensync', 'folder.json')), 'marker written');
});

await check('Peer B accepts the offer and receives every file with the same content', async () => {
  await syncNow();
  await toastHas('Synchronised with Peer B');
  const st = JSON.parse(cli(dataB, 'status', '--json'));
  assert(st.pending_folders.some((p) => p.id === 'docs'), JSON.stringify(st.pending_folders));
  cli(dataB, 'folder', 'accept', 'docs', '--device', plain(idA), '--path', docsB, '--create');
  await syncNow();
  await until('files on Peer B', () => same(tree(docsA), tree(docsB)));
  await until('state synced', async () => (await page.locator('[data-testid="folder-state"]').innerText()) === 'Up to date');
  assert(Object.keys(tree(docsB)).length === 23, 'file count');
  assert(!readdirSync(join(docsB, '.opensync', 'tmp')).some((f) => f.endsWith('.part')), 'no partial files');
});

await check('transfer log shows the session with bytes, rate and per-folder report', async () => {
  await nav('Transfer log').click();
  await until('two sessions', async () => (await rows('os-log').count()) >= 2);
  const r = await rows('os-log').first().innerText();
  assert(r.includes('Peer B') && r.includes('Outgoing') && r.includes('OK'), JSON.stringify(r));
  await rows('os-log').first().click();
  let d;
  await eventually(async () => { d = await details().innerText(); return d.includes('Sent') && /2\.\d+ MiB/.test(d) && d.includes('Docs'); }, async () => JSON.stringify(d));
  await shot('log-light-1280');
});

await check('a change on Peer B arrives here; the old version is kept and can be restored', async () => {
  const old = readFileSync(join(docsA, 'report.txt'), 'utf8');
  put(docsB, 'report.txt', 'quarterly report, final\n');
  await nav('Docs').click();
  await page.locator('.os-tablewrap').focus();
  await page.keyboard.press('F5');
  await until('report arrived', () => existsSync(join(docsA, 'report.txt')) && readFileSync(join(docsA, 'report.txt'), 'utf8') === 'quarterly report, final\n');
  await page.locator('.os-tablewrap').focus();
  await page.keyboard.press('3');
  await until('version listed', async () => (await rows('os-versions').filter({ hasText: 'report.txt' }).count()) === 1);
  await rows('os-versions').filter({ hasText: 'report.txt' }).click();
  await page.locator('[data-testid="restore"]').click();
  await dialog().locator('button', { hasText: 'Restore' }).last().click();
  await toastHas('Version restored');
  assert(readFileSync(join(docsA, 'report.txt'), 'utf8') === old, 'restored content');
  await syncNow();
  await until('restore reached Peer B', () => readFileSync(join(docsB, 'report.txt'), 'utf8') === old);
});

await check('concurrent edits keep both versions; the user picks the conflict copy', async () => {
  put(docsA, 'notes/readme.txt', 'edited on A\n');
  put(docsB, 'notes/readme.txt', 'edited on B, later\n');
  const t = Date.now() / 1000;
  utimesSync(join(docsA, 'notes/readme.txt'), t - 60, t - 60);
  await syncNow();
  await until('conflict copy', () => readdirSync(join(docsA, 'notes')).some((f) => f.includes('.sync-conflict-')));
  assert(readFileSync(join(docsA, 'notes/readme.txt'), 'utf8') === 'edited on B, later\n', 'newer edit has the name');
  await page.locator('.ou-tabs button', { hasText: 'Conflicts' }).click();
  await until('conflict row', async () => (await rows('os-conflicts').count()) === 1);
  assert((await nav('Docs').innerText()).includes('1!'), await nav('Docs').innerText());
  await rows('os-conflicts').first().click();
  await page.locator('[data-testid="conflict-details"]').waitFor();
  await shot('conflict-light-1280');
  await page.locator('[data-testid="keep-conflict"]').click();
  await toastHas('Conflict resolved');
  assert(readFileSync(join(docsA, 'notes/readme.txt'), 'utf8') === 'edited on A\n', 'kept the conflict copy');
  assert(!readdirSync(join(docsA, 'notes')).some((f) => f.includes('.sync-conflict-')), 'conflict copy gone');
  await syncNow();
  await until('decision reached Peer B', () => readFileSync(join(docsB, 'notes/readme.txt'), 'utf8') === 'edited on A\n');
  await until('no conflicts listed', async () => (await rows('os-conflicts').count()) === 0);
});

await check('mass deletion on Peer B pauses the folder; keeping the files restores them on Peer B', async () => {
  cli(dataB, 'ipc', 'folder_update', JSON.stringify({ id: 'docs', guard: { max_percent: 100, max_count: 0, min_files: 0 } }));
  for (let i = 0; i < 20; i++) unlinkSync(join(docsB, `bulk/item-${String(i).padStart(2, '0')}.txt`));
  await page.locator('.ou-tabs button', { hasText: 'Files' }).click();
  await syncNow();
  await page.locator('[data-testid="guard-banner"]').waitFor({ timeout: 30000 });
  let b;
  await eventually(async () => { b = await page.locator('[data-testid="guard-banner"]').innerText(); return b.includes('Peer B would delete 20 of 23 files here') && b.includes('Nothing was deleted'); }, async () => b);
  assert((await page.locator('[data-testid="folder-state"]').innerText()) === 'Deletions held back', 'state');
  assert(readdirSync(join(docsA, 'bulk')).length === 20, 'files still here');
  await shot('guard-light-1280');
  await page.locator('[data-testid="reject-deletions"]').click();
  await dialog().locator('button', { hasText: 'Keep files' }).click();
  await toastHas('Files kept');
  await until('banner gone', async () => (await page.locator('[data-testid="guard-banner"]').count()) === 0);
  await syncNow();
  await until('files back on Peer B', () => existsSync(join(docsB, 'bulk')) && readdirSync(join(docsB, 'bulk')).length === 20);
  assert(same(tree(docsA), tree(docsB)), 'trees equal');
});

await check('ignore patterns keep matching files away from this device', async () => {
  const area = page.locator('[data-testid="ignore"]');
  await area.fill('*.tmp\nscratch/');
  await page.locator('[data-testid="folder-save"]').click();
  await toastHas('Docs saved');
  put(docsB, 'cache.tmp', 'temporary');
  put(docsB, 'scratch/x.txt', 'scratch');
  put(docsB, 'keep.txt', 'keep me');
  await syncNow();
  await until('keep.txt arrived', () => existsSync(join(docsA, 'keep.txt')));
  assert(!existsSync(join(docsA, 'cache.tmp')) && !existsSync(join(docsA, 'scratch')), 'ignored files must not arrive');
  const cfg = JSON.parse(readFileSync(join(dataA, 'config.json'), 'utf8'));
  assert(JSON.stringify(cfg.folders.find((f) => f.id === 'docs').ignore) === JSON.stringify(['*.tmp', 'scratch/']), JSON.stringify(cfg.folders));
});

await check('a folder offered by Peer B is accepted under Requests and synchronised', async () => {
  cli(dataB, 'folder', 'add', photosB, '--id', 'photos', '--label', 'Photos', '--share', plain(idA));
  await syncNow();
  await until('request counted', async () => (await nav('Requests').innerText()).includes('1'));
  await nav('Requests').click();
  const row = rows('os-pending-folders').filter({ hasText: 'Photos' });
  await row.waitFor();
  assert((await row.innerText()).includes('Peer B'), await row.innerText());
  await shot('requests-light-1280');
  await row.locator('button', { hasText: 'Accept' }).click();
  await dialog().waitFor();
  assert((await dialog().innerText()).includes('Peer B offers this folder'), await dialog().innerText());
  await page.locator('[data-testid="folder-path"]').fill(photosA);
  await dialog().locator('button[type="submit"]').click();
  await toastHas('Photos added');
  await syncNow();
  await until('photo arrived', () => same(tree(photosA), tree(photosB)) && Object.keys(tree(photosA)).length === 1);
});

await check('verify re-hashes every file and reports a match', async () => {
  await nav('Docs').click();
  await page.locator('.os-head button', { hasText: 'Verify' }).click();
  await toastHas('All 24 files match their BLAKE3 hash');
});

await check('keyboard navigation, sorting and the context menu work in the file table', async () => {
  await rows('os-files').first().waitFor();
  await page.locator('.os-files th', { hasText: 'Size' }).click();
  await page.locator('.os-files th', { hasText: 'Size' }).click();
  await eventually(async () => (await rows('os-files').first().innerText()).includes('big.bin'), 'largest first');
  await rows('os-files').first().click();
  await page.locator('.os-tablewrap').focus();
  await page.keyboard.press('ArrowDown');
  let sel;
  await eventually(async () => { sel = await page.locator('.os-files tr[aria-selected="true"]').innerText(); return !sel.includes('big.bin'); }, async () => sel);
  assert((await details().innerText()).includes('Blocks'), 'file details');
  await rows('os-files').first().click({ button: 'right' });
  await page.locator('.os-menu button', { hasText: 'Copy path' }).click();
  await toastHas('Copied');
  await page.locator('.ou-search input').fill('item-1');
  await until('filtered', async () => (await rows('os-files').count()) === 10);
  await page.locator('.ou-search input').fill('');
});

await check('settings: bandwidth limit and German with Swiss formats', async () => {
  await page.keyboard.press('Control+,');
  await dialog().waitFor();
  await page.locator('[data-testid="limit-down"]').fill('2048');
  await dialog().getByLabel('Language').selectOption('de');
  await dialog().locator('button[type="submit"]').click();
  await toastHas('Einstellungen gespeichert');
  await until('limits in status bar', async () => (await page.locator('.ou-statusbar').innerText()).includes('Limits'));
  const sb = await page.locator('.ou-statusbar').innerText();
  assert(sb.includes('Limits ↓ 2’048 ↑ ∞ KiB/s') && sb.includes('Geräte: 1 · Ordner: 2'), JSON.stringify(sb));
  assert((await nav('Übertragungsprotokoll').count()) === 1, 'German nav');
  const big = await rows('os-files').filter({ hasText: 'big.bin' }).innerText();
  assert(big.includes('2.0 MiB') && /\d\d\.\d\d\.\d{4}/.test(big), big);
  const cfg = JSON.parse(readFileSync(join(dataA, 'config.json'), 'utf8'));
  assert(cfg.limits.down_kib === 2048, JSON.stringify(cfg.limits));
  await shot('de-light-1280');
  await page.keyboard.press('Control+,');
  await dialog().waitFor();
  await page.locator('[data-testid="limit-down"]').fill('0');
  await dialog().getByLabel('Sprache').selectOption('en');
  await dialog().locator('button[type="submit"]').click();
  await toastHas('Settings saved');
});

await check('settings: search for devices is off, sync after a change is on, both are saved', async () => {
  await page.locator('.ou-nav button').first().click();
  await eventually(async () => (await page.locator('[data-testid="me-discovery"]').innerText()) === 'off' && (await page.locator('[data-testid="me-watch"]').innerText()) === 'on', 'defaults');
  await page.keyboard.press('Control+Shift+N');
  await eventually(async () => (await page.locator('[data-testid="found"]').innerText()).includes('The search for devices is off'), 'hint in the pairing dialog');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+,');
  await dialog().waitFor();
  assert(!(await page.locator('[data-testid="set-discovery"]').isChecked()) && await page.locator('[data-testid="set-watch"]').isChecked(), 'switches');
  await page.locator('[data-testid="set-discovery"]').check();
  await page.locator('[data-testid="set-watch"]').uncheck();
  await dialog().locator('button[type="submit"]').click();
  await toastHas('Settings saved');
  await eventually(async () => (await page.locator('[data-testid="me-discovery"]').innerText()) === 'on' && (await page.locator('[data-testid="me-watch"]').innerText()) === 'off', 'values on the device page');
  let cfg = JSON.parse(readFileSync(join(dataA, 'config.json'), 'utf8'));
  assert(cfg.discovery === true && cfg.watch === false, JSON.stringify(cfg));
  await page.keyboard.press('Control+,');
  await page.locator('[data-testid="set-watch"]').check();
  await dialog().locator('button[type="submit"]').click();
  await eventually(async () => (await page.locator('[data-testid="me-watch"]').innerText()) === 'on', 'watch on again');
  cfg = JSON.parse(readFileSync(join(dataA, 'config.json'), 'utf8'));
  assert(cfg.discovery === true && cfg.watch === true, JSON.stringify(cfg));
});

const stranger = `${'Q'.repeat(51)}A`;
const live = async (route) => {
  const r = await route.fetch();
  const body = await r.json();
  if (route.request().postDataJSON()?.cmd === 'overview' && body.ok) {
    const o = body.ok;
    o.discovery = { status: { running: true, announcing: true, error: null }, devices: [
      { id: stranger, name: '<b>Studio</b> PC', addresses: ['192.168.1.77:22700', '[fd00::7]:22700'], paired: false },
      { id: plain(idB), name: 'Peer B', addresses: ['192.168.1.42:22700'], paired: true },
    ] };
    o.devices[0].found = ['192.168.1.42:22700'];
    for (const f of o.folders) { f.watch = f.id === 'docs' ? 'limit' : 'active'; f.watch_error = f.id === 'docs' ? 'OS file watch limit reached' : null; }
  }
  await route.fulfill({ response: r, json: body });
};

await check('a found device only fills in the address; the device ID still has to be entered', async () => {
  await page.route('**/__bridge/call', live);
  await page.keyboard.press('Control+Shift+N');
  const found = page.locator('[data-testid="found"]');
  await eventually(async () => (await found.locator('li').count()) === 1, 'one unpaired device');
  const row = await found.locator('li').innerText();
  assert(row.includes('<b>Studio</b> PC') && row.includes('QQQQQQQ') && !row.includes(stranger) && row.includes('192.168.1.77:22700'), row);
  await found.locator('button').click();
  await eventually(async () => (await page.locator('[data-testid="device-address"]').inputValue()) === '192.168.1.77:22700', 'address filled in');
  assert((await page.locator('[data-testid="device-id"]').inputValue()) === '', 'ID stays empty');
  assert(await dialog().locator('button[type="submit"]').isDisabled(), 'pairing needs the ID');
  await shot('found-light-1280');
  await page.keyboard.press('Escape');
  const devices = JSON.parse(cli(dataA, 'ipc', 'overview', '{}')).ok.devices;
  assert(devices.length === 1, JSON.stringify(devices));
});

await check('a paired device shows its found address and keeps the entered one', async () => {
  await nav('Peer B').click();
  await eventually(async () => (await page.locator('[data-testid="found-address"]').innerText()) === '192.168.1.42:22700', 'found address');
  const field = details().getByLabel('Address', { exact: true });
  assert((await field.inputValue()) === addrB, await field.inputValue());
  await page.locator('[data-testid="use-found"]').click();
  await eventually(async () => (await field.inputValue()) === '192.168.1.42:22700', 'offered address');
  const cfg = JSON.parse(readFileSync(join(dataA, 'config.json'), 'utf8'));
  assert(cfg.devices[0].address === addrB, 'nothing saved without the user');
});

await check('a folder that cannot be watched says that the interval is used', async () => {
  await nav('Docs').click();
  await eventually(async () => (await page.locator('[data-testid="watch-banner"]').innerText()).includes('system limit for watched folders is reached. Synchronised every 60 s'), 'banner');
  await nav('Photos').click();
  await eventually(async () => (await page.locator('[data-testid="watch-state"]').innerText()).includes('about 3 s after a change'), 'watched folder');
  assert((await page.locator('[data-testid="watch-banner"]').count()) === 0, 'no banner for a watched folder');
  if (shots) {
    await page.evaluate(() => { localStorage.setItem('opensync.theme', 'dark'); localStorage.setItem('opensync.lang', 'de'); });
    await page.reload();
    await nav('Docs').click();
    await page.locator('[data-testid="watch-banner"]').waitFor();
    await shot('watch-de-dark-1280');
    await page.keyboard.press('Control+,');
    await dialog().waitFor();
    await shot('settings-de-dark-1280');
    await page.keyboard.press('Escape');
    await nav('Peer B').click();
    await page.locator('[data-testid="use-found"]').waitFor();
    await shot('device-de-dark-1280');
    await page.keyboard.press('Control+Shift+N');
    await page.locator('[data-testid="found"] li').waitFor();
    await shot('found-de-dark-1280');
    await page.keyboard.press('Escape');
    await page.evaluate(() => { localStorage.setItem('opensync.theme', 'light'); localStorage.setItem('opensync.lang', 'en'); });
  }
  await page.unroute('**/__bridge/call', live);
  await page.reload();
});

await check('device view lists shared folders and sessions; no console errors', async () => {
  await nav('Peer B').click();
  await until('folders listed', async () => (await rows('os-dev-folders').count()) === 2);
  await until('sessions with Peer B', async () => (await rows('os-log').count()) > 3);
  assert((await details().innerText()).includes(idB), 'device id in inspector');
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) {
  const docs = async () => {
    await nav('Docs').click();
    await rows('os-files').first().waitFor();
    await rows('os-files').filter({ hasText: 'big.bin' }).click();
  };
  await page.evaluate(() => { localStorage.setItem('opensync.theme', 'light'); });
  await page.reload();
  await docs();
  await shot('light-1280');
  await page.evaluate(() => { localStorage.setItem('opensync.theme', 'dark'); });
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await docs();
    await shot(`dark-${w}`);
  }
}

await browser.close();
await server.close();
peer.kill();
await new Promise((r) => (peer.exitCode !== null ? r() : peer.once('exit', r)));
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
