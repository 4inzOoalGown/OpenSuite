import { createServer } from 'vite';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { execFileSync, spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { inflateRawSync } from 'node:zlib';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const target = process.env.CARGO_TARGET_DIR ?? resolve(app, '../target');
const bin = process.env.OPENOCR_BIN ?? join(target, 'debug', `openocr${exe}`);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build -p openocr-cli), missing ${bin}`);
const fixtures = resolve(app, '../crates/openocr-core/tests/fixtures');
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openocr-e2e-'));
const src = join(dir, 'scans with space');
const data = join(dir, 'data');
const out = join(dir, 'out');
mkdirSync(src);
mkdirSync(out);
for (const f of ['en-sans.png', 'de-scan.jpg', 'multi.tif', 'scan.pdf', 'en-rot90.png']) copyFileSync(join(fixtures, f), join(src, f));
const digest = () => readdirSync(src).sort().map((f) => `${f}:${createHash('sha256').update(readFileSync(join(src, f))).digest('hex')}`).join('|');
const before = digest();
process.env.OPENOCR_BIN = bin;
process.env.OPENOCR_BRIDGE_DATA = data;

const ipc = (cmd, args) => {
  const r = JSON.parse(execFileSync(bin, ['--data', data, 'ipc', cmd, JSON.stringify(args)], { encoding: 'utf8' }));
  if ('err' in r) throw new Error(r.err);
  return r.ok;
};
const engine = ipc('engine', {});
if (!engine.found) {
  console.log('SKIPPED browser e2e: Tesseract is not installed, the recognition flow cannot run');
  rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  process.exit(0);
}
const hasPdftotext = spawnSync('pdftotext', ['-v']).status === 0;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5250, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name);
    console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`);
    if (process.env.FAILSHOTS) await page.screenshot({ path: join(process.env.FAILSHOTS, `fail-${failures.length}.png`) }).catch(() => {});
  }
}
const assert = (c, m) => { if (!c) throw new Error(m); };

async function eventually(cond, msg, ms = 10000) {
  const end = Date.now() + ms;
  for (;;) {
    if (await cond()) return;
    if (Date.now() > end) return assert(false, typeof msg === 'function' ? await msg() : msg ?? 'condition not met');
    await new Promise((r) => setTimeout(r, 100));
  }
}

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
await ctx.grantPermissions(['clipboard-read', 'clipboard-write']);
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5250/');

const row = (name) => page.locator('.oc-doctable tbody tr', { hasText: name });
const tool = (label) => page.locator(`.oc-toolbar button[aria-label="${label}"]`);
const textPane = () => page.locator('[data-testid="text"]');
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s, { timeout: 60_000 });
const statusOf = (name) => row(name).locator('[data-status]').getAttribute('data-status');
const docId = async (name) => Number(await row(name).getAttribute('data-id'));
const waitStatus = (name, s) => page.waitForFunction(([n, st]) => [...document.querySelectorAll('.oc-doctable tbody tr')].some((r) => r.innerText.includes(n) && r.querySelector(`[data-status="${st}"]`)), [name, s], { timeout: 120_000 });

async function addFiles(files, langs, recognise) {
  await page.keyboard.press('Control+o');
  const dlg = page.locator('dialog[data-dialog="add"]');
  await dlg.waitFor();
  await dlg.locator('[data-testid="add-paths"]').fill(files.map((f) => join(src, f)).join('\n'));
  for (const box of await dlg.locator('.oc-langs label').all()) {
    const code = (await box.innerText()).match(/\((\w+)\)/)?.[1];
    const want = langs.includes(code);
    if ((await box.locator('input').isChecked()) !== want) await box.locator('input').click();
  }
  const q = dlg.locator('label.ou-check', { hasText: 'Recognise after adding' }).locator('input');
  if ((await q.isChecked()) !== recognise) await q.click();
  await dlg.locator('button[type="submit"]').click();
  await dlg.waitFor({ state: 'detached', timeout: 120_000 });
}

function zipPart(file, name) {
  const b = readFileSync(file);
  let at = b.readUInt32LE(b.lastIndexOf('PK\x05\x06', undefined, 'latin1') + 16);
  while (b.readUInt32LE(at) === 0x02014b50) {
    const n = b.readUInt16LE(at + 28);
    if (b.toString('utf8', at + 46, at + 46 + n) === name) {
      const local = b.readUInt32LE(at + 42);
      const start = local + 30 + b.readUInt16LE(local + 26) + b.readUInt16LE(local + 28);
      const body = b.subarray(start, start + b.readUInt32LE(at + 20));
      return (b.readUInt16LE(at + 10) === 8 ? inflateRawSync(body) : body).toString('utf8');
    }
    at += 46 + n + b.readUInt16LE(at + 30) + b.readUInt16LE(at + 32);
  }
  throw new Error(`${name} not in ${file}`);
}

const clipboardText = () => page.evaluate(() => navigator.clipboard.readText());
const setClipboardText = (s) => page.evaluate((x) => navigator.clipboard.writeText(x), s);
const setClipboardImage = (name) => page.evaluate(async (b64) => {
  const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
  await navigator.clipboard.write([new ClipboardItem({ 'image/png': new Blob([bytes], { type: 'image/png' }) })]);
}, readFileSync(join(fixtures, name)).toString('base64'));
const storedImages = () => (existsSync(join(data, 'clipboard')) ? readdirSync(join(data, 'clipboard')).sort() : []);
const pastedRows = () => page.locator('.oc-doctable tbody tr', { hasText: /Clipboard \d\d\.\d\d\.\d{4} \d\d\.\d\d/ });

async function exportAs(format, label) {
  await page.keyboard.press('Control+e');
  const dlg = page.locator('dialog[data-dialog="export"]');
  await dlg.waitFor();
  await dlg.locator(`input[value="${format}"]`).check();
  await dlg.locator('[data-testid="export-dir"]').fill(out);
  await dlg.locator('button[type="submit"]').click();
  await dlg.waitFor({ state: 'detached' });
  await toastHas(`${label} written`);
}

await check('the status bar shows the detected Tesseract version and languages', async () => {
  await page.waitForFunction(() => document.querySelector('[data-testid="sb-engine"]')?.innerText.includes('Tesseract 5'));
  let sb;
  await eventually(async () => { sb = await page.locator('[data-testid="sb-engine"]').innerText(); return sb.includes('eng') && sb.includes('deu') && !sb.includes('osd,'); }, async () => sb);
  assert(await page.locator('[data-testid="engine-missing"]').count() === 0, 'engine banner shown although found');
});

await check('adding files lists them unrecognised with page counts', async () => {
  await addFiles(['en-sans.png', 'multi.tif', 'scan.pdf', 'en-rot90.png'], ['eng'], false);
  await page.waitForFunction(() => document.querySelectorAll('.oc-doctable tbody tr').length === 4);
  assert(await statusOf('en-sans.png') === 'new', 'en-sans not new');
  assert((await row('multi.tif').innerText()).includes('2'), await row('multi.tif').innerText());
  assert((await row('scan.pdf').innerText()).includes('2'), await row('scan.pdf').innerText());
  assert((await page.locator('.ou-statusbar').innerText()).includes('4 documents'), await page.locator('.ou-statusbar').innerText());
});

await check('recognising shows the text, page confidence and one box per word', async () => {
  await row('en-sans.png').click();
  await page.locator('.oc-sheet img').waitFor();
  await tool('Recognise').click();
  await waitStatus('en-sans.png', 'done');
  await textPane().waitFor();
  let text;
  await eventually(async () => { text = await textPane().innerText(); return text.includes('Invoice 2026-0412') && text.includes('north gate'); }, async () => text);
  const stats = await page.locator('[data-testid="page-stats"]').innerText();
  assert(/Page confidence \d+\.\d/.test(stats) && /\d+ words/.test(stats), stats);
  const conf = Number(stats.match(/Page confidence (\d+\.\d)/)[1]);
  assert(conf > 80 && conf <= 100, `confidence ${conf}`);
  const words = await page.locator('.oc-text .oc-w').count();
  assert(words > 50, `words ${words}`);
  assert(await page.locator('[data-testid="overlay"] polygon').count() === words, 'box count differs from word count');
  const rowText = await row('en-sans.png').innerText();
  assert(rowText.includes(String(conf).split('.')[0]), rowText);
});

await check('clicking a word highlights its box and clicking a box selects the word', async () => {
  const w = page.locator('.oc-text .oc-w', { hasText: 'north' }).first();
  const id = await w.getAttribute('data-word');
  await w.click();
  await page.waitForFunction((i) => document.querySelector(`polygon[data-word="${i}"]`)?.classList.contains('oc-sel'), id);
  assert(await page.locator('polygon.oc-sel').count() === 1, 'more than one selected box');
  const box = await page.locator(`polygon[data-word="${id}"]`).boundingBox();
  assert(box && box.width > 20 && box.height > 10, JSON.stringify(box));
  const other = page.locator('.oc-text .oc-w', { hasText: 'gate' }).first();
  const oid = await other.getAttribute('data-word');
  await page.locator(`polygon[data-word="${oid}"]`).dispatchEvent('click');
  await page.waitForFunction((i) => document.querySelector(`.oc-text [data-word="${i}"]`)?.classList.contains('oc-sel'), oid);
});

await check('a corrected word is saved and the original OCR text is kept', async () => {
  const w = page.locator('.oc-text .oc-w', { hasText: 'Invoice' }).first();
  const id = Number(await w.getAttribute('data-word'));
  await w.dblclick();
  const input = page.locator('input.oc-wedit');
  await input.fill('INVOICE');
  await input.press('Enter');
  await page.waitForFunction((i) => document.querySelector(`.oc-text [data-word="${i}"]`)?.classList.contains('oc-edited'), id);
  const pv = ipc('page', { id: await docId('en-sans.png'), page: 0 });
  const saved = pv.words[id];
  assert(saved.text === 'INVOICE' && saved.ocr_text === 'Invoice' && saved.edited, JSON.stringify(saved));
  assert(pv.ocr_text.startsWith('Invoice') && pv.text.startsWith('INVOICE'), pv.text.slice(0, 40));
  assert((await page.locator('[data-testid="page-stats"]').innerText()).includes('1 corrected'), 'corrected count');
});

await check('TXT export writes the corrected text and never overwrites', async () => {
  await exportAs('txt', 'Text (TXT)');
  const f = join(out, 'en-sans-ocr.txt');
  const t = readFileSync(f, 'utf8');
  assert(t.startsWith('INVOICE 2026-0412') && t.includes('north gate'), t.slice(0, 80));
  await exportAs('txt', 'Text (TXT)');
  assert(existsSync(join(out, 'en-sans-ocr (2).txt')), readdirSync(out).join(','));
  assert(readFileSync(f, 'utf8') === t, 'first export changed');
});

await check('searchable PDF export has an extractable text layer', async () => {
  await exportAs('pdf', 'Searchable PDF');
  const f = join(out, 'en-sans-ocr.pdf');
  const b = readFileSync(f);
  assert(b.subarray(0, 5).toString() === '%PDF-' && b.length > 20_000, `pdf ${b.length} bytes`);
  if (hasPdftotext) {
    const t = execFileSync('pdftotext', [f, '-'], { encoding: 'utf8' });
    assert(t.includes('INVOICE') && t.includes('2026-0412') && t.includes('gate'), t.slice(0, 120));
  } else console.log('     pdftotext not installed, text layer checked by the Rust tests only');
});

await check('JSON export contains words, confidences, corrections and the original text', async () => {
  await exportAs('json', 'Structured JSON');
  const j = JSON.parse(readFileSync(join(out, 'en-sans-ocr.json'), 'utf8'));
  assert(j.format === 'openocr-result' && j.version === 1 && j.pages.length === 1, JSON.stringify(j).slice(0, 100));
  const ws = j.pages[0].lines.flatMap((l) => l.words);
  const e = ws.find((w) => w.edited);
  assert(e && e.text === 'INVOICE' && e.ocr_text === 'Invoice' && typeof e.conf === 'number' && e.bbox.length === 4, JSON.stringify(e));
});

await check('DOCX export contains the corrected text and the language', async () => {
  await exportAs('docx', 'Word (DOCX)');
  const f = join(out, 'en-sans-ocr.docx');
  const xml = zipPart(f, 'word/document.xml');
  assert(xml.includes('INVOICE 2026-0412') && xml.includes('north gate') && !xml.includes('Invoice 2026'), xml.slice(0, 300));
  assert(zipPart(f, 'word/styles.xml').includes('w:lang w:val="en-GB"'), 'language');
});

await check('the page text is copied with its corrections by shortcut and from the toolbar', async () => {
  const copied = async (press) => {
    await setClipboardText('before');
    await press();
    let t;
    await eventually(async () => { t = await clipboardText(); return t.startsWith('INVOICE 2026-0412') && t.includes('north gate'); }, async () => t);
  };
  await copied(() => page.keyboard.press('Control+Shift+c'));
  await toastHas('Text of page 1 copied');
  await copied(() => tool('Copy text').click());
  await copied(() => page.keyboard.press('Control+Shift+d'));
});

await check('German documents are queued and recognised with the German model', async () => {
  await addFiles(['de-scan.jpg'], ['deu'], true);
  await waitStatus('de-scan.jpg', 'done');
  await row('de-scan.jpg').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="text"]')?.innerText.includes('Gemeindesaal'), null, { timeout: 30_000 });
  let t;
  await eventually(async () => { t = await textPane().innerText(); return t.includes('Größere') && t.includes('3420.75'); }, async () => t);
});

await check('a rotated scan is turned upright by orientation detection', async () => {
  await row('en-rot90.png').click();
  await tool('Recognise').click();
  await waitStatus('en-rot90.png', 'done');
  await page.waitForFunction(() => document.querySelector('[data-testid="text"]')?.innerText.includes('north gate'), null, { timeout: 30_000 });
  await page.locator('.ou-tabs [role="tab"]', { hasText: 'Properties' }).click();
  let props;
  await eventually(async () => { props = await page.locator('.ou-props').innerText(); return /Rotation\s+270°/.test(props); }, async () => props);
  await page.locator('.ou-tabs [role="tab"]', { hasText: 'Text' }).click();
});

await check('multi-page TIFF pages can be browsed after recognition', async () => {
  await row('multi.tif').click();
  await tool('Recognise').click();
  await waitStatus('multi.tif', 'done');
  await page.waitForFunction(() => document.querySelector('[data-testid="page-no"]')?.innerText === 'Page 1 of 2');
  await textPane().waitFor();
  const p1 = await textPane().innerText();
  await page.locator('.oc-text').click({ position: { x: 2, y: 2 } });
  await page.keyboard.press('PageDown');
  await page.waitForFunction(() => document.querySelector('[data-testid="page-no"]')?.innerText === 'Page 2 of 2');
  await page.waitForFunction((a) => { const t = document.querySelector('[data-testid="text"]')?.innerText; return t && t !== a; }, p1);
  let p2;
  await eventually(async () => { p2 = await textPane().innerText(); return p1.includes('Invoice') && p2.includes('Protokoll'); }, async () => `${p1.slice(0, 30)} | ${p2.slice(0, 30)}`);
});

await check('the text of one page or of the whole document is copied', async () => {
  let t;
  await tool('Copy text').click();
  await page.locator('[data-testid="copy-menu"] [role="menuitem"]', { hasText: 'whole document' }).click();
  await eventually(async () => { t = await clipboardText(); return t.includes('Invoice') && t.includes('Protokoll'); }, async () => t);
  await page.locator('[data-testid="copy-menu"]').waitFor({ state: 'detached' });
  await tool('Copy text').click();
  await page.locator('[data-testid="copy-menu"] [role="menuitem"]', { hasText: 'this page' }).click();
  await eventually(async () => { t = await clipboardText(); return !t.includes('Invoice') && t.includes('Protokoll'); }, async () => t);
  await tool('Copy text').click();
  await page.locator('[data-testid="copy-menu"]').waitFor();
  await page.keyboard.press('Escape');
  await page.locator('[data-testid="copy-menu"]').waitFor({ state: 'detached' });
});

await check('a scanned PDF is recognised page by page', async () => {
  await row('scan.pdf').click();
  await tool('Recognise').click();
  await waitStatus('scan.pdf', 'done');
  const d = ipc('document', { id: await docId('scan.pdf') });
  assert(d.pages.length === 2 && d.pages.every((p) => p.status === 'done'), JSON.stringify(d.pages.map((p) => p.status)));
  assert((await row('scan.pdf').innerText()).match(/\d+\.\d/), await row('scan.pdf').innerText());
});

await check('search filters by name and by recognised text', async () => {
  await page.keyboard.press('Control+f');
  await page.keyboard.type('Gemeindesaal');
  await page.waitForFunction(() => document.querySelectorAll('.oc-doctable tbody tr').length >= 1);
  const names = await page.locator('.oc-doctable tbody tr').allInnerTexts();
  assert(names.every((n) => !n.includes('en-sans.png')), names.join('|'));
  await page.locator('.oc-search input').fill('');
  await page.waitForFunction(() => document.querySelectorAll('.oc-doctable tbody tr').length === 5);
});

await check('a pasted image becomes a recognised document', async () => {
  await setClipboardImage('en-mono.png');
  await page.locator('.oc-canvas').focus();
  await page.keyboard.press('Control+v');
  await toastHas('Image added');
  await eventually(async () => await pastedRows().count() === 1 && await pastedRows().locator('[data-status="done"]').count() === 1, async () => row('Clipboard').allInnerTexts());
  let text;
  await eventually(async () => { text = await textPane().innerText().catch(() => ''); return text.includes('north gate'); }, async () => text);
  assert(storedImages().length === 1 && /^Clipboard .*\.png$/.test(storedImages()[0]), storedImages().join('|'));
});

await check('the button pastes too, and the same image is not added twice', async () => {
  await tool('Paste image').click();
  await toastHas('already in the history');
  assert(storedImages().length === 1 && ipc('documents', {}).length === 6, storedImages().join('|'));
  await setClipboardImage('en-serif.png');
  await tool('Paste image').click();
  await eventually(async () => await pastedRows().count() === 2, async () => String(await pastedRows().count()));
  await eventually(() => storedImages().length === 2, () => storedImages().join('|'));
});

await check('pasting text adds no document and still works in text fields', async () => {
  await setClipboardText('gate');
  await page.locator('.oc-canvas').focus();
  await page.keyboard.press('Control+v');
  await toastHas('no image in the clipboard');
  await page.locator('.oc-search input').focus();
  await page.keyboard.press('Control+v');
  await eventually(async () => await page.locator('.oc-search input').inputValue() === 'gate', 'text not pasted');
  await page.locator('.oc-search input').fill('');
  assert(ipc('documents', {}).length === 7, 'document count changed');
});

await check('removing a pasted image deletes its stored copy after confirmation', async () => {
  for (const left of [1, 0]) {
    await pastedRows().first().click({ button: 'right' });
    await page.locator('.oc-menu [role="menuitem"]', { hasText: 'Remove from history' }).click();
    await page.locator('dialog[open]', { hasText: 'stored image are deleted' }).waitFor();
    assert(storedImages().length === left + 1, 'deleted before the confirmation');
    await page.locator('dialog[open] button', { hasText: 'Remove' }).click();
    await eventually(() => storedImages().length === left, () => storedImages().join('|'));
    await eventually(async () => await pastedRows().count() === left, 'row still listed');
  }
  assert(ipc('documents', {}).length === 5, 'other documents changed');
});

await check('a missing engine is reported with install instructions and recognition is blocked', async () => {
  await row('en-sans.png').click();
  await page.locator('.oc-toolbar button[aria-label="Settings"]').click();
  const dlg = page.locator('dialog[data-dialog="settings"]');
  await dlg.locator('[data-testid="tesseract-path"]').fill(join(dir, 'no-such', `tesseract${exe}`));
  await dlg.locator('button[type="submit"]').click();
  await dlg.waitFor({ state: 'detached' });
  await page.locator('[data-testid="engine-missing"]').waitFor();
  let msg;
  await eventually(async () => { msg = await page.locator('[data-testid="engine-missing"]').innerText(); return msg.includes('Tesseract was not found') && msg.includes('does not exist'); }, async () => msg);
  assert(await tool('Recognise').isDisabled(), 'recognise still enabled');
  assert((await page.locator('[data-testid="sb-engine"]').innerText()).includes('not found'), 'status bar');
  assert((await textPane().innerText()).includes('INVOICE'), 'earlier result no longer shown');
  await page.locator('.oc-toolbar button[aria-label="Settings"]').click();
  await dlg.locator('[data-testid="tesseract-path"]').fill('');
  await dlg.locator('button[type="submit"]').click();
  await dlg.waitFor({ state: 'detached' });
  await page.waitForFunction(() => !document.querySelector('[data-testid="engine-missing"]'));
  assert(!(await tool('Recognise').isDisabled()), 'recognise disabled after restore');
});

await check('German UI uses Swiss number and date formats', async () => {
  await page.locator('.oc-toolbar button[aria-label="Settings"]').click();
  const dlg = page.locator('dialog[data-dialog="settings"]');
  await dlg.locator('select[aria-label="Language"]').selectOption('de');
  await dlg.locator('button[type="submit"]').click();
  await dlg.waitFor({ state: 'detached' });
  await page.waitForFunction(() => document.querySelector('.oc-toolbar button[aria-label="Erkennen"]'));
  let stats;
  await eventually(async () => { stats = await page.locator('[data-testid="page-stats"]').innerText(); return /Seitenkonfidenz|Konfidenz/.test(stats) && /\d+\.\d/.test(stats); }, async () => stats);
  await page.locator('.ou-tabs [role="tab"]', { hasText: 'Eigenschaften' }).click();
  let props;
  await eventually(async () => { props = await page.locator('.ou-props').innerText(); return /\d{2}\.\d{2}\.\d{4} \d{2}:\d{2}/.test(props); }, async () => props);
  assert(props.includes('KiB'), props);
  await page.locator('.ou-tabs [role="tab"]', { hasText: 'Text' }).click();
  let sb;
  await eventually(async () => { sb = await page.locator('.ou-statusbar').innerText(); return sb.includes('5 Dokumente'); }, async () => sb);
  const labels = await page.locator('.oc-toolbar button, .ou-tabs [role="tab"], .oc-sidehead > span, .oc-head [role="radio"]').evaluateAll((els) => els.map((e) => (e.getAttribute('aria-label') ?? e.textContent ?? '').trim()));
  for (const en of ['Add documents', 'Paste image', 'Copy text', 'Recognise', 'Cancel', 'Export', 'Settings', 'Documents', 'Properties', 'Aligned', 'OCR input']) assert(!labels.includes(en), `untranslated: ${en} in ${labels.join('|')}`);
  await page.locator('.oc-toolbar button[aria-label="Einstellungen"]').click();
  await dlg.locator('select[aria-label="Sprache"]').selectOption('en');
  await dlg.locator('button[type="submit"]').click();
  await dlg.waitFor({ state: 'detached' });
});

await check('removing a document needs confirmation and keeps the source file', async () => {
  await row('en-rot90.png').click({ button: 'right' });
  await page.locator('.oc-menu [role="menuitem"]', { hasText: 'Remove from history' }).click();
  await page.locator('dialog[open] button', { hasText: 'Remove' }).click();
  await page.waitForFunction(() => document.querySelectorAll('.oc-doctable tbody tr').length === 4);
  assert(existsSync(join(src, 'en-rot90.png')), 'source deleted');
  assert(ipc('documents', {}).length === 4, 'not removed from the database');
});

await check('source files were not modified and no console errors', async () => {
  assert(digest() === before, 'source files changed');
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) {
  const prep = async () => {
    await row('en-sans.png').click();
    await page.waitForFunction(() => document.querySelector('[data-testid="text"]')?.innerText.includes('INVOICE'));
    await page.locator('.oc-text .oc-w', { hasText: 'north' }).first().click();
    await page.locator('.oc-sheet img').waitFor();
  };
  await page.evaluate(() => { localStorage.setItem('openocr.theme', 'light'); });
  await page.reload();
  await prep();
  await page.screenshot({ path: join(shots, 'openocr-light-1280.png') });
  await page.evaluate(() => { localStorage.setItem('openocr.theme', 'dark'); });
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await prep();
    await page.screenshot({ path: join(shots, `openocr-dark-${w}.png`) });
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.evaluate(() => { localStorage.setItem('openocr.theme', 'light'); localStorage.setItem('openocr.lang', 'de'); });
  await page.reload();
  await row('scan.pdf').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="text"]')?.innerText.length > 50);
  await page.locator('.ou-tabs [role="tab"]', { hasText: 'Eigenschaften' }).click();
  await page.locator('.oc-sheet img').waitFor();
  await page.screenshot({ path: join(shots, 'openocr-de-properties-1280.png') });
  await page.evaluate(() => { localStorage.setItem('openocr.theme', 'dark'); });
  await page.reload();
  await row('scan.pdf').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="text"]')?.innerText.length > 50);
  await page.locator('.oc-sheet img').waitFor();
  await tool('Text kopieren').click();
  await page.locator('[data-testid="copy-menu"]').waitFor();
  await page.screenshot({ path: join(shots, 'openocr-de-copy-1280.png') });
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+e');
  await page.locator('dialog[data-dialog="export"]').waitFor();
  await page.screenshot({ path: join(shots, 'openocr-de-export-1280.png') });
  await page.evaluate(() => { localStorage.setItem('openocr.lang', 'en'); localStorage.setItem('openocr.theme', 'light'); });
  await page.reload();
  await prep();
  await page.keyboard.press('Control+e');
  await page.locator('dialog[data-dialog="export"]').waitFor();
  await page.screenshot({ path: join(shots, 'openocr-export-1280.png') });
}

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
