import { createServer } from 'vite';
import { existsSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENMONITOR_BIN ?? resolve(app, '../target/release/openmonitor' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build --release), missing ${bin}`);
const seconds = Number(process.env.PERF_SECONDS ?? 60);
process.env.OPENMONITOR_BIN = bin;
process.env.OPENMONITOR_BRIDGE_DATA = mkdtempSync(join(tmpdir(), 'openmonitor-perf-'));

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5197, strictPort: true }, logLevel: 'error' });
await server.listen();
const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1920, height: 1080 }, locale: 'en-GB' });
const page = await ctx.newPage();
await page.addInitScript(() => {
  localStorage.setItem('openmonitor.interval', '1000');
  window.__long = [];
  new PerformanceObserver((l) => { for (const e of l.getEntries()) window.__long.push(e.duration); }).observe({ type: 'longtask', buffered: true });
});
const cdp = await ctx.newCDPSession(page);
await cdp.send('Performance.enable');
const metrics = async () => Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map((m) => [m.name, m.value]));

async function measure(view) {
  await page.click(`nav button[data-view="${view}"]`);
  await page.waitForTimeout(3000);
  await page.evaluate(() => { window.__long = []; });
  const a = await metrics();
  const t0 = Date.now();
  await page.waitForTimeout(seconds * 1000);
  const b = await metrics();
  const wall = (Date.now() - t0) / 1000;
  const long = await page.evaluate(() => window.__long);
  const per = (k) => (((b[k] - a[k]) * 1000) / wall).toFixed(2);
  console.log(`view ${view}, ${wall.toFixed(0)} s at 1 s sampling, 1920x1080`);
  console.log(`  main thread busy (TaskDuration)   ${per('TaskDuration')} ms per second`);
  console.log(`  script (ScriptDuration)           ${per('ScriptDuration')} ms per second`);
  console.log(`  layout (LayoutDuration)           ${per('LayoutDuration')} ms per second`);
  console.log(`  style (RecalcStyleDuration)       ${per('RecalcStyleDuration')} ms per second`);
  console.log(`  long tasks over 50 ms             ${long.length} (${long.reduce((n, x) => n + x, 0).toFixed(0)} ms total)`);
  console.log(`  JS heap used at end               ${(b.JSHeapUsedSize / 1e6).toFixed(1)} MB, DOM nodes ${b.Nodes}`);
}

await page.goto('http://localhost:5197/');
await page.locator('.om-overhead').waitFor({ timeout: 20000 });
console.log(`browser ${browser.version()}, headless Chromium (software rendering)`);
await measure('overview');
await measure('processes');
await browser.close();
await server.close();
