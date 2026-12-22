import { createServer } from 'vite';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { XLSX, makeDocs, startFake, zip } from './fakes.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENTRANSLATE_BIN ?? [resolve(app, `../target/debug/opentranslate${exe}`), process.env.CARGO_TARGET_DIR && resolve(process.env.CARGO_TARGET_DIR, `debug/opentranslate${exe}`)].find((p) => p && existsSync(p));
if (!bin || !existsSync(bin)) throw new Error('build the CLI first (cargo build -p opentranslate-cli)');
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'opentranslate-e2e-'));
const data = join(dir, 'data');
const docs = join(dir, 'docs');
const out = join(dir, 'out');
mkdirSync(out);
makeDocs(docs);
const fake = await startFake();
process.env.OPENTRANSLATE_BIN = bin;
process.env.OPENTRANSLATE_BRIDGE_DATA = data;
process.env.OPENTRANSLATE_NO_KEYCHAIN = '1';
process.env.OPENTRANSLATE_TEST_CLOUD_BASE = fake.base;

const ipc = (cmd, args = {}) => {
  const r = spawnSync(bin, ['--data', data, 'ipc', cmd, JSON.stringify(args)], { encoding: 'utf8' });
  const j = JSON.parse(r.stdout);
  if ('err' in j) throw new Error(j.err);
  return j.ok;
};

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5265, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); const at = String(e.stack).split('\n').find((l) => l.includes('ui.e2e.mjs')) ?? ''; console.log(`FAIL ${name}\n     ${String(e.message).split('\n')[0]}\n     ${at.trim()}`); }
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
await ctx.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: 'http://localhost:5265' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.addInitScript(() => { if (!localStorage.getItem('opentranslate.lang')) localStorage.setItem('opentranslate.lang', 'en'); });
await page.goto('http://localhost:5265/');

const nav = (v) => page.locator(`.ou-nav button[data-nav="${v}"]`);
const tid = (id) => page.locator(`[data-testid="${id}"]`);
const dialog = (id) => page.locator(`dialog[data-dialog="${id}"]`);
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s);
const sb = () => tid('statusbar').innerText();
const shot = async (name) => {
  if (!shots) return;
  const modal = await page.locator('dialog[open]').count();
  if (!modal) for (const b of await page.locator('.ou-toast button').all()) await b.click({ timeout: 2000 }).catch(() => {});
  await page.waitForFunction((m) => (m || !document.querySelector('.ou-toast')) && !document.querySelector('.ot-editor')?.innerText.includes('Loading'), modal);
  await page.evaluate(() => { const a = document.activeElement; if (a && a !== document.body && !a.closest('dialog')) a.blur(); });
  await page.screenshot({ path: join(shots, name) });
};
const waitText = async (sel, s) => {
  try {
    await page.waitForFunction(([a, b]) => document.querySelector(a)?.innerText.includes(b), [sel, s]);
  } catch (e) {
    const now = await page.evaluate((a) => document.querySelector(a)?.innerText ?? '(missing)', sel);
    throw new Error(`${sel} never showed "${s}"; it shows "${now}"`);
  }
};

await check('starts with the offline engine and all eight views', async () => {
  await waitText('[data-testid="sb-engine"]', 'Built-in (offline)');
  assert(await page.locator('.ou-nav button').count() === 8, 'eight nav entries');
  assert((await tid('engine').inputValue()) === 'builtin', 'builtin engine selected');
  assert((await page.locator('.ot-toolbar').innerText()).includes('Offline'), 'offline badge');
  const opts = await tid('engine').locator('option').allInnerTexts();
  assert(opts.some((o) => o.includes('DeepL API (Off (online services are off by default))')), opts.join('|'));
});

await check('terminology: a new term is saved and listed', async () => {
  await nav('terms').click();
  await tid('new-term').click();
  await tid('term-source').fill('Settings');
  await tid('term-target').fill('Einstellungen');
  await tid('term-save').click();
  await toastHas('Term "Settings" added');
  await page.locator('[data-testid="terms"] tbody tr', { hasText: 'Einstellungen' }).waitFor();
  const terms = ipc('terms', { src: 'en', tgt: 'de' });
  assert(terms.length === 1 && terms[0].target === 'Einstellungen', JSON.stringify(terms));
});

await check('translate: the built-in engine uses the term and marks the rest untranslated', async () => {
  await nav('translate').click();
  await tid('source-text').fill('Settings\n\nOpen the door.');
  await page.keyboard.press('Control+Enter');
  await page.locator('[data-testid="segments"] tbody tr').nth(1).waitFor();
  let res;
  await eventually(async () => { res = await tid('result').innerText(); return res.includes('Einstellungen') && res.includes('Open the door.'); }, async () => res);
  assert((await page.locator('.ot-tx-out .ot-untr-part').innerText()) === 'Open the door.', 'untranslated marked');
  await toastHas('1 segment stays untranslated');
  assert((await sb()).includes('2 segments, 1 translated, 0 approved'), await sb());
  const row = page.locator('[data-testid="segments"] tbody tr').nth(1);
  assert((await row.innerText()).includes('untranslated'), await row.innerText());
});

await check('translate: editing and approving a segment updates the result and the memory', async () => {
  await page.locator('[data-testid="segments"] tbody tr').nth(1).click();
  await tid('ed-target').fill('Öffne die Tür.');
  await tid('ed-target').press('Control+Enter');
  await waitText('[data-testid="result"]', 'Öffne die Tür.');
  await page.waitForFunction(() => document.querySelector('[data-testid="statusbar"]')?.innerText.includes('Memory: 1'));
  const tm = ipc('tm', { src: 'en', tgt: 'de' });
  assert(tm.total === 1 && tm.items[0].target === 'Öffne die Tür.', JSON.stringify(tm));
  assert((await page.locator('.ot-tx-out .ot-untr-part').count()) === 0, 'no untranslated part left');
});

await check('clipboard: copy result and paste source', async () => {
  await tid('copy-result').click();
  await toastHas('Copied to the clipboard');
  const clip = await page.evaluate(() => navigator.clipboard.readText());
  assert(clip === 'Einstellungen\n\nÖffne die Tür.', JSON.stringify(clip));
  await page.evaluate(() => navigator.clipboard.writeText('Open the door.'));
  await page.getByRole('button', { name: 'Paste' }).click();
  await page.waitForFunction(() => document.querySelector('[data-testid="source-text"]')?.value === 'Open the door.');
  await tid('translate').click();
  await page.waitForFunction(() => document.querySelector('[data-testid="segments"] tbody tr')?.innerText.includes('Memory'));
  assert((await tid('result').innerText()) === 'Öffne die Tür.', await tid('result').innerText());
  await shot('opentranslate-translate-light-1280.png');
});

await check('history lists the translations and reopens one', async () => {
  await nav('history').click();
  await page.locator('[data-testid="history"] tbody tr').nth(1).waitFor();
  assert((await page.locator('[data-testid="history"] tbody tr').count()) === 2, 'two entries');
  await page.locator('[data-testid="history"] tbody tr', { hasText: 'Settings' }).dblclick();
  await waitText('[data-testid="result"]', 'Einstellungen');
  assert((await tid('source-text').inputValue()) === 'Settings\n\nOpen the door.', 'source restored');
});

await check('documents: open, pre-translate, tag check, approve and export next to the original', async () => {
  await nav('documents').click();
  await tid('open-doc').first().click();
  await tid('open-path').fill(join(docs, 'guide.md'));
  await tid('open-doc-ok').click();
  await waitText('[data-testid="doc-name"]', 'guide.md');
  assert((await page.locator('[data-testid="segments"] tbody tr').count()) === 3, 'three segments');
  await tid('pretranslate').click();
  await toastHas('2 of 3 segments translated');
  await waitText('[data-testid="segments"] tbody tr', 'Einstellungen');
  const rows = page.locator('[data-testid="segments"] tbody tr');
  assert((await rows.nth(0).innerText()).includes('Einstellungen'), await rows.nth(0).innerText());
  assert((await rows.nth(1).innerText()).includes('Memory'), await rows.nth(1).innerText());
  await tid('seg-filter').selectOption('open');
  await eventually(async () => (await rows.count()) === 1, 'one open segment');
  await rows.first().click();
  await eventually(async () => (await tid('ed-source').innerText()).includes('⟦1⟧'), 'tag shown');
  await tid('ed-target').fill('Führe aus, um zu bauen.');
  await tid('approve').click();
  await dialog('approve-anyway').waitFor();
  assert((await dialog('approve-anyway').innerText()).includes('Tags ⟦n⟧ differ'), await dialog('approve-anyway').innerText());
  await dialog('approve-anyway').getByRole('button', { name: 'Cancel' }).click();
  assert(ipc('document', { id: 1 }).segments[2].status === 'new', 'not approved after cancel');
  await tid('ed-target').fill('Führe ⟦1⟧ aus, um zu bauen.');
  await tid('approve').click();
  await page.waitForFunction(() => document.querySelectorAll('[data-testid="segments"] tbody tr').length === 0 || document.querySelector('.ot-empty'));
  await tid('seg-filter').selectOption('all');
  assert(ipc('document', { id: 1 }).segments[2].status === 'approved', 'approved');
  await tid('export').click();
  const target = join(docs, 'guide.de.md');
  assert((await tid('export-path').inputValue()) === target, await tid('export-path').inputValue());
  await tid('export-ok').click();
  await toastHas(`Saved ${target}`);
  assert(readFileSync(target, 'utf8') === '# Einstellungen\n\nÖffne die Tür.\n\nFühre `make install` aus, um zu bauen.\n', readFileSync(target, 'utf8'));
  assert(readFileSync(join(docs, 'guide.md'), 'utf8').startsWith('# Settings'), 'original untouched');
});

await check('documents: export never replaces a file without confirmation', async () => {
  const target = join(docs, 'guide.de.md');
  const before = statSync(target).mtimeMs;
  await tid('export').click();
  await eventually(async () => (await dialog('export-doc').innerText()).includes('exists already'), 'exists warning');
  await tid('export-ok').click();
  await dialog('overwrite').waitFor();
  await dialog('overwrite').getByRole('button', { name: 'Cancel' }).click();
  assert(statSync(target).mtimeMs === before, 'file unchanged after cancel');
  await tid('export-ok').click();
  await dialog('overwrite').locator('[data-testid="ask-ok"]').click();
  await toastHas(`Saved ${target}`);
  if (shots) {
    await page.locator('[data-testid="segments"] tbody tr').nth(2).click();
    await page.waitForFunction(() => document.querySelector('[data-testid="term-hits"]') || document.querySelector('[data-testid="tm-matches"]') || document.querySelector('.ot-editor'));
    await shot('opentranslate-document-light-1280.png');
  }
});

await check('engines: LibreTranslate refuses non-local addresses and works on loopback', async () => {
  await nav('engines').click();
  await page.locator('tr[data-engine="libre"]').click();
  await tid('libre-url').fill('http://example.com:5000');
  await tid('libre-save').click();
  await toastHas('Only local addresses are allowed, not example.com');
  assert(ipc('settings').engines.libre_url === '', 'not saved');
  await tid('libre-url').fill(fake.base);
  await tid('libre-save').click();
  await waitText('[data-testid="engine-state"]', 'Ready');
  await tid('engine-test').click();
  await waitText('[data-testid="test-result"]', 'Reachable: 2 languages');
  await tid('engine').selectOption('libre');
  await waitText('[data-testid="sb-engine"]', 'LibreTranslate');
  await nav('translate').click();
  await tid('source-text').fill('Good morning.');
  await tid('translate').click();
  await waitText('[data-testid="result"]', 'LT[Good morning.]');
  assert(fake.log.some((r) => r.path === '/translate' && r.body.q?.[0] === 'Good morning.'), JSON.stringify(fake.log.at(-1)));
  assert(!fake.log.some((r) => r.path === '/v2/translate' || r.path === '/language/translate/v2'), 'no cloud request');
});

await check('engines: a local command runs without a shell', async () => {
  await nav('engines').click();
  await page.locator('tr[data-engine="command"]').click();
  await eventually(async () => (await tid('engine-state').innerText()).includes('Not configured'), async () => await tid('engine-state').innerText());
  await tid('cmd-program').fill(process.execPath);
  await tid('cmd-args').fill(`${join(here, 'fake-mt.mjs')}\n{src}\n{tgt}`);
  await tid('cmd-save').click();
  await waitText('[data-testid="engine-state"]', 'Ready');
  await tid('engine-test').click();
  await waitText('[data-testid="test-result"]', 'CMD[en>de:Hello.]');
  const s = ipc('settings');
  assert(s.engines.command.args[1] === '{src}' && s.engines.command.program === process.execPath, JSON.stringify(s.engines.command));
});

await check('engines: DeepL needs enabling, a key (plain file only with consent) and a confirmation per request', async () => {
  await page.locator('tr[data-engine="deepl"]').click();
  await waitText('[data-testid="engine-state"]', 'Off');
  await tid('cloud-enable').click();
  await waitText('[data-testid="engine-state"]', 'No API key saved');
  await tid('api-key').fill('synthetic-key:fx');
  await tid('save-key').click();
  await dialog('plaintext').waitFor();
  assert((await dialog('plaintext').innerText()).includes('unencrypted'), 'plaintext warning');
  await dialog('plaintext').locator('[data-testid="ask-ok"]').click();
  await toastHas('Key saved in a plain file');
  await waitText('[data-testid="engine-state"]', 'Ready');
  assert(!(await page.content()).includes('synthetic-key'), 'key never shown');
  await tid('engine').selectOption('deepl');
  await tid('online-badge').waitFor();
  await nav('translate').click();
  await tid('source-text').fill('Good night.');
  const before = fake.log.length;
  await tid('translate').click();
  await dialog('cloud-notice').waitFor();
  assert((await dialog('cloud-notice').innerText()).includes('11 characters'), await dialog('cloud-notice').innerText());
  await shot('opentranslate-cloud-notice-light-1280.png');
  await dialog('cloud-notice').getByRole('button', { name: 'Cancel' }).click();
  assert(fake.log.length === before, 'nothing sent after cancel');
  await tid('translate').click();
  await dialog('cloud-notice').locator('[data-testid="ask-ok"]').click();
  await waitText('[data-testid="result"]', 'DL[Good night.]');
  const req = fake.log.at(-1);
  assert(req.path === '/v2/translate' && req.auth === 'DeepL-Auth-Key synthetic-key:fx', JSON.stringify(req));
});

await check('documents: sending a document online needs a confirmation with its size', async () => {
  await nav('documents').click();
  await tid('open-doc').first().click();
  await tid('open-path').fill(join(docs, 'short.md'));
  await tid('open-doc-ok').click();
  await waitText('[data-testid="doc-name"]', 'short.md');
  const before = fake.log.length;
  await tid('pretranslate').click();
  await dialog('cloud-confirm').waitFor();
  let txt;
  await eventually(async () => { txt = await dialog('cloud-confirm').innerText(); return txt.includes('short.md') && txt.includes('127.0.0.1'); }, async () => txt);
  await dialog('cloud-confirm').getByRole('button', { name: 'Cancel' }).click();
  assert(fake.log.length === before, 'nothing sent after cancel');
  await tid('engine').selectOption('builtin');
  await waitText('[data-testid="sb-engine"]', 'Built-in');
  await tid('pretranslate').click();
  await toastHas('1 of 1 segments translated');
});

await check('batch: translates files into the output folder and reports unsupported ones', async () => {
  await tid('engine').selectOption('builtin');
  await waitText('[data-testid="sb-engine"]', 'Built-in');
  await page.keyboard.press('Control+3');
  await tid('batch-paths').fill([join(docs, 'short.md'), join(docs, 'app.po'), join(docs, 'notes.rtf')].join('\n'));
  await tid('batch-out').fill(out);
  await tid('batch-run').click();
  await page.locator('[data-testid="batch-results"] tbody tr').nth(2).waitFor();
  let t;
  await eventually(async () => { t = await tid('batch-results').innerText(); return t.includes('Files of type .rtf are not supported'); }, async () => t);
  assert(readdirSync(out).sort().join(',') === 'app.de.po,short.de.md', readdirSync(out).join(','));
  const po = readFileSync(join(out, 'app.de.po'), 'utf8');
  assert(po.includes('msgid "Settings"\nmsgstr "Einstellungen"') && po.includes('msgstr "Öffne die Tür."'), po);
  await tid('batch-run').click();
  await toastHas('0 of 3 files translated');
  assert((await tid('batch-results').innerText()).includes('The file exists already'), 'exists reported');
});

await check('memory: TMX import and export', async () => {
  await nav('history').click();
  await tid('tab-tm').click();
  await tid('tmx-import').click();
  await tid('tmx-in-path').fill(join(docs, 'memory.tmx'));
  await tid('tmx-in-ok').click();
  await toastHas('2 memory entries added');
  await page.locator('[data-testid="tm-table"] tbody tr', { hasText: 'Schliesse das Fenster.' }).waitFor();
  await tid('tmx-export').click();
  const p = join(out, 'memory.de.tmx');
  await tid('tmx-out-path').fill(p);
  await tid('tmx-out-ok').click();
  await toastHas(`Saved ${p}`);
  const x = readFileSync(p, 'utf8');
  assert(x.includes('<seg>Speichere die Datei.</seg>') && x.includes('<seg>Öffne die Tür.</seg>'), x.slice(0, 300));
});

await check('terminology: CSV import and TBX export', async () => {
  await nav('terms').click();
  await tid('terms-import').click();
  await tid('terms-in-path').fill(join(docs, 'glossary.csv'));
  await tid('terms-in-ok').click();
  await toastHas('2 added, 0 updated');
  await tid('terms-tbx').click();
  const p = join(out, 'glossary.tbx');
  await tid('terms-out-path').fill(p);
  await tid('terms-out-ok').click();
  await toastHas(`Saved ${p}`);
  const x = readFileSync(p, 'utf8');
  assert(x.includes('Einstellungen') && x.includes('Dokument') && x.includes('termEntry'), x.slice(0, 300));
});

await check('dictionaries: create, add an entry and import CSV', async () => {
  await nav('dicts').click();
  await tid('new-dict').first().click();
  await tid('dict-name').fill('Household');
  await tid('new-dict-ok').click();
  await page.locator('[data-testid="dicts"] tbody tr', { hasText: 'Household' }).waitFor();
  await tid('dict-add').click();
  await tid('pair-source').fill('door');
  await tid('pair-target').fill('Tür');
  await tid('pair-ok').click();
  await page.locator('[data-testid="dict-entries"] tbody tr', { hasText: 'Tür' }).waitFor();
  await tid('dict-import').click();
  await tid('dict-in-path').fill(join(docs, 'words.csv'));
  await tid('dict-in-ok').click();
  await toastHas('2 entries added');
  const d = ipc('dicts');
  assert(d.length === 1 && d[0].entries === 3, JSON.stringify(d));
  await tid('engine').selectOption('builtin');
  await waitText('[data-testid="sb-engine"]', 'Built-in');
  await nav('translate').click();
  await tid('source-text').fill('door');
  await tid('translate').click();
  await waitText('[data-testid="result"]', 'Tür');
});

await check('keyboard: Ctrl+number switches views and arrows move the segment selection', async () => {
  await page.keyboard.press('Control+2');
  await page.locator('[data-testid="docs"]').waitFor();
  await page.locator('[data-testid="docs"] tbody tr', { hasText: 'guide.md' }).click();
  await page.keyboard.press('Enter');
  await page.locator('[data-testid="segments"] tbody tr').nth(2).waitFor();
  await page.locator('[data-testid="segments"] tbody tr').first().click();
  await page.keyboard.press('ArrowDown');
  await eventually(async () => (await page.locator('[data-testid="segments"] tr[aria-selected="true"]').getAttribute('data-n')) === '2', 'moved to 2');
  await page.locator('[data-testid="segments"] tbody tr').first().click({ button: 'right' });
  await page.locator('.ot-menu').waitFor();
  assert((await page.locator('.ot-menu').innerText()).includes('Copy source to target'), 'context menu');
  await page.keyboard.press('Escape');
});

const segRows = page.locator('[data-testid="segments"] tbody tr');
const docList = async () => {
  await nav('translate').click();
  await tid('source-text').waitFor();
  await nav('documents').click();
  await page.locator('.ot-back, [data-testid="open-doc"]').first().waitFor();
  if (await page.locator('.ot-back').count()) await page.locator('.ot-back').click();
  await tid('open-doc').first().waitFor();
};
const reopen = async (name) => {
  await docList();
  await page.locator('[data-testid="docs"] tbody tr', { hasText: name }).dblclick();
  await waitText('[data-testid="doc-name"]', name);
};
const openDoc = async (name) => {
  await docList();
  await tid('open-doc').first().click();
  await tid('open-path').fill(join(docs, name));
  await tid('open-doc-ok').click();
  await waitText('[data-testid="doc-name"]', name);
  return ipc('documents').find((d) => d.name === name).id;
};
const sources = (id) => ipc('document', { id }).segments.map((s) => s.source);
const hintRows = page.locator('[data-testid="hints"] tbody tr');
const countsAre = (s) => eventually(async () => (await tid('quality-counts').innerText()) === s, async () => `counts ${await tid('quality-counts').innerText()}, expected ${s}`);

await check('documents: Excel, PowerPoint and ODT are translated and exported', async () => {
  for (const [name, res] of [['plan.xlsx', 'plan.de.xlsx'], ['talk.pptx', 'talk.de.pptx'], ['letter.odt', 'letter.de.odt']]) {
    const id = await openDoc(name);
    assert(sources(id).join('|') === 'Settings|Open the door.', `${name}: ${sources(id).join('|')}`);
    await tid('pretranslate').click();
    await toastHas('2 of 2 segments translated');
    await eventually(async () => (await segRows.nth(1).innerText()).includes('Öffne die Tür.'), 'translated');
    await tid('export').click();
    await tid('export-ok').click();
    await toastHas(`Saved ${join(docs, res)}`);
    const back = ipc('open_document', { path: join(docs, res), src: 'de', tgt: 'en' }).id;
    assert(sources(back).join('|') === 'Einstellungen|Öffne die Tür.', `${res}: ${sources(back).join('|')}`);
    ipc('delete_document', { id: back });
  }
  const orig = readFileSync(join(docs, 'plan.xlsx'));
  assert(orig.equals(zip(XLSX)), 'original untouched');
});

let report;
await check('documents: split and join segments with undo', async () => {
  report = await openDoc('report.txt');
  assert(sources(report).length === 5, sources(report).join('|'));
  await segRows.first().click();
  await eventually(async () => (await tid('ed-source').innerText()).startsWith('Open the red door'), 'editor shows the first segment');
  await tid('ed-target').fill('Öffne die rote Tür; schliesse sie.');
  await tid('split-seg').click();
  await dialog('split').waitFor();
  assert(ipc('document', { id: report }).segments[0].target.startsWith('Öffne'), 'unsaved text is saved first');
  assert((await dialog('split').locator('[data-testid="split-source"] .ot-split-b').allInnerTexts()).join('').trim() === 'close it.', 'suggested place');
  await shot('opentranslate-split-light-1280.png');
  await tid('split-source').press('ArrowLeft');
  assert((await dialog('split').locator('[data-testid="split-source"] .ot-split-b').allInnerTexts()).join('').trim().startsWith('door;'), 'arrow moves the place');
  await tid('split-source').press('ArrowRight');
  await tid('split-ok').click();
  await toastHas('Segment 1 split');
  await eventually(async () => (await segRows.count()) === 6, 'six segments');
  let s = ipc('document', { id: report }).segments;
  assert(s[0].source === 'Open the red door;' && s[0].target === 'Öffne die rote Tür;', JSON.stringify(s[0]));
  assert(s[1].source === 'close it.' && s[1].target === 'schliesse sie.', JSON.stringify(s[1]));

  await tid('join-seg').click();
  await toastHas('Segments 1 and 2 joined');
  await eventually(async () => (await segRows.count()) === 5, 'joined');
  s = ipc('document', { id: report }).segments;
  assert(s[0].source === 'Open the red door; close it.' && s[0].target === 'Öffne die rote Tür; schliesse sie.', JSON.stringify(s[0]));
  await page.keyboard.press('Control+z');
  await eventually(async () => (await segRows.count()) === 6, 'join undone');
  await segRows.nth(1).click();
  await eventually(async () => (await tid('ed-target').inputValue()) === 'schliesse sie.', 'second segment open');
  await tid('ed-target').fill('mach sie zu.');
  await tid('ed-target').press('Control+s');
  await eventually(() => ipc('document', { id: report }).segments[1].target === 'mach sie zu.', 'saved');
  await tid('undo').click();
  await dialog('undo-changed').waitFor();
  await dialog('undo-changed').getByRole('button', { name: 'Cancel' }).click();
  assert(sources(report).length === 6, 'nothing undone after cancel');
  await tid('undo').click();
  await dialog('undo-changed').locator('[data-testid="ask-ok"]').click();
  await eventually(async () => (await segRows.count()) === 5, 'split undone');
  await eventually(async () => await tid('undo').isDisabled(), 'nothing left to undo');
  await segRows.nth(1).click();
  await eventually(async () => (await tid('ed-source').innerText()).startsWith('Pay'), 'last segment of the paragraph');
  assert(await tid('join-seg').isDisabled(), 'no join across paragraphs');
});

await check('documents: quality check lists, jumps, ignores and can be configured', async () => {
  const targets = ['Öffne die rote Tür; schliesse sie.', 'Zahle {name} jetzt  1234.60', 'Besuche heute https://example.com.', 'Speichere die Datei.', 'Sichere die Datei.'];
  targets.forEach((target, i) => ipc('update_segment', { doc: report, n: i + 1, target, status: 'translated', force: true }));
  await reopen('report.txt');
  await tid('quality').click();
  await countsAre('Errors: 1, hints: 3');
  const text = await tid('hints').innerText();
  for (const x of ['Numbers and dates', 'missing: 1,234.50', 'Double spaces', 'Same source, different translation', '«.» is missing at the end']) assert(text.includes(x), `${x} not in ${text}`);
  await tid('seg-filter').selectOption('approved');
  await eventually(async () => (await segRows.count()) === 0, 'filtered');
  await page.locator('[data-testid="hints"] tr[data-rule="numbers"]').click();
  await eventually(async () => (await page.locator('[data-testid="segments"] tr[aria-selected="true"]').getAttribute('data-n').catch(() => null)) === '2', 'jumped');
  await shot('opentranslate-quality-light-1280.png');
  await page.locator('[data-testid="hints"] tr[data-rule="spaces"] button').click();
  await countsAre('Errors: 1, hints: 2');
  await reopen('report.txt');
  await tid('quality').click();
  await countsAre('Errors: 1, hints: 2');
  await tid('show-ignored').check();
  await eventually(async () => (await hintRows.count()) === 4, 'ignored hint shown');
  await page.locator('[data-testid="hints"] tr[data-rule="spaces"] button').click();
  await countsAre('Errors: 1, hints: 3');
  await tid('quality-rules').click();
  await dialog('quality-rules').locator('[data-rule="inconsistent"]').uncheck();
  await countsAre('Errors: 1, hints: 2');
  assert(ipc('settings').quality_off.join() === 'inconsistent', JSON.stringify(ipc('settings').quality_off));
  await dialog('quality-rules').locator('[data-rule="inconsistent"]').check();
  await countsAre('Errors: 1, hints: 3');
  await tid('rules-close').click();

  await tid('export').click();
  await waitText('[data-testid="export-quality"]', 'errors: 1, hints: 3');
  await tid('export-ok').click();
  await toastHas('Quality check – errors: 1, hints: 3');
  assert(readFileSync(join(docs, 'report.de.txt'), 'utf8').includes('1234.60'), 'export is not blocked');
  await segRows.nth(1).click();
  await eventually(async () => (await tid('ed-target').inputValue()).includes('1234.60'), 'segment 2 open');
  await tid('ed-target').fill('Zahle jetzt 1’234.50 an {name}.');
  await tid('ed-target').press('Control+s');
  await countsAre('Errors: 0, hints: 1');
});

await check('German at 960 px: nothing overflows in the editor, quality check and dialogs', async () => {
  await page.evaluate(() => { localStorage.setItem('opentranslate.lang', 'de'); localStorage.setItem('opentranslate.theme', 'dark'); });
  await page.setViewportSize({ width: 960, height: 640 });
  await page.reload();
  ipc('update_segment', { doc: report, n: 2, target: 'Zahle {name} jetzt  1234.60', status: 'translated', force: true });
  const fits = async (where) => {
    const bad = await page.evaluate(() => [...document.querySelectorAll('.ot-toolbar, [data-testid="statusbar"], .ot-filterbar, .ot-sub-head, .ot-ed-actions, .ot-qa, dialog[open], .ou-dialog-body, .ou-dialog-foot, .ot-rules')].flatMap((el) => {
      const r = el.getBoundingClientRect();
      if (!r.width) return [];
      const over = [...el.querySelectorAll('button, select, input, .ou-check, b')].filter((c) => c.closest('dialog') === el.closest('dialog')).filter((c) => { const x = c.getBoundingClientRect(); return x.width && (x.right > r.right + 1 || x.left < r.left - 1); }).map((c) => c.innerText || c.dataset.testid);
      return el.scrollWidth > el.clientWidth + 1 || over.length || r.right > innerWidth + 1 ? [`${el.className || el.dataset.testid} ${el.scrollWidth}>${el.clientWidth} ${over.join(',')}`] : [];
    }));
    assert(!bad.length, `${where}: ${bad.join(' | ')}`);
  };
  await reopen('report.txt');
  await tid('quality').click();
  await countsAre('Fehler: 1, Hinweise: 3');
  await page.locator('[data-testid="hints"] tr[data-rule="spaces"] button').click();
  await tid('show-ignored').waitFor();
  await page.locator('[data-testid="hints"] tr[data-rule="numbers"]').click();
  await tid('ed-target').waitFor();
  await fits('editor');
  await shot('opentranslate-quality-de-dark-960.png');
  await tid('quality-rules').click();
  await dialog('quality-rules').waitFor();
  await fits('rules');
  await shot('opentranslate-rules-de-dark-960.png');
  await tid('rules-close').click();
  await tid('split-seg').click();
  await dialog('split').waitFor();
  await fits('split');
  await shot('opentranslate-split-de-dark-960.png');
  await dialog('split').getByRole('button', { name: 'Abbrechen' }).click();
  await tid('export').click();
  await tid('export-quality').waitFor();
  await fits('export');
  await shot('opentranslate-export-de-dark-960.png');
  await tid('export-show').click();
  await tid('quality-panel').waitFor();
  await page.setViewportSize({ width: 1280, height: 720 });
  await fits('1280');
  await shot('opentranslate-quality-de-dark-1280.png');
  await page.evaluate(() => { localStorage.setItem('opentranslate.lang', 'en'); localStorage.setItem('opentranslate.theme', 'light'); });
  await page.reload();
  await waitText('.ou-nav', 'Translate');
});

await check('German with Swiss formats', async () => {
  await page.keyboard.press('Control+8');
  await tid('ui-lang').selectOption('de');
  await waitText('.ou-nav', 'Übersetzen');
  await page.keyboard.press('Control+2');
  await page.locator('[data-testid="docs"]').waitFor();
  await eventually(async () => /\d\d\.\d\d\.\d{4}, \d\d:\d\d/.test(await page.locator('[data-testid="docs"]').innerText()), async () => await page.locator('[data-testid="docs"]').innerText());
  await eventually(async () => (await sb()).includes('Speicher: '), async () => await sb());
  await shot('opentranslate-de-light-1280.png');
  await page.keyboard.press('Control+8');
  await tid('ui-lang').selectOption('en');
  await waitText('.ou-nav', 'Translate');
});

await check('no console errors', async () => {
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) {
  await page.evaluate(() => { localStorage.setItem('opentranslate.theme', 'light'); localStorage.setItem('opentranslate.view', 'engines'); });
  await page.reload();
  await page.locator('tr[data-engine="deepl"]').click();
  await waitText('[data-testid="engine-state"]', 'Ready');
  await shot('opentranslate-engines-light-1280.png');
  await page.evaluate(() => { localStorage.setItem('opentranslate.theme', 'dark'); localStorage.setItem('opentranslate.view', 'documents'); });
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await page.locator('[data-testid="docs"] tbody tr', { hasText: 'guide.md' }).dblclick();
    await page.locator('[data-testid="segments"] tbody tr').nth(2).click();
    await page.waitForFunction(() => document.querySelector('.ot-editor') && !document.querySelector('.ot-editor').innerText.includes('Loading'));
    await shot(`opentranslate-dark-${w}.png`);
  }
}

await browser.close();
await server.close();
await fake.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
