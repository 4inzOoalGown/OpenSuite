import { mkdtempSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { partsCsv, PARTS } from './fixture.mjs';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openparts-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openparts-native-'));
const out = join(dir, 'out');
mkdirSync(out);
const data = process.env.OPENPARTS_DATA ?? join(dir, 'data');

const driver = await startDriver({ port: 4506, env: { OPENPARTS_DATA: data } });
const s = await openSession(driver, appBin);
const diag = () => s.exec("return JSON.stringify({ msgs: [...document.querySelectorAll('.ou-toast, [role=alert], .ou-error, [class*=summary], [class*=error]')].map((e) => e.innerText.slice(0, 300)), inputs: [...document.querySelectorAll('input')].filter((i) => i.value).map((i) => `${i.getAttribute('aria-label') ?? i.id}=${i.value}`) })").catch((e) => String(e));
const waitFor = async (script, timeout = 30000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) { console.log(`     ui: ${await diag()}`); throw new Error(`timed out: ${script}`); }
    await new Promise((r) => setTimeout(r, 200));
  }
};
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const button = (scope, label) => s.findText(`${scope} button`, label);
const pasteValue = (css, value) => s.exec(`const e = document.querySelector(${JSON.stringify(css)}); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(e, ${JSON.stringify(value)}); e.dispatchEvent(new Event('input', { bubbles: true })); return e.value`);
const fill = async (css, value) => {
  const want = value.replace(/[\uE000-\uF8FF]/g, '');
  for (let i = 1; ; i++) {
    const e = await s.find(css);
    await e.clear();
    await e.type(value);
    if (want !== value) return;
    const got = await s.exec(`return document.querySelector(${JSON.stringify(css)})?.value ?? null`);
    if (got === null || got === want) return;
    console.log(`     typing into ${css} gave ${JSON.stringify(got)} (attempt ${i})`);
    if (i === 2) {
      const pasted = await pasteValue(css, want);
      if (pasted !== want) throw new Error(`could not enter ${JSON.stringify(want)} into ${css}`);
      console.log(`     entered the value as a paste (input event) instead`);
      return;
    }
  }
};

await check('native window starts with Tauri IPC and an empty database in OPENPARTS_DATA', async () => {
  await s.find('.op-toolbar', 20000);
  await s.exec('localStorage.clear(); location.reload(); return null');
  await new Promise((r) => setTimeout(r, 500));
  await s.find('.ou-empty', 20000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  await waitFor("return document.querySelector('.op-sb-check')?.innerText.includes('passed')");
  const sb = await text('.ou-statusbar');
  assert(sb.includes(join(data, 'openparts.sqlite')) && sb.includes('0 articles'), sb);
  assert(existsSync(join(data, 'openparts.sqlite')), 'database file created');
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('CSV import through the native command: bad rows block, good file imports', async () => {
  await (await s.find('.op-toolbar button[aria-label="Import"]')).click();
  await s.find('dialog[open][data-dialog="import"]');
  await fill('[data-testid="import-path"]', partsCsv(dir, { broken: true }));
  await (await button('dialog[open]', 'Check file')).click();
  await waitFor("return document.querySelector('.op-import-summary')?.innerText.includes('4 problems')");
  assert(await s.count('.op-preview tbody tr.op-bad-row') === 4, 'four bad rows');
  assert(await s.exec("return document.querySelector('dialog[open] footer .ou-primary').disabled"), 'import disabled');
  await fill('[data-testid="import-path"]', partsCsv(dir));
  await (await button('dialog[open]', 'Check file')).click();
  await waitFor("return document.querySelector('.op-import-summary')?.innerText.includes('Ready')");
  await (await button('dialog[open] footer', `Import ${PARTS.length} rows`)).click();
  await waitFor(`return document.querySelectorAll('.op-articles tbody tr').length === ${PARTS.length}`);
  const sb = await text('.ou-statusbar');
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes(`${PARTS.length} articles`) && sb.includes('7 below minimum'), sb);
});

await check('search plus Enter opens an article; an issue beyond stock is refused', async () => {
  await fill('input[aria-label="Search or scan"]', 'B-1002\uE007');
  await waitFor("return document.querySelector('.op-dhead')?.innerText.includes('B-1002')");
  await (await button('.op-details .op-actions', 'Issue')).click();
  await s.find('dialog[open][data-dialog="move"]');
  await fill('dialog[open] input[aria-label="Quantity"]', '3');
  await (await button('dialog[open]', 'Book issue')).click();
  await waitFor("return !!document.querySelector('dialog[open] [role=\"alert\"]')");
  const m = await text('dialog[open] [role="alert"]');
  assert(m.includes('Not enough stock of B-1002 at SHELF-A: 2 pcs available, 3 pcs requested'), m);
  await fill('dialog[open] input[aria-label="Quantity"]', '1');
  await (await button('dialog[open]', 'Book issue')).click();
  await waitFor("return !document.querySelector('dialog[open]')");
  await waitFor("return [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes('Stock now 1 pcs'))");
});

await check('QR label is written as PNG through the native command', async () => {
  await (await s.findText('.op-details [role="tab"]', 'Label')).click();
  await waitFor("return document.querySelector('.op-label-png')?.naturalWidth > 0");
  await fill('input[aria-label="Folder for label files"]', out);
  await (await button('.op-label-save', 'Save PNG')).click();
  const file = join(out, 'label-B-1002.png');
  const end = Date.now() + 15000;
  while (!existsSync(file) && Date.now() < end) await new Promise((r) => setTimeout(r, 200));
  assert(existsSync(file) && readFileSync(file).subarray(1, 4).toString() === 'PNG', file);
});

await check('Code128 label: barcode shown and written as PNG through the native command', async () => {
  await s.exec(`const e = document.querySelector('select[aria-label="Codes on the label"]'); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(e, 'qr_code128'); e.dispatchEvent(new Event('change', { bubbles: true })); return e.value`);
  await waitFor("return document.querySelector('[data-code128]')?.getAttribute('data-code128') === '55'");
  await (await button('.op-label-save', 'Save barcode PNG')).click();
  const file = join(out, 'label-B-1002-code128.png');
  const end = Date.now() + 15000;
  while (!existsSync(file) && Date.now() < end) await new Promise((r) => setTimeout(r, 200));
  const png = readFileSync(file);
  assert(png.subarray(1, 4).toString() === 'PNG' && png.readUInt32BE(16) === (101 + 20) * 3, file);
});

await check('backup is created and verified through the native command', async () => {
  await (await s.find('.op-toolbar button[aria-label="Backup"]')).click();
  await s.find('dialog[open][data-dialog="backup"]');
  await fill('[data-testid="backup-dir"]', out);
  await (await button('dialog[open]', 'Create backup')).click();
  await waitFor("return [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes('Backup created'))");
  const f = readdirSync(out).filter((n) => n.endsWith('.sqlite'));
  assert(f.length === 1 && readFileSync(join(out, f[0])).subarray(0, 15).toString() === 'SQLite format 3', f.join());
  await s.exec("document.querySelector('dialog[open]')?.close(); return null");
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `openparts-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openparts-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true });

process.exit(done() ? 0 : 1);
