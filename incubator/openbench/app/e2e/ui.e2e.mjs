import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENBENCH_BIN ?? resolve(app, '../target/debug/openbench' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openbench-e2e-'));
const disk = join(dir, 'disk');
mkdirSync(disk);
const data = join(dir, 'data');
process.env.OPENBENCH_BIN = bin;
process.env.OPENBENCH_BRIDGE_DATA = data;
delete process.env.OPENBENCH_FAKE_TEMP_C;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5201, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`); }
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
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB', acceptDownloads: true });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5201/');

const input = (label) => page.locator(`.ob-inspector input[aria-label="${label}"]`);
const setNum = async (label, v) => { await input(label).fill(String(v)); await input(label).blur(); };
const nav = (name) => page.locator('.ob-nav button', { hasText: name }).click();
const row = (id) => page.locator(`.ob-tests tr[data-id="${id}"]`);
const tick = (id) => row(id).locator('input[type="checkbox"]');
const toast = (text) => page.locator('.ou-toast', { hasText: text });
const diskFiles = () => readdirSync(disk);
const clearToasts = async () => { for (const b of await page.locator('.ou-toast button[aria-label="Close"]').all()) await b.click().catch(() => {}); };
const shot = async (name) => { if (shots) { await clearToasts(); await page.screenshot({ path: join(shots, name) }); } };
const RUN1 = ['cpu.integer.single', 'cpu.integer.multi', 'cpu.sha256.single', 'memory.read', 'memory.latency', 'storage.seq_write', 'storage.seq_read', 'storage.rand_read', 'storage.rand_write'];

await check('start screen lists 25 tests, 5 of them not in Quick, storage needs a folder, inventory in the status bar', async () => {
  await page.locator('.ob-tests').waitFor();
  assert(await page.locator('.ob-tests tr[data-id]').count() === 25, 'rows');
  assert(await page.locator('.ob-tests .ob-notquick').count() === 5 && await tick('memory.read_mt').isDisabled(), 'not in Quick');
  assert(await tick('storage.seq_write').isDisabled(), 'storage disabled without folder');
  assert((await page.locator('.ob-tests').innerText()).includes('Choose a folder to enable the storage tests.'), 'hint');
  assert(!(await page.locator('button:has-text("Start")').isDisabled()), 'start enabled');
  const sb = await page.locator('.ou-statusbar').innerText();
  assert(/threads/.test(sb) && sb.includes('Methodology 1.1') && sb.includes('CPU temp.:'), sb);
  await row('cpu.float.multi').click();
  await eventually(async () => (await page.locator('.ob-note').innerText()).includes('f64 matrix multiply 512 × 512 (per thread)'), async () => await page.locator('.ob-note').innerText());
});

await check('a device path is refused as storage folder', async () => {
  const dev = process.platform === 'win32' ? '\\\\.\\PhysicalDrive0' : '/dev';
  await input('Folder').fill(dev);
  await input('Folder').blur();
  const m = await page.locator('.ob-inspector .ob-msg').innerText();
  assert(m.includes('never opens raw devices'), m);
  assert(await input('Folder').getAttribute('aria-invalid') === 'true', 'invalid');
  assert(await tick('storage.seq_write').isDisabled(), 'still disabled');
});

await check('a normal folder shows drive and I/O mode and enables storage tests', async () => {
  await input('Folder').fill(disk);
  await input('Folder').blur();
  await page.locator('.ob-inspector .ob-props').first().waitFor();
  let p;
  await eventually(async () => { p = await page.locator('.ob-inspector .ob-props').first().innerText(); return p.includes('I/O mode') && (p.includes('Direct (') || p.includes('May include OS cache')) && p.includes('Free'); }, async () => p);
  assert(!(await tick('storage.seq_write').isDisabled()), 'enabled');
  assert(diskFiles().length === 0, 'probe file removed');
});

await check('custom settings and test selection', async () => {
  await page.click('button:has-text("Customise these settings")');
  await eventually(async () => await page.locator('.ob-toolbar select').inputValue() === 'custom', 'custom profile');
  await setNum('Repetitions', 2);
  await setNum('Memory buffer', 16);
  await setNum('Test file size', 16);
  await setNum('Random I/O duration', 0.3);
  await setNum('Repetitions', 99);
  assert(await input('Repetitions').inputValue() === '20', 'clamped to 20');
  await setNum('Repetitions', 2);
  await page.click('button:has-text("None")');
  for (const id of RUN1) await tick(id).check();
  await eventually(async () => (await page.locator('.ob-head').innerText()).includes('9 of 25 selected'), 'count');
  await input('Label').fill('first run');
});

let first;
await check('a run shows live progress, finishes and deletes its test file', async () => {
  await page.click('button:has-text("Start")');
  await page.locator('.ob-tests .ou-badge', { hasText: /Repetition|Warm-up|Preparing/ }).first().waitFor({ timeout: 20000 });
  assert(await page.locator('.ob-pbar').count() === 1, 'progress bar');
  assert((await page.locator('.ob-ptext').innerText()).includes('of 9'), await page.locator('.ob-ptext').innerText());
  await page.locator('.ob-tests .ou-badge', { hasText: 'Done' }).first().waitFor({ timeout: 30000 });
  if (shots) await page.screenshot({ path: join(shots, 'openbench-running-light-1280.png') });
  await toast('Benchmark finished').waitFor({ timeout: 120000 });
  await eventually(async () => await page.locator('.ob-results tr[data-id]').count() === 9, 'rows');
  assert(diskFiles().length === 0, `left: ${diskFiles()}`);
  const runs = readdirSync(join(data, 'results'));
  assert(runs.length === 1, runs.join());
  first = JSON.parse(readFileSync(join(data, 'results', runs[0]), 'utf8'));
  assert(first.outcome === 'completed' && first.label === 'first run' && first.config.repetitions === 2, first.outcome);
  for (const t of first.tests) assert(t.stats.n === 2 && t.stats.mean > 0, t.id);
  const head = await page.locator('.ob-head').innerText();
  assert(head.includes('first run') && head.includes('Custom · 2 repetitions') && head.includes('Completed'), head);
  const r = await page.locator('.ob-results tr[data-id="memory.latency"]').innerText();
  assert(r.includes('ns'), r);
  assert(await page.locator('.ob-bars .ob-barrow').count() === 3, 'cpu chart rows');
});

await check('test inspector: repetitions, latency distribution and conditions', async () => {
  await page.click('.ob-results tr[data-id="storage.rand_read"]');
  const insp = page.locator('.ob-inspector');
  await insp.locator('.ob-lat').waitFor();
  assert(await insp.locator('.ob-samples tbody tr').count() === 2, 'two repetitions');
  const txt = await insp.innerText();
  assert(txt.includes('p50') && txt.includes('p99') && txt.includes('µs') && txt.includes('IOPS'), txt.slice(0, 200));
  assert(await insp.locator('.ob-lat .ob-hbar').count() > 0, 'histogram bars');
  assert(await page.locator('.ob-bars .ob-barrow').count() === 4, 'storage chart rows');
  await shot('openbench-results-light-1280.png');
  await page.click('button[role="tab"]:has-text("Conditions")');
  let c;
  await eventually(async () => { c = await insp.innerText(); return c.includes(first.system.cpu_model) && c.includes('Methodology') && c.includes('Temporary file') && c.includes('deleted'); }, async () => c.slice(0, 300));
  assert(c.includes(first.thermal.available ? '°C' : 'Unavailable (no readable sensor)'), 'temperature');
  await insp.locator('input[aria-label="Run label"]').fill('baseline');
  await insp.locator('button:has-text("Save")').click();
  await page.locator('.ob-head', { hasText: 'baseline' }).waitFor();
  await page.click('button[role="tab"]:has-text("Test")');
});

await check('export JSON and CSV', async () => {
  const [dj] = await Promise.all([page.waitForEvent('download'), page.click('.ob-toolbar button:has-text("JSON")')]);
  const j = JSON.parse(readFileSync(await dj.path(), 'utf8'));
  assert(j.id === first.id && j.label === 'baseline' && j.tests.length === 9 && j.methodology_version === '1.1', 'json');
  assert(dj.suggestedFilename() === `openbench-${first.id}.json`, dj.suggestedFilename());
  const [dc] = await Promise.all([page.waitForEvent('download'), page.click('.ob-toolbar button:has-text("CSV")')]);
  const lines = readFileSync(await dc.path(), 'utf8').trim().split('\n');
  assert(lines.length === 10 && lines[0].startsWith('run_id,started_utc,label,outcome,methodology_version'), lines[0]);
  assert(lines.some((l) => l.includes('storage.rand_read') && l.includes('IOPS')), 'rand row');
});

await check('cancel stops a long storage test and deletes the file', async () => {
  await nav('Benchmark');
  await page.click('button:has-text("None")');
  for (const id of ['storage.seq_write', 'storage.rand_read']) await tick(id).check();
  await setNum('Random I/O duration', 20);
  await setNum('Repetitions', 5);
  await page.click('button:has-text("Start")');
  await page.locator('.ob-tests tr[data-id="storage.rand_read"] .ou-badge', { hasText: 'Repetition' }).waitFor({ timeout: 60000 });
  assert(diskFiles().length === 1 && diskFiles()[0].startsWith('openbench-'), `file during run: ${diskFiles()}`);
  await page.click('.ob-toolbar button:has-text("Cancel")');
  await toast('Benchmark cancelled').waitFor({ timeout: 30000 });
  assert(diskFiles().length === 0, `left: ${diskFiles()}`);
  const head = await page.locator('.ob-head').innerText();
  assert(head.includes('Cancelled'), head);
  assert((await page.locator('.ob-results tr[data-id="storage.rand_read"]').innerText()).includes('Cancelled'), 'test status');
  await setNum('Random I/O duration', 0.3).catch(() => {});
});

await check('thermal safeguard stops a run when the (simulated) temperature is too high', async () => {
  await nav('Benchmark');
  await setNum('Random I/O duration', 0.3);
  await setNum('Repetitions', 2);
  await page.click('button:has-text("None")');
  await tick('cpu.integer.single').check();
  await setNum('Temperature limit', 85);
  process.env.OPENBENCH_FAKE_TEMP_C = '97';
  await page.click('button:has-text("Start")');
  await toast('Thermal stop').waitFor({ timeout: 30000 });
  delete process.env.OPENBENCH_FAKE_TEMP_C;
  assert((await page.locator('.ob-msg').first().innerText()).includes('97.0 °C'), 'message');
  await page.click('button[role="tab"]:has-text("Conditions")');
  let c;
  await eventually(async () => { c = await page.locator('.ob-inspector').innerText(); return c.includes('97.0 °C at start') && c.includes('limit exceeded'); }, async () => c.slice(0, 400));
  await page.click('button[role="tab"]:has-text("Test")');
});

await check('history: search, context menu, compare two runs', async () => {
  await page.keyboard.press('Alt+3');
  await page.locator('.ob-history').waitFor();
  assert(await page.locator('.ob-history tbody tr').count() === 3, 'three runs');
  await page.fill('input[aria-label="Search runs"]', 'baseline');
  await eventually(async () => await page.locator('.ob-history tbody tr').count() === 1, 'search');
  await page.locator('.ob-history tbody tr').first().click({ button: 'right' });
  await page.locator('.ob-ctx [role="menuitem"]', { hasText: 'Use as base' }).click();
  await page.locator('.ob-compare').waitFor();
  await page.selectOption('select[aria-label="Compared run"]', { index: 2 });
  await page.locator('.ob-compare tbody tr').first().waitFor();
  await page.waitForFunction(() => {
    const el = document.querySelector('.ob-compare');
    return el && el.querySelectorAll('tbody tr').length === 9 && el.innerText.includes('Too few samples');
  }, null, { timeout: 10000 }).catch(() => {});
  const n = await page.locator('.ob-compare tbody tr').count();
  assert(n === 9, `rows ${n}`);
  const t = await page.locator('.ob-compare').innerText();
  assert(t.includes('Not in both runs'), 'missing verdict');
  assert(t.includes('Too few samples'), 'two repetitions per run are too few for a verdict: ' + t.replace(/\s+/g, ' ').slice(0, 300));
  assert(await page.locator('.ob-basis-msg').isVisible(), 'within-run note');
  const fit = await page.locator('.ob-compare').evaluate((e) => ({ t: e.getBoundingClientRect().right, w: e.parentElement.getBoundingClientRect().right, s: e.parentElement.scrollWidth, c: e.parentElement.clientWidth }));
  assert(fit.t <= fit.w + 1 && fit.s <= fit.c + 1, `compare table overflows: ${JSON.stringify(fit)}`);
  const warn = await page.locator('.ob-main .ob-msg').allInnerTexts();
  assert(warn.some((w) => w.includes('Not all runs completed')), warn.join('|'));
  assert(await page.locator('.ob-bars .ob-bar-base').count() > 0, 'base bars');
  await page.locator('.ob-compare tbody tr', { hasText: 'Too few samples' }).first().click();
  let insp;
  await eventually(async () => { insp = await page.locator('.ob-inspector').innerText(); return insp.includes('at least 3 samples') && insp.includes('95 % confidence interval of Δ') && insp.includes('Repetitions (spread within runs only)'); }, async () => insp.replace(/\n/g, ' | ').slice(0, 900));
  await page.click('button[aria-label="Swap"]');
  await page.waitForTimeout(300);
});

await check('delete a run from the history with confirmation', async () => {
  await nav('History');
  await page.fill('input[aria-label="Search runs"]', '');
  await page.locator('.ob-history tbody tr').nth(0).click();
  await page.click('.ob-head button:has-text("Delete")');
  await page.locator('dialog[open] button.ou-danger').click();
  await page.waitForFunction(() => document.querySelectorAll('.ob-history tbody tr').length === 2);
  assert(readdirSync(join(data, 'results')).length === 2, 'file removed');
  await shot('openbench-history-light-1280.png');
});

await check('run sets: comparison on the spread between runs (synthetic results)', async () => {
  const src = JSON.parse(readFileSync(join(data, 'results', `${first.id}.json`), 'utf8'));
  const stats = (v) => {
    const n = v.length; const mean = v.reduce((a, b) => a + b, 0) / n; const s = [...v].sort((a, b) => a - b);
    const sd = Math.sqrt(v.reduce((a, b) => a + (b - mean) ** 2, 0) / (n - 1));
    return { n, mean, min: s[0], max: s[n - 1], median: s[1], stdev: sd, cv_percent: sd / mean * 100 };
  };
  const make = (id, center, i) => {
    const t = structuredClone(src.tests.find((x) => x.id === 'cpu.integer.single'));
    t.samples = [0, 1, 2].map((k) => ({ value: center * (1 + 0.002 * k), seconds: 1 }));
    t.stats = stats(t.samples.map((x) => x.value));
    const r = { ...structuredClone(src), id, label: `synthetic ${id}`, started: src.started + 1000 + i, finished: src.finished + 1000 + i, tests: [t], storage: null, outcome: 'completed' };
    writeFileSync(join(data, 'results', `${id}.json`), JSON.stringify(r));
  };
  [100, 130, 85].forEach((c, i) => make(`synth-a-${i}`, c, i));
  [125, 90, 140].forEach((c, i) => make(`synth-b-${i}`, c, i + 3));
  await page.reload();
  await nav('History');
  await page.waitForFunction(() => document.querySelectorAll('.ob-history tbody tr').length === 8);
  await page.keyboard.press('Alt+4');
  const verdict = () => page.locator('.ob-compare tr[data-id="cpu.integer.single"] .ou-badge').innerText();
  await page.selectOption('select[aria-label="Base"]', 'synth-a-0');
  await page.selectOption('select[aria-label="Compared run"]', 'synth-b-0');
  await page.locator('.ob-compare tr[data-id="cpu.integer.single"]').waitFor();
  assert(await verdict() === 'Better', `one run each: ${await verdict()}`);
  assert(await page.locator('.ob-basis-msg').isVisible(), 'within-run note for single runs');
  for (const id of ['synth-a-1', 'synth-a-2']) await page.selectOption('select[aria-label="Add a run to Base"]', id);
  for (const id of ['synth-b-1', 'synth-b-2']) await page.selectOption('select[aria-label="Add a run to Compared run"]', id);
  await page.waitForFunction(() => !document.querySelector('.ob-basis-msg'));
  assert(await page.locator('.ob-sets .ob-chip').count() === 4, 'chips for the extra runs');
  assert(await verdict() === 'Within noise', `three runs each: ${await verdict()}`);
  const rowText = await page.locator('.ob-compare tr[data-id="cpu.integer.single"]').innerText();
  assert(rowText.includes('(n 3)') && rowText.includes('…'), rowText);
  await page.click('.ob-compare tr[data-id="cpu.integer.single"]');
  let insp;
  await eventually(async () => { insp = await page.locator('.ob-inspector').innerText(); return insp.includes('Run means (spread between runs)') && insp.includes('(3 runs)') && insp.includes('IQR'); }, async () => insp.slice(0, 600));
  await shot('openbench-compare-light-1280.png');
  await page.locator('.ob-chip[data-side="base"] button').first().click();
  await page.locator('.ob-basis-msg').waitFor();
  assert(await page.locator('.ob-sets .ob-chip').count() === 3, 'chip removed');
  const fit = await page.locator('.ob-compare').evaluate((e) => ({ s: e.parentElement.scrollWidth, c: e.parentElement.clientWidth }));
  assert(fit.s <= fit.c + 1, `compare table overflows: ${JSON.stringify(fit)}`);
  const badge = await page.locator('.ob-compare tr[data-id="cpu.integer.single"] .ou-badge').evaluate((e) => { const b = e.getBoundingClientRect(); const c = e.closest('td').getBoundingClientRect(); return { w: b.width, r: b.right, cr: c.right, cw: c.width }; });
  assert(badge.w > 40 && badge.r <= badge.cr + 1, `assessment not fully visible: ${JSON.stringify(badge)}`);
});

await check('then and now: reference, sentence per area, reasons and trend (synthetic results)', async () => {
  const src = JSON.parse(readFileSync(join(data, 'results', `${first.id}.json`), 'utf8'));
  const make = (id, i, factor, change) => {
    const r = { ...structuredClone(src), id, label: id, started: src.started + 86400000 * (i + 1), outcome: 'completed' };
    r.tests = r.tests.map((t) => {
      const v = [0.999, 1, 1.001].map((k) => 1000 * k * factor(t));
      return { ...t, samples: v.map((value) => ({ value, seconds: 1 })), stats: { n: 3, mean: v[1], min: v[0], max: v[2], median: v[1], stdev: v[1] / 1000, cv_percent: 0.1 } };
    });
    change?.(r);
    writeFileSync(join(data, 'results', `${id}.json`), JSON.stringify(r));
  };
  const gib = 2 ** 30;
  const disk500 = (r, free) => { r.system.storage = { ...r.system.storage, total: 500 * gib, available: free * gib }; };
  make('then', 0, () => 1, (r) => { r.facts = { power_source: 'mains', power_plan: 'balanced', cpu_load_percent: 2 }; disk500(r, 200); });
  make('between', 1, () => 1.01, (r) => { r.facts = { power_source: 'mains', power_plan: 'balanced', cpu_load_percent: 3 }; disk500(r, 200); });
  make('old-format', 2, () => 1, (r) => { delete r.facts; r.methodology_version = '1.0'; disk500(r, 200); });
  make('now', 3, (t) => (t.category === 'cpu' ? 0.8 : 1), (r) => { r.facts = { power_source: 'battery', power_plan: 'balanced', cpu_load_percent: 45 }; disk500(r, 20); });
  await page.reload();
  await nav('History');
  await page.locator('.ob-history tr[data-id="then"]').click({ button: 'right' });
  await page.locator('.ob-ctx [role="menuitem"]', { hasText: 'Set as reference' }).click();
  await page.locator('.ob-history tr[data-id="then"] .ou-badge', { hasText: 'Reference' }).waitFor();
  await page.locator('.ob-history tr[data-id="now"]').dblclick();
  await page.locator('.ob-nowline[data-change="partly_slower"]').waitFor();
  assert((await page.locator('.ob-nowline').innerText()).includes('This computer is slower in 3 of 9 tests'), await page.locator('.ob-nowline').innerText());
  await page.locator('.ob-nowline button').click();
  await page.locator('.ob-now-main[data-status="compared"]').waitFor();
  const change = (c) => page.locator(`.ob-now-areas [data-area="${c}"]`).getAttribute('data-change');
  assert(await change('cpu') === 'slower' && await change('memory') === 'same' && await change('storage') === 'same', `${await change('cpu')} ${await change('memory')} ${await change('storage')}`);
  assert((await page.locator('[data-area="memory"]').innerText()).includes('within the spread'), 'spread wording');
  const facts = await page.locator('.ob-reasons tbody tr').evaluateAll((l) => l.map((e) => e.dataset.fact));
  assert(facts.join() === 'power_source,cpu_load,free_disk', facts.join());
  assert((await page.locator('.ob-reasons').innerText()).includes('Battery'), 'battery');
  assert(await page.locator('.ob-trend-grid figure').count() === 9, 'one chart per test');
  const pts = page.locator('.ob-trend-grid figure[data-id="memory.read"] .ob-tp');
  await eventually(async () => await pts.count() === 5, async () => `points ${await pts.count()}`);
  assert(await page.locator('.ob-trend-grid figure').first().locator('.ob-tp-ref').count() === 1, 'reference marked');
  await shot('openbench-then-now-light-1280.png');
  await page.selectOption('select[aria-label="Run to judge"]', 'old-format');
  await eventually(async () => (await page.locator('.ob-unknown').count()) === 1 && (await page.locator('.ob-unknown').innerText()).includes('Power source'), 'old run says not recorded');
  assert((await page.locator('.ob-now-sentence').innerText()).includes('as fast as before within the spread'), 'old run compared');
  await page.selectOption('select[aria-label="Run to judge"]', 'synth-a-0');
  await page.locator('.ob-now-main[data-status="older"]').waitFor();
  assert(await page.locator('.ob-now-areas').count() === 0, 'no statement');
  await page.selectOption('select[aria-label="Run to judge"]', 'now');
  await page.locator('.ob-now-main[data-status="compared"]').waitFor();
  await page.click('button:has-text("Open comparison")');
  await page.locator('.ob-compare').waitFor();
  await eventually(async () => await page.locator('select[aria-label="Base"]').inputValue() === 'then', 'base');
});

await check('tests with several threads run on their own and delete the file', async () => {
  await nav('Benchmark');
  await page.click('button:has-text("None")');
  await setNum('Repetitions', 1);
  await setNum('Random I/O duration', 0.1);
  await setNum('Memory buffer', 16);
  await setNum('Test file size', 16);
  await setNum('Temperature limit', 90);
  for (const id of ['memory.read_mt', 'storage.rand_read_mt', 'storage.rand_write_mt']) await tick(id).check();
  await page.click('button:has-text("Start")');
  await toast('Benchmark finished').waitFor({ timeout: 120000 });
  await page.locator('.ob-results tr[data-id="storage.rand_write_mt"]').waitFor();
  const r = await page.locator('.ob-results tr[data-id="storage.rand_read_mt"] td').nth(1).innerText();
  assert(r === '4', `threads ${r}`);
  assert(diskFiles().length === 0, `left: ${diskFiles()}`);
});

await check('system view and methodology', async () => {
  await page.keyboard.press('Alt+5');
  await page.locator('.ob-sys-grid').waitFor();
  let s;
  await eventually(async () => { s = await page.locator('.ob-sys').innerText(); return s.includes(first.system.cpu_model) && s.includes('Logical threads') && s.includes(disk); }, async () => s.slice(0, 200));
  assert(s.includes(first.system.cpu_temp_c != null ? '°C' : 'unavailable'), 'temperature line');
  await shot('openbench-system-light-1280.png');
  await page.keyboard.press('Alt+6');
  await page.locator('.ob-md h2').waitFor();
  assert((await page.locator('.ob-md h2').innerText()).includes('version 1.1'), 'version');
  assert(await page.locator('.ob-md table').count() >= 3, 'tables');
});

await check('German, dark theme and Swiss number format', async () => {
  await nav('Benchmark');
  await shot('openbench-setup-light-1280.png');
  await page.click('button[aria-label="Settings"]');
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.selectOption('dialog[open] select[aria-label="Darstellung"]', 'dark');
  await page.keyboard.press('Escape');
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  assert((await page.locator('.ob-nav').innerText()).includes('Verlauf'), 'German nav');
  await page.locator('.ob-nav button', { hasText: 'Verlauf' }).click();
  await page.locator('.ob-history tbody tr', { hasText: 'baseline' }).dblclick();
  await page.locator('.ob-results').waitFor();
  let head;
  await eventually(async () => { head = await page.locator('.ob-results thead').innerText(); return head.includes('Mittelwert') && head.includes('Std.-Abw.'); }, async () => head);
  const body = await page.locator('.ob-results tbody').innerText();
  assert(/\d’\d{3}/.test(body), `Swiss grouping: ${body.slice(0, 200)}`);
  assert((await page.locator('.ob-head').innerText()).includes('Benutzerdefiniert · 2 Wiederholungen'), 'German run line');
  await page.click('button[role="tab"]:has-text("Bedingungen")');
  assert(/\d\d\.\d\d\.\d{4} \d\d:\d\d:\d\d/.test(await page.locator('.ob-inspector').innerText()), 'de-CH date');
  await page.click('button[role="tab"]:has-text("Test")');
  await page.click('.ob-results tr[data-id="storage.rand_read"]');
});

await check('then and now in German fits at 960, 1280 and 1920 pixels', async () => {
  await page.locator('.ob-nav button', { hasText: 'Früher und heute' }).click();
  await page.locator('.ob-now').waitFor();
  await page.selectOption('select[aria-label="Beurteilter Durchlauf"]', 'now');
  await page.locator('.ob-now-main[data-status="compared"]').waitFor();
  assert((await page.locator('.ob-now-sentence').innerText()).includes('in 3 von 9 Tests langsamer'), await page.locator('.ob-now-sentence').innerText());
  const fits = async (sels, w) => {
    for (const sel of sels) {
      const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(o.s <= o.c + 1, `${sel} overflows at ${w}: ${JSON.stringify(o)}`);
    }
  };
  for (const w of [960, 1280, 1920]) {
    await page.setViewportSize({ width: w, height: 720 });
    await page.waitForTimeout(250);
    await fits(['.ob-toolbar', '.ob-head', '.ob-now', '.ou-statusbar', '.ob-trend-grid', '.ob-now-areas'], w);
    const head = await page.locator('.ob-head').evaluate((e) => [...e.children].every((c) => c.getBoundingClientRect().right <= e.getBoundingClientRect().right + 1));
    assert(head, `head buttons cut at ${w}`);
    await shot(`openbench-then-now-dark-${w}.png`);
    const cut = await page.locator('.ob-trend-grid figcaption b').evaluateAll((l) => l.filter((e) => e.scrollWidth > e.clientWidth + 1).map((e) => e.textContent));
    assert(!cut.length, `chart titles cut at ${w}: ${cut}`);
    await page.locator('.ob-trends').evaluate((e) => e.scrollIntoView());
    await shot(`openbench-trend-dark-${w}.png`);
    await page.locator('.ob-now').evaluate((e) => { e.scrollTop = 0; });
  }
  await page.setViewportSize({ width: 960, height: 720 });
  await page.locator('.ob-nav button', { hasText: 'Verlauf' }).click();
  await page.locator('.ob-history tr[data-id="now"]').dblclick();
  await page.locator('.ob-nowline').waitFor();
  await fits(['.ob-nowline', '.ob-toolbar', '.ou-statusbar'], 960);
  await shot('openbench-nowline-dark-960.png');
  await page.locator('.ob-nav button', { hasText: 'Verlauf' }).click();
  await page.locator('.ob-history tbody tr', { hasText: 'baseline' }).dblclick();
  await page.click('.ob-results tr[data-id="storage.rand_read"]');
});

for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(250);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    for (const sel of ['.ob-toolbar', '.ob-head', '.ob-tablewrap', '.ob-chart-body', '.ob-inspector .ou-panel-body', '.ou-statusbar']) {
      const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(o.s <= o.c + 1, `${sel} overflows: ${JSON.stringify(o)}`);
    }
    const tb = await page.locator('.ob-toolbar').evaluate((e) => e.getBoundingClientRect().height);
    assert(tb < 48, `toolbar wraps: ${tb}`);
    await shot(`openbench-dark-${w}.png`);
  });
}

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
