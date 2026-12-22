import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openbim-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const fixtures = resolve(here, '../../crates/openbim-core/tests/fixtures');
const dir = mkdtempSync(join(tmpdir(), 'openbim-native-'));
const models = join(dir, 'models');
const out = join(dir, 'out');
const data = join(dir, 'data');
mkdirSync(models);
mkdirSync(out);
for (const f of ['architecture.ifc', 'structure.ifc', 'mep.ifc']) copyFileSync(join(fixtures, f), join(models, f));
const project = () => JSON.parse(readFileSync(join(data, 'project.json'), 'utf8'));
const issuesFile = () => JSON.parse(readFileSync(join(data, 'issues.json'), 'utf8'));

const driver = await startDriver({ port: 4558, env: { OPENBIM_DATA: data } });
const s = await openSession(driver, appBin);
const waitFor = async (script, timeout = 30000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) {
      const ui = await s.exec("return [...document.querySelectorAll('dialog[open], .ou-toast, [role=alert], .ou-statusbar, [data-testid=statusbar]')].map((e) => e.innerText.replace(/\\s+/g, ' ').slice(0, 300)).join(' | ')").catch((e) => String(e));
      console.log(`     ui: ${ui}`);
      throw new Error(`timed out: ${script}`);
    }
    await new Promise((r) => setTimeout(r, 200));
  }
};
const waitForReload = async () => {
  const end = Date.now() + 30000;
  while (await s.exec('return window.__reloading === 1').catch(() => true)) {
    if (Date.now() > end) throw new Error('timed out: page reload');
    await new Promise((r) => setTimeout(r, 100));
  }
};
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  const proto = i instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : i instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event(i instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true })); return i.value`);
const click = (css) => s.exec(`const b = document.querySelector(${JSON.stringify(css)}); b.click(); return !!b`);
const clickText = (css, label) => s.exec(`const b = [...document.querySelectorAll(${JSON.stringify(css)})].find((x) => x.innerText.includes(${JSON.stringify(label)})); b.click(); return !!b`);
const toastHas = (x) => waitFor(`return [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(${JSON.stringify(x)}))`);
const noDialog = () => waitFor("return !document.querySelector('dialog[open]') && !document.querySelector('.ob-loading')");

await check('native window starts with Tauri IPC and an empty project', async () => {
  await s.find('.ob-toolbar', 30000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('openbim.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await s.find('.ob-toolbar', 30000);
  await waitFor("return document.querySelector('.ou-statusbar')?.innerText.includes('0 models')");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
  const gl = await s.exec("return document.querySelector('.ob-overlay-empty[role=alert]')?.innerText ?? 'WebGL viewer started'");
  console.log(`     3D view: ${gl.replace(/\s+/g, ' ')}`);
});

await check('three IFC models are federated through the native commands', async () => {
  for (const f of ['architecture.ifc', 'structure.ifc', 'mep.ifc']) {
    await click('[data-testid="add-model"]');
    await s.find('dialog[open]');
    await setValue('[data-testid="add-path"]', join(models, f));
    await click('dialog[open] button[type="submit"]');
    await noDialog();
  }
  await waitFor("return document.querySelectorAll('.ob-trow[data-kind=\"model\"]').length === 3");
  const p = project();
  assert(p.models.map((m) => `${m.name}:${m.discipline}`).join() === 'architecture:architectural,structure:structural,mep:mep_hvac', JSON.stringify(p.models.map((m) => m.name)));
  await waitFor("return /27 elements/.test(document.querySelector('.ou-statusbar').innerText) && document.querySelector('[data-testid=\"sb-elements\"]').innerText.includes('25 visible')");
  console.log(`     status: ${(await text('.ou-statusbar')).replace(/\s+/g, ' ')}`);
});

await check('MEP is aligned to the architecture by its map conversion', async () => {
  await clickText('.ob-trow[data-kind="model"]', 'mep');
  await s.find('[data-testid="model-inspector"]');
  const ref = await s.exec("return [...document.querySelectorAll('[data-testid=\"align-ref\"] option')].find((o) => o.innerText.includes('architecture')).value");
  await setValue('[data-testid="align-ref"]', ref);
  await click('[data-testid="align-btn"]');
  await toastHas('mep aligned');
  const tr = project().models.find((m) => m.name === 'mep').transform;
  assert(Math.abs(tr.tx - 10) < 1e-9 && tr.ty === 0 && tr.rz_deg === 0, JSON.stringify(tr));
});

await check('clash test MEP against architecture and structure finds 5 hard clashes', async () => {
  await click('[role="tab"][data-tab="clashes"]');
  await clickText('.ob-tabbar button', 'New test');
  await s.find('dialog[open]');
  await setValue('dialog[open] input[aria-label="Name"]', 'MEP x building');
  for (const [set, name] of [['set-a', 'mep'], ['set-b', 'architecture'], ['set-b', 'structure']]) {
    await s.exec(`[...document.querySelectorAll('[data-testid="${set}"] label')].find((l) => l.innerText.includes(${JSON.stringify(name)})).querySelector('input').click(); return null`);
  }
  await click('dialog[open] button[type="submit"]');
  await noDialog();
  await click('[data-testid="run-clash"]');
  await waitFor("return document.querySelectorAll('tr[data-clash]').length === 5", 60000);
  const sum = await text('[data-testid="clash-summary"]');
  assert(sum.includes('5 clashes') && sum.includes('1 inside openings ignored'), sum);
  assert(project().clash_tests[0].last.clashes.length === 5, 'saved');
});

await check('an issue is created from a clash and exported as BCF 3.0', async () => {
  await click('tr[data-clash]');
  await s.find('[data-testid="clash-inspector"]');
  await clickText('[data-testid="clash-inspector"] button', 'Create issue');
  await toastHas('Issue created');
  const iss = issuesFile();
  assert(iss.length === 1 && iss[0].topic_type === 'Clash' && iss[0].viewpoints.length === 1, JSON.stringify(iss).slice(0, 300));
  await click('[role="tab"][data-tab="issues"]');
  await clickText('.ob-tabbar button', 'Export BCF');
  await s.find('dialog[open]');
  await setValue('[data-testid="bcf-export-path"]', join(out, 'issues.bcf'));
  await click('dialog[open] button[type="submit"]');
  await toastHas('as BCF 3.0');
  const z = readFileSync(join(out, 'issues.bcf')).toString('latin1');
  assert(z.startsWith('PK') && z.includes('markup.bcf') && z.includes('viewpoint.bcfv'), 'bcf content');
});

await check('quantities are grouped, selected and exported as XLSX', async () => {
  await click('[role="tab"][data-tab="quantities"]');
  await waitFor("return document.querySelector('[data-testid=\"qty-total\"]')?.innerText.includes('27')");
  const row = "[...document.querySelectorAll('table.ob-qty tbody tr[data-i]')].find((x) => x.innerText.includes('Wall'))";
  await waitFor(`const r = ${row}; if (r) return true; const e = document.querySelector('.ob-tablewrap'); e.scrollTop = e.scrollTop + e.clientHeight >= e.scrollHeight ? 0 : e.scrollTop + e.clientHeight / 2; return false`);
  await s.exec(`const r = ${row}; r.scrollIntoView({ block: 'center' }); r.click(); return null`);
  await s.find('[data-testid="qty-inspector"]');
  const t = (await text('[data-testid="qty-inspector"]')).trim();
  assert(t.includes('NetVolume') && t.includes('openings not deducted'), t);
  await click('[data-testid="qty-export"]');
  await s.find('dialog[open]');
  await setValue('[data-testid="table-path"]', join(out, 'quantities.xlsx'));
  await click('dialog[open] button[type="submit"]');
  await toastHas('rows written');
  assert(readFileSync(join(out, 'quantities.xlsx')).subarray(0, 2).toString() === 'PK', 'xlsx');
});

await check('rooms are listed and exported', async () => {
  await click('[role="tab"][data-tab="rooms"]');
  await waitFor("return document.querySelector('table.ob-rooms tr[data-room=\"001\"]')?.innerText.includes('72.96')");
  await s.exec("document.querySelector('table.ob-rooms tr[data-room=\"001\"]').click(); return null");
  await s.find('[data-testid="room-inspector"]');
  await click('[data-testid="room-export"]');
  await s.find('dialog[open]');
  await setValue('[data-testid="table-path"]', join(out, 'rooms.xlsx'));
  await click('dialog[open] button[type="submit"]');
  await waitFor("return !document.querySelector('dialog[open]')");
  assert(readFileSync(join(out, 'rooms.xlsx')).subarray(0, 2).toString() === 'PK', 'xlsx');
});

await check('coordination report is written as HTML, Markdown and JSON', async () => {
  await click('[data-testid="report"]');
  await s.find('dialog[open]');
  await setValue('[data-testid="report-dir"]', join(out, 'report'));
  await click('dialog[open] button[type="submit"]');
  await toastHas('3 files written');
  const json = JSON.parse(readFileSync(join(out, 'report', 'coordination-report.json'), 'utf8'));
  assert(json.issues.length === 1 && existsSync(join(out, 'report', 'coordination-report.html')) && existsSync(join(out, 'report', 'coordination-report.md')), 'report files');
  await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); document.querySelector('tr[data-clash]')?.click(); return null");
  await click('[role="tab"][data-tab="clashes"]');
  if (shots) {
    await s.screenshot(join(shots, `openbim-native-${os}-webdriver.png`));
    if (os === 'linux') { try { screenGrab(join(shots, `openbim-native-${os}-xvfb.png`)); } catch (e) { console.log(`     screen grab skipped: ${e.message}`); } }
  }
});

await s.close();
await driver.stop();
rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
process.exit(done() ? 0 : 1);
