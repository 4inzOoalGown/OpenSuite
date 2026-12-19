import { mkdtempSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const exe = process.platform === 'win32' ? '.exe' : '';
const appBin = process.env.NATIVE_APP ?? resolve(here, `../../target/debug/openphoto-app${exe}`);
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const cli = process.env.OPENPHOTO_BIN ?? [join(dirname(appBin), `openphoto${exe}`), resolve(here, `../../target/debug/openphoto${exe}`)].find((p) => existsSync(p)) ?? `openphoto${exe}`;
if (!existsSync(cli)) throw new Error(`missing ${cli}: run "cargo build -p openphoto-cli"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openphoto-native-'));
const photos = join(dir, 'photos');
const out = join(dir, 'out');
mkdirSync(out);
execFileSync(cli, ['synth', photos]);
const data = process.env.OPENPHOTO_DATA ?? join(dir, 'data');
const ipc = (cmd, args = {}) => {
  const r = JSON.parse(execFileSync(cli, ['--data', data, 'ipc', cmd, JSON.stringify(args)], { encoding: 'utf8' }));
  if ('err' in r) throw new Error(r.err);
  return r.ok;
};

const driver = await startDriver({ port: 4572, env: { OPENPHOTO_DATA: data } });
const s = await openSession(driver, appBin);
const waitFor = async (script, timeout = 30000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) {
      const ui = await s.exec("return [...document.querySelectorAll('dialog[open], .ou-toast, [role=alert], .ou-statusbar, [data-testid=statusbar]')].map((e) => e.innerText.replace(/\\s+/g, ' ').slice(0, 300)).join(' | ')").catch((e) => String(e));
      console.log(`     ui: ${ui}`);
      throw new Error(`timed out: ${script}`);
    }
    await new Promise((r) => setTimeout(r, 200));
  }
};
const waitForReload = async () => {
  const end = Date.now() + 30000;
  while (await s.exec('return window.__reloading === 1').catch(() => true)) {
    if (Date.now() > end) throw new Error('timed out: page reload');
    await new Promise((r) => setTimeout(r, 100));
  }
};
const until = async (f, what, timeout = 30000) => {
  const end = Date.now() + timeout;
  while (!f()) {
    if (Date.now() > end) throw new Error(`timed out: ${what}`);
    await new Promise((r) => setTimeout(r, 200));
  }
};
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  const proto = i instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
const clickReady = async (css) => {
  const probe = `const e = document.querySelector(${JSON.stringify(css)}); if (!e) return 'missing'; const r = e.getBoundingClientRect(); const h = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return JSON.stringify({ w: r.width, h: r.height, top: r.top, left: r.left, disabled: !!e.disabled, hit: h ? (h === e || e.contains(h) ? 'self' : h.outerHTML.slice(0, 120)) : null, vw: innerWidth, vh: innerHeight })`;
  await waitFor(`const v = (() => { ${probe} })(); if (v === 'missing') return false; const o = JSON.parse(v); return o.w > 0 && o.h > 0 && !o.disabled && o.hit === 'self';`, 10000).catch(() => {});
  try {
    await (await s.find(css)).click();
  } catch (e) {
    throw new Error(`${e.message}; ${await s.exec(probe)}`);
  }
};
const cellJs = (name) => `[...document.querySelectorAll('[data-testid="grid"] [role="option"]')].find((c) => c.innerText.includes(${JSON.stringify(name)}))`;
const expected = () => (ipc('info').raw_decoder ? 5 : 4);
const byName = (name) => ipc('photos', { filter: {} }).find((p) => p.name === name);

await check('native window starts with Tauri IPC and an empty catalogue in the test data folder', async () => {
  await s.find('.op-top', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('openphoto.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor("return !!document.querySelector('.op-empty') && document.querySelector('.ou-statusbar')?.innerText.includes('Catalogue:')");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const sb = await text('.ou-statusbar');
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes('0 photos in catalogue') && sb.includes(data), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('import through the native command adds the synthetic folder', async () => {
  await (await s.find('.op-top button[aria-label="Import folder"]')).click();
  await s.find('dialog[open][data-dialog="import"]');
  await setValue('[data-testid="import-path"]', photos);
  await (await s.find('dialog[open] footer button[type="submit"]')).click();
  await waitFor("return !!document.querySelector('dialog[open][data-dialog=\"import-result\"]')");
  const r = await text('dialog[open][data-dialog="import-result"]');
  assert(r.includes(`${expected()} added`) && r.includes('1 not supported'), r);
  await s.exec("document.querySelector('dialog[open][data-dialog=\"import-result\"] footer button').click(); return null");
  await waitFor(`return document.querySelectorAll('[data-testid="grid"] img').length === ${expected()}`);
});

await check('rating set in the inspector is stored in the catalogue', async () => {
  await s.exec(`${cellJs('gradient.jpg')}.click(); return null`);
  await waitFor("return document.querySelector('.op-insp')?.innerText.includes('OpenPhoto Synthetic')");
  await s.exec("document.querySelector('.op-insp [role=\"radio\"][aria-label=\"4 stars\"]').click(); return null");
  await until(() => byName('gradient.jpg').rating === 4, 'rating stored');
});

await check('develop renders natively and a slider edit is stored with history', async () => {
  await s.exec(`${cellJs('warm-cast.tif')}.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); return null`);
  await waitFor("return !!document.querySelector('[data-testid=\"img-after\"]')?.getAttribute('src')");
  await waitFor("return document.querySelector('[data-testid=\"clip-high\"]')?.innerText.includes('%')");
  const num = '.op-slider[data-ctl="exposure"] .op-num';
  await setValue(num, '1');
  await waitFor(`return document.querySelector('${num}').value === '1'`);
  await s.exec(`document.querySelector('${num}').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); return null`);
  const id = byName('warm-cast.tif').id;
  try {
    await until(() => ipc('photo', { id }).edit.exposure === 1, 'exposure stored');
  } catch (e) {
    throw new Error(`${e.message}; input ${await s.exec(`return document.querySelector('${num}').value`)}, stored ${ipc('photo', { id }).edit.exposure}`);
  }
  await waitFor("return document.querySelectorAll('[data-testid=\"history\"] li').length === 2");
  const sb = await text('[data-testid="sb-render"]');
  console.log(`     ${sb}`);
  assert(/Preview \d+ × \d+ in [\d,]+ ms/.test(sb), sb);
});

await check('export through the native command writes a file and asks on conflict', async () => {
  await clickReady('.op-top button[aria-label="Export"]');
  await s.find('dialog[open][data-dialog="export"]');
  await setValue('[data-testid="export-dir"]', out);
  await clickReady('dialog[open] footer button[type="submit"]');
  await waitFor("return !!document.querySelector('dialog[open][data-dialog=\"export-result\"]')");
  assert(readdirSync(out).join() === 'warm-cast.jpg', readdirSync(out).join());
  const b = readFileSync(join(out, 'warm-cast.jpg'));
  assert(b[0] === 0xff && b[1] === 0xd8, 'jpeg');
  await s.exec("document.querySelector('dialog[open][data-dialog=\"export-result\"] footer button').click(); return null");
  await clickReady('.op-top button[aria-label="Export"]');
  await s.find('dialog[open][data-dialog="export"]');
  await setValue('[data-testid="export-dir"]', out);
  await clickReady('dialog[open] footer button[type="submit"]');
  await waitFor("return !!document.querySelector('[data-testid=\"conflicts\"]')");
  assert(readdirSync(out).length === 1, 'nothing written before the choice');
  await s.exec("document.querySelector('dialog[open][data-dialog=\"export\"] footer button.ou-btn:not(.ou-primary)').click(); return null");
  await waitFor("return !document.querySelector('dialog[open]')");
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `openphoto-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openphoto-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
