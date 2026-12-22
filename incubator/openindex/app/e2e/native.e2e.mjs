import { appendFileSync, existsSync, mkdirSync, mkdtempSync, rmSync, utimesSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { makeCorpus } from './fixture.mjs';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openindex-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openindex-native-'));
const root = join(dir, 'docs');
makeCorpus(root);
const data = process.env.OPENINDEX_DATA ?? join(dir, 'data');

const driver = await startDriver({ port: 4568, env: { OPENINDEX_DATA: data } });
const s = await openSession(driver, appBin);
const waitFor = async (script, timeout = 60000) => {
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
  const proto = i instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
const clickText = (css, label) => s.exec(`const b = [...document.querySelectorAll(${JSON.stringify(css)})].find((x) => x.innerText.includes(${JSON.stringify(label)})); b?.click(); return !!b`);
const search = async (q) => {
  await s.exec("document.querySelector('input[type=\"search\"]').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); return null");
  await waitFor("return !document.querySelector('.oi-results')");
  await setValue('input[type="search"]', q);
  await s.exec("document.querySelector('.oi-searchform').requestSubmit(); return null");
  await waitFor(`return document.querySelector('.oi-results > li') && document.querySelector('.oi-head-text b')?.innerText.includes('document')`);
};

await check('native window starts with Tauri IPC and an empty index in the given data folder', async () => {
  await s.find('.oi-toolbar', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('openindex.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor("return document.querySelector('.ou-statusbar')?.innerText.includes('0 documents')", 60000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const sb = await text('.ou-statusbar');
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes('Offline: no network use') && sb.includes(data), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('adding a folder indexes it in the background and reports progress', async () => {
  await (await s.find('.oi-toolbar button[aria-label="Add folder"]')).click();
  await s.find('dialog[open][data-dialog="add-folder"]');
  await setValue('[data-testid="folder-path"]', root);
  await (await s.find('dialog[open] footer .ou-primary')).click();
  await waitFor("return !document.querySelector('dialog[open]')");
  await waitFor("return document.querySelector('.ou-statusbar')?.innerText.includes('6 documents')", 120000);
  await s.exec("document.querySelector('.ou-nav button[title=\"Ctrl+5\"]').click(); return null");
  await waitFor("return document.querySelector('.oi-progress-block')?.getAttribute('data-state') === 'finished'");
  assert((await text('[data-count="added"]')) === '6', await text('.oi-progress-block'));
  assert(existsSync(join(data, 'index.sqlite')), 'index file in the data folder');
});

await check('search, citation and preview through the native command', async () => {
  await search('compressor maintenance');
  const first = await text('.oi-results > li');
  assert(first.includes('heat-pump.pdf') && first.includes('page 2'), first);
  await waitFor("return document.querySelector('[data-testid=\"preview-cite\"]')?.innerText === 'page 2'");
  assert((await text('[data-testid="preview-text"] mark')).includes('eighteen months'), await text('[data-testid="preview-text"]'));
  assert(await s.exec("return !document.querySelector('.oi-actions .ou-btn').disabled"), 'open buttons are enabled in the desktop app');
});

await check('ask gives an extract and generation stays off', async () => {
  await s.exec("document.querySelector('.ou-nav button[title=\"Ctrl+2\"]').click(); return null");
  await s.find('.oi-askbar input');
  await setValue('.oi-askbar input', 'How often is the compressor maintenance due?');
  await s.exec("document.querySelector('.oi-askbar').requestSubmit(); return null");
  await waitFor("return document.querySelector('[data-testid=\"extract\"]')?.innerText.includes('eighteen months')");
  assert(await s.exec("return document.querySelector('[data-testid=\"generate\"]').disabled"), 'generation disabled');
  assert(!(await s.exec("return !!document.querySelector('[data-testid=\"generated\"]')")), 'no generated answer');
});

await check('a changed file is picked up by indexing again in the background', async () => {
  appendFileSync(join(root, 'notes/meeting.txt'), '\nAction: order quasarfluff samples.\n');
  utimesSync(join(root, 'notes/meeting.txt'), new Date(), new Date(Date.now() + 5000));
  await s.exec("document.querySelector('.oi-toolbar button[aria-label=\"Index now\"]').click(); return null");
  await waitFor("return [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes('Changed: 1'))", 120000);
  await s.exec("document.querySelector('.ou-nav button[title=\"Ctrl+1\"]').click(); return null");
  await search('quasarfluff');
  assert((await text('.oi-results > li')).includes('meeting.txt'), await text('.oi-results'));
});

await check('removing the folder empties the index', async () => {
  await s.exec("document.querySelector('.ou-nav button[title=\"Ctrl+3\"]').click(); return null");
  await waitFor("return !!document.querySelector('.oi-folders tbody tr')");
  await s.exec("document.querySelector('.oi-folders tbody tr').click(); return null");
  await waitFor(`return [...document.querySelectorAll('.oi-details-body button')].some((b) => b.innerText.includes('Remove from index'))`);
  if (shots) await s.screenshot(join(shots, `openindex-native-${os}-folders.png`));
  await clickText('.oi-details-body button', 'Remove from index');
  await waitFor("return !!document.querySelector('dialog[open] button.ou-danger')");
  await s.exec("document.querySelector('dialog[open] button.ou-danger').click(); return null");
  await waitFor("return document.querySelector('.ou-statusbar')?.innerText.includes('0 documents')");
});

await check('the index can be filled again for the screenshot', async () => {
  await (await s.find('.oi-toolbar button[aria-label="Add folder"]')).click();
  await s.find('dialog[open][data-dialog="add-folder"]');
  await setValue('[data-testid="folder-path"]', root);
  await (await s.find('dialog[open] footer .ou-primary')).click();
  await waitFor("return document.querySelector('.ou-statusbar')?.innerText.includes('6 documents')", 120000);
  await s.exec("document.querySelector('.ou-nav button[title=\"Ctrl+1\"]').click(); return null");
  await search('compressor schedule checklist minutes plan');
  await waitFor("return !!document.querySelector('[data-testid=\"preview-text\"] mark') && document.querySelector('.oi-preview .oi-dhead b')?.innerText === document.querySelector('.oi-results > li .oi-rhead b')?.innerText");
});

await waitFor("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return !document.querySelector('.ou-toast')", 10000).catch(() => undefined);
if (shots) await s.screenshot(join(shots, `openindex-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openindex-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
