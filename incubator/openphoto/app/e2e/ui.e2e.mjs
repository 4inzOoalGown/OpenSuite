import { createServer } from 'vite';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENPHOTO_BIN ?? join(process.env.CARGO_TARGET_DIR ?? resolve(app, '../target'), 'debug', `openphoto${exe}`);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build -p openphoto-cli), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openphoto-e2e-'));
const photos = join(dir, 'photos');
const data = join(dir, 'data');
const out = join(dir, 'out');
mkdirSync(out);
execFileSync(bin, ['synth', photos]);
writeFileSync(join(photos, 'patches.png.xmp'), '<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Test chart</rdf:li></rdf:Alt></dc:title></rdf:Description></rdf:RDF></x:xmpmeta>');
writeFileSync(join(photos, 'day2', 'noise.xmp'), '<x:xmpmeta');
const raw = JSON.parse(execFileSync(bin, ['--data', data, 'ipc', 'info', '{}'], { encoding: 'utf8' })).ok.raw_decoder !== null;
const hashes = () => readdirSync(photos, { recursive: true }).filter((f) => !String(f).endsWith('.xmp')).sort()
  .map((f) => { const p = join(photos, String(f)); try { return `${f}:${createHash('sha256').update(readFileSync(p)).digest('hex')}`; } catch { return String(f); } }).join('|');
const before = hashes();
process.env.OPENPHOTO_BIN = bin;
process.env.OPENPHOTO_BRIDGE_DATA = data;

const ipc = (cmd, args = {}) => {
  const r = JSON.parse(execFileSync(bin, ['--data', data, 'ipc', cmd, JSON.stringify(args)], { encoding: 'utf8' }));
  if ('err' in r) throw new Error(r.err);
  return r.ok;
};
const byName = (name) => ipc('photos', { filter: {} }).find((p) => p.name === name && !p.copy_name);

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5266, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name);
    console.log(`FAIL ${name}\n     ${String(e.message).split('\n')[0]}`);
    if (process.env.FAIL_SHOTS) await page.screenshot({ path: join(process.env.FAIL_SHOTS, `fail-${failures.length}.png`) }).catch(() => {});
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
const until = async (f, what, ms = 15000) => {
  const end = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out: ${what}`);
    await new Promise((r) => setTimeout(r, 100));
  }
};

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error' && !m.text().includes('Failed to load resource')) errors.push(m.text()); });
await page.goto('http://localhost:5266/');

const cells = () => page.locator('[data-testid="grid"] [role="option"]');
const cell = (name) => page.locator('[data-testid="grid"] [role="option"]', { hasText: name }).first();
const nav = (label) => page.locator('.ou-nav button', { hasText: label }).first();
const dialog = (id) => page.locator(`dialog[data-dialog="${id}"]`);
const closeReport = async () => { for (const id of ['import-result', 'export-result']) if (await dialog(id).isVisible()) await dialog(id).getByRole('button', { name: 'Close' }).click(); };
const expectedPhotos = raw ? 5 : 4;
const blur = () => page.evaluate(() => (document.activeElement instanceof HTMLElement ? document.activeElement.blur() : undefined));
const library = async () => { await blur(); await page.getByRole('tab', { name: 'Library' }).click(); };
const shot = async (name) => {
  if (!shots) return;
  for (const b of await page.locator('.ou-toast button').all()) await b.click().catch(() => {});
  await until(async () => (await page.locator('.ou-toast').count()) === 0, 'toasts closed');
  await page.screenshot({ path: join(shots, name) });
};

await check('empty catalogue offers an import', async () => {
  await page.locator('.op-empty', { hasText: 'The catalogue is empty' }).waitFor();
  assert(await page.locator('.ou-statusbar').innerText().then((s) => s.includes('0 photos in catalogue')), 'status bar count');
});

await check('import adds the synthetic folder by reference and reports unsupported and broken files', async () => {
  await page.keyboard.press('Control+Shift+I');
  await page.getByTestId('import-path').fill(photos);
  await dialog('import').getByRole('button', { name: 'Import' }).click();
  await dialog('import-result').waitFor();
  let txt;
  await eventually(async () => { txt = await dialog('import-result').innerText(); return txt.includes(`${expectedPhotos} added`) && txt.includes('1 not supported') && txt.includes('1 failed') && txt.includes('broken.jpg'); }, async () => txt);
  assert(txt.includes('1 XMP sidecar read') && txt.includes('noise.xmp') && txt.includes('damaged or not valid'), txt);
  assert(byName('patches.png').title === 'Test chart' && byName('patches.png').rating === 0, 'title from the sidecar');
  await closeReport();
  await until(async () => (await cells().count()) === expectedPhotos, 'grid shows the photos');
  assert((await page.locator('.ou-statusbar').innerText()).includes(`${expectedPhotos} photos in catalogue`), 'status bar');
  assert(ipc('photos', { filter: {} }).length === expectedPhotos, 'catalogue rows');
  await until(async () => (await page.locator('[data-testid="grid"] img').count()) === expectedPhotos, 'thumbnails');
});

await check('rating, label and flag from the keyboard are stored in the catalogue', async () => {
  await nav('All photos').click();
  await cell('gradient.jpg').click();
  await page.keyboard.press('4');
  await page.keyboard.press('6');
  await page.keyboard.press('p');
  await until(() => { const p = byName('gradient.jpg'); return p.rating === 4 && p.label === 'red' && p.flag === 1; }, 'stored rating/label/flag');
  await until(async () => (await page.locator('.op-insp [role="radio"][aria-checked="true"]').count()) >= 2, 'inspector shows rating and label');
  assert((await nav('Picks').innerText()).includes('1'), await nav('Picks').innerText());
});

await check('inspector shows EXIF and keywords are added', async () => {
  const insp = await page.locator('.op-insp').innerText();
  assert(insp.includes('OpenPhoto Synthetic') && insp.includes('Test Artist') && insp.includes('46.94800'), insp.slice(0, 400));
  const kw = page.getByLabel('Add keyword, Enter to confirm');
  await kw.fill('beach, Summer');
  await kw.press('Enter');
  await until(() => byName('gradient.jpg').keywords.join(',') === 'beach,Summer', 'keywords stored');
  await page.locator('.op-insp .op-tag', { hasText: 'beach' }).waitFor();
  await nav('beach').waitFor();
});

await check('collections are created and photos added from the inspector', async () => {
  await page.getByRole('button', { name: 'New collection' }).click();
  await dialog('collection').getByRole('textbox').fill('Trip 2026');
  await dialog('collection').getByRole('textbox').press('Enter');
  await until(() => ipc('library').collections.some((c) => c.name === 'Trip 2026'), 'collection stored');
  await nav('All photos').click();
  await cell('gradient.jpg').click();
  await page.locator('.op-colls label', { hasText: 'Trip 2026' }).locator('input').click();
  const id = ipc('library').collections.find((c) => c.name === 'Trip 2026').id;
  await until(() => ipc('photos', { filter: { collection: id } }).length === 1, 'photo in collection');
  await nav('Trip 2026').click();
  await until(async () => (await cells().count()) === 1, 'collection view');
  await nav('All photos').click();
});

await check('search and rating filter narrow the grid', async () => {
  await page.getByRole('searchbox', { name: 'Search' }).fill('warm');
  await until(async () => (await cells().count()) === 1 && (await cells().first().innerText()).includes('warm-cast.tif'), 'search result is warm-cast.tif only');
  await page.getByRole('searchbox', { name: 'Search' }).fill('');
  await page.getByLabel('Rating', { exact: true }).first().selectOption('4');
  await until(async () => (await cells().count()) === 1, 'rating filter');
  await page.getByLabel('Rating', { exact: true }).first().selectOption('0');
  await until(async () => (await cells().count()) === expectedPhotos, 'filter cleared');
  await page.getByRole('button', { name: 'List' }).click();
  await until(async () => (await page.locator('[data-testid="list"] tbody tr').count()) === expectedPhotos, 'list layout');
  await page.getByRole('button', { name: 'Grid' }).click();
});

await check('develop waits for the opened photo instead of showing the previous one', async () => {
  await cell('gradient.jpg').click();
  await until(async () => (await page.locator('.op-insp').innerText()).includes('gradient.jpg'), 'gradient selected');
  let release;
  const held = new Promise((r) => { release = r; });
  let heldCalls = 0;
  await page.route('**/__bridge/call', async (route) => {
    if (route.request().postDataJSON()?.cmd === 'photo') { heldCalls++; await held; }
    await route.continue();
  });
  await cell('warm-cast.tif').dblclick();
  await page.getByText('Loading photo…').waitFor();
  assert(heldCalls > 0, 'the photo request was not held');
  assert((await page.locator('.op-slider').count()) === 0, 'sliders of the previous photo are shown while the opened one loads');
  release();
  await page.locator('.op-slider[data-ctl="exposure"]').waitFor();
  await page.unroute('**/__bridge/call');
  await library();
});

await check('develop renders, a slider edit is stored in history and undo restores it', async () => {
  await cell('warm-cast.tif').dblclick();
  const img = page.getByTestId('img-after');
  await img.waitFor();
  const src0 = await img.getAttribute('src');
  const id = byName('warm-cast.tif').id;
  const num = page.locator('.op-slider[data-ctl="exposure"] .op-num');
  await num.click();
  await num.fill('1');
  await num.press('Enter');
  await until(() => ipc('photo', { id }).edit.exposure === 1, 'exposure stored');
  await until(async () => (await page.locator('[data-testid="history"] li').count()) === 2, 'history step');
  assert((await page.getByTestId('history').innerText()).includes('Exposure'), 'history label');
  await until(async () => (await img.getAttribute('src')) !== src0, 'preview re-rendered');
  assert((await page.getByTestId('sb-render').innerText()).match(/Preview \d+ × \d+ in [\d,]+ ms/), 'render time in status bar');
  await blur();
  await until(() => page.evaluate(() => !['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName ?? '') || document.activeElement?.type === 'range'), 'focus left the text fields');
  await page.keyboard.press('Control+z');
  try {
    await until(() => ipc('photo', { id }).edit.exposure === 0 && ipc('photo', { id }).pos === 0, 'undo');
  } catch (e) {
    const p = ipc('photo', { id });
    throw new Error(`${e.message}; exposure ${p.edit.exposure}, pos ${p.pos}, history ${p.history?.length}; focus ${await page.evaluate(() => document.activeElement?.tagName + ' ' + (document.activeElement?.getAttribute('aria-label') ?? ''))}; toasts ${await page.locator('.ou-toast').allInnerTexts()}`);
  }
  await page.keyboard.press('Control+y');
  await until(() => ipc('photo', { id }).edit.exposure === 1, 'redo');
});

await check('histogram and clipping indicators come from the rendered preview', async () => {
  const hi = page.getByTestId('clip-high');
  await until(async () => (await hi.innerText()) !== '–', 'histogram');
  const v = Number((await hi.innerText()).replace(/[^\d.]/g, ''));
  const num = page.locator('.op-slider[data-ctl="exposure"] .op-num');
  await num.click();
  await num.fill('4');
  await num.press('Enter');
  await until(async () => Number((await hi.innerText()).replace(/[^\d.]/g, '')) > v + 5, 'more highlight clipping at +4 EV');
  await blur();
  await page.keyboard.press('j');
  await page.getByTestId('clip-overlay').waitFor();
  await page.keyboard.press('j');
  await page.keyboard.press('Control+z');
});

await check('heuristic auto suggestion neutralises the warm cast', async () => {
  const id = byName('warm-cast.tif').id;
  await page.getByRole('button', { name: 'Auto', exact: true }).click();
  const s = page.getByTestId('suggestion');
  await s.waitFor();
  assert((await s.innerText()).includes('not AI'), await s.innerText());
  await s.getByRole('button', { name: 'Apply' }).click();
  await until(() => ipc('photo', { id }).edit.temperature < 6000, 'warm cast corrected with lower temperature');
});

await check('before/after split shows both renders', async () => {
  await page.keyboard.press('y');
  await page.getByTestId('img-before').waitFor();
  await page.getByTestId('img-after').waitFor();
  await page.keyboard.press('\\');
  await page.keyboard.press('\\');
});

await check('presets are saved and applied to another photo', async () => {
  await page.getByRole('button', { name: 'Save preset' }).click();
  await dialog('preset').getByRole('textbox', { name: 'Name' }).fill('Warm fix');
  await dialog('preset').getByRole('button', { name: 'All', exact: true }).click();
  await dialog('preset').getByRole('button', { name: 'Save' }).click();
  await until(() => ipc('presets').some((p) => p.name === 'Warm fix'), 'preset stored');
  await library();
  await cell('patches.png').dblclick();
  await page.locator('.op-list-main', { hasText: 'Warm fix' }).click();
  const id = byName('patches.png').id;
  await until(() => ipc('photo', { id }).edit.temperature < 6000, 'preset applied');
  await until(async () => (await page.getByTestId('history').innerText()).includes('Preset: Warm fix'), 'history shows preset');
});

await check('export writes a JPEG, asks on conflict and never overwrites without consent', async () => {
  await library();
  await cell('warm-cast.tif').click();
  await page.keyboard.press('Control+e');
  await page.getByTestId('export-dir').fill(out);
  await dialog('export').getByRole('button', { name: 'Export', exact: true }).click();
  await dialog('export-result').waitFor();
  assert((await dialog('export-result').innerText()).includes('1 written'), await dialog('export-result').innerText());
  await closeReport();
  const f = join(out, 'warm-cast.jpg');
  const b = readFileSync(f);
  assert(b[0] === 0xff && b[1] === 0xd8, 'jpeg magic');
  assert(b.includes('http://ns.adobe.com/xap/1.0/\0'), 'XMP packet embedded');
  await page.keyboard.press('Control+e');
  await dialog('export').getByRole('button', { name: 'Export', exact: true }).click();
  await page.getByTestId('conflicts').waitFor();
  assert((await page.getByTestId('conflicts').innerText()).includes('exists'), 'conflict reason');
  await page.getByRole('button', { name: 'Add a number' }).click();
  await dialog('export-result').waitFor();
  await closeReport();
  assert(createHash('sha256').update(readFileSync(f)).digest('hex') === createHash('sha256').update(b).digest('hex'), 'first export unchanged');
  assert(existsSync(join(out, 'warm-cast (2).jpg')), readdirSync(out).join(','));
});

await check('XMP sidecar is written only on request, next to the original', async () => {
  const x = join(photos, 'gradient.xmp');
  assert(!existsSync(x), 'no sidecar before');
  await cell('gradient.jpg').click({ button: 'right' });
  await page.locator('.op-ctx').getByRole('menuitem', { name: 'Write XMP sidecar' }).click();
  await until(() => existsSync(x), 'sidecar written');
  const s = readFileSync(x, 'utf8');
  assert(s.includes('xmp:Rating="4"') || s.includes('<xmp:Rating>4</xmp:Rating>'), s.slice(0, 300));
  assert(s.includes('beach'), 'keywords in sidecar');
});

const readXmp = async () => {
  await cell('gradient.jpg').click({ button: 'right' });
  await page.locator('.op-ctx').getByRole('menuitem', { name: 'Read XMP sidecar' }).click();
};
await check('reading a sidecar shows what changes and asks before it replaces catalogue values', async () => {
  const id = byName('gradient.jpg').id;
  await readXmp();
  await page.locator('.ou-toast', { hasText: 'Nothing to change' }).waitFor();
  ipc('set_meta', { ids: [id], rating: 1, title: 'Mine' });
  const ask = page.locator('dialog[open]', { hasText: 'Read XMP sidecars?' });
  await readXmp();
  await ask.waitFor();
  const txt = await ask.innerText();
  assert(txt.includes('1 of 1 photos would change') && txt.includes('Rating (1), Title (1)') && txt.includes('ignored'), txt);
  await ask.getByRole('button', { name: 'Cancel' }).click();
  await until(async () => (await ask.count()) === 0, 'dialog closed');
  assert(byName('gradient.jpg').title === 'Mine', 'cancel changes nothing');
  await readXmp();
  await ask.getByRole('button', { name: 'Replace values' }).click();
  await until(() => { const p = byName('gradient.jpg'); return p.rating === 4 && p.title === ''; }, 'values from the sidecar');
  await page.locator('.ou-toast', { hasText: '1 photo updated from its XMP sidecar' }).waitFor();
});

await check('slideshow fills the window, preloads, never blanks and follows the keyboard', async () => {
  const show = page.getByTestId('slideshow');
  const shown = async () => Number(await show.getAttribute('data-shown'));
  const pos = () => page.getByTestId('slide-pos').innerText();
  await nav('All photos').click();
  await until(async () => (await cells().count()) === expectedPhotos, 'all photos');
  const order = await cells().evaluateAll((l) => l.map((c) => Number(c.dataset.id)));
  await cells().first().click();
  await page.keyboard.press('Control+Enter');
  await until(async () => (await shown()) === order[0], 'first slide');
  const box = await show.boundingBox();
  assert(box.x === 0 && box.y === 0 && box.width === 1280 && box.height === 720, JSON.stringify(box));
  await page.keyboard.press(' ');
  await show.getByRole('button', { name: 'Continue' }).waitFor();
  await show.locator(`img[data-id="${order[1]}"]`).waitFor({ state: 'attached' });
  await page.evaluate(() => {
    window.__blank = 0;
    window.__frames = 0;
    const tick = () => {
      const d = document.querySelector('.op-show');
      if (!d) return;
      const on = d.querySelectorAll('img.op-on');
      window.__frames++;
      if (on.length !== 1 || !on[0].complete || !on[0].naturalWidth) window.__blank++;
      requestAnimationFrame(tick);
    };
    tick();
  });
  for (let i = 1; i <= order.length; i++) {
    await page.keyboard.press('ArrowRight');
    await until(async () => (await shown()) === order[i % order.length], `slide ${i}`);
  }
  await page.keyboard.press('ArrowLeft');
  await until(async () => (await shown()) === order[order.length - 1], 'wraps to the last photo');
  assert((await pos()) === `${expectedPhotos} / ${expectedPhotos}`, await pos());
  await page.mouse.move(600, 300);
  await show.getByLabel('Interval').fill('2');
  await show.locator('.op-show-pos').click();
  const last = await shown();
  await page.keyboard.press(' ');
  await until(async () => (await shown()) !== last, 'advances by itself');
  const f = await page.evaluate(() => [window.__frames, window.__blank]);
  assert(f[0] > 20 && f[1] === 0, `frames ${f[0]}, blank ${f[1]}`);
  await page.keyboard.press('Escape');
  await until(async () => (await show.count()) === 0, 'closed');

  await cell('patches.png').click();
  await cell('gradient.jpg').click({ modifiers: ['Control'] });
  await page.locator('[data-menu="view"]').click();
  await page.locator('.op-dropdown').getByRole('menuitem', { name: 'Slideshow' }).click();
  await until(async () => (await pos()).endsWith('/ 2'), 'only the selection');
  await page.keyboard.press(' ');
  await until(async () => { if ((await shown()) === byName('patches.png').id) return true; await page.keyboard.press('ArrowRight'); return false; }, 'patches.png shown');
  assert((await page.getByTestId('slide-text').innerText()) === 'Test chart', 'title line');
  await show.getByRole('button', { name: 'Title and caption' }).click();
  await until(async () => (await page.getByTestId('slide-text').count()) === 0, 'title line off');
  await show.getByRole('button', { name: 'Title and caption' }).click();
  await show.getByRole('button', { name: 'End slideshow' }).click();
  await until(async () => (await show.count()) === 0, 'closed by button');
});

await check('virtual copy and remove from catalogue', async () => {
  await cell('patches.png').click();
  await page.keyboard.press('Control+Quote');
  await until(async () => (await cells().count()) === expectedPhotos + 1, 'copy in grid');
  assert(ipc('photos', { filter: {} }).some((p) => p.copy_name === 'Copy 1'), 'copy stored');
  await page.keyboard.press('Delete');
  await page.locator('dialog[open]').getByRole('button', { name: 'Remove' }).click();
  await until(async () => (await cells().count()) === expectedPhotos, 'copy removed');
});

await check('German UI uses de-CH formats', async () => {
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await dialog('settings').getByLabel('Language').selectOption('de');
  await dialog('settings').getByRole('button', { name: 'Schliessen' }).click();
  await nav('Alle Fotos').waitFor();
  assert((await page.locator('.ou-statusbar').innerText()).includes('Fotos im Katalog'), 'german status bar');
  await cell('gradient.jpg').click();
  await until(async () => (await page.locator('.op-insp').innerText()).includes('17.05.2026 10:30'), 'Swiss date');
  if (shots) {
    await page.keyboard.press('Control+Shift+I');
    await dialog('import').waitFor();
    await shot('openphoto-import-dark-de-1280.png');
    await dialog('import').getByRole('button', { name: 'Abbrechen' }).click();
    ipc('set_meta', { ids: [byName('gradient.jpg').id], title: 'Aare bei Bern', caption: 'Abendlicht im Mai', rating: 2 });
    await cell('gradient.jpg').click({ button: 'right' });
    await page.locator('.op-ctx').getByRole('menuitem', { name: 'XMP-Filialdatei lesen' }).click();
    const ask = page.locator('dialog[open]', { hasText: 'XMP-Filialdateien lesen?' });
    await ask.waitFor();
    await shot('openphoto-read-xmp-dark-de-1280.png');
    await ask.getByRole('button', { name: 'Abbrechen' }).click();
    await page.keyboard.press('F5');
    await until(async () => (await page.locator('[data-testid="grid"] .op-active .op-stars .op-on').count()) === 2, 'grid reloaded');
    await page.keyboard.press('Control+Enter');
    await page.getByTestId('slide-text').waitFor();
    await page.keyboard.press(' ');
    await page.screenshot({ path: join(shots, 'openphoto-slideshow-dark-de-1280.png') });
    await page.keyboard.press('Escape');
  }
  await page.getByRole('button', { name: 'Einstellungen', exact: true }).click();
  await dialog('settings').getByLabel('Sprache').selectOption('en');
  await dialog('settings').getByRole('button', { name: 'Close' }).click();
});

await check('originals are never modified', async () => {
  assert(hashes() === before, 'fixture files changed');
});

await check('a long catalogue path never pushes the toolbar out of a 1024 px window', async () => {
  const long = `C:\\Users\\someone\\AppData\\Local\\${'a-long-folder-name\\'.repeat(12)}catalog.sqlite`;
  await page.route('**/__bridge/call', async (route) => {
    if (route.request().postDataJSON()?.cmd !== 'info') return route.continue();
    const r = await route.fetch();
    const j = await r.json();
    j.ok.catalog = long;
    await route.fulfill({ response: r, json: j });
  });
  try {
    await page.setViewportSize({ width: 1024, height: 600 });
    await page.reload();
    await page.locator('.op-sb-path').filter({ hasText: 'a-long-folder-name' }).waitFor();
    const m = await page.evaluate(() => {
      const right = (sel) => document.querySelector(sel).getBoundingClientRect().right;
      return { vw: innerWidth, top: document.querySelector('.op-top').scrollWidth, exp: right('.op-top .ou-primary'), gear: right('.op-top .ou-icon-btn'), bar: document.querySelector('.ou-statusbar').scrollWidth };
    });
    assert(m.top <= m.vw && m.exp <= m.vw && m.gear <= m.vw && m.bar <= m.vw, JSON.stringify(m));
  } finally {
    await page.unroute('**/__bridge/call');
    await page.setViewportSize({ width: 1280, height: 720 });
    await page.reload();
  }
});

await check('no console errors', async () => { assert(errors.length === 0, errors.join(' | ')); });

if (shots) {
  const large = join(dir, 'large');
  execFileSync(bin, ['synth', large, '--scale', '12']);
  const rep = ipc('import', { path: large, recursive: true });
  const ids = Object.fromEntries(ipc('photos', { filter: { folder: rep.folder_id } }).map((p) => [p.name, p.id]));
  const preset = ipc('presets').find((p) => p.name === 'Warm fix');
  ipc('apply_preset', { id: preset.id, ids: [ids['warm-cast.tif']] });
  ipc('set_meta', { ids: [ids['gradient.jpg']], rating: 5, label: 'green', flag: 1 });
  ipc('set_meta', { ids: [ids['patches.png']], rating: 3 });
  ipc('keywords', { ids: [ids['gradient.jpg'], ids['patches.png']], add: ['synthetic'], remove: [] });
  await page.reload();
  const folderNav = () => page.locator('.ou-nav button', { hasText: 'large' }).first();
  const views = async (w, h, theme) => {
    await page.setViewportSize({ width: w, height: h });
    await library();
    await folderNav().click();
    await cell('gradient.jpg').click();
    await until(async () => (await page.locator('[data-testid="grid"] img').count()) === 5, 'thumbs');
    await shot(`openphoto-library-${theme}-${w}.png`);
    await cell('warm-cast.tif').dblclick();
    await page.getByTestId('img-after').waitFor();
    await until(async () => (await page.locator('.ou-spinner').count()) === 0 && (await page.getByTestId('clip-high').innerText()) !== '–', 'render settled');
    await shot(`openphoto-develop-${theme}-${w}.png`);
  };
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) await views(w, h, 'dark');
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await dialog('settings').getByLabel('Theme').selectOption('light');
  await dialog('settings').getByRole('button', { name: 'Close' }).click();
  await views(1280, 720, 'light');
  await library();
  await cell('gradient.jpg').click();
  await page.keyboard.press('Control+e');
  await dialog('export').waitFor();
  await shot('openphoto-export-light-1280.png');
}

await browser.close();
await server.close();
rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
