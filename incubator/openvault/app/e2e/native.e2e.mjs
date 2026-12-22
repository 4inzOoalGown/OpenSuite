import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? resolve(here, '../../target/debug/openvault-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'openvault-native-'));
const vault = join(dir, 'vault.ovault');
const MASTER = 'synthetic native master passphrase 93';
const PW = 'Nv8#synthetic-native-Login-Pw';

const driver = await startDriver({ port: 4564, env: { OPENVAULT_VAULT: vault, OPENVAULT_TEST_MODE: '1' } });
const s = await openSession(driver, appBin);
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
const waitFor = async (script, timeout = 30000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) {
      const ui = await s.exec("return [...document.querySelectorAll('dialog[open], .ou-toast, [role=alert], .ou-statusbar, [data-testid=statusbar]')].map((e) => e.innerText.replace(/\\s+/g, ' ').slice(0, 300)).join(' | ')").catch((e) => String(e));
      console.log(`     ui: ${ui}`);
      throw new Error(`timed out: ${script}`);
    }
    await pause(200);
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
const clickText = (css, label) => s.exec(`const b = [...document.querySelectorAll(${JSON.stringify(css)})].find((x) => x.innerText.includes(${JSON.stringify(label)})); b.click(); return !!b`);
const ipc = async (cmd, args = {}) => {
  await s.exec(`window.__ovr = undefined; window.__TAURI_INTERNALS__.invoke('call', { cmd: ${JSON.stringify(cmd)}, args: ${JSON.stringify(args)} })
    .then((v) => { window.__ovr = { ok: v ?? null }; }, (e) => { window.__ovr = { err: String(e) }; }); return null`);
  await waitFor('return window.__ovr !== undefined', 15000);
  return s.exec('return window.__ovr');
};

await check('native window starts with Tauri IPC and offers to create the vault at the given path', async () => {
  await s.find('.ov-lockbox', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('openvault.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await pause(500);
  await s.find('form[aria-label="Create vault"]', 20000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  assert((await text('[data-testid="vault-path"]')) === vault, await text('[data-testid="vault-path"]'));
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('creates the vault with the default Argon2id parameters', async () => {
  await setValue('[data-testid="master"]', MASTER);
  await setValue('[data-testid="master2"]', MASTER);
  await waitFor("return !document.querySelector('.ov-unlock').disabled");
  const t0 = Date.now();
  await (await s.find('.ov-unlock')).click();
  await waitFor("return !!document.querySelector('.ou-statusbar')", 60000);
  console.log(`     create + first unlock in the UI: ${Date.now() - t0} ms`);
  const sb = await text('.ou-statusbar');
  assert(sb.includes('Unlocked') && sb.includes('Argon2id 64 MiB, 3 passes'), sb);
  const head = readFileSync(vault);
  assert(head.subarray(0, 4).toString() === 'OVLT' && head.length > 169, 'vault file written');
});

await check('adds a login through the dialog; the file holds no plaintext', async () => {
  await (await s.find('.ov-toolbar button[aria-label="New login"]')).click();
  await s.find('dialog[open][data-dialog="item"]');
  await setValue('dialog[open] input[aria-label="Title"]', 'Synthetic Native Login');
  await setValue('dialog[open] input[aria-label="Username"]', 'native@example.test');
  await setValue('[data-testid="item-password"]', PW);
  await setValue('[data-testid="item-totp"]', 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ');
  await waitFor("return !!document.querySelector('[data-testid=\"totp-preview\"]')");
  await (await s.find('dialog[open] button[type="submit"]')).click();
  await waitFor("return !document.querySelector('dialog[open]') && document.querySelectorAll('.ov-items tbody tr').length === 1");
  const raw = readFileSync(vault);
  assert(!raw.includes(Buffer.from('Synthetic Native')) && !raw.includes(Buffer.from(PW)), 'encrypted');
});

await check('reveal and copy go through the native commands and the system clipboard', async () => {
  await s.exec("document.querySelector('.ov-items tbody tr').click(); return null");
  await waitFor("return document.querySelector('.ov-details-body .ov-dhead')?.innerText.includes('Synthetic Native Login')");
  assert(!(await s.exec(`return document.body.innerHTML.includes(${JSON.stringify(PW)})`)), 'masked before reveal');
  await s.exec("[...document.querySelectorAll('.ov-details-body button')].find((b) => b.getAttribute('aria-label') === 'Show').click(); return null");
  await waitFor(`return document.querySelector('[data-testid="password"]')?.textContent === ${JSON.stringify(PW)}`);
  await waitFor("return /\\d{3} \\d{3}/.test(document.querySelector('[data-testid=\"detail-code\"]')?.innerText ?? '')");
  if (shots) await s.screenshot(join(shots, `openvault-native-${os}-details.png`));
  await s.exec("[...document.querySelectorAll('.ov-details-body button')].find((b) => b.getAttribute('aria-label') === 'Copy password').click(); return null");
  await waitFor("return !!document.querySelector('[data-testid=\"clip-in\"]')", 10000);
  const c = await ipc('clipboard_test');
  assert(c.ok === PW, `system clipboard: ${JSON.stringify(c)}`);
});

await check('locking clears the clipboard; wrong password is refused; unlock works', async () => {
  await (await s.find('.ov-toolbar button[aria-label="Lock"]')).click();
  await s.find('form[aria-label="Unlock vault"]', 10000);
  const c = await ipc('clipboard_test');
  assert(c.ok === null || c.ok === '', `clipboard after lock: ${JSON.stringify(c)}`);
  assert(String((await ipc('list')).err).includes('locked'), 'service locked');
  await setValue('[data-testid="master"]', 'not the synthetic master');
  await (await s.find('.ov-unlock')).click();
  await waitFor("return (document.querySelector('[data-testid=\"lock-error\"]')?.innerText ?? '').includes('Wrong master password')", 30000);
  await setValue('[data-testid="master"]', MASTER);
  const t0 = Date.now();
  await (await s.find('.ov-unlock')).click();
  await waitFor("return document.querySelectorAll('.ov-items tbody tr').length === 1", 30000);
  console.log(`     unlock in the UI: ${Date.now() - t0} ms`);
});

await check('locks automatically after inactivity in the native app', async () => {
  await ipc('test_idle', { ms: 2000 });
  await waitFor("return (document.querySelector('[data-testid=\"lock-note\"]')?.innerText ?? '').includes('without activity')", 20000);
  await ipc('test_idle', { ms: null });
  if (shots) await s.screenshot(join(shots, `openvault-native-${os}-locked.png`));
});

if (shots && os === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'openvault-native-linux-xvfb.png'));
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
