import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { pdfText, seed } from './fixture.mjs';

const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const win = process.platform === 'win32';
const exe = win ? '.exe' : '';
const target = process.env.CARGO_TARGET_DIR ?? resolve(here, '../../target');
const appBin = process.env.NATIVE_APP ?? resolve(target, `debug/opengarage-app${exe}`);
const cliBin = process.env.OPENGARAGE_BIN ?? resolve(target, `debug/opengarage${exe}`);
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
if (!existsSync(cliBin)) throw new Error(`missing ${cliBin}: run "cargo build -p opengarage-cli"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const platform = win ? 'windows' : 'linux';
const { check, assert, done } = harness();

const dir = mkdtempSync(join(tmpdir(), 'opengarage-native-'));
const data = join(dir, 'data');
seed(cliBin, data, dir);
const ipc = (cmd, args = {}) => JSON.parse(spawnSync(cliBin, ['--data', data, 'ipc', cmd, JSON.stringify(args)], { encoding: 'utf8' }).stdout);
const doc = join(dir, 'tyre-invoice.pdf');
writeFileSync(doc, '%PDF-1.4\n% synthetic test document\nTyre invoice CHF 640.00\n%%EOF\n');
const docHash = createHash('sha256').update(readFileSync(doc)).digest('hex');

const driver = await startDriver({ port: 4504, env: { OPENGARAGE_DATA: data } });
let s = await openSession(driver, appBin);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const waitFor = async (script, timeout = 30000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) {
      const ui = await s.exec("return [...document.querySelectorAll('dialog[open], .ou-toast, [role=alert], .ou-statusbar, [data-testid=statusbar]')].map((e) => e.innerText.replace(/\\s+/g, ' ').slice(0, 300)).join(' | ')").catch((e) => String(e));
      console.log(`     ui: ${ui}`);
      throw new Error(`timed out: ${script}`);
    }
    await sleep(200);
  }
};
const waitForReload = async () => {
  const end = Date.now() + 30000;
  while (await s.exec('return window.__reloading === 1').catch(() => true)) {
    if (Date.now() > end) throw new Error('timed out: page reload');
    await new Promise((r) => setTimeout(r, 100));
  }
};
const click = (css) => s.exec(`const e = document.querySelector(${JSON.stringify(css)}); if (!e) throw new Error('missing ${css.replace(/'/g, '')}'); e.click(); return null`);
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const rowCount = () => s.exec("return document.querySelectorAll('.og-tablewrap table.og-table tbody tr[data-id]').length");
const fill = async (css, value) => { const e = await s.find(css); await e.clear(); await e.type(value); };
const vehicle = (name) => s.exec(`[...document.querySelectorAll('.og-nav button[data-vehicle]')].find((b) => b.innerText.includes(${JSON.stringify(name)})).click(); return null`);
const menu = async (top, id) => {
  await s.exec(`const b = [...document.querySelectorAll('.ou-menubar > button')].find((x) => x.innerText.trim() === ${JSON.stringify(top)}); b.dispatchEvent(new MouseEvent('mousedown', { bubbles: true })); return null`);
  await waitFor(`return !!document.querySelector('.ou-menu [data-id="${id}"]')`);
  await click(`.ou-menu [data-id="${id}"]`);
};

await check('native window starts with Tauri IPC and lists the seeded vehicles', async () => {
  await s.find('.og-nav button[data-vehicle]', 30000);
  await s.exec("window.__reloading = 1; localStorage.clear(); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await sleep(500);
  await s.find('.og-nav button[data-vehicle]', 30000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const nav = await text('.og-nav');
  assert(nav.includes('VW Golf Variant') && nav.includes('Honda Africa Twin') && nav.includes('Renault Zoe'), nav);
  const sb = await text('.ou-statusbar');
  assert(sb.includes(data), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('a vehicle and a fuel entry are saved through the native commands', async () => {
  await click('[data-act="new-vehicle"]');
  await s.find('[data-dialog="vehicle"] #veh-name');
  await fill('#veh-name', 'Native Test');
  await fill('#veh-plate', 'BE 12 345');
  await fill('#veh-purchase_date', '01/06/2025');
  await fill('#veh-purchase_km', '1000');
  await click('[data-dialog="vehicle"] footer button.ou-primary');
  await waitFor("return [...document.querySelectorAll('.og-nav button[data-vehicle]')].some((b) => b.innerText.includes('Native Test'))");
  await click('button[data-tab="fuel"]');
  await click('[data-act="new-entry"]');
  await s.find('[data-dialog="record"] #fld-km');
  await fill('#fld-date', '01/07/2025');
  await fill('#fld-km', '1500');
  await fill('#fld-quantity', '42.5');
  await fill('#fld-amount', '80.10');
  await click('[data-dialog="record"] footer button.ou-primary');
  await waitFor(`return document.querySelectorAll('.og-tablewrap table.og-table tbody tr[data-id]').length === 1`);
  const list = ipc('vehicles').ok;
  const v = list.find((x) => x.vehicle.name === 'Native Test');
  assert(v, JSON.stringify(list).slice(0, 200));
  const fuel = ipc('list', { kind: 'fuel', vehicle_id: v.vehicle.id }).ok;
  assert(fuel.length === 1 && fuel[0].quantity === 42500 && fuel[0].amount === 8010 && fuel[0].km === 1500, JSON.stringify(fuel));
});

await check('an odometer value lower than an earlier one is refused by the core', async () => {
  await click('[data-act="new-entry"]');
  await s.find('[data-dialog="record"] #fld-km');
  await fill('#fld-date', '02/07/2025');
  await fill('#fld-km', '1200');
  await fill('#fld-quantity', '10');
  await click('[data-dialog="record"] footer button.ou-primary');
  await waitFor("return !!document.querySelector('[data-dialog=\"record\"] [role=\"alert\"]')");
  const m = await text('[data-dialog="record"] [role="alert"]');
  assert(m.includes('1,200 km on 02/07/2025 is lower than 1,500 km on 01/07/2025'), m);
  await s.exec("[...document.querySelectorAll('[data-dialog=\"record\"] footer button')].find((b) => b.innerText === 'Cancel').click(); return null");
});

await check('a document is copied into the data folder with its SHA-256', async () => {
  await click('button[data-tab="documents"]');
  await click('[data-act="new-entry"]');
  await s.find('[data-dialog="document"] #doc-path');
  await fill('#doc-path', doc);
  await fill('#doc-name', 'Tyre invoice');
  await click('[data-dialog="document"] footer button.ou-primary');
  await waitFor("return document.querySelector('.og-tablewrap')?.innerText.includes('Verified')");
  const stored = join(data, 'attachments', docHash.slice(0, 2), `${docHash}.pdf`);
  assert(existsSync(stored), stored);
  assert(createHash('sha256').update(readFileSync(stored)).digest('hex') === docHash, 'hash of the stored copy');
});

await check('the HTML report is written into the exports folder', async () => {
  await menu('Export', 'export-report');
  await waitFor("return !!document.querySelector('[data-dialog=\"export\"] .og-export-path')");
  const p = (await text('[data-dialog="export"] .og-export-path')).trim();
  assert(p.startsWith(join(data, 'exports')) && existsSync(p), p);
  const html = readFileSync(p, 'utf8');
  assert(html.includes('Native Test') && html.includes('Tyre invoice') && html.includes('42.50'), 'report content');
  await click('[data-dialog="export"] footer button.ou-primary');
});

await check('data persists after the app is restarted', async () => {
  await s.close();
  s = await openSession(driver, appBin);
  await s.find('.og-nav button[data-vehicle]', 30000);
  await vehicle('Native Test');
  await click('button[data-tab="fuel"]');
  await waitFor('return document.querySelectorAll(\'.og-tablewrap table.og-table tbody tr[data-id]\').length === 1');
  const row = await text('.og-tablewrap table.og-table tbody tr[data-id]');
  assert(row.includes('01/07/2025') && row.includes('1,500 km') && row.includes('42.50 l') && row.includes('CHF 80.10'), row);
  await click('button[data-tab="documents"]');
  await waitFor("return document.querySelector('.og-tablewrap')?.innerText.includes('Tyre invoice')");
  assert(await rowCount() === 1, 'one document');
});

await check('analysis and reminders render from real data in the native window', async () => {
  await vehicle('VW Golf Variant');
  await click('button[data-tab="analysis"]');
  await waitFor("return document.querySelectorAll('.og-analysis svg.ou-chart').length >= 2");
  if (shots) await s.screenshot(join(shots, `opengarage-native-${platform}-analysis.png`));
  await click('button[data-tab="maintenance"]');
  await waitFor("return document.querySelectorAll('.og-tablewrap table.og-table tbody tr[data-id]').length === 5");
  const t = await text('.og-tablewrap');
  assert(t.includes('Timing belt') && t.includes('Overdue'), t.slice(0, 300));
});

const golfId = () => ipc('vehicles').ok.find((v) => v.vehicle.name === 'VW Golf Variant').vehicle.id;

await check('an overdue reminder is marked done in one step and the service is stored', async () => {
  const belt = ipc('list', { kind: 'item', vehicle_id: golfId() }).ok.find((i) => i.name === 'Timing belt');
  await s.exec(`document.querySelector('.og-tablewrap tr[data-id="${belt.id}"]').click(); return null`);
  await waitFor("return !!document.querySelector('.og-inspector [data-act=\"done\"]')");
  await click('.og-inspector [data-act="done"]');
  await s.find('[data-dialog="done"] #done-km');
  await fill('#done-date', '05/12/2026');
  await fill('#done-km', '81950');
  await fill('#done-workshop', 'Garage Native');
  await click('[data-dialog="done"] footer button.ou-primary');
  await waitFor(`return !document.querySelector('[data-dialog="done"]')`);
  await waitFor(`return document.querySelector('.og-tablewrap tr[data-id="${belt.id}"]')?.innerText.includes('OK')`);
  const svc = ipc('list', { kind: 'service', vehicle_id: golfId() }).ok.filter((x) => x.workshop === 'Garage Native');
  assert(svc.length === 1 && svc[0].items.includes(belt.id) && svc[0].km === 81950 && svc[0].date === '2026-12-05', JSON.stringify(svc));
  const h = ipc('item_history', { item_id: belt.id, today: '2026-12-10' }).ok;
  assert(h.entries[0].type === 'done' && h.entries[0].from_reminder === true && h.reminder.status === 'ok', JSON.stringify(h.entries[0]));
});

await check('a PDF report is written into the exports folder and parses', async () => {
  await menu('Export', 'export-pdf');
  await s.find('[data-dialog="pdf"] [data-preset="all"]');
  await click('[data-dialog="pdf"] [data-preset="all"]');
  await click('[data-dialog="pdf"] footer button.ou-primary');
  await waitFor("return !!document.querySelector('[data-dialog=\"export\"] .og-export-path')");
  const p = (await text('[data-dialog="export"] .og-export-path')).trim();
  assert(p.startsWith(join(data, 'exports')) && p.endsWith('.pdf') && existsSync(p), p);
  const buf = readFileSync(p);
  const txt = pdfText(buf);
  assert(buf.subarray(0, 5).toString() === '%PDF-' && txt.includes('Vehicle report – VW Golf Variant') && txt.includes('05/12/2026\nService\n81,950 km\nTiming belt') && txt.includes('Insurance policy 2026 (expires)'), txt.slice(-1200));
  await click('[data-dialog="export"] footer button.ou-primary');
});

await check('a backup is verified right after it is written and recorded as the last verified one', async () => {
  const zip = join(dir, 'native-backup.zip');
  await menu('File', 'backup');
  await s.find('[data-dialog="backup"] #bk-path');
  await fill('#bk-path', zip);
  assert(await s.exec("return document.querySelector('[data-dialog=\"backup\"] input[name=\"verify\"]').checked"), 'verify is on by default');
  await click('[data-dialog="backup"] footer button.ou-primary');
  await waitFor("return !!document.querySelector('[data-dialog=\"backup\"] [data-testid=\"verification\"]')", 60000);
  const steps = await s.exec("return [...document.querySelectorAll('[data-dialog=\"backup\"] tr[data-step]')].map((r) => r.dataset.step + ':' + r.dataset.status).join(' ')");
  assert(steps === 'archive:ok manifest:ok entries:ok files:ok database:ok counts:ok documents:ok', steps);
  if (shots) await s.screenshot(join(shots, `opengarage-native-${platform}-backup-verified.png`));
  await click('[data-dialog="backup"] footer button.ou-primary');
  const st = ipc('settings').ok;
  assert(st.last_verified_backup?.path === zip && existsSync(zip), JSON.stringify(st));
});

if (shots) await s.screenshot(join(shots, `opengarage-native-${platform}-webdriver.png`));
if (shots && !win && process.env.DISPLAY) screenGrab(join(shots, 'opengarage-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
