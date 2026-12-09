import { createServer } from 'vite';
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENMONITOR_BIN ?? resolve(app, '../target/debug/openmonitor' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
process.env.OPENMONITOR_BIN = bin;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5197, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`); }
}
const assert = (c, m) => { if (!c) throw new Error(m); };

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB', acceptDownloads: true });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.addInitScript(() => { if (!localStorage.getItem('openmonitor.interval')) localStorage.setItem('openmonitor.interval', '500'); });
await page.goto('http://localhost:5197/');
const count = async () => Number(((await page.locator('.ou-statusbar').innerText()).match(/([\d,'’]+) (samples|Messwerte)/)?.[1] ?? '0').replace(/\D/g, ''));
const waitCount = async (n, ms = 15000) => {
  const end = Date.now() + ms;
  while (Date.now() < end) { if ((await count()) >= n) return; await page.waitForTimeout(100); }
  throw new Error(`expected ${n} samples, have ${await count()}`);
};

const burn = spawn(process.execPath, ['-e', 'const e=Date.now()+5000; while(Date.now()<e){}']);

await check('samples arrive and the four charts draw lines', async () => {
  await waitCount(4);
  for (const id of ['cpu', 'mem', 'disk', 'net']) {
    const d = await page.locator(`section[aria-labelledby="${id}-t"] path.om-line`).first().getAttribute('d');
    assert(d && d.split('L').length >= 3, `${id} line ${d}`);
  }
});

await check('processor load is measured', async () => {
  await waitCount(8);
  const cpu = await page.locator('section[aria-labelledby="cpu-t"] .om-val').innerText();
  const v = Number(cpu.replace(/[^\d.]/g, ''));
  assert(v > 5 && v <= 100, `cpu ${cpu} while a core is busy`);
  const bars = await page.locator('.om-bar').count();
  assert(bars >= 1, 'core bars');
});

await check('memory shows used of total', async () => {
  const t = await page.locator('section[aria-labelledby="mem-t"] .om-val').first().innerText();
  assert(/GB of [\d.]+ GB/.test(t), t);
});

await check('missing sensors and GPU are stated, not invented', async () => {
  const s = await page.locator('.om-sensors').innerText();
  assert(s.includes('Graphics load is not read'), s);
  assert(s.includes('°C') || s.includes('No temperature sensor'), s);
});

await check('statusbar shows OpenMonitor overhead', async () => {
  assert(/OpenMonitor: [\d.]+ % CPU, [\d.]+ ms per sample, [\d.]+ MB/.test(await page.locator('.om-overhead').innerText()), await page.locator('.om-overhead').innerText());
});

await check('pause stops sampling and resume restarts it', async () => {
  await page.click('button:has-text("Pause")');
  await page.locator('.ou-statusbar:has-text("Paused")').waitFor();
  await page.waitForTimeout(1200);
  await page.click('button:has-text("Resume")');
  await waitCount(2);
});

await check('interval change restarts the series', async () => {
  await page.selectOption('select[aria-label="Refresh interval"]', '1000');
  await waitCount(2);
  const first = await page.evaluate(() => localStorage.getItem('openmonitor.interval'));
  assert(first === '1000', `stored ${first}`);
});

await check('CSV export has a header and one row per sample', async () => {
  const n = await count();
  const [dl] = await Promise.all([page.waitForEvent('download'), page.click('button:has-text("Export CSV")')]);
  const text = readFileSync(await dl.path(), 'utf8').trim().split('\n');
  assert(text[0].startsWith('time_ms,cpu_percent,mem_used_bytes'), text[0]);
  assert(text.length - 1 >= n && text[1].split(',').length === 11, `${text.length} lines for ${n} samples`);
  assert(dl.suggestedFilename().endsWith('.csv'), dl.suggestedFilename());
});

if (shots) await page.screenshot({ path: join(shots, 'openmonitor-light-1280.png') });

await check('settings: German, dark theme', async () => {
  await page.click('button[aria-label="Settings"]');
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.selectOption('dialog[open] select[aria-label="Darstellung"]', 'dark');
  await page.keyboard.press('Escape');
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  await page.locator('b:has-text("Arbeitsspeicher")').waitFor();
  assert((await page.locator('.om-sensors').innerText()).includes('Herstellerbibliotheken'), 'German GPU note');
  assert(/GB von/.test(await page.locator('section[aria-labelledby="mem-t"] .om-val').first().innerText()), 'German memory');
});

await page.selectOption('select[aria-label="Aktualisierung"]', '500');
const burn2 = spawn(process.execPath, ['-e', 'const e=Date.now()+9000; while(Date.now()<e){}']);
await page.waitForTimeout(4000);
const burn3 = spawn(process.execPath, ['-e', 'const e=Date.now()+5000; while(Date.now()<e){}']);
await waitCount(30, 30000);
burn2.kill();
burn3.kill();

for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(300);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    for (const c of await page.locator('.om-card').all()) {
      const r = await c.evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(r.s <= r.c, `card overflows ${JSON.stringify(r)}`);
    }
    const tb = await page.locator('.ou-toolbar').evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
    assert(tb.s <= tb.c, `toolbar overflows: ${JSON.stringify(tb)}`);
    if (shots) await page.screenshot({ path: join(shots, `openmonitor-dark-${w}.png`) });
  });
}

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

burn.kill();
await browser.close();
await server.close();
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
