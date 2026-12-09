import { mkdtempSync, existsSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { makeFixture } from './fixture.mjs';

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
process.exit(done() ? 0 : 1);
