import { mkdtempSync, existsSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as sleep } from 'node:timers/promises';

const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? process.env.OPENMONITOR_APP ?? resolve(here, '../../target/debug/openmonitor-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();

const dir = mkdtempSync(join(tmpdir(), 'openmonitor-native-'));
const driver = await startDriver({ env: { OPENMONITOR_DATA: dir } });
const s = await openSession(driver, appBin);
const samples = () => s.exec("return Number((document.querySelector('.ou-statusbar').innerText.match(/([\\d,'’]+) samples/) || [0, '0'])[1].replace(/\\D/g, ''))");

await check('native window samples through Tauri IPC and draws the charts', async () => {
  await s.find('.ou-statusbar', 20000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  await (await s.find('nav button[data-view="overview"]')).click();
  for (let i = 0; i < 60 && (await samples()) < 4; i++) await sleep(250);
  assert((await samples()) >= 4, `samples ${await samples()}`);
  const line = () => s.exec("return document.querySelector('section[aria-labelledby=\"cpu-t\"] path.om-line')?.getAttribute('d') ?? ''");
  let d = await line();
  for (let i = 0; i < 40 && d.split('L').length < 3; i++) { await sleep(250); d = await line(); }
  assert(d.split('L').length >= 3, `cpu line ${d}`);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

if (shots) await s.screenshot(join(shots, `openmonitor-native-${process.platform === 'win32' ? 'windows' : 'linux'}-webdriver.png`));

await check('processes view lists real processes', async () => {
  await (await s.find('nav button[data-view="processes"]')).click();
  await s.find('table[aria-label="Processes"] tbody tr:not(.om-spacer)', 15000);
  await (await s.find('input[aria-label="Filter by name"]')).type('openmonitor');
  await s.findText('table[aria-label="Processes"] tbody tr:not(.om-spacer)', 'openmonitor', 15000).catch(() => undefined);
  const names = await s.exec("return [...document.querySelectorAll('table[aria-label=\"Processes\"] tbody tr:not(.om-spacer)')].map(e => e.innerText.replace(/\\s+/g, ' '))");
  assert(names.some((n) => /openmonitor/i.test(n)), `own process missing: ${names.slice(0, 15).join(', ')}`);
});

if (shots && process.env.DISPLAY) screenGrab(join(shots, 'openmonitor-native-linux-xvfb.png'));

await s.close();
driver.stop();
process.exit(done() ? 0 : 1);
