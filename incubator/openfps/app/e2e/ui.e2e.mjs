import { createServer } from 'vite';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = 'openfps' + (process.platform === 'win32' ? '.exe' : '');
const bin = process.env.OPENFPS_BIN ?? [process.env.CARGO_TARGET_DIR && join(process.env.CARGO_TARGET_DIR, 'debug', exe), resolve(app, '../target/debug', exe)].find((p) => p && existsSync(p));
if (!bin || !existsSync(bin)) throw new Error(`build the CLI first (cargo build -p openfps-cli), missing ${bin}`);
const shots = process.env.SHOTS ? resolve(process.env.SHOTS) : null;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openfps-e2e-'));
const data = join(dir, 'data');
const files = join(dir, 'captures');
const out = join(dir, 'out');
const logs = join(dir, 'mangohud');
for (const d of [files, out, logs]) mkdirSync(d);
const fixtures = resolve(app, '../crates/openfps-core/tests/fixtures');
for (const f of readdirSync(fixtures)) copyFileSync(join(fixtures, f), join(files, f));
const PM2 = join(files, 'presentmon-2x.csv');
const MH = join(files, 'Synthetic Game_2026-12-03_12-00-00.csv');
const MHS = join(files, 'mangohud-sampled.csv');
const BIG = join(files, 'synthetic-100k.csv');
{
  const rows = ['Application,ProcessID,SwapChainAddress,Runtime,SyncInterval,PresentFlags,AllowsTearing,PresentMode,Dropped,TimeInSeconds,msInPresentAPI,msBetweenPresents,msUntilRenderComplete,msUntilDisplayed,msBetweenDisplayChange'];
  let t = 0;
  let seed = 7;
  for (let i = 0; i < 100_000; i++) {
    seed = (seed * 1103515245 + 12345) % 2147483648;
    const ft = i % 997 === 0 ? 48 : 6.9 + (seed / 2147483648) * 0.8;
    t += ft / 1000;
    rows.push(`Synthetic Bench.exe,777,0x0000000000000001,DXGI,0,0,1,Hardware: Independent Flip,0,${t.toFixed(6)},0.100,${ft.toFixed(3)},1.000,2.000,${ft.toFixed(3)}`);
  }
  writeFileSync(BIG, rows.join('\n') + '\n');
}
const cliStats = (file) => JSON.parse(execFileSync(bin, ['--data', join(dir, 'cli-data'), 'stats', file, '--json'], { encoding: 'utf8' }));

process.env.OPENFPS_BIN = bin;
process.env.OPENFPS_BRIDGE_DATA = data;
process.env.OPENFPS_SYNTHETIC = '1';

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5226, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name);
    console.log(`FAIL ${name}\n     ${String(e.message).split('\n')[0]}`);
    for (let i = 0; i < 2 && await page.locator('dialog[open]').count(); i++) await page.keyboard.press('Escape');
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
const fmt1 = (v) => new Intl.NumberFormat('en-GB', { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(v);

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
await ctx.addInitScript(() => { if (!localStorage.getItem('openfps.theme')) localStorage.setItem('openfps.theme', 'light'); });
const page = await ctx.newPage();
page.setDefaultTimeout(10_000);
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5226/');

const nav = (label) => page.locator('.ou-nav button', { hasText: label }).first();
const rows = () => page.locator('.of-sessions tbody tr');
const row = (name) => page.locator('.of-sessions tbody tr', { hasText: name });
const details = () => page.locator('.of-details-body');
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s);
const sbHas = (s) => page.waitForFunction((x) => document.querySelector('.ou-statusbar')?.innerText.includes(x), s);
const stat = (k) => page.locator(`.of-details-body tr[data-stat="${k}"] td.ou-num`).innerText();
const shot = async (name) => {
  if (!shots) return;
  await page.evaluate(() => {
    document.querySelectorAll('.ou-toast button').forEach((b) => b.click());
    document.querySelectorAll('.of-scroll').forEach((e) => { e.scrollTop = 0; });
    document.activeElement?.blur?.();
  });
  await page.waitForFunction(() => !document.querySelector('.ou-toast'));
  await page.screenshot({ path: join(shots, `${name}.png`) });
};

async function importFile(path, name) {
  await page.keyboard.press('Control+o');
  await page.locator('[data-testid="import-path"]').fill(path);
  await page.locator('dialog[data-dialog="import"] button', { hasText: 'Check file' }).click();
  await page.locator('[data-testid="import-format"]').waitFor();
  const format = await page.locator('[data-testid="import-format"]').innerText();
  if (name) await page.locator('dialog[data-dialog="import"] input[aria-label="Session name"]').fill(name);
  await page.locator('[data-testid="import-commit"]').click();
  await page.locator('dialog[data-dialog="import"]').waitFor({ state: 'detached' });
  return format;
}

await check('starts empty, shows the synthetic-source warning and the live view', async () => {
  await sbHas('0 sessions');
  await sbHas('Synthetic source enabled');
  await nav('Live monitor').click();
  await eventually(async () => (await page.locator('[data-testid="live-fps"]').innerText()) === '–', 'no fps without a source');
  assert(await page.locator('.of-graph-empty', { hasText: 'No frames yet' }).count() === 1, 'empty graph');
});

await check('live telemetry shows CPU and RAM and gives a reason for every unavailable value', async () => {
  await page.waitForFunction(() => /%/.test(document.querySelector('tr[data-metric="cpu"] td.ou-num')?.textContent ?? ''), null, { timeout: 10_000 });
  let ram;
  await eventually(async () => { ram = await page.locator('tr[data-metric="ram"] td.ou-num').innerText(); return /GiB|MiB/.test(ram); }, async () => ram);
  for (const m of ['gpu_util', 'vram', 'cpu_temp', 'gpu_temp']) {
    const r = page.locator(`tr[data-metric="${m}"]`);
    const v = await r.locator('td.ou-num').innerText();
    const why = await r.locator('td.of-why').innerText();
    assert(v !== 'unavailable' || why.trim().length > 5, `${m} unavailable without reason`);
  }
  assert((await page.locator('.of-core').count()) > 0, 'per-core bars');
});

await check('imports a PresentMon 2.x CSV with a process choice; statistics match the core', async () => {
  const format = await importFile(PM2, 'PM 2.x run');
  assert(format.includes('PresentMon 2') && format.includes('MsBetweenPresents'), format);
  await toastHas('Imported PM 2.x run');
  await row('PM 2.x run').waitFor();
  await details().locator('.of-dhead', { hasText: 'PM 2.x run' }).waitFor();
  const s = cliStats(PM2);
  assert((await stat('avg_fps')) === fmt1(s.avg_fps), `${await stat('avg_fps')} vs ${s.avg_fps}`);
  assert((await stat('low1_fps')) === fmt1(s.low1_fps), `${await stat('low1_fps')} vs ${s.low1_fps}`);
  assert((await stat('low01_fps')) === fmt1(s.low01_fps), `${await stat('low01_fps')} vs ${s.low01_fps}`);
  assert((await page.locator('.of-details-body tr[data-stat="stutters"] td.ou-num').innerText()) === String(s.stutters), 'stutters');
  const d = await details().innerText();
  assert(d.includes('PresentMon CSV files do not'), 'no system info note');
  assert(d.includes('other processes in the file were not imported'), d);
});

await check('imports MangoHud logs with system info, sampled flag and reasons for missing telemetry', async () => {
  await importFile(MH);
  await row('Synthetic Game').first().waitFor();
  await page.locator('.of-dhead', { hasText: 'Synthetic Game' }).waitFor();
  let d = await details().innerText();
  assert(d.includes('Synthetic CPU 8-Core') && d.includes('Synthetic GPU') && d.includes('Mesa 24.0.0'), d);
  assert(d.includes('MangoHud logged 0 for the whole run'), 'gpu_temp zero reason');
  const fmt = await importFile(MHS, 'Sampled log');
  assert(fmt.includes('MangoHud log'), fmt);
  await page.locator('.of-dhead', { hasText: 'Sampled log' }).waitFor();
  d = await details().innerText();
  assert(d.includes('Sampled') && d.includes('not every frame'), d);
  await sbHas('3 sessions');
});

await check('rejects files that are neither PresentMon nor MangoHud and the MangoHud summary', async () => {
  await page.keyboard.press('Control+o');
  await page.locator('[data-testid="import-path"]').fill(join(files, 'unknown.csv'));
  await page.locator('dialog[data-dialog="import"] button', { hasText: 'Check file' }).click();
  await page.locator('dialog[data-dialog="import"] [role="alert"]', { hasText: 'neither a PresentMon CSV nor a MangoHud log' }).waitFor();
  await page.locator('[data-testid="import-path"]').fill(join(files, 'Synthetic Game_2026-12-03_12-00-00_summary.csv'));
  await page.locator('dialog[data-dialog="import"] button', { hasText: 'Check file' }).click();
  await page.locator('dialog[data-dialog="import"] [role="alert"]', { hasText: 'summary' }).waitFor();
  assert(await page.locator('[data-testid="import-commit"]').isDisabled(), 'import disabled');
  await page.keyboard.press('Escape');
  await page.locator('dialog[data-dialog="import"]').waitFor({ state: 'detached' });
});

let renderMs = null;
await check('draws 100’000 frames with decimation and reports the render time', async () => {
  await importFile(BIG, 'Big synthetic');
  await page.locator('.of-dhead', { hasText: 'Big synthetic' }).waitFor();
  await page.waitForFunction(() => document.querySelector('[data-testid="session-graph"]')?.getAttribute('data-frames') === '100000');
  renderMs = Number(await page.locator('[data-testid="session-graph"]').getAttribute('data-render-ms'));
  const info = await page.locator('[data-testid="render-info"]').innerText();
  assert(info.includes('100,000 frames'), info);
  assert(renderMs > 0 && renderMs < 250, `render ${renderMs} ms`);
  console.log(`     graph render: 100000 frames in ${renderMs.toFixed(2)} ms`);
  const s = cliStats(BIG);
  assert((await stat('avg_fps')) === fmt1(s.avg_fps), 'big avg');
  assert(s.stutters >= 90, `stutters ${s.stutters}`);
  assert((await page.locator('.of-details-body tr[data-stat="stutters"] td.ou-num').innerText()) === String(s.stutters), 'big stutters');
  await shot('openfps-history-light-1280');
});

await check('search, source filter and sorting of the history', async () => {
  await page.fill('input[aria-label="Search"]', 'sampled');
  await page.waitForFunction(() => document.querySelectorAll('.of-sessions tbody tr').length === 1);
  await page.fill('input[aria-label="Search"]', '');
  await page.selectOption('select[aria-label="Filter by source"]', 'presentmon');
  await page.waitForFunction(() => document.querySelectorAll('.of-sessions tbody tr').length === 2);
  await page.selectOption('select[aria-label="Filter by source"]', '');
  await page.locator('.of-sessions th', { hasText: 'Avg FPS' }).click();
  const fps = await rows().evaluateAll((r) => r.map((x) => Number(x.children[6].textContent.replace(/,/g, ''))));
  assert(fps.length === 4 && fps.every((v, i) => i === 0 || fps[i - 1] >= v), fps.join(' '));
  await page.locator('.of-sessions th', { hasText: 'Avg FPS' }).click();
  const up = await rows().evaluateAll((r) => r.map((x) => Number(x.children[6].textContent.replace(/,/g, ''))));
  assert(up.every((v, i) => i === 0 || up[i - 1] <= v), up.join(' '));
  await page.locator('.of-tablewrap').focus();
  await page.keyboard.press('Home');
  await page.waitForFunction(() => document.querySelector('.of-sessions tbody tr[aria-selected="true"]') === document.querySelector('.of-sessions tbody tr'));
});

await check('rename with F2, notes are saved, delete from the context menu', async () => {
  await row('Sampled log').click();
  await page.keyboard.press('F2');
  const input = page.locator('dialog[data-dialog="rename"] input');
  await input.fill('Sampled renamed');
  await input.press('Enter');
  await row('Sampled renamed').waitFor();
  await page.locator('textarea[aria-label="Notes"]').fill('driver 999 synthetic');
  await page.locator('input[aria-label="Search"]').click();
  await toastHas('Saved');
  await page.fill('input[aria-label="Search"]', 'driver 999');
  await page.waitForFunction(() => document.querySelectorAll('.of-sessions tbody tr').length === 1);
  await page.fill('input[aria-label="Search"]', '');
  await row('Sampled renamed').click({ button: 'right' });
  await page.locator('.of-menu button', { hasText: 'Delete' }).click();
  await page.locator('dialog[open] button', { hasText: 'Delete' }).click();
  await toastHas('Sampled renamed deleted');
  await sbHas('3 sessions');
  assert(await row('Sampled renamed').count() === 0, 'deleted row still shown');
});

await check('records a timed synthetic benchmark and stores it with system info', async () => {
  await nav('Live monitor').click();
  await page.selectOption('select[aria-label="Frame source"]', 'synthetic');
  await page.locator('[data-testid="capture-start"]').click();
  await page.waitForFunction(() => /^\d+$/.test(document.querySelector('[data-testid="live-fps"]')?.textContent ?? ''), null, { timeout: 10_000 });
  await page.locator('[data-testid="live-graph"][data-frames]').waitFor();
  await page.waitForFunction(() => Number(document.querySelector('[data-testid="live-graph"]')?.getAttribute('data-frames')) > 50);
  await sbHas('Capturing');
  await shot('openfps-monitor-light-1280');
  await page.locator('input[aria-label="Name"]').fill('Timed synthetic');
  await page.locator('input[aria-label="Stop after"]').check();
  await page.locator('input[aria-label="Duration"]').fill('2');
  await page.locator('[data-testid="rec-start"]').click();
  await page.locator('[data-testid="rec-state"]').waitFor();
  await page.locator('[data-testid="last-saved"]', { hasText: 'Timed synthetic' }).waitFor({ timeout: 15_000 });
  await toastHas('Recording saved');
  await sbHas('4 sessions');
  await page.locator('[data-testid="last-saved"] button').click();
  await page.locator('.of-dhead', { hasText: 'Timed synthetic' }).waitFor();
  let d;
  await eventually(async () => { d = await details().innerText(); return d.includes('Synthetic data from the test source'); }, async () => 'synthetic note');
  assert(d.includes('this computer'), 'system origin');
  const frames = Number((await page.locator('.of-details-body .ou-props').first().innerText()).match(/Frames\s+([\d,]+)/)[1].replace(/,/g, ''));
  assert(frames > 150 && frames < 400, `frames ${frames}`);
});

await check('F9 starts and stops a recording; the capture can be stopped', async () => {
  await nav('Live monitor').click();
  await page.locator('input[aria-label="Name"]').fill('Hotkey run');
  await page.locator('input[aria-label="Stop after"]').uncheck();
  await page.locator('body').click({ position: { x: 600, y: 300 } });
  await page.keyboard.press('F9');
  await page.locator('[data-testid="rec-state"]').waitFor();
  await page.waitForFunction(() => /· [1-9][\d,]* frames/.test(document.querySelector('[data-testid="rec-state"]')?.textContent ?? '') && Number((document.querySelector('[data-testid="rec-state"]')?.textContent.match(/· ([\d,]+) frames/) ?? [])[1]?.replace(/,/g, '')) > 100);
  await page.keyboard.press('F9');
  await page.locator('[data-testid="last-saved"]', { hasText: 'Hotkey run' }).waitFor({ timeout: 10_000 });
  await sbHas('5 sessions');
  await page.locator('[data-testid="capture-stop"]').click();
  await sbHas('No capture');
});

await check('compares two runs with deltas and exports a Markdown and HTML report', async () => {
  await nav('Compare runs').click();
  const ids = await page.locator('select[aria-label="Run A"] option').evaluateAll((o) => o.map((x) => [x.value, x.textContent]));
  const pm = ids.find(([, t]) => t.includes('PM 2.x run'))[0];
  const big = ids.find(([, t]) => t.includes('Big synthetic'))[0];
  await page.selectOption('select[aria-label="Run A"]', pm);
  await page.selectOption('select[aria-label="Run B"]', big);
  const a = cliStats(PM2);
  const b = cliStats(BIG);
  await page.waitForFunction(([x, y]) => { const t = document.querySelector('[data-testid="deltas"] tr[data-delta="avg_fps"]')?.textContent ?? ''; return t.includes(x) && t.includes(y); }, [fmt1(a.avg_fps), fmt1(b.avg_fps)]);
  let r;
  await eventually(async () => { r = await page.locator('[data-testid="deltas"] tr[data-delta="avg_fps"]').innerText(); return r.includes(fmt1(a.avg_fps)) && r.includes(fmt1(b.avg_fps)) && r.includes(`+${fmt1(b.avg_fps - a.avg_fps)}`); }, async () => r);
  assert(await page.locator('[data-testid="deltas"] tr[data-delta="avg_fps"] td.of-better').innerText() === fmt1(b.avg_fps), 'better marker');
  await shot('openfps-compare-light-1280');
  await page.keyboard.press('Control+e');
  await page.locator('[data-testid="export-dir"]').fill(out);
  await page.locator('dialog[data-dialog="export"] button[type="submit"]').click();
  await page.locator('dialog[data-dialog="export"]').waitFor({ state: 'detached' });
  await toastHas('2 files written');
  const written = readdirSync(out);
  const md = written.find((f) => f.endsWith('.md'));
  const html = written.find((f) => f.endsWith('.html'));
  assert(md && html, written.join(','));
  const mdText = readFileSync(join(out, md), 'utf8');
  assert(mdText.includes('PM 2.x run') && mdText.includes('Big synthetic') && mdText.includes('1 % low'), mdText.slice(0, 200));
  const htmlText = readFileSync(join(out, html), 'utf8');
  assert(htmlText.includes('<svg') && !htmlText.includes('<script'), 'html report');
});

await check('exports one session as frame-time CSV and JSON', async () => {
  const sub = join(out, 'single');
  mkdirSync(sub);
  await nav('Performance history').click();
  await row('PM 2.x run').click();
  await page.locator('.of-details-body button', { hasText: 'Export' }).click();
  await page.locator('[data-testid="export-dir"]').fill(sub);
  await page.locator('dialog[data-dialog="export"] input[data-format="html"]').uncheck();
  await page.locator('dialog[data-dialog="export"] button[type="submit"]').click();
  await page.locator('dialog[data-dialog="export"]').waitFor({ state: 'detached' });
  const w = readdirSync(sub);
  assert(w.length === 2, w.join(','));
  const csv = readFileSync(join(sub, w.find((f) => f.endsWith('.csv'))), 'utf8').trim().split('\n');
  const s = cliStats(PM2);
  assert(csv[0] === 'frame,time_ms,frametime_ms,fps' && csv.length === s.frames + 1, `${csv[0]} ${csv.length}`);
  const j = JSON.parse(readFileSync(join(sub, w.find((f) => f.endsWith('.json'))), 'utf8'));
  assert(j.format === 'openfps-session' && j.session.stats.frames === s.frames && j.session.frametimes.length === s.frames, JSON.stringify(j).slice(0, 120));
});

await check('frame source settings are validated, saved and kept after a reload', async () => {
  await nav('Frame sources').click();
  const pm = page.locator('section[data-section="presentmon"]');
  await pm.locator('[data-testid="pm-program"]').fill(join(dir, 'missing', 'PresentMon.exe'));
  await page.locator('input[aria-label="Process name (recommended)"]').fill('Game.exe');
  await page.locator('section[data-section="mangohud"] [data-testid="mh-folder"]').fill(logs);
  await page.locator('[data-testid="sources-save"]').click();
  await toastHas('Frame source settings saved');
  await pm.locator('h3', { hasText: process.platform === 'win32' ? 'File not found' : 'Windows only' }).waitFor();
  let cmd;
  await eventually(async () => { cmd = await page.locator('[data-testid="pm-command"]').innerText(); return cmd.includes('--output_stdout') && cmd.includes('--process_name Game.exe') && cmd.includes('--session_name OpenFPS'); }, async () => cmd);
  if (process.platform === 'linux') {
    await page.locator('section[data-section="mangohud"] h3', { hasText: 'Ready' }).waitFor();
    assert((await page.locator('[data-testid="mh-latest"]').innerText()).includes('No log in this folder yet'), 'no log yet');
    assert((await page.locator('[data-testid="access"]').innerText()).includes('Windows only'), 'access only on windows');
  }
  await shot('openfps-sources-light-1280');
  await page.reload();
  await nav('Frame sources').click();
  await eventually(async () => (await page.locator('[data-testid="mh-folder"]').inputValue()) === logs, 'folder kept');
  assert((await page.locator('input[aria-label="Process name (recommended)"]').inputValue()) === 'Game.exe', 'process kept');
});

await check('a MangoHud log written during the capture is followed live', async () => {
  if (process.platform !== 'linux') return;
  await nav('Live monitor').click();
  await page.selectOption('select[aria-label="Frame source"]', 'mangohud');
  await page.locator('[data-testid="capture-start"]').click();
  await sbHas('Capturing');
  const file = join(logs, 'Synthetic Live_2026-12-10_12-00-00.csv');
  const head = 'os,cpu,gpu,ram,kernel,driver,cpuscheduler\nSynthetic Linux,Synthetic CPU,Synthetic GPU,16384 MB,6.1,Mesa,performance\nfps,frametime,cpu_load,gpu_load,cpu_temp,gpu_temp,gpu_vram_used,ram_used,elapsed\n';
  let body = '';
  for (let i = 1; i <= 120; i++) body += `100,10.000,20,80,50,60,1.5,6.0,${i * 10_000_000}\n`;
  writeFileSync(file, head + body);
  await page.waitForFunction(() => document.querySelector('[data-testid="live-sub"]')?.textContent.includes('Synthetic Live'), null, { timeout: 10_000 });
  await page.locator('[data-testid="capture-stop"]').click();
  await sbHas('No capture');
});

await check('overlay settings change the preview and are kept; the window itself is desktop only', async () => {
  await nav('Overlay').click();
  const preview = page.locator('[data-testid="overlay-preview"]');
  await preview.locator('[data-metric="fps"]').waitFor();
  await page.locator('input[type="checkbox"][data-metric="cpu_temp"]').click();
  await preview.locator('[data-metric="cpu_temp"]').waitFor();
  await page.locator('input[type="checkbox"][data-metric="ram"]').click();
  await preview.locator('[data-metric="ram"]').waitFor({ state: 'detached' });
  await page.selectOption('select[aria-label="Position"]', 'bottom-right');
  const font = page.locator('input[aria-label="Font size (px)"]');
  await font.fill('20');
  await font.blur();
  await page.waitForFunction(() => document.querySelector('[data-testid="overlay-preview"] .of-overlay')?.style.fontSize === '20px');
  const op = page.locator('input[aria-label="Background opacity"]');
  await op.focus();
  await page.keyboard.press('ArrowLeft');
  await page.waitForFunction(() => document.querySelector('[data-testid="overlay-preview"] .of-overlay')?.style.background.includes('0.8)'));
  assert((await page.locator('[data-testid="overlay-state"]').innerText()).includes('only in the desktop app'), 'desktop only');
  await shot('openfps-overlay-light-1280');
  await page.reload();
  await nav('Overlay').click();
  await page.locator('[data-testid="overlay-preview"] [data-metric="cpu_temp"]').waitFor();
  assert(await page.locator('[data-testid="overlay-preview"] [data-metric="ram"]').count() === 0, 'ram removed');
  assert((await page.locator('select[aria-label="Position"]').inputValue()) === 'bottom-right', 'corner kept');
  assert((await page.locator('input[aria-label="Font size (px)"]').inputValue()) === '20', 'font kept');
  const bad = await page.evaluate(() => fetch('/__bridge/call', { method: 'POST', body: JSON.stringify({ cmd: 'save_settings', args: { settings: { overlay: { opacity: 7 } } } }) }).then((r) => r.json()));
  assert(JSON.parse(bad.err).code === 'invalid', JSON.stringify(bad));
});

await check('German (Switzerland) translates the UI and uses Swiss number and date formats', async () => {
  await page.locator('button[aria-label="Settings"]').click();
  await page.selectOption('select[aria-label="Language"]', 'de');
  await page.locator('dialog[data-dialog="settings"] button', { hasText: 'Schliessen' }).click();
  await nav('Leistungsverlauf').click();
  await row('Big synthetic').click();
  await page.locator('[data-testid="render-info"]', { hasText: '100’000 Frames' }).waitFor();
  let r;
  await eventually(async () => { r = await row('Big synthetic').innerText(); return /\d\d\.\d\d\.\d{4} \d\d:\d\d/.test(r); }, async () => r);
  assert(/\d+\.\d/.test(await stat('avg_fps')), 'decimal point');
  await sbHas('Aufzeichnungen');
  const body = await page.locator('body').innerText();
  for (const en of ['Performance history', 'Live monitor', 'Compare runs', 'Average FPS', 'Settings']) assert(!body.includes(en), `untranslated: ${en}`);
  await shot('openfps-history-de-light-1280');
  await page.locator('button[aria-label="Einstellungen"]').click();
  await page.selectOption('select[aria-label="Sprache"]', 'en');
  await page.locator('dialog[data-dialog="settings"] button', { hasText: 'Close' }).click();
});

await check('keyboard: Ctrl+1…5 switch views, Ctrl+F focuses the search', async () => {
  await page.locator('body').click({ position: { x: 640, y: 400 } });
  await page.keyboard.press('Control+3');
  await page.locator('.ou-nav button[aria-current="page"]', { hasText: 'Compare runs' }).waitFor();
  await page.keyboard.press('Control+5');
  await page.locator('.ou-nav button[aria-current="page"]', { hasText: 'Overlay' }).waitFor();
  await page.keyboard.press('Control+f');
  await page.waitForFunction(() => document.activeElement?.getAttribute('aria-label') === 'Search');
});

const PM_HEAD = 'Application,ProcessID,SwapChainAddress,Runtime,SyncInterval,PresentFlags,AllowsTearing,PresentMode,Dropped,TimeInSeconds,msInPresentAPI,msBetweenPresents,msUntilRenderComplete,msUntilDisplayed,msBetweenDisplayChange';
const call = async (cmd, args) => {
  const r = await page.evaluate(([c, a]) => fetch('/__bridge/call', { method: 'POST', body: JSON.stringify({ cmd: c, args: a }) }).then((x) => x.json()), [cmd, args]);
  assert(!r.err, r.err);
  return r.ok;
};
const trendCsv = (i, ms, n) => {
  let t = 0;
  const lines = [PM_HEAD];
  for (let i = 0; i < n; i++) {
    const ft = i === 300 ? 60 : ms;
    t += ft / 1000;
    lines.push(`Trend.exe,9,0x1,DXGI,0,0,1,Hardware: Independent Flip,0,${t.toFixed(6)},0.1,${ft.toFixed(3)},1,2,${ft.toFixed(3)}`);
  }
  const p = join(files, `trend${i}.csv`);
  writeFileSync(p, lines.join('\n') + '\n');
  const at = Date.now() / 1000 - 3600 + i * 120;
  utimesSync(p, at, at);
  return p;
};

await check('lists stutters, jumps to one in the graph, and says why MangoHud has none', async () => {
  await nav('Performance history').click();
  await row('Big synthetic').click();
  await page.locator('.of-dhead', { hasText: 'Big synthetic' }).waitFor();
  const graph = page.locator('[data-testid="session-graph"]');
  const s = cliStats(BIG);
  await eventually(async () => (await graph.getAttribute('data-marks')) === String(s.stutters), async () => `marks ${await graph.getAttribute('data-marks')}`);
  assert((await stat('stutters_per_min')) === fmt1(s.stutters_per_min), 'per minute');
  assert((await stat('stutter_max_ms')).startsWith('48.00'), 'longest');
  const items = page.locator('[data-testid="stutters"] tbody tr');
  assert(await items.count() === s.stutters, 'list length');
  await items.nth(2).locator('button').click();
  await eventually(async () => Number(await graph.getAttribute('data-frames')) < 1000, async () => `frames ${await graph.getAttribute('data-frames')}`);
  await page.locator('[data-testid="jump-info"]', { hasText: 'Around' }).waitFor();
  await page.locator('button', { hasText: 'Whole run' }).click();
  await eventually(async () => (await graph.getAttribute('data-frames')) === '100000', 'whole run');
  await row('Synthetic Game').first().click();
  await page.locator('[data-testid="stutters-na"]', { hasText: 'samples, not single frames' }).waitFor();
  assert(await page.locator('tr[data-stat="stutters"]').count() === 0, 'count shown for MangoHud');
});

await check('shows the limit hint with its numbers, unclear without load data', async () => {
  await row('PM 2.x run').click();
  const hint = page.locator('[data-testid="bottleneck"]');
  await hint.filter({ hasText: 'was not recorded' }).waitFor();
  await page.route('**/__bridge/call', async (route) => {
    if (route.request().postDataJSON().cmd !== 'session') return route.continue();
    const r = await route.fetch();
    const j = await r.json();
    j.ok.bottleneck = { verdict: 'cpu', reason: 'cpu', samples: 42, gpu: 61, core: 97, steady: 35 };
    return route.fulfill({ response: r, json: j });
  });
  await row('Hotkey run').click();
  await hint.filter({ hasText: 'Mostly processor' }).waitFor();
  const text = await hint.innerText();
  assert(text.includes('61 %') && text.includes('97 %') && text.includes('Only a hint'), text);
  await page.unroute('**/__bridge/call');
});

await check('groups runs by game, renames a game, judges the spread and compares the last two', async () => {
  for (const [i, ms, n] of [[1, 10, 1000], [2, 10.4, 1000], [3, 10.2, 1000]]) await call('import', { path: trendCsv(i, ms, n), name: `Trend ${i}` });
  await page.reload();
  await nav('Games').waitFor();
  await page.keyboard.press('Control+6');
  const g = page.locator('[data-testid="games"] tr[data-game="trend.exe"]');
  await g.click();
  const d = page.locator('[data-testid="game-details"]');
  await d.locator('[data-testid="spread"]', { hasText: '3 comparable runs' }).waitFor();
  await d.locator('[data-spread="avg_fps"]', { hasText: 'within the usual spread' }).waitFor();
  assert(await d.locator('[data-testid="hints"] .of-warn').count() === 0, 'no hints expected');
  await d.locator('input[aria-label="Display name"]').fill('My trend game');
  await d.locator('input[aria-label="Display name"]').press('Enter');
  await g.locator('td', { hasText: 'My trend game' }).waitFor();
  await call('import', { path: trendCsv(4, 10.2, 4000), name: 'Trend 4' });
  await page.reload();
  await nav('Games').click();
  await g.locator('td', { hasText: 'My trend game' }).waitFor();
  await g.click();
  const latest = (await call('games', {})).find((x) => x.key === 'trend.exe').runs.slice(-2);
  await d.locator('[data-testid="hints"] .of-warn', { hasText: 'twice as long' }).waitFor();
  await d.locator('button', { hasText: 'Compare the last two' }).click();
  await eventually(async () => (await page.locator('select[aria-label="Run A"]').inputValue()) === String(latest[0].id) && (await page.locator('select[aria-label="Run B"]').inputValue()) === String(latest[1].id), 'last two selected');
  await page.locator('.of-details [data-testid="hints"]', { hasText: 'twice as long' }).waitFor();
  await page.locator('[data-delta="stutters_per_min"]').waitFor();
});

await check('games and stutters in German with the dark theme', async () => {
  await page.evaluate(() => { localStorage.setItem('openfps.theme', 'dark'); localStorage.setItem('openfps.lang', 'de'); });
  await page.reload();
  await nav('Spiele').click();
  await page.locator('tr[data-game="trend.exe"]').click();
  await page.locator('[data-testid="game-details"]', { hasText: 'Streuung über mehrere Läufe' }).waitFor();
  const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  assert(over <= 0, `overflow ${over}px`);
  await shot('openfps-games-de-dark-1280');
  await nav('Leistungsverlauf').click();
  await row('Timed synthetic').click();
  await page.locator('[data-testid="bottleneck"]').waitFor();
  await row('Trend 1').click();
  await page.locator('[data-testid="stutters"] tbody button').first().click();
  await page.locator('[data-testid="jump-info"]', { hasText: 'Um 3.00 s' }).waitFor();
  await page.locator('.of-details-body h4', { hasText: 'Ruckler' }).evaluate((e) => e.scrollIntoView());
  await shot('openfps-stutters-de-dark-1280');
  await page.evaluate(() => localStorage.setItem('openfps.lang', 'en'));
  await page.reload();
});

await check('dark theme screenshots at five sizes without horizontal overflow', async () => {
  await page.evaluate(() => localStorage.setItem('openfps.theme', 'dark'));
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await nav('Performance history').click();
    await row('Big synthetic').click();
    await page.waitForFunction(() => document.querySelector('[data-testid="session-graph"]')?.getAttribute('data-frames') === '100000');
    const theme = await page.evaluate(() => document.documentElement.getAttribute('data-theme'));
    assert(theme === 'dark', theme);
    const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    assert(over <= 0, `overflow ${over}px at ${w}`);
    await shot(`openfps-history-dark-${w}`);
  }
  await page.setViewportSize({ width: 1280, height: 720 });
  await nav('Compare runs').click();
  await page.locator('[data-testid="deltas"]').waitFor();
  await shot('openfps-compare-dark-1280');
});

await check('no console errors', async () => {
  const real = errors.filter((e) => !e.includes('Failed to load resource'));
  assert(real.length === 0, real.join(' | '));
});

await browser.close();
await server.close();
rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed${renderMs != null ? ` (100k render ${renderMs.toFixed(2)} ms)` : ''}`);
process.exit(failures.length ? 1 : 0);
