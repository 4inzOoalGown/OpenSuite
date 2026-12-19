import { mkdtempSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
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
const waitForReload = async () => {
  const end = Date.now() + 30000;
  while (await s.exec('return window.__reloading === 1').catch(() => true)) {
    if (Date.now() > end) throw new Error('timed out: page reload');
    await new Promise((r) => setTimeout(r, 100));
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

const selectByText = (css, label) => s.exec(`const e = document.querySelector(arguments[0]); const o = [...e.options].find((x) => x.text.replace(/×/g, 'x') === arguments[1]); if (!o) return 'missing: ' + [...e.options].map((x) => x.text).join('|'); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(e, o.value); e.dispatchEvent(new Event('change', { bubbles: true })); return e.value`, [css, label]);
const ipc = async (cmd, args = {}) => {
  const key = `k${Date.now()}${Math.random()}`;
  await s.exec("const a = arguments; window.__ipc = window.__ipc || {}; window.__TAURI_INTERNALS__.invoke('call', { cmd: a[0], args: a[1] }).then((v) => { window.__ipc[a[2]] = { ok: v }; }, (e) => { window.__ipc[a[2]] = { err: String(e) }; }); return null", [cmd, args, key]);
  await waitFor(`return !!window.__ipc?.[${JSON.stringify(key)}]`);
  const r = await s.exec(`return window.__ipc[${JSON.stringify(key)}]`);
  if (r.err) throw new Error(`${cmd}: ${r.err}`);
  return r.ok;
};
const toast = (t) => waitFor(`return [...document.querySelectorAll('.ou-toast')].some((e) => e.innerText.includes(${JSON.stringify(t)}))`);
const nav = async (name) => {
  const ok = await s.exec("const b = [...document.querySelectorAll('.ou-nav button')].find((e) => e.textContent.includes(arguments[0])); if (b) b.click(); return !!b", [name]);
  if (!ok) throw new Error(`no navigation entry ${name}: ${await s.exec("return [...document.querySelectorAll('.ou-nav button')].map((e) => e.textContent).join('|') + ' dialogs=' + document.querySelectorAll('dialog[open]').length + ' w=' + innerWidth")}`);
};
const waitFile = async (file) => {
  const end = Date.now() + 15000;
  while (!existsSync(file) && Date.now() < end) await new Promise((r) => setTimeout(r, 200));
  assert(existsSync(file), `missing ${file}`);
};

await check('native window starts with Tauri IPC and an empty database in OPENPARTS_DATA', async () => {
  await s.find('.op-toolbar', 20000);
  await s.exec('window.__reloading = 1; localStorage.clear(); setTimeout(() => location.reload(), 0); return null');
  await waitForReload();
  await s.find('.ou-empty', 20000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  await waitFor("return document.querySelector('.op-sb-check')?.innerText.includes('passed')");
  await waitFor(`return (document.querySelector('.ou-statusbar')?.innerText ?? '').includes(${JSON.stringify(join(data, 'openparts.sqlite'))}) && document.querySelector('.ou-statusbar').innerText.includes('0 articles')`, 60000);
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

await check('purchase order through the native commands: partial receipt, over-receipt only with confirmation', async () => {
  await nav('Purchase orders');
  await (await button('.op-head', 'New order')).click();
  await s.find('dialog[open][data-dialog="order"]');
  await selectByText('dialog[open] select[aria-label="Supplier"]', 'Moto Parts AG');
  await (await button('dialog[open]', 'Create order')).click();
  await waitFor("return !!document.querySelector('.op-details [data-order-detail]')");
  const po = await s.exec("return document.querySelector('.op-details [data-order-detail]').getAttribute('data-order-detail')");
  assert(/^PO-\d{4}-0001$/.test(po), po);
  await (await button('.op-details', 'Add line')).click();
  await s.find('dialog[open][data-dialog="line"]');
  await fill('dialog[open] input[aria-label="Article number"]', 'B-1001');
  await fill('dialog[open] input[aria-label="Quantity"]', '10');
  await (await button('dialog[open] footer', 'Add line')).click();
  await waitFor("return !!document.querySelector('.op-lines tr[data-line=\"B-1001\"]')");
  await (await button('.op-details', 'Mark as ordered')).click();
  await toast(`${po} marked as ordered`);
  await (await button('.op-details', 'Receive goods')).click();
  await s.find('dialog[open][data-dialog="receive"]');
  await fill('dialog[open] input[aria-label="Quantity to receive for B-1001"]', '4');
  await (await button('dialog[open] footer', 'Book receipt')).click();
  await toast(`is now Partially received`);
  assert((await ipc('scan', { code: 'B-1001' })).stock === 16, 'stock 12 + 4');
  await (await button('.op-details', 'Receive goods')).click();
  await s.find('dialog[open][data-dialog="receive"]');
  await fill('dialog[open] input[aria-label="Quantity to receive for B-1001"]', '8');
  await waitFor("return document.querySelector('dialog[open] .op-over')?.innerText.includes('More than ordered: B-1001 (+2 pcs).')");
  assert(await s.exec("return [...document.querySelectorAll('dialog[open] footer button')].find((b) => b.innerText.includes('Book receipt')).disabled"), 'needs confirmation');
  await (await s.find('[data-testid="confirm-over"]')).click();
  await (await button('dialog[open] footer', 'Book receipt')).click();
  await toast(`${po} is now Received`);
  const id = (await ipc('orders')).find((o) => o.number === po).id;
  const d = await ipc('order', { id });
  const kinds = d.events.map((e) => e.kind).join();
  assert(d.order.status === 'received' && d.lines[0].received === 12 && kinds === 'created,ordered,received,received,over_confirmed', kinds);
  const a = await ipc('scan', { code: 'B-1001' });
  assert(a.stock === 24 && a.on_order === 0, JSON.stringify(a));
});

await check('attachment is copied in with its SHA-256 through the native command', async () => {
  const src = join(dir, 'datasheet.pdf');
  const body = Buffer.concat([Buffer.from('%PDF-1.4\n% synthetic\n'), Buffer.alloc(2000, 0x42)]);
  writeFileSync(src, body);
  await nav('Articles');
  await fill('input[aria-label="Search or scan"]', 'B-1001\uE007');
  await waitFor("return document.querySelector('.op-dhead')?.innerText.includes('B-1001')");
  await (await s.findText('.op-details [role="tab"]', 'Files')).click();
  await fill('[data-testid="attach-path"]', src);
  await (await button('.op-details', 'Copy in')).click();
  await toast('datasheet.pdf copied in');
  const list = await ipc('attachments', { article_id: (await ipc('scan', { code: 'B-1001' })).id });
  assert(list.length === 1 && list[0].kind === 'datasheet' && list[0].sha256 === createHash('sha256').update(body).digest('hex'), JSON.stringify(list));
  assert(readFileSync(join(data, 'attachments', list[0].stored)).equals(body) && readFileSync(src).equals(body), 'copy and original');
  await (await button('.op-details', 'Verify')).click();
  await toast('All files unchanged');
});

await check('PDF report is written through the native command', async () => {
  const rep = join(out, 'reports');
  mkdirSync(rep);
  await nav('Reports');
  await waitFor("return !!document.querySelector('.op-report tfoot')");
  await fill('[data-testid="report-dir"]', rep);
  await (await button('.op-details', 'Save PDF')).click();
  await toast('PDF report written');
  const f = readdirSync(rep);
  assert(f.length === 1 && f[0].endsWith('.pdf'), f.join());
  const pdf = readFileSync(join(rep, f[0])).toString('latin1');
  assert(pdf.startsWith('%PDF-') && pdf.includes('(B-1001) Tj'), 'pdf with the articles');
});

await check('A4 Code 128 label sheet is written as PDF through the native command', async () => {
  const sheets = join(out, 'sheets');
  mkdirSync(sheets);
  await nav('Label sheets');
  await waitFor("return document.querySelector('select[aria-label=\"Template\"]')?.options.length >= 4");
  const v = await selectByText('select[aria-label="Template"]', 'A4 4 x 10, 48.5 x 25.4 mm, Code 128');
  assert(!String(v).startsWith('missing'), v);
  await waitFor("return document.querySelector('.op-details')?.innerText.includes('48.5')");
  await fill('input[aria-label="Article number or code"]', 'B-1002');
  await (await button('.op-details form', 'Add')).click();
  await waitFor("return !!document.querySelector('.op-queue tr[data-queue=\"B-1002\"]')");
  await fill('input[aria-label="Copies of B-1002"]', '5');
  await waitFor("return document.querySelector('[data-testid=\"sheet-info\"]')?.innerText.includes('5 labels on 1 page of 210 × 297 mm')");
  assert((await text('.op-details')).includes('5 labels, 1 page'), 'queue summary');
  await fill('[data-testid="labels-dir"]', sheets);
  await (await button('.op-head', 'Save PDF')).click();
  await toast('PDF with 5 labels written');
  const f = readdirSync(sheets);
  assert(f.length === 1 && f[0].endsWith('.pdf'), f.join());
  const pdf = readFileSync(join(sheets, f[0])).toString('latin1');
  assert(pdf.startsWith('%PDF-') && pdf.split('(B-1002) Tj').length - 1 === 5, 'five labels in the PDF');
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `openparts-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openparts-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
