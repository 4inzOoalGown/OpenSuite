import { mkdtempSync, existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { makeDocs, startFake } from './fakes.mjs';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/opentranslate-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'opentranslate-native-'));
const docs = join(dir, 'docs');
makeDocs(docs);
const data = join(dir, 'data');
const fake = await startFake();

const driver = await startDriver({ port: 4570, env: { OPENTRANSLATE_DATA: data, OPENTRANSLATE_NO_KEYCHAIN: '1', OPENTRANSLATE_TEST_CLOUD_BASE: fake.base } });
process.on('exit', () => { driver.stop(); if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); });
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
const q = (css) => JSON.stringify(css);
const text = (css) => s.exec(`return document.querySelector(${q(css)})?.innerText ?? ''`);
const has = (css, t) => waitFor(`return (document.querySelector(${q(css)})?.innerText ?? '').includes(${JSON.stringify(t)})`);
const setValue = (css, value) => s.exec(`const i = document.querySelector(${q(css)});
  const proto = i instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : i instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event(i instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true })); return i.value`);
const click = (css) => s.exec(`const b = document.querySelector(${q(css)}); b.click(); return !!b`);
const tid = (id) => `[data-testid="${id}"]`;
const nav = (v) => click(`.ou-nav button[data-nav="${v}"]`);
const toast = (t) => waitFor(`return [...document.querySelectorAll('.ou-toast')].some((x) => x.innerText.includes(${JSON.stringify(t)}))`);

await check('native window starts with Tauri IPC and the offline engine', async () => {
  await s.find('.ot-toolbar', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('opentranslate.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor(`return document.querySelector('[data-testid="sb-engine"]')?.innerText.includes('Built-in (offline)')`);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const sb = await text(tid('statusbar'));
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes(data), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('a term is saved and the text translation uses it', async () => {
  await nav('terms');
  await s.find(tid('new-term'));
  await click(tid('new-term'));
  await s.find(tid('term-source'));
  await setValue(tid('term-source'), 'Settings');
  await setValue(tid('term-target'), 'Einstellungen');
  await click(tid('term-save'));
  await toast('Term "Settings" added');
  await nav('translate');
  await s.find(tid('source-text'));
  await setValue(tid('source-text'), 'Settings\n\nOpen the door.');
  await click(tid('translate'));
  await has(tid('result'), 'Einstellungen');
  assert((await text('.ot-tx-out .ot-untr-part')) === 'Open the door.', 'untranslated segment marked');
});

await check('approving an edited segment updates the result and the memory', async () => {
  await s.exec(`document.querySelectorAll('[data-testid="segments"] tbody tr')[1].click(); return null`);
  await s.find(tid('ed-target'));
  await waitFor(`return document.querySelector('[data-testid="ed-source"]')?.innerText.includes('Open the door.')`);
  await setValue(tid('ed-target'), 'Öffne die Tür.');
  await click(tid('approve'));
  await has(tid('result'), 'Öffne die Tür.');
  await has(tid('statusbar'), 'Memory: 1');
});

await check('a document is opened, pre-translated and exported next to the original', async () => {
  await nav('documents');
  await s.find(tid('open-doc'));
  await click(tid('open-doc'));
  await s.find(tid('open-path'));
  await setValue(tid('open-path'), join(docs, 'guide.md'));
  await click(tid('open-doc-ok'));
  await has(tid('doc-name'), 'guide.md');
  await click(tid('pretranslate'));
  await toast('2 of 3 segments translated');
  await waitFor(`return document.querySelectorAll('[data-testid="segments"] tbody tr')[2] !== undefined`);
  await s.exec(`document.querySelectorAll('[data-testid="segments"] tbody tr')[2].click(); return null`);
  await waitFor(`return document.querySelector('[data-testid="ed-source"]')?.innerText.includes('to build')`);
  await setValue(tid('ed-target'), 'Führe ⟦1⟧ aus, um zu bauen.');
  await click(tid('approve'));
  await waitFor(`return document.querySelectorAll('[data-testid="segments"] [data-status="approved"]').length === 1`);
  await click(tid('export'));
  await s.find(tid('export-path'));
  const target = join(docs, 'guide.de.md');
  assert((await s.exec(`return document.querySelector('[data-testid="export-path"]').value`)) === target, 'suggested path');
  await click(tid('export-ok'));
  await toast('Saved');
  const end = Date.now() + 10000;
  while (!existsSync(target) && Date.now() < end) await new Promise((r) => setTimeout(r, 100));
  assert(readFileSync(target, 'utf8') === '# Einstellungen\n\nÖffne die Tür.\n\nFühre `make install` aus, um zu bauen.\n', readFileSync(target, 'utf8'));
});

await check('a local command engine runs without a shell', async () => {
  await nav('engines');
  await s.find('tr[data-engine="command"]');
  await click('tr[data-engine="command"]');
  await s.find(tid('cmd-program'));
  await setValue(tid('cmd-program'), process.execPath);
  await setValue(tid('cmd-args'), `${join(here, 'fake-mt.mjs')}\n{src}\n{tgt}`);
  await click(tid('cmd-save'));
  await has(tid('engine-state'), 'Ready');
  await setValue(tid('engine'), 'command');
  await nav('translate');
  await s.find(tid('source-text'));
  await setValue(tid('source-text'), 'Good morning.');
  await click(tid('translate'));
  await has(tid('result'), 'CMD[en>de:Good morning.]');
});

await check('DeepL is sent only after the key consent and the per-request confirmation', async () => {
  await nav('engines');
  await s.find('tr[data-engine="deepl"]');
  if (!(await text('tr[data-engine="deepl"]')).includes('127.0.0.1')) {
    console.log('     skipped: this build ignores the loopback test address for online engines (release build), so nothing is sent');
    return;
  }
  await click('tr[data-engine="deepl"]');
  await has(tid('engine-state'), 'Off');
  await click(tid('cloud-enable'));
  await has(tid('engine-state'), 'No API key saved');
  await setValue(tid('api-key'), 'synthetic-key:fx');
  await click(tid('save-key'));
  await s.find('dialog[open][data-dialog="plaintext"]');
  await click('dialog[open] [data-testid="ask-ok"]');
  await has(tid('engine-state'), 'Ready');
  await setValue(tid('engine'), 'deepl');
  await nav('translate');
  await s.find(tid('source-text'));
  await setValue(tid('source-text'), 'Good night.');
  const before = fake.log.length;
  await click(tid('translate'));
  await s.find('dialog[open][data-dialog="cloud-notice"]');
  assert(fake.log.length === before, 'nothing sent before confirmation');
  await click('dialog[open] [data-testid="ask-ok"]');
  await has(tid('result'), 'DL[Good night.]');
  const r = fake.log.at(-1);
  assert(r.path === '/v2/translate' && r.auth === 'DeepL-Auth-Key synthetic-key:fx', JSON.stringify(r));
  await setValue(tid('engine'), 'builtin');
  await has(tid('sb-engine'), 'Built-in');
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
await nav('documents');
await s.find(tid('docs'));
await waitFor(`return [...document.querySelectorAll('[data-testid="docs"] tbody tr')].some((r) => r.innerText.includes('guide.md'))`);
await s.exec(`[...document.querySelectorAll('[data-testid="docs"] tbody tr')].find((r) => r.innerText.includes('guide.md'))?.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); return null`);
await s.find(tid('segments'));
await waitFor("const e = document.querySelector('.ot-editor'); return !!e && !e.innerText.includes('Loading')");
if (shots) await s.screenshot(join(shots, `opentranslate-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'opentranslate-native-linux-xvfb.png'));
await s.close();
driver.stop();
await fake.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
