import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openocr-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openocr-native-'));
const src = join(dir, 'scans');
const out = join(dir, 'out');
mkdirSync(src);
mkdirSync(out);
const fixtures = resolve(here, '../../crates/openocr-core/tests/fixtures');
copyFileSync(join(fixtures, 'en-sans.png'), join(src, 'en-sans.png'));
const original = readFileSync(join(src, 'en-sans.png'));
const data = join(dir, 'data');

const driver = await startDriver({ port: 4540, env: { OPENOCR_DATA: data, ...(process.env.OPENOCR_TESSERACT ? { OPENOCR_TESSERACT: process.env.OPENOCR_TESSERACT } : {}) } });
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
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  const proto = i instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
let engineFound = false;

await check('native window starts with Tauri IPC and detects the engine', async () => {
  await s.find('.oc-toolbar', 20000);
  await s.exec("localStorage.clear(); localStorage.setItem('openocr.lang', 'en'); window.__old = true; setTimeout(() => location.reload(), 0); return null");
  await waitFor("return !window.__old && document.readyState === 'complete' && !!document.querySelector('.oc-toolbar') && /Tesseract/.test(document.querySelector('[data-testid=\"sb-engine\"]')?.innerText ?? '') && !/Looking/.test(document.querySelector('[data-testid=\"sb-engine\"]').innerText)");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const sb = await text('.ou-statusbar');
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
  assert(sb.includes(data), sb);
  engineFound = !sb.includes('not found');
  if (!engineFound) {
    assert(!!(await text('[data-testid="engine-missing"]')), 'engine banner missing');
    console.log('     Tesseract not installed: the recognition checks below are skipped');
  }
});

await check('a fixture image is imported through the add dialog', async () => {
  await (await s.find('.oc-toolbar button[aria-label="Add documents"]')).click();
  await s.find('dialog[open][data-dialog="add"]');
  await setValue('[data-testid="add-paths"]', join(src, 'en-sans.png'));
  await s.exec(`const q = [...document.querySelectorAll('dialog[open] label.ou-check')].find((l) => l.innerText.includes('Recognise after adding'))?.querySelector('input'); if (q && q.checked) q.click(); return null`);
  await (await s.find('dialog[open] button[type="submit"]')).click();
  await waitFor("return !document.querySelector('dialog[open]') && document.querySelectorAll('.oc-doctable tbody tr').length === 1");
  await waitFor("return document.querySelector('.oc-doctable tbody tr [data-status]')?.getAttribute('data-status') === 'new'");
  await waitFor("return document.querySelector('[data-testid=\"page-no\"]')?.innerText === 'Page 1 of 1' && !!document.querySelector('.oc-sheet img')");
});

if (engineFound) {
  await check('recognition runs in the background worker and shows text and confidence', async () => {
    await (await s.find('.oc-toolbar button[aria-label="Recognise"]')).click();
    await waitFor("return document.querySelector('.oc-doctable tbody tr [data-status]')?.getAttribute('data-status') === 'done'", 120000);
    await waitFor("return (document.querySelector('[data-testid=\"text\"]')?.innerText ?? '').includes('Invoice 2026-0412')", 30000);
    const stats = await text('[data-testid="page-stats"]');
    const m = stats.match(/Page confidence (\d+\.\d)/);
    assert(m && Number(m[1]) > 80, stats);
    const boxes = await s.exec("return document.querySelectorAll('[data-testid=\"overlay\"] polygon').length");
    const words = await s.exec("return document.querySelectorAll('.oc-text .oc-w').length");
    assert(words > 50 && boxes === words, `${words} words, ${boxes} boxes`);
    console.log(`     ${stats.replace(/\s+/g, ' ')}`);
  });

  await check('clicking a word highlights its box', async () => {
    const id = await s.exec("const w = [...document.querySelectorAll('.oc-text .oc-w')].find((x) => x.innerText === 'north'); w.click(); return w.dataset.word");
    await waitFor(`return document.querySelector('polygon[data-word="${id}"]')?.classList.contains('oc-sel')`);
  });

  await check('TXT export through the native command writes the recognised text', async () => {
    await (await s.find('.oc-toolbar button[aria-label="Export"]')).click();
    await s.find('dialog[open][data-dialog="export"]');
    await s.exec("document.querySelector('dialog[open] input[value=\"txt\"]').click(); return null");
    await setValue('[data-testid="export-dir"]', out);
    await (await s.find('dialog[open] footer .ou-primary')).click();
    await waitFor("return !document.querySelector('dialog[open]')");
    const f = readdirSync(out);
    assert(f.length === 1 && f[0] === 'en-sans-ocr.txt', f.join());
    const t = readFileSync(join(out, f[0]), 'utf8');
    assert(t.startsWith('Invoice 2026-0412 for the repair of the north gate.') && t.includes("between 8 and 17 o'clock."), t.slice(0, 120));
  });
}

await check('the source image was not modified', async () => {
  assert(Buffer.compare(readFileSync(join(src, 'en-sans.png')), original) === 0, 'source changed');
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
await waitFor("return !document.querySelector('.ou-toast')", 5000).catch(() => {});
if (shots) await s.screenshot(join(shots, `openocr-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openocr-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
