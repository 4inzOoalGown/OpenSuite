import { mkdtempSync, existsSync, mkdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { makeFixture } from './fixture.mjs';
import { controlledCatalogue } from './controlled.mjs';

const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const target = resolve(here, '../../target/debug');
const exe = (n) => join(target, n + (process.platform === 'win32' ? '.exe' : ''));
const appBin = process.env.NATIVE_APP ?? process.env.OPENHUB_APP ?? exe('openhub-app');
const cli = process.env.OPENHUB_BIN ?? exe('openhub');
for (const f of [appBin, cli]) if (!existsSync(f)) throw new Error(`missing ${f}: run "npx tauri build --debug --no-bundle" and "cargo build"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openhub-native-'));
const fx = makeFixture(dir, cli);
const driver = await startDriver({ port: Number(process.env.WEBDRIVER_PORT ?? 4522), env: { OPENHUB_HOME: join(dir, 'hub') } });
const s = await openSession(driver, appBin);
const { check, assert, done } = harness();
const row = (name) => s.findText('.hub-table tbody td', name);

await check('native window renders the setup screen', async () => {
  await s.find('.hub-setup');
  const ua = await s.exec('return navigator.userAgent');
  console.log(`     webview: ${ua}`);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
});

await check('setup through real Tauri IPC verifies the catalogue', async () => {
  await (await s.find('#s-src')).type(fx.source);
  await (await s.find('#s-key-0')).type(fx.publicKey);
  await (await s.find('.hub-setup button.ou-primary')).click();
  await s.find('.hub-st-ok', 20000);
  assert(await s.count('.hub-table tbody tr') === 5, 'five apps listed');
});

await check('install shows native progress events and writes files', async () => {
  await (await row('OpenSearch')).click();
  await (await s.findText('.hub-details button', 'Install')).click();
  await s.findText('.ou-toast', 'OpenSearch 0.3.0 installed', 30000);
  assert(existsSync(join(dir, 'hub/apps/opensearch/0.3.0/bin/run.sh')), 'files on disk');
});

if (shots) await s.screenshot(join(shots, `openhub-native-${process.platform === 'win32' ? 'windows' : 'linux'}-webdriver.png`));

await check('start runs the installed program through the native launcher', async () => {
  await (await s.findText('.hub-details button', 'Start')).click();
  const t = await s.findText('.ou-toast', process.platform === 'win32' ? 'could not start' : 'ran and ended right away', 10000);
  console.log(`     launch result: ${(await t.text()).replace(/\s+/g, ' ')}`);
  await (await s.findText('nav button', 'History')).click();
  await s.find('.ou-table tbody tr').catch(() => null);
  const hist = await s.exec("return document.querySelector('main')?.innerText ?? document.body.innerText");
  assert(/Started/.test(hist), hist.slice(0, 400));
  if (process.platform === 'win32') assert(/Error/.test(hist), 'failed start recorded as an error');
});

await check('switch to a TUF test repository through real Tauri IPC', async () => {
  const tuf = fx.tuf();
  await (await s.findText('nav button', 'Settings')).click();
  await (await s.find('#tuf-src')).type(tuf.source);
  await (await s.find('.hub-switch button.ou-primary')).click();
  await (await s.findText('dialog[open] button', 'Switch')).click();
  await s.findText('.ou-toast', 'Update metadata now comes from the TUF repository', 30000);
  assert(await s.count('.hub-roles tbody tr') === 4, 'four TUF roles listed');
  const bar = await s.exec("return document.querySelector('.ou-statusbar').innerText");
  assert(bar.includes('TUF root 1'), bar);
  if (shots) await s.screenshot(join(shots, `openhub-native-${process.platform === 'win32' ? 'windows' : 'linux'}-tuf.png`));
});

if (shots && process.env.DISPLAY && process.platform === 'linux') screenGrab(join(shots, 'openhub-native-linux-xvfb.png'));

await s.close();
driver.stop();

const ctl = controlledCatalogue(cli, dir);
await ctl.serve();
const hub2 = join(dir, 'hub2');
ctl.initHub(hub2);
ctl.cli(hub2, ['install', 'sample-notes', '--version', '1.0.0', '--yes']);
const port2 = Number(process.env.WEBDRIVER_PORT ?? 4522) + 2;
const driver2 = await startDriver({ port: port2, env: { OPENHUB_HOME: hub2 } });
const s2 = await openSession(driver2, appBin);
const text = (sel) => s2.exec(`return document.querySelector(${JSON.stringify(sel)})?.innerText ?? ''`);
const clickRow = async (name) => (await s2.findText('.hub-table tbody td', name)).click();
const qState = (name) => s2.exec(`return [...document.querySelectorAll('.hub-queue-table tbody tr')].find((r) => r.innerText.includes(${JSON.stringify(name)}))?.dataset.state ?? ''`);
const waitFor = async (fn, what, ms = 30000) => { const end = Date.now() + ms; while (!(await fn())) { if (Date.now() > end) throw new Error(`timed out: ${what}`); await new Promise((r) => setTimeout(r, 200)); } };

await check('controlled catalogue over HTTPS: installed list and update badge', async () => {
  await s2.find('.hub-table', 30000);
  await (await s2.findText('nav button', 'Installed')).click();
  await waitFor(async () => (await s2.count('.hub-table tbody tr')) === 1, 'one installed app');
  assert((await text('.hub-table tbody tr')).includes('Sample Notes'), await text('.hub-table tbody tr'));
  await s2.find('.hub-table tbody .hub-update-badge');
  await clickRow('Sample Notes');
  assert((await text('.hub-update-line')).includes('Update available: 1.0.0 → 1.1.0'), JSON.stringify(await text('.hub-update-line')));
  assert((await s2.count('.hub-trust-item')) === 3, 'three trust items');
  const ext = await text('.hub-external');
  if (process.platform === 'win32') assert(/Windows uninstall list|No matching/.test(ext), ext);
  else assert(ext.includes('not available'), ext);
  if (shots) await s2.screenshot(join(shots, `openhub-native-${process.platform === 'win32' ? 'windows' : 'linux'}-installed.png`));
});

await check('download queue through Tauri IPC: cancel a waiting item, run the rest, failure has a code', async () => {
  await (await s2.findText('nav button', 'Downloads')).click();
  await (await s2.find('.hub-q-pause')).click();
  await s2.find('.hub-queue-paused');
  await (await s2.findText('nav button', 'All applications')).click();
  for (const n of ['Sample Tools', 'Sample Tampered']) {
    await clickRow(n);
    await (await s2.find('.hub-details .hub-queue-btn')).click();
    await s2.findText('.ou-toast', `${n}`, 15000);
  }
  await (await s2.findText('nav button', 'Downloads')).click();
  await waitFor(async () => (await qState('Sample Tools')) === 'queued' && (await qState('Sample Tampered')) === 'queued', 'two queued');
  await s2.exec(`[...document.querySelectorAll('.hub-queue-table tbody tr')].find((r) => r.innerText.includes('Sample Tools')).querySelector('button').click()`);
  await waitFor(async () => (await qState('Sample Tools')) === 'cancelled', 'cancelled');
  await (await s2.find('.hub-q-start')).click();
  await waitFor(async () => (await qState('Sample Tampered')) === 'failed', 'tampered failed');
  const row = await s2.exec(`return [...document.querySelectorAll('.hub-queue-table tbody tr')].find((r) => r.innerText.includes('Sample Tampered')).innerText`);
  assert(row.includes('OH-INTEGRITY'), row);
  assert(!existsSync(join(hub2, 'apps/sample-tampered')), 'tampered package not installed');
  assert(!existsSync(join(hub2, 'apps/sample-tools')), 'cancelled package not installed');
  if (shots) await s2.screenshot(join(shots, `openhub-native-${process.platform === 'win32' ? 'windows' : 'linux'}-queue.png`));
});

await check('offline label when the source goes away', async () => {
  await ctl.stop();
  await (await s2.findText('nav button', 'All applications')).click();
  await (await s2.findText('.ou-toolbar button', 'Refresh')).click();
  await s2.find('.hub-fresh-offline', 30000);
  assert((await text('.hub-st-fresh')).startsWith('offline · verified'), await text('.hub-st-fresh'));
  assert((await s2.count('.hub-table tbody tr')) === 5, 'last verified catalogue still listed');
  if (shots) await s2.screenshot(join(shots, `openhub-native-${process.platform === 'win32' ? 'windows' : 'linux'}-offline.png`));
});

await s2.close();
driver2.stop();
await ctl.stop();
const ok = done();
if (!process.env.KEEP) try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 }); } catch (e) { console.log(`     temp folder kept: ${e.message}`); }
process.exit(ok ? 0 : 1);
