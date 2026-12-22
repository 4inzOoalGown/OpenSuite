import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startServe } from './serve.mjs';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const exe = process.platform === 'win32' ? '.exe' : '';
const appBin = process.env.NATIVE_APP ?? resolve(here, `../../target/debug/opentransfer-app${exe}`);
const cliBin = process.env.OPENTRANSFER_BIN ?? resolve(here, `../../target/debug/opentransfer${exe}`);
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
if (!existsSync(cliBin)) throw new Error(`missing ${cliBin}: run "cargo build -p opentransfer-cli"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';
const APP_PORT = 47160;
const PEER_PORT = 47161;

const dir = mkdtempSync(join(tmpdir(), 'opentransfer-native-'));
const data = process.env.OPENTRANSFER_DATA ?? join(dir, 'app-data');
const down = join(dir, 'app-downloads');
const src = join(dir, 'source');
mkdirSync(src);
const content = Buffer.alloc(2 * 1024 * 1024 + 77);
for (let i = 0; i < content.length; i++) content[i] = (i * 13 + (i >> 11)) & 255;
writeFileSync(join(src, 'native-sample.bin'), content);
execFileSync(cliBin, ['--data', data, 'ipc', 'save_settings', JSON.stringify({ settings: { device_name: 'Native App', download_dir: down, listen_addr: '127.0.0.1', port: APP_PORT, discovery: false } })]);
const peer = startServe(cliBin, join(dir, 'peer-data'));
await peer.call('save_settings', { settings: { device_name: 'CLI Peer', download_dir: join(dir, 'peer-downloads'), listen_addr: '127.0.0.1', port: PEER_PORT, discovery: false } });
const until = async (what, f, ms = 30000) => {
  const end = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await new Promise((r) => setTimeout(r, 200));
  }
};
const listFiles = () => (existsSync(down) ? readdirSync(down).filter((f) => !f.startsWith('.')) : []);

const driver = await startDriver({ port: 4544, env: { OPENTRANSFER_DATA: data } });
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
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  const proto = i instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
const clickText = (css, label) => s.exec(`const b = [...document.querySelectorAll(${JSON.stringify(css)})].find((x) => x.innerText.includes(${JSON.stringify(label)})); b?.click(); return !!b`);

await check('native window starts with Tauri IPC, receiving off', async () => {
  await s.find('.ot-toolbar', 20000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('opentransfer.theme', 'light'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor("return document.querySelector('.ou-statusbar')?.innerText.includes('Not receiving')");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  const sb = await text('.ou-statusbar');
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  assert(sb.includes('Native App') && sb.includes(down), sb);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('pairing with a CLI peer: the app enters the code and both confirm the same verification code', async () => {
  const code = (await peer.call('invite_start', { address: '127.0.0.1' })).code;
  await (await s.find('.ot-toolbar button[aria-label="Pair device"]')).click();
  await s.find('dialog[open][data-dialog="pair"]');
  await clickText('dialog[open][data-dialog="pair"] [role="tab"]', 'Enter a code');
  await s.find('[data-testid="code-input"]');
  await setValue('[data-testid="code-input"]', code);
  await (await s.find('dialog[open][data-dialog="pair"] footer .ou-primary')).click();
  await s.find('dialog[open][data-dialog="pair-confirm"]', 20000);
  const pp = await until('peer confirm', async () => (await peer.call('state')).pairings.find((p) => p.status === 'confirm'));
  const sas = (await text('[data-testid="sas"]')).trim();
  assert(sas === pp.sas, `${sas} != ${pp.sas}`);
  await clickText('dialog[open][data-dialog="pair-confirm"] footer button', 'Codes match');
  await peer.call('pair_decide', { id: pp.id, accept: true });
  await waitFor("return document.querySelector('[data-testid=\"pair-status\"]')?.innerText.includes('Paired with CLI Peer')");
  await until('peer paired', async () => (await peer.call('peers')).length === 1);
  await clickText('dialog[open][data-dialog="pair"] footer button', 'Close');
});

await check('receiving a file after approval writes the exact content to the download folder', async () => {
  await (await s.find('.ot-receive')).click();
  await waitFor(`return document.querySelector('.ou-statusbar')?.innerText.includes('Receiving on 127.0.0.1:${APP_PORT}')`);
  const fp = (await peer.call('peers'))[0].fingerprint;
  const r = await peer.call('send', { fingerprint: fp, paths: [join(src, 'native-sample.bin')] });
  await s.find('dialog[open][data-dialog="offer"]', 30000);
  const o = await text('dialog[open][data-dialog="offer"]');
  assert(o.includes('CLI Peer wants to send files') && o.includes('native-sample.bin') && o.includes('2.0 MiB'), o);
  assert(listFiles().length === 0, 'written before approval');
  if (shots) await s.screenshot(join(shots, `opentransfer-native-${os}-offer.png`));
  await clickText('dialog[open][data-dialog="offer"] footer button', 'Accept');
  const h = await until('peer transfer finished', async () => (await peer.call('history', {})).find((x) => x.id === r.id));
  assert(h.status === 'completed', JSON.stringify(h));
  const got = readFileSync(join(down, 'native-sample.bin'));
  assert(got.equals(content), `content differs (${got.length} bytes)`);
  await waitFor("return /[0-9a-f]{8} /.test(document.querySelector('[data-testid=\"checksum\"]')?.textContent ?? '')");
  const shown = (await text('[data-testid="checksum"]')).replace(/\s/g, '');
  assert(shown === h.checksum, `${shown} != ${h.checksum}`);
});

await check('a text is received after approval, copied, pasted from the clipboard and sent back', async () => {
  const fp = (await peer.call('peers'))[0].fingerprint;
  const files = listFiles().length;
  await peer.call('set_receive', { enabled: true });
  await peer.call('send_text', { fingerprint: fp, text: 'https://b\u00fccher.example/\u202E' });
  await s.find('dialog[open][data-dialog="offer"]', 30000);
  const o = await text('dialog[open][data-dialog="offer"]');
  assert(o.includes('CLI Peer wants to send a text') && !o.includes('example'), o);
  await clickText('dialog[open][data-dialog="offer"] footer button', 'Accept');
  await waitFor("return document.querySelector('[data-testid=\"received-text\"]')?.textContent === 'https://b\u00fccher.example/[U+202E]'");
  assert(listFiles().length === files, 'text written to the download folder');
  await (await s.find('.ot-actions[aria-label="Received text"] button')).click();
  await waitFor("return [...document.querySelectorAll('.ou-toast')].some((e) => e.innerText.includes('Without 1 hidden character'))");
  await (await s.find('.ot-toolbar button[aria-label="Send text"]')).click();
  await s.find('dialog[open][data-dialog="send-text"]');
  await (await s.find('dialog[open][data-dialog="send-text"] .ot-actions button')).click();
  await waitFor("return document.querySelector('[data-testid=\"send-text\"]').value === 'https://b\u00fccher.example/'");
  await (await s.find('dialog[open][data-dialog="send-text"] footer .ou-primary')).click();
  const offer = await until('text offer', async () => (await peer.call('state')).offers[0]);
  await peer.call('offer_decide', { id: offer.id, accept: true });
  const got = await until('text on the peer', async () => (await peer.call('state')).texts.includes(offer.id) && peer.call('text', { id: offer.id }));
  assert(got.link?.host === 'xn--bcher-kva.example', JSON.stringify(got));
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `opentransfer-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'opentransfer-native-linux-xvfb.png'));
await s.close();
driver.stop();
await peer.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
