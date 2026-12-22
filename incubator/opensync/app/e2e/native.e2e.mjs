import { spawn, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createInterface } from 'node:readline';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const exe = process.platform === 'win32' ? '.exe' : '';
const target = process.env.CARGO_TARGET_DIR ?? resolve(here, '../../target');
const appBin = process.env.NATIVE_APP ?? resolve(target, 'debug', `opensync-app${exe}`);
const bin = process.env.OPENSYNC_BIN ?? resolve(target, 'debug', `opensync${exe}`);
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
if (!existsSync(bin)) throw new Error(`missing ${bin}: run "cargo build -p opensync-cli"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();
const os = process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux';

const dir = mkdtempSync(join(tmpdir(), 'opensync-native-'));
const dataA = process.env.OPENSYNC_DATA ?? join(dir, 'data-a');
const dataB = join(dir, 'data-b');
const docsA = join(dir, 'a-docs');
const docsB = join(dir, 'b-docs');
const put = (root, rel, body) => { const p = join(root, rel); mkdirSync(dirname(p), { recursive: true }); writeFileSync(p, body); };
put(docsA, 'plan.txt', 'synthetic plan\n');
put(docsA, 'data/table.csv', 'a,b\n1,2\n'.repeat(5000));
const cli = (...args) => { try { return execFileSync(bin, ['--data', dataB, ...args], { encoding: 'utf8' }); } catch (e) { return String(e.stdout ?? '') + String(e.stderr ?? ''); } };
const tree = (root) => {
  const out = {};
  const walk = (d, pre) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      if (e.name === '.opensync') continue;
      const rel = pre ? `${pre}/${e.name}` : e.name;
      if (e.isDirectory()) walk(join(d, e.name), rel);
      else out[rel] = createHash('sha256').update(readFileSync(join(d, e.name))).digest('hex');
    }
  };
  if (existsSync(root)) walk(root, '');
  return JSON.stringify(Object.entries(out).sort());
};
const idB = cli('id').split('\n')[0].trim().replaceAll('-', '');
const peer = spawn(bin, ['--data', dataB, 'serve', '--listen', '127.0.0.1:0'], { stdio: ['ignore', 'pipe', 'inherit'] });
const addrB = await new Promise((res, rej) => {
  createInterface({ input: peer.stdout }).once('line', (l) => res(l.replace('listening on ', '').trim()));
  peer.once('exit', (c) => rej(new Error(`peer exited with ${c}`)));
});

const driver = await startDriver({ port: 4546, env: { OPENSYNC_DATA: dataA, OPENSYNC_LISTEN: '127.0.0.1:0' } });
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
const until = async (what, fn, timeout = 60000) => {
  const end = Date.now() + timeout;
  while (!(await fn())) {
    if (Date.now() > end) throw new Error(`timed out: ${what}`);
    await new Promise((r) => setTimeout(r, 300));
  }
};
const text = (css) => s.exec(`return document.querySelector(${JSON.stringify(css)})?.innerText ?? ''`);
const setValue = (css, value) => s.exec(`const i = document.querySelector(${JSON.stringify(css)});
  const proto = i instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(i, ${JSON.stringify(value)});
  i.dispatchEvent(new Event('input', { bubbles: true })); return i.value`);
const clickText = (css, label) => s.exec(`const b = [...document.querySelectorAll(${JSON.stringify(css)})].find((x) => x.innerText.includes(${JSON.stringify(label)})); b?.click(); return !!b`);
const syncNow = async () => {
  await waitFor("return !document.querySelector('[data-testid=\"sync-now\"]')?.disabled");
  await s.exec("document.querySelector('[data-testid=\"sync-now\"]').click(); return null");
  await new Promise((r) => setTimeout(r, 300));
  await waitFor("return !document.querySelector('[data-testid=\"sync-now\"]')?.disabled", 60000);
};
let addrA = '';
let idA = '';

await check('native window starts the background service and listens on loopback', async () => {
  await s.find('.os-toolbar', 30000);
  await s.exec("window.__reloading = 1; localStorage.clear(); localStorage.setItem('opensync.lang', 'en'); setTimeout(() => location.reload(), 0); return null");
  await waitForReload();
  await waitFor("return !!document.querySelector('[data-testid=\"me-id\"]')");
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  await waitFor("return /Listening on 127\\.0\\.0\\.1:\\d+/.test(document.querySelector('.ou-statusbar')?.innerText ?? '')");
  const sb = await text('.ou-statusbar');
  addrA = sb.match(/Listening on (127\.0\.0\.1:\d+)/)[1];
  idA = (await text('[data-testid="me-id"]')).trim().replaceAll('-', '');
  assert(idA.length === 52 && !sb.includes('Browser preview'), sb);
  console.log(`     status: ${sb.replace(/\s+/g, ' ')}`);
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('an unpaired device is rejected and listed under Requests, then paired from there', async () => {
  cli('device', 'add', idA, '--name', 'App', '--address', addrA);
  const out = cli('sync', '--device', idA);
  assert(/connect_failed|refused|rejected|failed/i.test(out), out);
  await clickText('.ou-nav button', 'Requests');
  await waitFor(`return !!document.querySelector('.os-pending-dev tr[data-key="${idB}"]')`, 30000);
  await s.exec(`document.querySelector('.os-pending-dev tr[data-key="${idB}"] .ou-primary').click(); return null`);
  await s.find('dialog[open]');
  assert((await s.exec("return document.querySelector('[data-testid=\"device-id\"]').value")).replaceAll('-', '').toUpperCase() === idB, 'ID prefilled');
  await setValue('dialog[open] input[aria-label="Name"]', 'Peer B');
  await setValue('[data-testid="device-address"]', addrB);
  await waitFor("return !!document.querySelector('[data-testid=\"verify-id\"]')");
  await s.exec("document.querySelector('dialog[open] button[type=\"submit\"]').click(); return null");
  await waitFor("return [...document.querySelectorAll('.ou-nav button')].some((b) => b.innerText.includes('Peer B'))");
  await waitFor(`return !document.querySelector('.os-pending-dev tr[data-key="${idB}"]')`);
  const cfg = JSON.parse(readFileSync(join(dataA, 'config.json'), 'utf8'));
  assert(cfg.devices.length === 1 && cfg.devices[0].id === idB, JSON.stringify(cfg.devices));
});

await check('a folder added in the app reaches the peer with identical content', async () => {
  await (await s.find('.os-toolbar button[aria-label="Add folder"]')).click();
  await s.find('dialog[open]');
  await setValue('[data-testid="folder-path"]', docsA);
  await setValue('dialog[open] input[aria-label="Label"]', 'Docs');
  await setValue('[data-testid="folder-id"]', 'docs');
  await s.exec("const l = [...document.querySelectorAll('dialog[open] label.ou-check')].find((x) => x.innerText.includes('Peer B')); l.querySelector('input').click(); return null");
  await s.exec("document.querySelector('dialog[open] button[type=\"submit\"]').click(); return null");
  await waitFor("return document.querySelectorAll('.os-files tbody tr').length === 2", 30000);
  await until('offer on peer', async () => {
    if (JSON.parse(cli('status', '--json')).pending_folders?.some((p) => p.id === 'docs')) return true;
    await syncNow();
    return false;
  });
  cli('folder', 'accept', 'docs', '--device', idA, '--path', docsB, '--create');
  await until('files on peer', async () => {
    if (tree(docsA) === tree(docsB)) return true;
    await syncNow();
    return false;
  });
});

await check('a change made on the peer is pushed into the app through its listening socket', async () => {
  put(docsB, 'from-peer.txt', 'written on Peer B\n');
  await until('peer sync ok', async () => cli('sync', '--device', idA).includes('docs: synced'));
  await until('file arrived', async () => existsSync(join(docsA, 'from-peer.txt')));
  assert(readFileSync(join(docsA, 'from-peer.txt'), 'utf8') === 'written on Peer B\n', 'content');
  await waitFor("return [...document.querySelectorAll('.os-files tbody tr')].some((r) => r.innerText.includes('from-peer.txt'))", 30000);
  await clickText('.ou-nav button', 'Transfer log');
  await waitFor("return [...document.querySelectorAll('.os-log tbody tr')].some((r) => r.innerText.includes('Incoming'))", 30000);
  await clickText('.ou-nav button', 'Docs');
  await waitFor("return document.querySelectorAll('.os-files tbody tr').length === 3");
});

await check('a change here reaches the peer by itself: the folder is watched', async () => {
  await waitFor("return (document.querySelector('[data-testid=\"watch-state\"]')?.innerText ?? '').includes('watched, synchronised about 3 s after a change')", 30000);
  put(docsA, 'by-itself.txt', 'nobody clicked\n');
  await until('file on peer', async () => existsSync(join(docsB, 'by-itself.txt')), 30000);
  await waitFor("return document.querySelectorAll('.os-files tbody tr').length === 4", 30000);
});

await s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
if (shots) await s.screenshot(join(shots, `opensync-native-${os}-webdriver.png`));
if (shots && process.platform === 'linux' && process.env.DISPLAY) screenGrab(join(shots, 'opensync-native-linux-xvfb.png'));
await s.close();
driver.stop();
peer.kill();
await new Promise((r) => (peer.exitCode !== null ? r() : peer.once('exit', r)));
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
