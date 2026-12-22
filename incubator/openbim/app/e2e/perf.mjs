import { createServer } from 'vite';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const bin = process.env.OPENBIM_BIN ?? resolve(app, '../target/debug/openbim' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const [storeys, nx, ny] = (process.env.PERF_SIZE ?? '10x29x29').split('x').map(Number);
const frames = Number(process.env.PERF_FRAMES ?? 30);

const dir = mkdtempSync(join(tmpdir(), 'openbim-perf-'));
const models = join(dir, 'models');
mkdirSync(models);
execFileSync(bin, ['generate', '--storeys', String(storeys), '--nx', String(nx), '--ny', String(ny), '--out', models]);
const files = ['synthetic-structure.ifc', 'synthetic-mep.ifc'];
process.env.OPENBIM_BIN = bin;
process.env.OPENBIM_BRIDGE_DATA = join(dir, 'data');

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5229, strictPort: true }, logLevel: 'error' });
await server.listen();
const browser = await chromium.launch();
const page = await (await browser.newContext({ viewport: { width: 1920, height: 1080 }, locale: 'en-GB' })).newPage();
await page.goto('http://localhost:5229/');
await page.locator('.ob-overlay-empty').waitFor();

const load = [];
for (const [i, f] of files.entries()) {
  const t0 = Date.now();
  await page.getByTestId('add-model').click();
  await page.getByTestId('add-path').fill(join(models, f));
  await page.locator('dialog[open] button[type="submit"]').click();
  await page.waitForFunction((n) => window.__openbim.viewer.models.size === n && !document.querySelector('.ob-loading'), i + 1, { timeout: 1800000, polling: 500 });
  load.push({ file: f, bytes: statSync(join(models, f)).size, add_parse_mesh_transfer_upload_ms: Date.now() - t0 });
}

const result = await page.evaluate(async (n) => {
  const v = window.__openbim.viewer;
  v.fitAll();
  const gl = v.renderer.getContext();
  const ext = gl.getExtension('WEBGL_debug_renderer_info');
  const px = new Uint8Array(4);
  const times = [];
  const target = v.controls.target.clone();
  const r = v.camera.position.clone().sub(target);
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2;
    v.camera.position.set(target.x + r.x * Math.cos(a) - r.y * Math.sin(a), target.y + r.x * Math.sin(a) + r.y * Math.cos(a), target.z + r.z);
    v.camera.lookAt(target);
    const t0 = performance.now();
    v.renderer.render(v.scene, v.camera);
    gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
    times.push(performance.now() - t0);
    await new Promise((res) => requestAnimationFrame(res));
  }
  const s = [...times].sort((a, b) => a - b);
  return {
    gl_renderer: ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER),
    canvas: [v.renderer.domElement.width, v.renderer.domElement.height],
    elements: [...v.models.values()].reduce((a, m) => a + m.count, 0),
    triangles: v.triangles(),
    draw_calls: v.renderer.info.render.calls,
    frames: n,
    frame_ms_median: s[Math.floor(s.length / 2)],
    frame_ms_min: s[0],
    frame_ms_max: s[s.length - 1],
  };
}, frames);

console.log(JSON.stringify({ size: `${storeys}x${nx}x${ny}`, cli: bin, load, render: result, note: 'headless Chromium; render time = renderer.render + 1-pixel readPixels sync, measured with performance.now' }, null, 2));
await browser.close();
await server.close();
rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
