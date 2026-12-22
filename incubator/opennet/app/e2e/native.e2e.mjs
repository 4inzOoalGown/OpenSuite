import { mkdtempSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/opennet-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'opennet-native-'));
const out = join(dir, 'out');
mkdirSync(out);
const data = process.env.OPENNET_DATA ?? join(dir, 'data');
const service = createServer((c) => c.end());
await new Promise((r) => service.listen(0, '127.0.0.1', r));
const port = service.address().port;

const driver = await startDriver({ port: 4548, env: { OPENNET_DATA: data } });
const s = await openSession(driver, appBin);
const waitFor = async (script, timeout = 30000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) {
      const ui = await s.exec("return [...document.querySelectorAll('.ou-toast, [role=alert], .ou-statusbar, [data-result], .on-toolbar button[type=submit]')].map((e) => (e.disabled ? '[disabled] ' : '') + (e.querySelector('.ou-spinner') ? '[running] ' : '') + e.innerText.replace(/\\s+/g, ' ').slice(0, 300)).concat([...document.querySelectorAll('.on-toolbar input')].map((i) => `${i.placeholder || i.className}=${i.value}`)).join(' | ')").catch((e) => String(e));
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
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  const proto = i instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
const click = (css) => s.exec(`const b = document.querySelector(${JSON.stringify(css)}); b.click(); return !!b`);
const nav = (v) => click(`.ou-nav button[data-nav="${v}"]`);
const issued = async () => Number((await text('[data-sb="issued"]')).replace(/[^0-9]/g, ''));
const toastHas = (t) => waitFor(`return [...document.querySelectorAll('.ou-toast')].some((x) => x.innerText.includes(${JSON.stringify(t)}))`);

await check('native window starts with Tauri IPC, an unconfirmed scope and no probes sent', async () => {
  await s.find('.on-toolbar-main', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('opennet.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor("return document.readyState === 'complete' && !!document.querySelector('[data-sb=\"issued\"]')");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  await waitFor("return !!document.querySelector('[data-banner=\"scope\"]')");
  const sb = await text('.ou-statusbar');
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes('Scope not confirmed') && sb.includes('0 probes sent') && sb.includes(data), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('a target is added and refused while the scope is unconfirmed', async () => {
  await click('.on-toolbar-main button[aria-label="Add target"]');
  await s.find('dialog[open][data-dialog="target"]');
  await setValue('dialog[open] [data-field="name"]', 'Native loopback');
  await setValue('dialog[open] [data-field="address"]', '127.0.0.1');
  await setValue('dialog[open] [data-field="ports"]', String(port));
  await click('dialog[open] button[type="submit"]');
  await waitFor("return !document.querySelector('dialog[open]') && document.querySelector('.on-details .on-dhead')?.innerText.includes('Native loopback')");
  await click('.on-check-now');
  await toastHas('The scope is not confirmed. No probe was sent.');
  assert(await issued() === 0, 'no probe sent');
});

await check('the scope is confirmed through the native command and the target is checked', async () => {
  await click('[data-banner="scope"] button');
  await waitFor("return !!document.querySelector('tr[data-net=\"127.0.0.0/8\"]')");
  await s.exec("const c = document.querySelector('[data-ack]'); if (!c.checked) c.click(); return null");
  await waitFor("return !document.querySelector('[data-confirm-scope]').disabled");
  await click('[data-confirm-scope]');
  await waitFor("return !document.querySelector('[data-banner=\"scope\"]')");
  await nav('targets');
  await waitFor("return !!document.querySelector('.on-targets tbody tr')");
  await click('.on-targets tbody tr');
  await waitFor("return !!document.querySelector('.on-check-now') && !document.querySelector('.on-check-now').disabled");
  await click('.on-check-now');
  await toastHas('Native loopback is reachable');
  await waitFor("return document.querySelector('.on-targets tbody tr')?.innerText.includes('100.0 %')");
  await waitFor("return Number((document.querySelector('[data-sb=\"issued\"]')?.textContent ?? '').replace(/[^0-9]/g, '')) >= 1");
});

await check('an address outside the scope is refused without a probe', async () => {
  const before = await issued();
  await nav('latency');
  await waitFor("return !!document.querySelector('.on-addr')");
  await setValue('.on-addr', '8.8.8.8');
  await click('.on-toolbar button[type="submit"]');
  await waitFor("return document.querySelector('[data-error]')?.innerText.includes('8.8.8.8 is outside the confirmed scope')");
  await click('.on-toolbar-main button[aria-label="Refresh"]');
  await waitFor("return !document.querySelector('[data-error]')");
  await waitFor(`return Number((document.querySelector('[data-sb="issued"]')?.textContent ?? '').replace(/[^0-9]/g, '')) === ${before}`);
});

await check('latency is measured and the method is named', async () => {
  await setValue('.on-addr', '127.0.0.1');
  await setValue('.on-toolbar input[placeholder="443"]', String(port));
  await setValue('.on-toolbar input.on-num', '3');
  await click('.on-toolbar button[type="submit"]');
  await waitFor("return !!document.querySelector('[data-result=\"latency\"]')", 30000);
  const r = await text('[data-result="latency"]');
  console.log(`     latency: ${r.split('\n').slice(0, 7).join(' ')}`);
  assert(r.includes('3 sent, 3 answered'), r);
});

await check('bandwidth is measured between the built-in server and client on loopback', async () => {
  await nav('bandwidth');
  await waitFor("return document.querySelectorAll('section').length === 2");
  await s.exec("document.querySelectorAll('section')[0].querySelectorAll('input')[1].focus(); return null");
  await s.exec(`const i = document.querySelectorAll('section')[0].querySelectorAll('input')[1];
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, '47312'); i.dispatchEvent(new Event('input', { bubbles: true })); return null`);
  await s.exec("document.querySelectorAll('section')[0].querySelector('button[type=\"submit\"]').click(); return null");
  await waitFor("return !!document.querySelector('[data-code]')");
  const code = await s.exec("return document.querySelector('[data-code]').getAttribute('data-code')");
  await s.exec(`const ins = document.querySelectorAll('section')[1].querySelectorAll('input');
    const set = (i, v) => { Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, v); i.dispatchEvent(new Event('input', { bubbles: true })); };
    set(ins[0], '127.0.0.1'); set(ins[1], '47312'); set(ins[2], ${JSON.stringify(code)}); set(ins[3], '1'); return null`);
  await s.exec("document.querySelectorAll('section')[1].querySelector('button[type=\"submit\"]').click(); return null");
  await waitFor("return !!document.querySelector('[data-mbps]')", 30000);
  const mbps = Number(await s.exec("return document.querySelector('[data-mbps]').getAttribute('data-mbps')"));
  console.log(`     loopback bandwidth (1 s, debug build): ${mbps} Mbit/s`);
  assert(mbps > 0, String(mbps));
  await s.exec("[...document.querySelectorAll('section')[0].querySelectorAll('button')].find((b) => b.innerText.includes('Stop server')).click(); return null");
  await waitFor("return !document.querySelector('[data-bw-server]')");
});

await check('a report is exported through the native command', async () => {
  await nav('reports');
  await waitFor("return !!document.querySelector('[data-report-table]')");
  await setValue('.on-export input', out);
  await click('[data-export]');
  await waitFor("return !!document.querySelector('[data-exported]')");
  const f = readdirSync(out).sort();
  assert(f.length === 2, f.join());
  assert(readFileSync(join(out, f[1]), 'utf8').includes('Native loopback'), 'markdown has the target');
});

await check('topology is shown and labelled as inferred', async () => {
  await nav('topology');
  await waitFor("return !!document.querySelector('[data-inferred=\"true\"]') && document.querySelectorAll('.on-node').length >= 2");
});

await nav('targets');
await waitFor("return !!document.querySelector('.on-targets tbody tr')");
await click('.on-targets tbody tr');
await waitFor("return !!document.querySelector('.on-details svg.on-chart')");
await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
await waitFor("return !document.querySelector('.ou-toast')");
if (shots) await s.screenshot(join(shots, `opennet-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'opennet-native-linux-xvfb.png'));
await s.close();
driver.stop();
service.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
