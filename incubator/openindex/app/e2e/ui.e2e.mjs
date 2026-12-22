import { createServer } from 'vite';
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, renameSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { createServer as httpServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { makeCorpus, makeMore, MARKER } from './fixture.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = 'openindex' + (process.platform === 'win32' ? '.exe' : '');
const bin = process.env.OPENINDEX_BIN ?? resolve(process.env.CARGO_TARGET_DIR ?? resolve(app, '../target'), 'debug', exe);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build -p openindex-cli), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openindex-e2e-'));
const root = join(dir, 'docs');
const data = join(dir, 'data');
makeCorpus(root);
process.env.OPENINDEX_BIN = bin;
process.env.OPENINDEX_BRIDGE_DATA = data;

const llm = [];
const fake = httpServer((req, res) => {
  let body = '';
  req.on('data', (c) => (body += c));
  req.on('end', () => {
    llm.push({ method: req.method, url: req.url, body });
    res.setHeader('content-type', 'application/json');
    if (req.url === '/v1/models') res.end(JSON.stringify({ data: [{ id: 'fake-model' }] }));
    else if (req.url === '/v1/chat/completions') res.end(JSON.stringify({ choices: [{ message: { content: 'Fake model says: service the compressor every eighteen months [1].' } }] }));
    else { res.statusCode = 404; res.end('{}'); }
  });
});
await new Promise((r) => fake.listen(0, '127.0.0.1', r));
const llmUrl = `http://127.0.0.1:${fake.address().port}`;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5234, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name);
    console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`);
    if (process.env.FAIL_SHOTS) await page.screenshot({ path: join(process.env.FAIL_SHOTS, `fail-${failures.length}.png`) }).catch(() => undefined);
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
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error' && !m.text().includes('Failed to load resource')) errors.push(m.text()); });
await page.goto('http://localhost:5234/');

const sb = () => page.locator('.ou-statusbar').innerText();
const waitText = (sel, s, timeout = 60000) => page.waitForFunction(([a, b]) => [...document.querySelectorAll(a)].some((e) => e.innerText.includes(b)), [sel, s], { timeout });
const toastHas = (s) => waitText('.ou-toast', s);
const nav = (label) => page.locator('.ou-nav button', { hasText: label }).first();
const results = () => page.locator('.oi-results > li');
const dialog = (id) => page.locator(`dialog[data-dialog="${id}"]`);
const search = async (q, mode = 0, label = 'Search', word = 'document') => {
  const box = page.getByRole('searchbox', { name: label });
  await box.fill('');
  await box.press('Escape');
  await page.waitForFunction((w) => !document.querySelector('.oi-head-text b')?.innerText.includes(w), word);
  await page.locator('.oi-seg button').nth(mode).click();
  await box.fill(q);
  await box.press('Enter');
  await page.waitForFunction((w) => document.querySelector('.oi-head-text b')?.innerText.includes(w), word);
};
const settings = async (fn) => {
  await page.locator('.oi-toolbar button.ou-icon-btn').last().click();
  await dialog('settings').getByTestId('gen-enabled').waitFor();
  await fn(dialog('settings'));
};
const indexed = (n) => page.waitForFunction((x) => document.querySelector('.ou-statusbar')?.innerText.includes(x), `${n} documents`, { timeout: 120000 });

await check('an empty index shows how to start and the status bar reports no network use', async () => {
  await waitText('.ou-empty', 'Add folder');
  assert((await page.getByTestId('sb-net').innerText()) === 'Offline: no network use', await page.getByTestId('sb-net').innerText());
  assert((await sb()).includes('0 documents'), await sb());
});

await check('a relative folder path is refused with a translated message', async () => {
  await page.getByRole('toolbar').getByRole('button', { name: 'Add folder' }).click();
  await dialog('add-folder').getByTestId('folder-path').fill('relative/docs');
  await dialog('add-folder').getByRole('button', { name: 'Add and index' }).click();
  await waitText('dialog[data-dialog="add-folder"]', 'Not an absolute path: relative/docs');
  await dialog('add-folder').getByRole('button', { name: 'Cancel' }).click();
  await dialog('add-folder').waitFor({ state: 'detached' });
});

await check('adding the folder indexes the documents and lists the legacy file as not indexed', async () => {
  await page.getByRole('toolbar').getByRole('button', { name: 'Add folder' }).click();
  await dialog('add-folder').getByTestId('folder-path').fill(root);
  await dialog('add-folder').getByRole('button', { name: 'Add and index' }).click();
  await indexed(6);
  await toastHas('Indexing finished');
  assert((await nav('Not indexed').innerText()).includes('1'), await nav('Not indexed').innerText());
  await nav('Not indexed').click();
  const row = page.locator('.oi-problems tr[data-status="unsupported"]');
  assert((await row.innerText()).includes('old-budget.xls'), await row.innerText());
  await nav('Indexing').click();
  await page.locator('.oi-progress-block[data-state="finished"]').waitFor();
  assert((await page.locator('[data-count="added"]').innerText()) === '6', 'added count');
  assert((await page.locator('[data-count="failed"]').innerText()) === '1', 'failed count');
});

await check('an overlapping folder is refused', async () => {
  await page.getByRole('toolbar').getByRole('button', { name: 'Add folder' }).click();
  await dialog('add-folder').getByTestId('folder-path').fill(join(root, 'notes'));
  await dialog('add-folder').getByRole('button', { name: 'Add and index' }).click();
  await waitText('dialog[data-dialog="add-folder"]', 'overlaps with the indexed folder');
  await dialog('add-folder').getByRole('button', { name: 'Cancel' }).click();
});

await check('hybrid search finds the PDF page and the preview opens at the cited passage', async () => {
  await search('compressor maintenance');
  const first = results().first();
  assert((await first.locator('.oi-rhead').innerText()).includes('heat-pump.pdf'), await first.innerText());
  assert((await first.locator('.oi-cite').first().innerText()) === 'page 2', await first.locator('.oi-cite').first().innerText());
  assert(!(await page.locator('.oi-results').innerText()).includes('node_modules'), 'excluded folder in results');
  await first.locator('.oi-passage').first().click();
  await page.getByTestId('preview-cite').waitFor();
  assert((await page.getByTestId('preview-cite').innerText()) === 'page 2', 'cite');
  assert((await page.locator('[data-testid="preview-text"] mark').innerText()).includes('compressor maintenance interval is eighteen months'), await page.locator('[data-testid="preview-text"] mark').innerText());
  assert((await page.locator('.oi-segsel').inputValue()) === '2', 'segment selector on page 2');
  if (shots) await page.screenshot({ path: join(shots, 'openindex-search-light-1280.png') });
});

await check('keyword mode stems German words and cites the DOCX page and paragraph', async () => {
  await search('Kündigungsfristen', 1);
  assert((await results().count()) === 1, `results ${await results().count()}`);
  const r = await results().first().innerText();
  assert(r.includes('lease.docx') && r.includes('page 1, paragraph'), r);
  assert((await results().first().locator('.oi-snip mark').first().innerText()) === 'Kündigungsfrist', 'highlight');
});

await check('Escape discards a search that is still running', async () => {
  let release;
  const held = new Promise((r) => { release = r; });
  await page.route('**/__bridge/search', async (route) => { await held; await route.continue(); });
  const box = page.locator('input[type="search"]');
  await box.fill('compressor');
  await page.locator('.oi-searchform').evaluate((f) => f.requestSubmit());
  await box.press('Escape');
  release();
  await page.waitForTimeout(1500);
  await page.unroute('**/__bridge/search');
  assert(!(await page.locator('.oi-results').count()), 'results came back after Escape');
});

await check('similar-words mode tolerates typos', async () => {
  await search('compresor maintenence', 2);
  assert((await results().first().innerText()).includes('heat-pump.pdf'), await results().first().innerText());
});

await check('type filter limits results and arrow keys move the selection', async () => {
  await search('schedule checklist minutes plan');
  assert((await results().count()) >= 3, `results ${await results().count()}`);
  await page.locator('.oi-filters label', { hasText: 'PDF' }).click();
  await page.waitForFunction(() => [...document.querySelectorAll('.oi-results .oi-fmt')].every((e) => e.textContent === 'PDF'));
  assert((await results().count()) === 1, 'only the PDF');
  await page.getByRole('button', { name: 'Clear filters' }).click();
  await page.waitForFunction(() => document.querySelectorAll('.oi-results > li').length >= 3);
  await page.getByRole('searchbox', { name: 'Search' }).focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.waitForFunction(() => document.querySelector('.oi-results > li[aria-selected="true"]')?.getAttribute('data-result') === '2');
  await page.keyboard.press('Control+3');
  await page.waitForFunction(() => document.querySelector('.ou-nav button[aria-current="page"]')?.innerText.includes('Folders'));
  await page.keyboard.press('Control+1');
});

await check('a question gives an extract labelled as not generated, with numbered sources', async () => {
  await page.keyboard.press('Control+2');
  const q = page.getByRole('textbox', { name: 'Ask a question' });
  await q.fill('How often is the compressor maintenance due?');
  await q.press('Enter');
  await page.getByTestId('extract').waitFor();
  let ex;
  await eventually(async () => { ex = await page.getByTestId('extract').innerText(); return ex.includes('extract, not generated') && ex.includes('eighteen months') && ex.includes('[1]'); }, async () => ex);
  assert(await page.getByTestId('generated').count() === 0, 'no generated answer');
  assert(await page.getByTestId('generate').isDisabled(), 'generation checkbox disabled');
  await page.getByTestId('extract').locator('.oi-ref').first().click();
  await page.waitForFunction(() => document.querySelector('[data-testid="preview-cite"]')?.innerText === 'page 2');
});

await check('plain http to another computer is refused in the settings', async () => {
  await settings(async (d) => {
    await d.getByTestId('gen-enabled').check();
    await d.getByTestId('gen-endpoint').fill('http://192.0.2.10:8080');
    await d.getByTestId('gen-model').fill('remote-model');
    await d.getByRole('button', { name: 'Save' }).click();
    await waitText('dialog[data-dialog="settings"]', 'must use https://');
    await d.getByRole('button', { name: 'Cancel' }).click();
  });
  assert((await page.getByTestId('sb-net').innerText()) === 'Offline: no network use', 'still offline');
  assert(llm.length === 0, 'no request');
});

await check('a loopback endpoint answers the check and generates an answer from the passages only', async () => {
  await settings(async (d) => {
    await d.getByTestId('gen-enabled').check();
    await d.getByTestId('gen-endpoint').fill(llmUrl);
    await d.getByTestId('gen-model').fill('fake-model');
    await d.getByRole('button', { name: 'Check endpoint' }).click();
    await waitText('[data-testid="endpoint-models"]', 'fake-model');
    await d.getByRole('button', { name: 'Save' }).click();
  });
  await toastHas('Settings saved');
  await waitText('[data-testid="sb-net"]', '(this computer)');
  await page.getByTestId('generate').check();
  await page.getByRole('button', { name: 'Ask', exact: true }).click();
  await page.getByTestId('generated').waitFor();
  let g;
  await eventually(async () => { g = await page.getByTestId('generated').innerText(); return g.includes('Fake model says') && g.includes('generated by fake-model'); }, async () => g);
  const chat = llm.filter((r) => r.url === '/v1/chat/completions');
  assert(chat.length === 1, `chat requests ${chat.length}`);
  const body = JSON.parse(chat[0].body);
  const sent = JSON.stringify(body);
  assert(body.model === 'fake-model' && sent.includes('eighteen months'), 'passage sent');
  assert(!sent.includes(MARKER) && !sent.includes('Entry 700:'), 'unrelated text was sent');
  assert(sent.length < 12000, `sent ${sent.length} chars`);
  if (shots) await page.screenshot({ path: join(shots, 'openindex-ask-light-1280.png') });
});

await check('an endpoint on another computer asks before sending and sends nothing on cancel', async () => {
  await settings(async (d) => {
    await d.getByTestId('gen-endpoint').fill('https://llm.example.invalid');
    await d.getByRole('button', { name: 'Save' }).click();
  });
  await waitText('[data-testid="sb-net"]', '(asks before sending)');
  const before = llm.length;
  await page.getByTestId('generate').check();
  await page.getByRole('button', { name: 'Ask', exact: true }).click();
  await dialog('send').waitFor();
  assert((await dialog('send').getByTestId('send-endpoint').innerText()).startsWith('https://llm.example.invalid'), 'endpoint shown');
  const rows = await dialog('send').locator('tbody tr').allInnerTexts();
  assert(rows.length >= 1 && rows.length <= 5 && rows[0].includes('heat-pump.pdf') && rows[0].includes('page 2'), rows.join(' | '));
  assert((await dialog('send').locator('header').innerText()) === 'Send passages to llm.example.invalid?', await dialog('send').locator('header').innerText());
  if (shots) await page.screenshot({ path: join(shots, 'openindex-confirm-light-1280.png') });
  await dialog('send').getByRole('button', { name: 'Cancel' }).click();
  await toastHas('Nothing was sent');
  assert(llm.length === before, 'a request was made');
  await settings(async (d) => {
    await d.getByTestId('gen-enabled').uncheck();
    await d.getByRole('button', { name: 'Save' }).click();
  });
  await waitText('[data-testid="sb-net"]', 'Offline: no network use');
});

await check('German UI uses Swiss number and date formats', async () => {
  await settings(async (d) => {
    await d.getByRole('combobox', { name: 'Language' }).selectOption('de');
    await d.getByRole('button', { name: 'Abbrechen' }).click();
  });
  await waitText('.ou-nav', 'Suchergebnisse');
  const s = await sb();
  assert(/\d’\d{3} Passagen/.test(s) && s.includes('Offline: keine Netzwerknutzung'), s);
  await page.keyboard.press('Control+1');
  await search('night train passport compressor', 0, 'Suchen', 'Dokument');
  assert((await results().first().innerText()).includes('12.03.2026'), await results().first().innerText());
  await results().first().locator('.oi-passage').first().click();
  await page.locator('.oi-docprops').waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'openindex-de-light-1280.png') });
  await settings(async (d) => {
    await d.getByRole('combobox', { name: 'Sprache' }).selectOption('en');
    await d.getByRole('button', { name: 'Cancel' }).click();
  });
  await waitText('.ou-nav', 'Search results');
});

if (shots) {
  const shoot = async (name) => {
    await search('compressor schedule checklist minutes plan');
    await results().first().locator('.oi-passage').first().click();
    await page.locator('[data-testid="preview-text"] mark').waitFor();
    await page.screenshot({ path: join(shots, name) });
  };
  const ready = () => page.waitForFunction(() => /\d documents/.test(document.querySelector('.ou-statusbar')?.innerText ?? ''));
  await page.evaluate(() => localStorage.setItem('openindex.theme', 'light'));
  await page.reload();
  await ready();
  await page.keyboard.press('Control+3');
  await page.locator('.oi-folders tbody tr').first().click();
  await page.locator('.oi-details-body form').waitFor();
  await page.screenshot({ path: join(shots, 'openindex-folders-light-1280.png') });
  await shoot('openindex-light-1280.png');
  await page.evaluate(() => localStorage.setItem('openindex.theme', 'dark'));
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await ready();
    await shoot(`openindex-dark-${w}.png`);
  }
  await page.evaluate(() => localStorage.setItem('openindex.theme', 'system'));
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.reload();
  await ready();
}

await check('changed, deleted and renamed files are picked up incrementally', async () => {
  appendFileSync(join(root, 'notes/meeting.txt'), '\nAction: order quasarfluff samples for the lab.\n');
  utimesSync(join(root, 'notes/meeting.txt'), new Date(), new Date(Date.now() + 5000));
  rmSync(join(root, 'notes/travel.html'));
  renameSync(join(root, 'notes/garden.md'), join(root, 'notes/garden-plan.md'));
  await page.keyboard.press('Control+5');
  await page.locator('.oi-progress-block').waitFor();
  await page.keyboard.press('F5');
  await page.waitForFunction(() => document.querySelector('[data-count="updated"]')?.textContent === '1' && document.querySelector('.oi-progress-block')?.getAttribute('data-state') === 'finished', null, { timeout: 120000 });
  assert((await page.locator('[data-count="removed"]').innerText()) === '1', 'removed');
  assert((await page.locator('[data-count="renamed"]').innerText()) === '1', 'renamed');
  assert((await page.locator('[data-count="unchanged"]').innerText()) === '4', `unchanged ${await page.locator('[data-count="unchanged"]').innerText()}`);
  await indexed(5);
  await search('quasarfluff');
  assert((await results().count()) === 1 && (await results().first().innerText()).includes('meeting.txt'), await page.locator('.oi-main').innerText());
  await search('night train Vienna', 1);
  assert((await results().count()) === 0, 'deleted file still found');
});

await check('folder exclusions are saved and applied by indexing the folder again', async () => {
  await page.keyboard.press('Control+3');
  await page.locator('.oi-folders tbody tr').first().click();
  const side = page.locator('.oi-details-body');
  await side.getByRole('textbox', { name: 'Exclude' }).fill('**/archive/**');
  await side.getByRole('button', { name: 'Save' }).click();
  await toastHas('Folder settings saved');
  await side.getByRole('button', { name: 'Index this folder' }).click();
  await indexed(4);
  await page.waitForFunction(() => !document.querySelector('.oi-folders tbody tr td:nth-child(3) button'));
  assert((await page.locator('.oi-folders tbody tr').first().innerText()).includes("4"), await page.locator('.oi-folders tbody tr').first().innerText());
});

await check('removing the folder deletes its documents from the index', async () => {
  await page.locator('.oi-folders tbody tr').first().click();
  await page.locator('.oi-details-body').getByRole('button', { name: 'Remove from index' }).click();
  await page.locator('dialog[aria-labelledby="confirm-title"] button.ou-danger').click();
  await toastHas('Folder removed');
  await indexed(0);
  await waitText('.oi-main .ou-empty', 'The index is empty');
  await search('compressor');
  assert((await results().count()) === 0, 'results after removal');
});

await check('e-mail, RTF, EPUB and speaker notes are found with their place', async () => {
  const more = join(dir, 'more');
  const n = makeMore(more);
  await page.getByRole('toolbar').getByRole('button', { name: 'Add folder' }).click();
  await dialog('add-folder').getByTestId('folder-path').fill(more);
  assert(!(await dialog('add-folder').getByTestId('folder-watch').isChecked()), 'keep up to date must be off by default');
  await dialog('add-folder').getByRole('button', { name: 'Add and index' }).click();
  await indexed(n);
  for (const [q, file, cite] of [
    ['Lieferfrist', 'Offerte für die Wärmepumpe', 'line 1'],
    ['Wolfram', 'Offerte für die Wärmepumpe', 'attachment ‘liste.txt’, line 1'],
    ['Zeitungsabonnement', 'Abo beenden', 'paragraph 1'],
    ['Eierschalen', 'Gartenbuch', 'chapter 2'],
    ['Sponsoren', 'start.pptx', 'notes for slide 1'],
  ]) {
    await search(q, 1);
    let r;
    await eventually(async () => { r = await results().first().innerText(); return r.includes(file) && r.includes(cite); }, () => `${q}: ${r}`);
  }
  await page.locator('.oi-filters label', { hasText: 'E-mails' }).click();
  await search('Lieferfrist', 1);
  await eventually(async () => (await results().count()) === 1 && (await results().first().locator('.oi-fmt').innerText()) === 'EML', 'only the mail');
  await page.getByRole('button', { name: 'Clear filters' }).click();
  assert(!(await page.title()).includes('pwned'), 'script ran');
  assert((await page.locator('.oi-preview img').count()) === 0, 'image rendered');
});

const reopen = async () => { await page.reload(); await page.waitForFunction(() => /\d (documents|Dokumente)/.test(document.querySelector('.ou-statusbar')?.innerText ?? '')); };
const patch = async (cmd, fn) => page.route('**/__bridge/call', async (route) => {
  if (JSON.parse(route.request().postData()).cmd !== cmd) return route.fallback();
  const r = await route.fetch();
  const j = await r.json();
  fn(j.ok);
  await route.fulfill({ json: j });
});

await check('keep up to date is switched per folder and says when a folder cannot be watched', async () => {
  let state = 'active';
  await patch('folders', (l) => { for (const f of l) { f.watch_state = f.watch ? state : null; f.watch_error = state === 'limit' ? 'OS file watch limit reached' : null; } });
  await page.keyboard.press('Control+3');
  await page.locator('.oi-folders tbody tr').first().click();
  const side = page.locator('.oi-details-body');
  const said = (s) => eventually(async () => (await side.getByTestId('watch-state').innerText()) === s, async () => side.getByTestId('watch-state').innerText());
  await said('off');
  await side.getByTestId('folder-watch').check();
  await side.getByRole('button', { name: 'Save' }).click();
  await toastHas('indexed automatically');
  await said('on, folder is watched');
  assert((await side.getByTestId('watch-fail').count()) === 0, 'no warning');
  state = 'limit';
  await reopen();
  await page.keyboard.press('Control+3');
  await page.locator('.oi-folders tbody tr').first().click();
  await said('not watched');
  await eventually(async () => (await side.getByTestId('watch-fail').innerText()).includes('system limit for watched folders is reached'), 'reason');
  await eventually(async () => (await page.locator('.oi-folders tbody tr').first().innerText()).includes('not watched'), 'badge');
  if (shots) {
    await page.evaluate(() => { localStorage.setItem('openindex.theme', 'dark'); localStorage.setItem('openindex.lang', 'de'); });
    await reopen();
    await page.keyboard.press('Control+3');
    await page.locator('.oi-folders tbody tr').first().click();
    await side.getByTestId('watch-fail').waitFor();
    await page.screenshot({ path: join(shots, 'openindex-watch-de-dark-1280.png') });
    await page.keyboard.press('Control+1');
    await search('Wolfram', 1, 'Suchen', 'Dokument');
    await results().first().locator('.oi-passage').first().click();
    await page.locator('[data-testid="preview-text"] mark').waitFor();
    await page.screenshot({ path: join(shots, 'openindex-mail-de-dark-1280.png') });
    await page.evaluate(() => { localStorage.setItem('openindex.theme', 'system'); localStorage.setItem('openindex.lang', 'en'); });
    await reopen();
  }
  await page.unroute('**/__bridge/call');
});

await check('an automatic run refreshes the counts and the open search without a message', async () => {
  await page.keyboard.press('Control+1');
  await search('Lieferfrist', 1);
  await eventually(async () => (await results().count()) === 1, 'one result');
  writeFileSync(join(dir, 'more/neu.txt'), 'Die Lieferfrist wurde verlängert.');
  const run = spawnSync(bin, ['--data', data, 'index', '-q']);
  assert(run.status === 0, String(run.stderr));
  await patch('index_status', (p) => { p.auto = true; });
  await eventually(async () => (await results().count()) === 2, async () => `results ${await results().count()}`);
  await indexed(5);
  assert((await page.locator('.ou-toast', { hasText: 'Indexing finished' }).count()) === 0, 'no message');
  await page.unroute('**/__bridge/call');
});

await check('no console errors', async () => {
  assert(errors.length === 0, errors.join('\n'));
});

await browser.close();
await server.close();
fake.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
