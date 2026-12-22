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
const TABLET_PORT = 47152;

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

const host = (cmd, args = {}) => page.evaluate(([c, a]) => fetch('/__bridge/call', { method: 'POST', body: JSON.stringify({ cmd: c, args: a }) }).then((x) => x.json()).then((x) => { if ('err' in x) throw new Error(x.err); return x.ok; }), [cmd, args]);
const tablet = startServe(bin, join(dir, 'tablet-data'));
await tablet.call('save_settings', { settings: { device_name: 'Test Tablet', download_dir: join(dir, 'tablet-downloads'), listen_addr: '127.0.0.1', port: TABLET_PORT, discovery: false } });
await tablet.call('set_receive', { enabled: true });
const tabletFp = (await tablet.call('info')).fingerprint;
const uiFp = (await host('info')).fingerprint;
const textBox = () => page.locator('[data-testid="received-text"]');
const sendTo = (p, text) => p.call('send_text', { fingerprint: uiFp, text });
const offerOf = (name, p) => until(`offer on ${name}`, async () => (await p.call('state')).offers[0]);
const finishedOn = (p, id) => until(`transfer ${id} finished`, async () => (await p.call('history', {})).find((x) => x.id === id));
async function acceptText() {
  await dialog('offer').waitFor();
  const id = (await host('state')).offers[0].id;
  await dialog('offer').locator('footer button', { hasText: 'Accept' }).click();
  await page.waitForFunction((i) => document.querySelector(`.ot-transfers tr[data-id="${i}"][aria-selected="true"]`)?.innerText.includes('Completed'), id);
  await textBox().waitFor();
  return id;
}

let textId;
await check('a received text needs approval, is plain text with visible hidden characters, and is copied without them', async () => {
  await ctx.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: 'http://localhost:5252' });
  for (const [p, name] of [[peer, 'Test Laptop'], [tablet, 'Test Tablet']]) {
    const code = (await host('invite_start', { address: '127.0.0.1' })).code;
    const { id } = await p.call('pair', { code });
    await until('peer confirm', async () => (await p.call('state')).pairings.some((x) => x.id === id && x.status === 'confirm'));
    await page.locator('dialog[open][data-dialog="pair-confirm"]', { hasText: name }).locator('footer button', { hasText: 'Codes match' }).click();
    await p.call('pair_decide', { id, accept: true });
    await until('peer paired', async () => (await p.call('state')).pairings.some((x) => x.id === id && x.status === 'paired'));
  }
  await eventually(async () => await page.locator('.ot-peernav').count() === 2, 'two devices');
  await page.evaluate(() => navigator.clipboard.writeText('untouched'));
  const text = 'WLAN: gast\u202E-4711\n<img src=x onerror="document.title=1"><b>bold</b>\u001b[31m';
  const before = listFiles(uiDown).join('|');
  const r = await sendTo(peer, text);
  await dialog('offer').waitFor();
  let o;
  await eventually(async () => { o = await dialog('offer').innerText(); return o.includes('Test Laptop wants to send a text') && o.includes('Key fingerprint') && o.includes('Verification code') && o.includes(`${Buffer.byteLength(text)} B`); }, async () => o);
  assert(!(await page.content()).includes('WLAN') && !JSON.stringify(await host('state')).includes('WLAN'), 'content before approval');
  if (shots) { await closeToasts(); await page.screenshot({ path: join(shots, 'opentransfer-text-offer-light-1280.png') }); }
  textId = await acceptText();
  const shown = await textBox().evaluate((e) => ({ text: e.textContent, children: e.childElementCount }));
  assert(shown.text === 'WLAN: gast[U+202E]-4711\n<img src=x onerror="document.title=1"><b>bold</b>[U+001B][31m', JSON.stringify(shown));
  assert(shown.children === 0, 'rendered as HTML');
  assert((await page.locator('[data-testid="hidden-note"]').innerText()).includes(': 2.'), 'hidden note');
  assert(await details().locator('button', { hasText: 'Open link' }).count() === 0, 'link button for plain text');
  assert(await page.evaluate(() => navigator.clipboard.readText()) === 'untouched', 'copied without asking');
  await details().locator('button', { hasText: 'Copy' }).click();
  await eventually(async () => await page.evaluate(() => navigator.clipboard.readText()) === 'WLAN: gast-4711\n<img src=x onerror="document.title=1"><b>bold</b>[31m', 'clipboard');
  assert((await finishedOn(peer, r.id)).status === 'completed', 'sender status');
  assert(listFiles(uiDown).join('|') === before, 'written without asking');
  assert(!JSON.stringify(await host('history')).includes('WLAN') && !JSON.stringify(await host('events')).includes('WLAN'), 'content in the history');
});

await check('a received text is saved as a file only on request and never overwrites', async () => {
  const text = (await host('text', { id: textId })).shown;
  for (const n of [1, 2]) {
    const before = listFiles(uiDown);
    await closeToasts();
    await details().locator('button', { hasText: 'Save as file' }).click();
    await eventually(() => listFiles(uiDown).length === before.length + 1, 'not saved');
    const added = listFiles(uiDown).filter((f) => !before.includes(f))[0];
    assert(new RegExp(`^Text \\d{4}-\\d\\d-\\d\\d \\d\\d-\\d\\d${n === 2 ? ' \\(1\\)' : ''}\\.txt$`).test(added), added);
    const got = readFileSync(join(uiDown, added), 'utf8');
    assert(got.includes('\u202E') && got.replace('\u202E', '[U+202E]').replace('\u001b', '[U+001B]') === text, JSON.stringify(got));
    let d;
    await eventually(async () => { d = await page.locator('[data-testid="dest"]').innerText(); return d === join(uiDown, added); }, async () => d);
  }
});

await check('a link is opened only after a confirmation that shows the real host', async () => {
  const opened = [];
  await page.route('**/__bridge/open_link', async (route) => { opened.push(route.request().postDataJSON()); await route.fulfill({ json: { ok: null } }); });
  await sendTo(peer, 'https://bank.example@\u0430pple.example/login?x=1');
  const id = await acceptText();
  await details().locator('button', { hasText: 'Open link' }).click();
  assert(await dialog('link').locator('[data-testid="link-host"]').innerText() === 'xn--pple-43d.example', await dialog('link').innerText());
  assert(await dialog('link').locator('[data-testid="link-url"]').innerText() === 'https://bank.example@xn--pple-43d.example/login?x=1', await dialog('link').innerText());
  assert((await dialog('link').innerText()).includes('special characters'), 'host warning');
  if (shots) { await closeToasts(); await page.screenshot({ path: join(shots, 'opentransfer-link-light-1280.png') }); }
  await dialog('link').locator('footer button', { hasText: 'Cancel' }).click();
  await dialog('link').waitFor({ state: 'detached' });
  assert(opened.length === 0, 'opened without confirmation');
  await details().locator('button', { hasText: 'Open link' }).click();
  await dialog('link').locator('footer .ou-primary').click();
  await eventually(() => opened.length === 1 && opened[0].id === id, () => JSON.stringify(opened));
  await sendTo(peer, 'javascript:alert(1)');
  await acceptText();
  await eventually(async () => await textBox().textContent() === 'javascript:alert(1)', 'text');
  assert(await details().locator('button', { hasText: 'Open link' }).count() === 0, 'link button for javascript:');
  await page.unroute('**/__bridge/open_link');
});

await check('a text from the clipboard goes to two devices, each with its own approval', async () => {
  await page.evaluate(() => navigator.clipboard.writeText('Treffpunkt 14:30 – Gleis 7'));
  await page.locator('.ot-toolbar button[aria-label="Send text"]').click();
  const d = dialog('send-text');
  assert(await d.locator('footer .ou-primary').isDisabled(), 'send without text');
  await d.locator('[data-testid="send-text"]').fill('x'.repeat(64 * 1024 + 1));
  await d.locator('[role="alert"]', { hasText: 'too long' }).waitFor();
  assert(await d.locator('footer .ou-primary').isDisabled(), 'send with a text that is too long');
  await d.locator('[data-testid="send-text"]').fill('');
  await d.locator('button', { hasText: 'From clipboard' }).click();
  await eventually(async () => await d.locator('[data-testid="send-text"]').inputValue() === 'Treffpunkt 14:30 – Gleis 7', 'not pasted');
  await d.locator(`input[data-fp="${peerFp}"]`).check();
  await d.locator(`input[data-fp="${tabletFp}"]`).check();
  if (shots) { await closeToasts(); await page.screenshot({ path: join(shots, 'opentransfer-send-text-light-1280.png') }); }
  await d.locator('footer .ou-primary').click();
  const [a, b] = [await offerOf('laptop', peer), await offerOf('tablet', tablet)];
  assert(a.kind === 'text' && a.total === 28 && b.kind === 'text', JSON.stringify([a, b]));
  await tablet.call('offer_decide', { id: b.id, accept: false });
  const row2 = (name) => page.locator('.ot-transfers tbody tr', { hasText: name }).first();
  await eventually(async () => (await row2('Test Tablet').innerText()).includes('Declined'), async () => await row2('Test Tablet').innerText());
  await eventually(async () => (await row2('Test Laptop').innerText()).includes('Waiting for approval'), async () => await row2('Test Laptop').innerText());
  await peer.call('offer_decide', { id: a.id, accept: true });
  await eventually(async () => (await row2('Test Laptop').innerText()).includes('Completed'), async () => await row2('Test Laptop').innerText());
  await finishedOn(peer, a.id);
  assert((await peer.call('text', { id: a.id })).shown === 'Treffpunkt 14:30 – Gleis 7', 'text differs');
  await row2('Test Laptop').click();
  await eventually(async () => (await details().innerText()).includes('stores only the length'), async () => await details().innerText());
  assert(!(await details().innerText()).includes('Treffpunkt'), 'content in the history');
});

await check('files go to two devices and one of them can be cancelled alone', async () => {
  await page.locator('.ot-toolbar button[aria-label="Send files"]').click();
  const d = dialog('send');
  for (const fp of [peerFp, tabletFp]) await d.locator(`input[data-fp="${fp}"]`).uncheck();
  await d.locator('[data-testid="send-paths"]').fill(join(src, 'measurements.bin'));
  await d.locator('[data-testid="send-preview"]').waitFor();
  assert(await d.locator('footer .ou-primary').isDisabled(), 'send without a device');
  for (const fp of [peerFp, tabletFp]) await d.locator(`input[data-fp="${fp}"]`).check();
  await d.locator('footer .ou-primary').click();
  const [a, b] = [await offerOf('laptop', peer), await offerOf('tablet', tablet)];
  const out = await until('two transfers', async () => { const l = (await host('state')).transfers; return l.length === 2 && l; });
  const cancelled = out.find((x) => x.peer_fp === peerFp).id;
  await row(cancelled).click();
  await details().locator('button', { hasText: 'Cancel transfer' }).click();
  await page.locator('dialog[open] footer button', { hasText: 'Cancel transfer' }).click();
  await eventually(async () => (await row(cancelled).innerText()).includes('Cancelled'), async () => await row(cancelled).innerText());
  assert((await finishedOn(peer, a.id)).status === 'cancelled_by_peer', 'laptop status');
  await tablet.call('offer_decide', { id: b.id, accept: true });
  const other = out.find((x) => x.peer_fp === tabletFp).id;
  await eventually(async () => (await row(other).innerText()).includes('Completed'), async () => await row(other).innerText());
  assert(readFileSync(join(dir, 'tablet-downloads', 'measurements.bin')).equals(readFileSync(join(src, 'measurements.bin'))), 'file differs');
  assert(!existsSync(join(peerDown, 'measurements.bin')), 'cancelled file written');
});

await check('German text dialogs', async () => {
  await page.evaluate(() => { localStorage.setItem('opentransfer.lang', 'de'); localStorage.setItem('opentransfer.theme', 'dark'); });
  await page.reload();
  await page.locator('.ot-toolbar button[aria-label="Text senden"]').click();
  await dialog('send-text').locator('[data-testid="send-text"]').fill('Hallo');
  for (const fp of [peerFp, tabletFp]) await dialog('send-text').locator(`input[data-fp="${fp}"]`).check();
  let d;
  await eventually(async () => { d = await dialog('send-text').innerText(); return d.includes('Senden an') && d.includes('Aus Zwischenablage') && d.includes('5 B von höchstens 64.0 KiB') && d.includes('Jedes Gerät'); }, async () => d);
  if (shots) await page.screenshot({ path: join(shots, 'opentransfer-send-text-de-dark-1280.png') });
  await dialog('send-text').locator('footer button', { hasText: 'Abbrechen' }).click();
  await sendTo(tablet, 'https://z\u00fcrich.example/fahrplan?von=Bern&nach=Z\u00fcrich\u200F');
  await dialog('offer').waitFor();
  await eventually(async () => { d = await dialog('offer').innerText(); return d.includes('Test Tablet möchte einen Text senden') && d.includes('erst übertragen und angezeigt'); }, async () => d);
  if (shots) { await closeToasts(); await page.screenshot({ path: join(shots, 'opentransfer-text-offer-de-dark-1280.png') }); }
  await dialog('offer').locator('footer button', { hasText: 'Annehmen' }).click();
  await textBox().waitFor();
  assert((await textBox().textContent()).endsWith('[U+200F]'), await textBox().textContent());
  await sendTo(tablet, 'https://z\u00fcrich.example/fahrplan?von=Bern&nach=Z\u00fcrich');
  await dialog('offer').locator('footer button', { hasText: 'Annehmen' }).click();
  await details().locator('button', { hasText: 'Link öffnen' }).waitFor();
  if (shots) { await closeToasts(); await page.screenshot({ path: join(shots, 'opentransfer-text-de-dark-1280.png') }); }
  await details().locator('button', { hasText: 'Link öffnen' }).click();
  assert(await dialog('link').locator('[data-testid="link-host"]').innerText() === 'xn--zrich-kva.example', 'host');
  if (shots) await page.screenshot({ path: join(shots, 'opentransfer-link-de-dark-1280.png') });
  await dialog('link').locator('footer button', { hasText: 'Abbrechen' }).click();
  await page.evaluate(() => { localStorage.setItem('opentransfer.lang', 'en'); localStorage.setItem('opentransfer.theme', 'light'); });
  await page.reload();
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
await tablet.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
