import { createServer } from 'vite';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { startServe } from './serve.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENTRANSFER_BIN ?? resolve(app, `../target/debug/opentransfer${exe}`);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const UI_PORT = 47150;
const PEER_PORT = 47151;

const dir = mkdtempSync(join(tmpdir(), 'opentransfer-e2e-'));
const uiData = join(dir, 'ui-data');
const uiDown = join(dir, 'ui-downloads');
const peerDown = join(dir, 'peer-downloads');
const src = join(dir, 'source');
const pattern = (len, seed) => { const b = Buffer.alloc(len); for (let i = 0; i < len; i++) b[i] = (i * 31 + seed * 17 + (i >> 9)) & 255; return b; };
mkdirSync(join(src, 'Holiday 2026', 'day 2'), { recursive: true });
writeFileSync(join(src, 'measurements.bin'), pattern(3 * 1024 * 1024 + 123, 1));
writeFileSync(join(src, 'Holiday 2026', 'notes.txt'), 'synthetic test notes\n');
writeFileSync(join(src, 'Holiday 2026', 'day 2', 'track.bin'), pattern(200_000, 2));
writeFileSync(join(src, 'declined.bin'), pattern(4096, 3));
mkdirSync(join(src, 'outgoing'));
writeFileSync(join(src, 'outgoing', 'report.txt'), 'report from the browser side\n');
writeFileSync(join(src, 'outgoing', 'data.bin'), pattern(1_500_000, 4));

execFileSync(bin, ['--data', uiData, 'ipc', 'save_settings', JSON.stringify({ settings: { device_name: 'Workstation', download_dir: uiDown, listen_addr: '127.0.0.1', port: UI_PORT, discovery: false } })]);
const peer = startServe(bin, join(dir, 'peer-data'));
await peer.call('save_settings', { settings: { device_name: 'Test Laptop', download_dir: peerDown, listen_addr: '127.0.0.1', port: PEER_PORT, discovery: false } });
const peerFp = (await peer.call('info')).fingerprint;

process.env.OPENTRANSFER_BIN = bin;
process.env.OPENTRANSFER_BRIDGE_DATA = uiData;
const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5252, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name);
    console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`);
    if (process.env.FAIL_SHOTS) await page.screenshot({ path: join(process.env.FAIL_SHOTS, `fail-${failures.length}.png`) }).catch(() => {});
    await page.keyboard.press('Escape').catch(() => {});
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
async function until(what, f, ms = 30000) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await new Promise((r) => setTimeout(r, 100));
  }
}
const peerHistory = (id) => until(`peer transfer ${id} finished`, async () => (await peer.call('history', {})).find((x) => x.id === id));
const peerPairing = (status) => until(`peer pairing ${status}`, async () => (await peer.call('state')).pairings.findLast((p) => p.status === status));
const listFiles = (root) => (existsSync(root) ? readdirSync(root, { recursive: true }).map(String).filter((f) => !f.startsWith('.opentransfer-partial')).sort() : []);

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.addInitScript(() => { if (!localStorage.getItem('opentransfer.theme')) localStorage.setItem('opentransfer.theme', 'light'); });
await page.goto('http://localhost:5252/');

const nav = (label) => page.locator('.ou-nav button', { hasText: label }).first();
const details = () => page.locator('.ot-details-body');
const dialog = (id) => page.locator(`dialog[open][data-dialog="${id}"]`);
const sb = () => page.locator('.ou-statusbar').innerText();
const closeToasts = () => page.evaluate(() => document.querySelectorAll('.ou-toast button').forEach((b) => b.click()));
const row = (id) => page.locator(`.ot-transfers tbody tr[data-id="${id}"]`);

await check('starts with receiving and discovery off and an empty list', async () => {
  await page.waitForFunction(() => document.querySelector('.ou-statusbar')?.innerText.includes('Not receiving'));
  assert(await page.locator('.ot-receive').getAttribute('aria-pressed') === 'false', 'receive pressed');
  const s = await sb();
  assert(s.includes('Discovery off') && s.includes('Workstation') && s.includes(uiDown), s);
  assert((await page.locator('.ou-empty').innerText()).includes('No transfers yet'), 'empty state');
  await nav('Nearby').click();
  await eventually(async () => (await page.locator('.ou-empty').innerText()).includes('Discovery is off'), async () => await page.locator('.ou-empty').innerText());
  await nav('All transfers').click();
});

await check('pairing: browser shows a code, the CLI peer enters it, both confirm the same verification code', async () => {
  await page.locator('.ot-toolbar button[aria-label="Pair device"]').click();
  await dialog('pair').locator('select[aria-label="Address in the code"]').selectOption('127.0.0.1');
  await dialog('pair').locator('footer .ou-primary').click();
  const code = (await dialog('pair').locator('[data-testid="pair-code"]').innerText()).trim();
  assert(/^OT1-[A-Z0-9-]+$/.test(code), code);
  assert(await dialog('pair').locator('img.ot-qr').count() === 1, 'qr code');
  assert((await dialog('pair').innerText()).includes('127.0.0.1'), 'address shown');
  const bad = code.slice(0, -2) + (code.endsWith('A') ? 'B' : 'A') + code.slice(-1);
  await peer.call('pair', { code: bad }).then(() => { throw new Error('typo accepted'); }, (e) => assert(e.message.includes('code_typo') || e.message.includes('bad_code'), e.message));
  await peer.call('pair', { code });
  const pp = await peerPairing('confirm');
  await dialog('pair-confirm').waitFor();
  const sas = (await dialog('pair-confirm').locator('[data-testid="sas"]').innerText()).trim();
  assert(sas === pp.sas, `${sas} != ${pp.sas}`);
  assert((await dialog('pair-confirm').innerText()).includes('Test Laptop'), 'peer name');
  if (shots) await page.screenshot({ path: join(shots, 'opentransfer-pair-confirm-light-1280.png') });
  await dialog('pair-confirm').locator('footer button', { hasText: 'Codes match' }).click();
  await page.waitForFunction(() => document.querySelector('[data-testid="pair-status"]')?.innerText.includes('Waiting for the other device'));
  assert((await peer.call('peers')).length === 0, 'peer stored before both confirmed');
  await peer.call('pair_decide', { id: pp.id, accept: true });
  await page.waitForFunction(() => document.querySelector('[data-testid="pair-status"]')?.innerText.includes('Paired with Test Laptop'));
  await peerPairing('paired');
  await dialog('pair').locator('footer button', { hasText: 'Close' }).click();
  await nav('Paired devices').click();
  let r;
  await eventually(async () => { r = await page.locator(`.ot-peers tbody tr[data-fp="${peerFp}"]`).innerText(); return r.includes('Test Laptop') && r.includes(pp.sas) && r.includes(`127.0.0.1:${PEER_PORT}`); }, async () => r);
  const pPeers = await peer.call('peers');
  assert(pPeers.length === 1 && pPeers[0].name === 'Workstation' && pPeers[0].address === `127.0.0.1:${UI_PORT}`, JSON.stringify(pPeers));
});

await check('pairing: a typing error is refused and "codes differ" stores nothing', async () => {
  const code = (await peer.call('invite_start', { address: '127.0.0.1' })).code;
  await page.locator('.ot-toolbar button[aria-label="Pair device"]').click();
  await dialog('pair').locator('[role="tab"]', { hasText: 'Enter a code' }).click();
  const g = code.split('-');
  g[3] = (g[3][0] === 'Q' ? 'R' : 'Q') + g[3].slice(1);
  await dialog('pair').locator('[data-testid="code-input"]').fill(g.join('-'));
  await dialog('pair').locator('footer .ou-primary').click();
  await dialog('pair').locator('[role="alert"]', { hasText: 'typing error' }).waitFor();
  await dialog('pair').locator('[data-testid="code-input"]').fill(code);
  await dialog('pair').locator('footer .ou-primary').click();
  await dialog('pair-confirm').waitFor();
  const pp = await peerPairing('confirm');
  assert((await dialog('pair-confirm').locator('[data-testid="sas"]').innerText()).trim() === pp.sas, 'sas');
  await dialog('pair-confirm').locator('footer button', { hasText: 'Codes differ' }).click();
  await page.waitForFunction(() => document.querySelector('[data-testid="pair-status"]')?.innerText.includes('You rejected the pairing'));
  await until('peer sees rejection', async () => (await peer.call('state')).pairings.some((p) => p.id === pp.id && p.status === 'rejected_by_peer'));
  await dialog('pair').locator('footer button', { hasText: 'Close' }).click();
  await eventually(async () => (await peer.call('peers')).length === 1 && (await page.locator('.ot-peers tbody tr').count()) === 1, 'peer count changed');
});

let inId;
await check('incoming transfer needs approval and is written only after accepting', async () => {
  await nav('All transfers').click();
  const r0 = await peer.call('send', { fingerprint: (await peer.call('peers'))[0].fingerprint, paths: [join(src, 'measurements.bin')] });
  const refused = await peerHistory(r0.id);
  assert(refused.status === 'failed' && refused.error.code === 'unreachable', JSON.stringify(refused.error));
  await page.locator('.ot-receive').click();
  await page.waitForFunction((p) => document.querySelector('.ou-statusbar')?.innerText.includes(`Receiving on 127.0.0.1:${p}`), UI_PORT);
  assert(await page.locator('.ot-receive').getAttribute('aria-pressed') === 'true', 'receive pressed');
  const r = await peer.call('send', { fingerprint: (await peer.call('peers'))[0].fingerprint, paths: [join(src, 'measurements.bin'), join(src, 'Holiday 2026')] });
  await dialog('offer').waitFor();
  let o;
  await eventually(async () => { o = await dialog('offer').innerText(); return o.includes('Test Laptop wants to send files') && o.includes('files: 3 · folders: 2') && o.includes('3.2 MiB') && o.includes(uiDown); }, async () => o);
  assert(o.includes('Holiday 2026/day 2/track.bin'), o);
  assert(listFiles(uiDown).length === 0, 'written before accepting');
  inId = (await until('offer in state', async () => (await page.evaluate(() => fetch('/__bridge/call', { method: 'POST', body: JSON.stringify({ cmd: 'state', args: {} }) }).then((x) => x.json()))).ok.offers[0])).id;
  if (shots) { await closeToasts(); await page.screenshot({ path: join(shots, 'opentransfer-offer-light-1280.png') }); }
  await dialog('offer').locator('footer button', { hasText: 'Accept' }).click();
  const done = await peerHistory(r.id);
  assert(done.status === 'completed', JSON.stringify(done));
  await page.waitForFunction((id) => document.querySelector(`.ot-transfers tr[data-id="${id}"]`)?.innerText.includes('Completed'), inId);
  await row(inId).click();
  await page.waitForFunction(() => /[0-9a-f]{8} /.test(document.querySelector('[data-testid="checksum"]')?.textContent ?? ''));
  const shown = (await page.locator('[data-testid="checksum"]').innerText()).replace(/\s/g, '');
  assert(shown === done.checksum, `${shown} != ${done.checksum}`);
  assert(readFileSync(join(uiDown, 'measurements.bin')).equals(readFileSync(join(src, 'measurements.bin'))), 'measurements.bin differs');
  assert(readFileSync(join(uiDown, 'Holiday 2026', 'notes.txt'), 'utf8') === 'synthetic test notes\n', 'notes differ');
  assert(readFileSync(join(uiDown, 'Holiday 2026', 'day 2', 'track.bin')).equals(readFileSync(join(src, 'Holiday 2026', 'day 2', 'track.bin'))), 'track differs');
  const d = await details().innerText();
  assert(d.includes('From Test Laptop') && d.includes('Verified'), d);
});

await check('declining writes nothing and the sender sees the decline', async () => {
  const before = listFiles(uiDown).join('|');
  const r = await peer.call('send', { fingerprint: peerFp === '' ? '' : (await peer.call('peers'))[0].fingerprint, paths: [join(src, 'declined.bin')] });
  await dialog('offer').waitFor();
  await dialog('offer').locator('footer button', { hasText: 'Decline' }).click();
  const h = await peerHistory(r.id);
  assert(h.status === 'declined', JSON.stringify(h));
  assert(listFiles(uiDown).join('|') === before, 'files changed');
  await nav('Failed or stopped').click();
  await page.locator('.ot-transfers tbody tr', { hasText: 'declined.bin' }).waitFor();
  await nav('All transfers').click();
});

await check('sending from the browser: preview, approval on the peer, content and checksum on the peer', async () => {
  await peer.call('set_receive', { enabled: true });
  await closeToasts();
  await page.locator('.ot-toolbar button[aria-label="Send files"]').click();
  await dialog('send').locator('[data-testid="send-paths"]').fill('relative/path');
  await dialog('send').locator('[role="alert"]', { hasText: 'Not an absolute path' }).waitFor();
  await dialog('send').locator('[data-testid="send-paths"]').fill(join(src, 'outgoing'));
  await dialog('send').locator('[data-testid="send-preview"]', { hasText: 'Files: 2 · folders: 1' }).waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'opentransfer-send-light-1280.png') });
  await dialog('send').locator('footer .ou-primary').click();
  const offer = await until('peer offer', async () => (await peer.call('state')).offers[0]);
  assert(offer.peer_name === 'Workstation' && offer.file_count === 2, JSON.stringify(offer));
  await page.waitForFunction(() => document.querySelector('.ot-transfers tr[aria-selected="true"]')?.innerText.includes('Waiting for approval'));
  await peer.call('offer_decide', { id: offer.id, accept: true });
  await page.waitForFunction(() => document.querySelector('.ot-transfers tr[aria-selected="true"]')?.innerText.includes('Completed'));
  const pin = await until('peer incoming finished', async () => (await peer.call('history', {})).find((x) => x.id === offer.id && x.status === 'completed'));
  await page.waitForFunction(() => /[0-9a-f]{8} /.test(document.querySelector('[data-testid="checksum"]')?.textContent ?? ''));
  assert((await page.locator('[data-testid="checksum"]').innerText()).replace(/\s/g, '') === pin.checksum, 'checksums differ');
  assert(readFileSync(join(peerDown, 'outgoing', 'data.bin')).equals(readFileSync(join(src, 'outgoing', 'data.bin'))), 'data.bin differs');
  assert(readFileSync(join(peerDown, 'outgoing', 'report.txt'), 'utf8') === 'report from the browser side\n', 'report differs');
});

await check('settings are validated and receiving can be switched off', async () => {
  await page.locator('.ot-toolbar button[aria-label="Settings"]').click();
  await dialog('settings').locator('input[aria-label="Device name"]').fill('');
  await dialog('settings').locator('input[aria-label="Download folder"]').fill('downloads');
  await dialog('settings').locator('footer .ou-primary').click();
  await dialog('settings').locator('[role="alert"]').first().waitFor();
  let t1;
  await eventually(async () => { t1 = await dialog('settings').innerText(); return t1.includes('Device name is required'); }, async () => t1);
  await dialog('settings').locator('input[aria-label="Device name"]').fill('Workstation');
  await dialog('settings').locator('footer .ou-primary').click();
  await dialog('settings').locator('[role="alert"]', { hasText: 'Not an absolute path' }).waitFor();
  assert(!(await dialog('settings').locator('input[aria-label="Announce and find devices on the local network (mDNS)"]').isChecked()), 'discovery on');
  await dialog('settings').locator('footer button', { hasText: 'Close' }).click();
  assert((await page.evaluate(() => fetch('/__bridge/call', { method: 'POST', body: JSON.stringify({ cmd: 'settings', args: {} }) }).then((x) => x.json()))).ok.download_dir === uiDown, 'settings changed');
});

await check('security log, devices screenshot and unpairing refuses the old peer', async () => {
  await nav('Paired devices').click();
  await page.locator(`.ot-peers tbody tr[data-fp="${peerFp}"]`).click();
  if (shots) { await closeToasts(); await page.screenshot({ path: join(shots, 'opentransfer-devices-light-1280.png') }); }
  await details().locator('button', { hasText: 'Unpair' }).click();
  await page.locator('dialog[open] footer button', { hasText: 'Unpair' }).click();
  await page.waitForFunction(() => document.querySelectorAll('.ot-peers tbody tr').length === 0);
  const r = await peer.call('send', { fingerprint: (await peer.call('peers'))[0].fingerprint, paths: [join(src, 'declined.bin')] });
  const h = await peerHistory(r.id);
  assert(h.status === 'failed' && h.error.code === 'peer_refused', JSON.stringify(h.error));
  await nav('Security log').click();
  await page.locator('.ot-log tbody tr[data-kind="unpaired_refused"]').first().waitFor({ timeout: 15000 }).catch(async () => {
    await page.locator('.ot-head button', { hasText: 'Refresh' }).click();
    await page.locator('.ot-log tbody tr[data-kind="unpaired_refused"]').first().waitFor();
  });
  assert(await page.locator('.ot-log tbody tr[data-kind="paired"]').count() === 1, 'paired event');
  assert(await page.locator('.ot-log tbody tr[data-kind="unpaired"]').count() === 1, 'unpaired event');
  await page.locator('.ot-log tbody tr[data-kind="unpaired_refused"]').first().click();
  await eventually(async () => (await details().innerText()).includes('refused before any data was exchanged'), async () => await details().innerText());
  if (shots) { await closeToasts(); await page.screenshot({ path: join(shots, 'opentransfer-security-log-light-1280.png') }); }
});

await check('German with Swiss formats', async () => {
  await page.locator('.ot-toolbar button[aria-label="Settings"]').click();
  await dialog('settings').locator('select[aria-label="Language"]').selectOption('de');
  await dialog('settings').locator('footer button', { hasText: 'Schliessen' }).click();
  await nav('Alle Übertragungen').click();
  await page.waitForFunction(() => document.querySelector('.ou-statusbar')?.innerText.includes('Gerätesuche aus'));
  await row(inId).click();
  let r;
  await eventually(async () => { r = await row(inId).innerText(); return r.includes('Empfangen') && r.includes('Abgeschlossen') && r.includes('3.2 MiB') && r.includes('+1 weitere'); }, async () => r);
  const d = await details().innerText();
  assert(d.includes('Von Test Laptop') && d.includes('Prüfsumme (BLAKE3)') && d.includes('Verifiziert') && /\d\d\.\d\d\.\d{4}, \d\d:\d\d/.test(d), d);
  await closeToasts();
  if (shots) await page.screenshot({ path: join(shots, 'opentransfer-de-light-1280.png') });
  await page.locator('.ot-toolbar button[aria-label="Einstellungen"]').click();
  await dialog('settings').locator('select[aria-label="Sprache"]').selectOption('en');
  await dialog('settings').locator('footer button', { hasText: 'Close' }).click();
});

await check('keyboard: arrows move the selection, Ctrl+F focuses search and filters', async () => {
  await nav('All transfers').click();
  await row(inId).click();
  await page.locator('.ot-tablewrap').focus();
  await page.keyboard.press('ArrowUp');
  await eventually(async () => await page.locator('.ot-transfers tr[aria-selected="true"]').getAttribute('data-id') !== inId, 'selection did not move');
  await page.keyboard.press('ArrowDown');
  await eventually(async () => await page.locator('.ot-transfers tr[aria-selected="true"]').getAttribute('data-id') === inId, 'selection did not move back');
  await page.keyboard.press('Control+f');
  await eventually(async () => await page.evaluate(() => document.activeElement?.getAttribute('type') === 'search'), 'search not focused');
  await page.keyboard.type('track.bin');
  await page.waitForFunction(() => document.querySelectorAll('.ot-transfers tbody tr').length === 1);
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Backspace');
});

await check('no console errors', async () => {
  assert(errors.length === 0, errors.join('\n'));
});

if (shots) {
  await page.evaluate(() => { localStorage.setItem('opentransfer.theme', 'light'); });
  await page.reload();
  await row(inId).click();
  await page.waitForFunction(() => /[0-9a-f]{8} /.test(document.querySelector('[data-testid="checksum"]')?.textContent ?? ''));
  await page.screenshot({ path: join(shots, 'opentransfer-light-1280.png') });
  await page.evaluate(() => { localStorage.setItem('opentransfer.theme', 'dark'); });
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await row(inId).click();
    await page.waitForFunction(() => /[0-9a-f]{8} /.test(document.querySelector('[data-testid="checksum"]')?.textContent ?? ''));
    await page.screenshot({ path: join(shots, `opentransfer-dark-${w}.png`) });
  }
}

await browser.close();
await server.close();
const { stop } = await import('./bridge.mjs');
await stop();
await peer.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
