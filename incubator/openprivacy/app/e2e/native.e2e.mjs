import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const win = process.platform === 'win32';
const exe = win ? '.exe' : '';
const target = process.env.CARGO_TARGET_DIR ?? resolve(here, '../../target');
const appBin = process.env.NATIVE_APP ?? resolve(target, `debug/openprivacy-app${exe}`);
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const platform = win ? 'windows' : 'linux';
const { check, assert, done } = harness();

const dir = mkdtempSync(join(tmpdir(), 'openprivacy-native-'));
const data = join(dir, 'data');
const env = { OPENPRIVACY_DATA: data };
if (process.platform === 'linux') {
  const cfg = join(dir, 'config');
  mkdirSync(join(cfg, 'autostart'), { recursive: true });
  writeFileSync(join(cfg, 'autostart', 'fixture-native.desktop'), '[Desktop Entry]\nName=Fixture Native Entry\nExec=/opt/fixture/native\n');
  Object.assign(env, { XDG_CONFIG_HOME: cfg, XDG_CONFIG_DIRS: join(dir, 'xdg'), XDG_DATA_HOME: join(dir, 'share') });
}

const driver = await startDriver({ port: 4512, env });
const s = await openSession(driver, appBin);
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
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const rowCount = () => s.exec("return document.querySelectorAll('.op-itemtable tbody tr[data-id]').length");
const menu = async (top, id) => {
  await s.exec(`const b = [...document.querySelectorAll('.ou-menubar > button')].find((x) => x.innerText.trim() === ${JSON.stringify(top)}); b.dispatchEvent(new MouseEvent('mousedown', { bubbles: true })); return null`);
  await waitFor(`return !!document.querySelector('.ou-menu [data-id="${id}"]')`);
  await s.exec(`document.querySelector('.ou-menu [data-id="${id}"]').click(); return null`);
};

await check('native window starts with Tauri IPC and the read-only statement', async () => {
  await s.find('.op-itemtable', 30000);
  await s.exec("window.__reloading = 1; localStorage.clear(); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await sleep(500);
  await s.find('.op-itemtable tbody tr[data-id]', 30000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const ro = await text('[data-banner="read-only"]');
  assert(ro.includes('changes nothing') && ro.includes('never touches antivirus, firewall, Windows Update'), ro);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('the live inventory of this computer is read through the native commands', async () => {
  const sb = await text('.ou-statusbar');
  if (win) {
    await waitFor("return document.querySelectorAll('.op-itemtable tbody tr[data-id]').length === 14");
    assert(sb.includes('Platform: Windows') && sb.includes('Data: this computer'), sb);
    assert(!(await s.exec("return !!document.querySelector('[data-banner=\"notice\"]')")), 'no Linux notice on Windows');
    await s.exec("document.querySelector('.op-itemtable tr[data-id=\"diagtrack\"]').click(); return null");
    const ins = await text('.op-insp');
    assert(ins.includes('HKLM\\SYSTEM\\CurrentControlSet\\Services\\DiagTrack\\Start'), ins.slice(0, 300));
    const states = await s.exec("return [...document.querySelectorAll('.op-itemtable [data-state]')].map((b) => b.dataset.state)");
    console.log(`     live states: ${states.join(', ')}`);
  } else {
    assert(sb.includes('Platform: Linux'), sb);
    const n = await text('[data-banner="notice"]');
    assert(n.includes('Windows-only inventory; on Linux these checks are not available'), n);
    await s.exec("document.querySelector('.op-itemtable tr[data-id=\"lx_autostart\"]').click(); return null");
    await waitFor("return document.querySelector('.op-entrytable')?.innerText.includes('Fixture Native Entry')");
  }
  if (shots) await s.screenshot(join(shots, `openprivacy-native-${platform}-live.png`));
});

await check('the synthetic Windows example is labelled as fixture data', async () => {
  await s.exec("const e = document.querySelector('.op-data select'); e.value = 'example'; e.dispatchEvent(new Event('change', { bubbles: true })); return null");
  await waitFor("return !!document.querySelector('[data-banner=\"fixture\"]')");
  assert(await rowCount() === 14, 'fourteen items');
  const b = await text('[data-banner="fixture"]');
  assert(b.includes('synthetic Windows 11 example'), b);
  await s.exec("document.querySelector('.op-itemtable tr[data-id=\"startup\"]').click(); return null");
  await waitFor("return document.querySelectorAll('.op-entrytable tbody tr[data-id]').length === 6");
  if (shots) await s.screenshot(join(shots, `openprivacy-native-${platform}-example.png`));
});

await check('changes: disabled on fixture data, the journal opens, and the native service answers', async () => {
  assert(await s.exec("return document.querySelectorAll('[data-act=\"row-change\"]').length") === 3, 'three change buttons');
  assert(await s.exec("return document.querySelectorAll('[data-act=\"row-change\"]:not([disabled])').length") === 0, 'disabled for fixture data');
  await s.exec("document.querySelector('.op-itemtable tr[data-id=\"app_launches\"]').click(); return null");
  await waitFor("return document.querySelector('[data-section=\"change\"] [data-reason]')?.innerText.includes('not on fixture data')");
  await s.exec("window.__opChg = null; window.__TAURI_INTERNALS__.invoke('privacy', { cmd: 'change_plan', args: { lang: 'en', setting: 'language_list' } }).then((v) => { window.__opChg = { ok: v }; }, (e) => { window.__opChg = { err: String(e) }; }); return null");
  await waitFor('return window.__opChg !== null');
  const r = await s.exec('return window.__opChg');
  if (win) {
    assert(r.ok && r.ok.plan_id.startsWith('language_list-') && r.ok.key === 'HKCU\\Control Panel\\International\\User Profile', JSON.stringify(r).slice(0, 300));
    console.log(`     live plan (read only, not applied): current ${r.ok.current_display}, can_apply ${r.ok.can_apply}`);
  } else {
    assert(r.err && r.err.includes('Changes are not available on this system'), JSON.stringify(r));
  }
  await s.exec("document.querySelector('[data-act=\"journal\"]').click(); return null");
  await waitFor("return !!document.querySelector('[data-dialog=\"journal\"] .op-journal-path code')?.innerText");
  const jp = await text('[data-dialog="journal"] .op-journal-path code');
  assert(jp.startsWith(join(data, 'changes')), jp);
  assert((await text('[data-dialog="journal"]')).includes('No changes recorded yet.'), 'empty journal');
  await s.exec("[...document.querySelectorAll('[data-dialog=\"journal\"] footer button')].find((b) => b.innerText.trim() === 'Close').click(); return null");
  await waitFor("return !document.querySelector('dialog[open]')");
});

await check('an HTML report is written into the exports folder', async () => {
  await menu('File', 'export-html');
  await waitFor("return !!document.querySelector('#exp-path')?.value");
  await s.exec("document.querySelector('[data-dialog=\"export\"] footer .ou-primary').click(); return null");
  await waitFor("return !!document.querySelector('.op-export-path')");
  const p = (await text('.op-export-path')).trim();
  assert(p.startsWith(join(data, 'exports')) && existsSync(p), p);
  const html = readFileSync(p, 'utf8');
  assert(html.includes('Fixture data') && html.includes('Startup apps'), 'report content');
  await s.exec("document.querySelector('[data-dialog=\"export\"] footer .ou-primary').click(); return null");
  assert(readdirSync(join(data, 'exports')).length === 1, 'one export');
});

await check('German texts in the native window', async () => {
  await menu('View', 'lang-de');
  await waitFor("return document.querySelector('.ou-statusbar')?.innerText.includes('Plattform: Windows')");
  await waitFor("return document.querySelector('.op-itemtable')?.innerText.includes('Erforderlich (1), durch Richtlinie gesetzt')");
  await menu('Ansicht', 'lang-en');
});

if (shots) await s.screenshot(join(shots, `openprivacy-native-${platform}-webdriver.png`));
if (shots && !win && process.env.DISPLAY) screenGrab(join(shots, 'openprivacy-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
