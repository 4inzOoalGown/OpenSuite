import { createServer } from 'vite';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { writeFixtures } from './fixture.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENMESH3D_BIN ?? [resolve(app, `../target/debug/openmesh3d${exe}`), process.env.CARGO_TARGET_DIR && join(process.env.CARGO_TARGET_DIR, `debug/openmesh3d${exe}`)].filter(Boolean).find((p) => existsSync(p));
if (!bin || !existsSync(bin)) throw new Error('build the CLI first (cargo build -p openmesh3d-cli) or set OPENMESH3D_BIN');
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const port = Number(process.env.E2E_PORT ?? 5267);

const dir = mkdtempSync(join(tmpdir(), 'openmesh3d-e2e-'));
const models = join(dir, 'models');
const data = join(dir, 'data');
const out = join(dir, 'out');
mkdirSync(models);
mkdirSync(out);
const files = writeFixtures(models);
const sha = (p) => createHash('sha256').update(readFileSync(p)).digest('hex');
const before = Object.fromEntries(Object.values(files).map((f) => [f, sha(f)]));
process.env.OPENMESH3D_BIN = bin;
process.env.OPENMESH3D_BRIDGE_DATA = data;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${String(e.message).split('\n').slice(0, process.env.E2E_VERBOSE ? 12 : 1).join('\n     ')}`); if (process.env.E2E_VERBOSE) await page.screenshot({ path: join(tmpdir(), `om-fail-${passed + failures.length}.png`) }).catch(() => undefined); }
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
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto(`http://localhost:${port}/`);

const dlg = () => page.locator('dialog[open]');
const sb = () => page.locator('.ou-statusbar').innerText();
const tab = (k) => page.locator(`[role="tab"][data-tab="${k}"]`).click();
const txt = (id) => page.getByTestId(id).innerText();
const waitText = (id, re, timeout = 20000) => page.waitForFunction(([i, r]) => new RegExp(r).test(document.querySelector(`[data-testid="${i}"]`)?.textContent ?? ''), [id, re.source], { timeout });
const idle = () => page.waitForFunction(() => !document.querySelector('[data-testid="sb-busy"]'), null, { timeout: 60000 });
const meshes = () => page.getByTestId('canvas').getAttribute('data-meshes');
const waitMeshes = (n) => page.waitForFunction((k) => (document.querySelector('[data-testid="canvas"]')?.getAttribute('data-meshes') ?? '').split(',').filter(Boolean).length === k, n, { timeout: 20000 });
const clearToasts = async () => { for (const b of await page.locator('.ou-toast button').all()) await b.click().catch(() => undefined); };
const shot = async (name) => { if (!shots) return; await clearToasts(); await page.waitForTimeout(250); await page.screenshot({ path: join(shots, `${name}.png`) }); };
const row = (name) => page.locator('.om-row', { hasText: name }).first();
const openFile = async (p) => {
  await page.getByTestId('open').click();
  await page.getByTestId('open-path').fill(p);
  await page.getByTestId('dlg-ok').click();
};
const analyze = async () => { await tab('analysis'); await page.getByTestId('analyze').click(); await idle(); await page.getByTestId('an-closed').waitFor(); };
const canvasPoint = async (fx, fy) => { const b = await page.getByTestId('canvas').boundingBox(); return { x: b.x + b.width * fx, y: b.y + b.height * fy }; };

await check('starts empty with a hint and status bar', async () => {
  await page.locator('.om-overlay-empty').waitFor();
  assert((await sb()).includes('0 objects'), await sb());
  assert(await page.locator('[role="tab"][data-tab="analysis"]').isDisabled(), 'tabs disabled without object');
  await shot('openmesh3d-empty-light-1280x720');
});

await check('opens a binary STL with a hole and draws it', async () => {
  await openFile(files.holed);
  await dlg().waitFor({ state: 'detached' });
  await row('cube-open-top').waitFor();
  await waitMeshes(1);
  assert((await sb()).includes('1 object'), await sb());
  assert((await txt('obj-faces')) === '10', await txt('obj-faces'));
  assert((await txt('obj-size')).startsWith('10.00 / 10.00 / 10.00 mm'), await txt('obj-size'));
});

await check('analysis finds the open boundary and highlights it', async () => {
  await analyze();
  assert((await txt('an-closed')).includes('No'), await txt('an-closed'));
  assert((await txt('an-holes')).startsWith('1'), await txt('an-holes'));
  assert((await txt('an-boundary')).startsWith('4'), await txt('an-boundary'));
  assert((await txt('an-volume')).includes('mm³'), 'volume shown');
  assert(await page.locator('.om-propnote').count() > 0, 'volume flagged unreliable');
  await page.getByTestId('show-boundary').check();
  await page.getByTestId('legend').getByText('Boundary edges').waitFor();
  await shot('openmesh3d-analysis-light-1280x720');
});

await check('fill holes closes the mesh and reports exactly what changed', async () => {
  await tab('repair');
  await page.getByTestId('op-fill_holes').click();
  await idle();
  const rep = await txt('change-report');
  assert(rep.includes('1 hole filled') && rep.includes('2 triangles added'), rep);
  await tab('object');
  await waitText('obj-faces', /^12$/);
  await analyze();
  assert((await txt('an-closed')).includes('Yes'), await txt('an-closed'));
  assert((await txt('an-volume')).startsWith('1,000.00 mm³'), await txt('an-volume'));
  assert(!(await page.getByTestId('legend').innerText()).includes('Boundary edges'), 'stale highlight removed after change');
});

await check('undo and redo restore the previous mesh', async () => {
  await page.getByTestId('undo').click();
  await idle();
  await tab('object');
  await waitText('obj-faces', /^10$/);
  await page.keyboard.press('Control+y');
  await waitText('obj-faces', /^12$/);
  assert((await page.getByTestId('history').innerText()).includes('Fill holes'), 'history lists the operation');
});

await check('auto repair fixes a mesh with flipped triangles (OBJ with groups)', async () => {
  await openFile(files.flipped);
  await dlg().waitFor({ state: 'detached' });
  await row('cube-flipped').waitFor();
  await waitMeshes(2);
  assert((await page.locator('[data-testid="inspector"]').innerText()).includes('steel'), 'material reference shown');
  await analyze();
  assert(!(await txt('an-inconsistent')).startsWith('0'), await txt('an-inconsistent'));
  await tab('repair');
  await page.getByTestId('op-auto').click();
  await idle();
  assert((await txt('change-report')).includes('flipped'), await txt('change-report'));
  await analyze();
  assert((await txt('an-inconsistent')).startsWith('0'), await txt('an-inconsistent'));
  assert((await txt('an-volume')).startsWith('1,000.00 mm³'), await txt('an-volume'));
  await shot('openmesh3d-repair-light-1280x720');
});

await check('opens binary PLY and reports a broken file without closing the dialog', async () => {
  await openFile(files.ply);
  await dlg().waitFor({ state: 'detached' });
  await row('cube').waitFor();
  await waitMeshes(3);
  await openFile(files.broken);
  await dlg().locator('[role="alert"]').waitFor();
  let msg;
  await eventually(async () => { msg = await dlg().locator('[role="alert"]').innerText(); return /PLY|Invalid|File/i.test(msg); }, async () => msg);
  await dlg().locator('footer button', { hasText: 'Cancel' }).click();
  await dlg().waitFor({ state: 'detached' });
});

await check('cross-section of the closed cube has area 100 mm²', async () => {
  await row('cube-flipped').click();
  await tab('measure');
  await page.getByTestId('section-on').check();
  await waitText('section-area', /^100\.00 mm²/);
  assert((await txt('section-perimeter')).startsWith('40.00 mm'), await txt('section-perimeter'));
  await page.getByTestId('section-on').uncheck();
});

await check('distance and edge tools measure on the model', async () => {
  for (const r of await page.locator('.om-row input.om-vis').all()) await r.uncheck();
  await row('cube-flipped').locator('input.om-vis').check();
  await row('cube-flipped').click();
  await page.keyboard.press('f');
  await page.locator('[data-tool="distance"]').click();
  await page.getByTestId('tool-hint').getByText('first point').waitFor();
  const a = await canvasPoint(0.47, 0.45);
  const b = await canvasPoint(0.53, 0.55);
  await page.mouse.click(a.x, a.y);
  await page.getByTestId('tool-hint').getByText('second point').waitFor();
  await page.mouse.click(b.x, b.y);
  await page.locator('[data-testid="measures"] tr[data-kind="distance"]').waitFor();
  let v;
  await eventually(async () => { v = await page.locator('[data-testid="measures"] tr[data-kind="distance"]').innerText(); return /\d+\.\d+ mm/.test(v); }, async () => v);
  await page.locator('[data-tool="edge"]').click();
  await page.mouse.click(a.x, a.y);
  await page.locator('[data-testid="measures"] tr[data-kind="edge"]').waitFor();
  let e;
  await eventually(async () => { e = await page.locator('[data-testid="measures"] tr[data-kind="edge"]').innerText(); return /(10\.00|14\.142) mm/.test(e); }, async () => e);
  assert(await page.locator('.om-mlabel').count() >= 2, 'labels drawn');
  await shot('openmesh3d-measure-light-1280x720');
  await page.keyboard.press('Escape');
  for (const r of await page.locator('.om-row input.om-vis').all()) await r.check();
});

await check('printability check passes, then fails with a tiny build volume', async () => {
  await tab('print');
  await page.getByTestId('pc-run').click();
  await idle();
  const v1 = await txt('pc-verdict');
  assert(!v1.includes('Not printable'), v1);
  await page.getByTestId('pc-build-x').fill('5');
  await page.getByTestId('pc-run').click();
  await idle();
  await waitText('pc-verdict', /Not printable/);
  assert((await page.locator('tr[data-check="build_volume"]').innerText()).includes('Problem'), 'build volume flagged');
  await shot('openmesh3d-print-light-1280x720');
});

await check('simplify a torus to a target triangle count', async () => {
  await page.getByTestId('add-shape').click();
  await page.locator('[data-shape="torus"]').click();
  await idle();
  await row('Torus').waitFor();
  await waitMeshes(4);
  await tab('modify');
  await page.getByTestId('simplify-target').fill('400');
  await page.getByTestId('run-simplify').click();
  await idle();
  await tab('object');
  const f = Number((await txt('obj-faces')).replace(/\D/g, ''));
  assert(f <= 400 && f > 100, String(f));
});

await check('exports 3MF and reads it back', async () => {
  const target = join(out, 'scene.3mf');
  await page.getByTestId('export').click();
  await page.getByTestId('export-visible').check();
  await page.getByTestId('export-format').selectOption('3mf');
  await page.getByTestId('export-path').fill(target);
  await page.getByTestId('dlg-ok').click();
  await dlg().waitFor({ state: 'detached' });
  assert(existsSync(target) && statSync(target).size > 200, 'file written');
  const n = (await meshes()).split(',').length;
  await openFile(target);
  await dlg().waitFor({ state: 'detached' });
  await page.waitForFunction((k) => (document.querySelector('[data-testid="canvas"]')?.getAttribute('data-meshes') ?? '').split(',').filter(Boolean).length > k, n, { timeout: 20000 });
});

await check('rename with F2 and remove with Delete after confirmation', async () => {
  await row('cube-open-top').click();
  await page.getByTestId('object-list').focus();
  await page.keyboard.press('F2');
  await page.getByTestId('obj-name').fill('Lid test');
  await page.keyboard.press('Enter');
  await row('Lid test').waitFor();
  const n = (await meshes()).split(',').length;
  await page.getByTestId('object-list').focus();
  await page.keyboard.press('Delete');
  await dlg().locator('button.ou-danger').click();
  await page.waitForFunction(() => ![...document.querySelectorAll('.om-row')].some((r) => r.textContent.includes('Lid test')));
  await waitMeshes(n - 1);
});

await check('German UI uses de-CH number formats', async () => {
  await page.getByTestId('settings').click();
  await page.getByTestId('set-lang').selectOption('de');
  await dlg().locator('footer button').first().click();
  await page.locator('[role="tab"][data-tab="analysis"]', { hasText: 'Analyse' }).waitFor();
  await row('cube-flipped').click();
  await analyze();
  assert((await txt('an-volume')).startsWith('1’000.00 mm³'), await txt('an-volume'));
  assert((await sb()).includes('Objekte'), await sb());
  await shot('openmesh3d-analysis-de-light-1280x720');
});

await check('German toolbar fits the window at every screen size and keeps its labels when there is room', async () => {
  for (const [w, h] of [[1024, 768], [1152, 720], [1280, 720], [1440, 900], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(300);
    const m = await page.evaluate(() => {
      const tb = document.querySelector('.om-toolbar');
      const out = [...tb.querySelectorAll('button, select')].filter((e) => e.getBoundingClientRect().width > 0 && e.getBoundingClientRect().right > innerWidth + 1).map((e) => e.innerText || e.getAttribute('aria-label'));
      return { out, hscroll: document.documentElement.scrollWidth > innerWidth, compact: tb.dataset.compact, labels: [...tb.querySelectorAll('.om-tool span')].filter((e) => e.getBoundingClientRect().width > 0).length };
    });
    assert(!m.hscroll && m.out.length === 0, `${w}x${h}: ${m.out.join(', ')}`);
    if (w >= 3440) assert(m.compact === '0' && m.labels > 0, `${w}x${h}: labels hidden (${m.compact})`);
  }
  await page.setViewportSize({ width: 1280, height: 720 });
});

await check('dark theme at common screen sizes', async () => {
  await page.getByTestId('settings').click();
  await page.getByTestId('set-theme').selectOption('dark');
  await page.getByTestId('set-lang').selectOption('en');
  await dlg().locator('footer button').first().click();
  await eventually(async () => await page.evaluate(() => document.documentElement.getAttribute('data-theme')) === 'dark', 'dark');
  await tab('analysis');
  await page.getByTestId('analyze').click();
  await idle();
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(300);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth || document.documentElement.scrollHeight > window.innerHeight);
    assert(!overflow, `page overflows at ${w}x${h}`);
    await shot(`openmesh3d-analysis-dark-${w}x${h}`);
  }
  await page.setViewportSize({ width: 1280, height: 720 });
});

const german = async () => {
  await page.getByTestId('settings').click();
  await page.getByTestId('set-lang').selectOption('de');
  await dlg().locator('footer button').first().click();
  await page.locator('[role="tab"][data-tab="modify"]', { hasText: 'Ändern' }).waitFor();
};
const rows = () => page.locator('.om-row');
const only = async (name) => {
  await eventually(async () => {
    const list = await rows().all();
    for (const r of list) {
      const keep = (await r.locator('.om-rname').innerText()) === name;
      const box = r.locator('input.om-vis');
      if (await box.isChecked() !== keep) await box.setChecked(keep);
    }
    return (await page.locator('.om-row input.om-vis:checked').count()) === 1;
  }, `only ${name} visible`);
};
const fitsWindow = async (what) => {
  const m = await page.evaluate(() => {
    const wide = [...document.querySelectorAll('.om-toolbar, .ou-statusbar, [data-testid="inspector"], .om-scrollbox')].filter((e) => e.scrollWidth > e.clientWidth + 1).map((e) => `${e.className} ${e.scrollWidth}>${e.clientWidth}`);
    return { wide, page: document.documentElement.scrollWidth > innerWidth };
  });
  assert(!m.page && m.wide.length === 0, `${what}: ${m.wide.join(', ')}`);
};

await check('splits a cube with pins, shows the volumes and undoes it', async () => {
  await german();
  const n = await rows().count();
  await page.getByTestId('add-shape').click();
  await page.locator('[data-shape="cube"]').click();
  await idle();
  await eventually(async () => (await rows().count()) === n + 1, 'cube added');
  await tab('object');
  await page.getByTestId('obj-name').fill('Klotz');
  await page.keyboard.press('Enter');
  await row('Klotz').waitFor();
  await only('Klotz');
  await row('Klotz').click();
  await tab('modify');
  assert(await page.getByTestId('run-split').isDisabled(), 'needs a plane first');
  await page.getByTestId('split-plane-on').check();
  await page.getByTestId('section-pos').fill('8');
  await page.getByTestId('split-pins').check();
  await page.getByTestId('pin-diameter').fill('3');
  await page.getByTestId('pin-length').fill('5');
  await shot('openmesh3d-split-de-dark-1280x720');
  await page.setViewportSize({ width: 960, height: 720 });
  await page.waitForTimeout(300);
  await fitsWindow('split 960');
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.getByTestId('run-split').click();
  await idle();
  await waitText('split-result', /2 geschlossene Teile.*2 Stifte/);
  await row('Klotz A').waitFor();
  await row('Klotz B').waitFor();
  assert(!(await page.locator('.om-rname').allInnerTexts()).includes('Klotz'), 'original replaced');
  await tab('object');
  await waitText('obj-size', /13\.00/);
  await analyze();
  assert((await txt('an-closed')).includes('Ja'), await txt('an-closed'));
  await page.getByTestId('undo').click();
  await eventually(async () => (await page.locator('.om-rname').allInnerTexts()).includes('Klotz'), 'original is back');
  assert(await rows().count() === n + 1, 'parts are gone');
  await page.getByTestId('redo').click();
  await row('Klotz B').waitFor();
  await page.getByTestId('undo').click();
  await eventually(async () => (await rows().count()) === n + 1, 'undone again');
});

await check('splits with a free plane', async () => {
  await tab('modify');
  await page.getByTestId('split-pins').uncheck();
  await page.getByTestId('split-plane-on').check();
  await page.getByTestId('section-axis').selectOption('free');
  await page.getByTestId('section-ny').fill('0.5');
  await page.getByTestId('run-split').click();
  await idle();
  await waitText('split-result', /2 geschlossene Teile/);
  await page.getByTestId('undo').click();
  await eventually(async () => (await page.locator('.om-rname').allInnerTexts()).includes('Klotz'), 'undone');
});

await check('split to fit the printer proposes cuts and runs them', async () => {
  await tab('print');
  for (const [k, v] of [['x', 12], ['y', 30], ['z', 12]]) await page.getByTestId(`pc-build-${k}`).fill(String(v));
  await tab('modify');
  await page.getByTestId('split-plan').click();
  await waitText('split-plan-result', /4 Teile mit 2 Schnitten/);
  await shot('openmesh3d-split-plan-de-dark-1280x720');
  await page.getByTestId('run-split-fit').click();
  await idle();
  await waitText('split-result', /4 geschlossene Teile/);
  await row('Klotz 4').waitFor();
  await page.getByTestId('undo').click();
  await eventually(async () => (await page.locator('.om-rname').allInnerTexts()).includes('Klotz'), 'undone');
});

await check('arranges copies on the bed and says what does not fit', async () => {
  await tab('print');
  for (const [k, v] of [['x', 70], ['y', 50], ['z', 30]]) await page.getByTestId(`pc-build-${k}`).fill(String(v));
  await page.getByTestId('arrange').locator('input').first().fill('8');
  const before2 = await rows().count();
  await page.getByTestId('run-arrange').click();
  await idle();
  await waitText('arrange-result', /6 von 8 platziert/);
  await waitText('arrange-result', /Klotz: kein Platz für 2 von 8/);
  await eventually(async () => (await rows().count()) === before2 + 5, 'copies listed');
  await page.getByTestId('mat-kind').selectOption('petg');
  await waitText('mat-total', /Total48\.061\.0/);
  await page.getByTestId('arrange').scrollIntoViewIfNeeded();
  await page.getByTestId('material').scrollIntoViewIfNeeded();
  await shot('openmesh3d-arrange-de-dark-1280x720');
  await page.setViewportSize({ width: 960, height: 720 });
  await page.waitForTimeout(300);
  await fitsWindow('print 960');
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.getByTestId('undo').click();
  await eventually(async () => (await rows().count()) === before2, 'arrangement undone');
  await waitText('mat-total', /Total8\.010\.2/);
});

await check('input files were not modified', async () => {
  for (const [f, h] of Object.entries(before)) assert(sha(f) === h, f);
});

await check('no errors in the browser console', async () => {
  const real = errors.filter((e) => !/GPU stall|WebGL/i.test(e));
  assert(real.length === 0, real.join('\n'));
});

await browser.close();
await server.close();
const { stop } = await import('./bridge.mjs');
stop();
rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
