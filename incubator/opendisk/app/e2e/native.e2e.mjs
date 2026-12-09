import { mkdtempSync, existsSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { makeFixture } from './fixture.mjs';

const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? process.env.OPENDISK_APP ?? resolve(here, '../../target/debug/opendisk-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();

const dir = mkdtempSync(join(tmpdir(), 'opendisk-native-'));
const os = process.platform === 'win32' ? 'windows' : 'linux';

if (process.platform === 'linux') {
  const sys = makeFixture(dir);
  const driver = await startDriver({ env: { OPENDISK_DATA: join(dir, 'data'), OPENDISK_FIXTURE: sys } });
  const s = await openSession(driver, appBin);
  await check('native window lists the fixture drives through Tauri IPC', async () => {
    await s.find('.od-drive', 20000);
    assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
    const names = await s.exec("return [...document.querySelectorAll('.od-drive')].map(e => e.innerText)");
    assert(names.length === 3 && names[0].includes('Fixture NVMe SSD 1TB'), names.join(' | '));
    console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
  });
  await check('health tab shows the reported NVMe values', async () => {
    await (await s.findText('.ou-tabs [role="tab"]', 'Health')).click();
    const t = await s.exec("return document.querySelector('.od-health').innerText");
    assert(t.includes('6,321 h') && t.includes('15.30 TB'), t.slice(0, 300));
  });
  console.log('     tab: ' + await s.exec("return document.querySelector('[role=tab][aria-selected=true]').innerText + ' busy=' + !!document.querySelector('.od-spin')"));
  if (shots) await s.screenshot(join(shots, `opendisk-native-${process.platform === 'win32' ? 'windows' : 'linux'}-webdriver.png`));
  if (shots && process.env.DISPLAY) screenGrab(join(shots, 'opendisk-native-linux-xvfb.png'));
  await s.close();
  driver.stop();
}

{
  const driver = await startDriver({ port: 4446, env: { OPENDISK_DATA: join(dir, 'data-real') } });
  const s = await openSession(driver, appBin);
  await check('real system: starts read-only and reports what this machine exposes', async () => {
    await s.find('.ou-statusbar', 20000);
    await s.exec("return null");
    for (let i = 0; i < 50; i++) {
      if (await s.count('.od-drive') || await s.count('.ou-empty')) break;
      await new Promise((r) => setTimeout(r, 200));
    }
    const drives = await s.exec("return [...document.querySelectorAll('.od-drive')].map(e => e.innerText.replace(/\\s+/g, ' '))");
    const status = await s.exec("return document.querySelector('.ou-statusbar').innerText.replace(/\\s+/g, ' ')");
    console.log(`     drives: ${drives.join(' | ') || 'none'}`);
    console.log(`     status: ${status}`);
    assert(!status.includes('Fixture'), 'no fixture in use');
    if (process.platform === 'win32') assert(drives.length > 0, 'Windows reports at least one drive');
  });
  if (shots) await s.screenshot(join(shots, `opendisk-native-${os}-system.png`));
  await s.close();
  driver.stop();
}

process.exit(done() ? 0 : 1);
