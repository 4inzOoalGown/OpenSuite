import { createServer } from 'vite';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { createHmac } from 'node:crypto';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENVAULT_BIN ?? join(process.env.CARGO_TARGET_DIR ?? resolve(app, '../target'), 'debug', `openvault${exe}`);
if (!existsSync(bin)) throw new Error(`build the CLI first (cargo build -p openvault-cli), missing ${bin}`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openvault-e2e-'));
const vault = join(dir, 'vault.ovault');
process.env.OPENVAULT_BIN = bin;
process.env.OPENVAULT_BRIDGE_VAULT = vault;

const MASTER = 'synthetic correct horse battery staple 41';
const PW = 'Kx7#synthetic-Login-Pw-2026';
const SECRET = 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ';
const csvPath = join(dir, 'bitwarden-export.csv');
writeFileSync(csvPath, [
  'folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp',
  'Shop,,login,Synthetic Shop,,,0,https://shop.example.test,anna,password1,',
  'Shop,,login,Synthetic Forum,,,0,http://forum.example.test,anna,password1,',
  ',,note,Synthetic Wifi,SSID test-net,,0,,,,',
  ',,login,,,,0,,,,',
  ',,login,Synthetic Bank,,,0,https://bank.example.test,anna,Qm9-synthetic-strong-Bank-77,not-a-secret!',
].join('\n') + '\n');

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5262, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) { failures.push(name); console.log(`FAIL ${name}\n     ${String(e.message).split('\n')[0]}`); }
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

function totp(secretAscii, t) {
  const c = Buffer.alloc(8);
  c.writeBigUInt64BE(BigInt(Math.floor(t / 30)));
  const h = createHmac('sha1', Buffer.from(secretAscii)).update(c).digest();
  const o = h[19] & 15;
  return String((h.readUInt32BE(o) & 0x7fffffff) % 1e6).padStart(6, '0');
}
const validCodes = () => { const now = Date.now() / 1000; return [now - 30, now, now + 30].map((x) => totp('12345678901234567890', x)); };

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB', colorScheme: 'light' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5262/');

const bridge = (cmd, args = {}) => page.evaluate(async ([c, a]) => {
  const r = await fetch('/__bridge/call', { method: 'POST', body: JSON.stringify({ cmd: c, args: a }) });
  return r.json();
}, [cmd, args]);
const rows = () => page.locator('.ov-items tbody tr');
const row = (name) => page.locator('.ov-items tbody tr', { hasText: name });
const nav = (label) => page.locator('.ou-nav button', { hasText: label }).first();
const details = () => page.locator('.ov-details-body');
const dialog = (id) => page.locator(`dialog[data-dialog="${id}"]`);
const toastHas = (s) => page.waitForFunction((x) => [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes(x)), s, { timeout: 5000 });
const unlockedUi = () => page.locator('.ov-items, .ou-empty').first().waitFor({ timeout: 30000 });
const shot = async (name) => {
  await page.evaluate(() => document.querySelectorAll('.ou-toast button').forEach((b) => b.click()));
  await page.waitForFunction(() => !document.querySelector('.ou-toast'));
  await page.screenshot({ path: join(shots, name) });
};
const save = (id) => dialog(id).locator('footer button[type="submit"]').click();

await check('lock screen offers to create a vault with a prototype warning and checks the master password', async () => {
  await page.locator('form[aria-label="Create vault"]').waitFor();
  let text;
  await eventually(async () => { text = await page.locator('.ov-lockbox').innerText(); return text.includes('Unreviewed prototype') && text.includes('There is no recovery'); }, async () => text);
  assert((await page.getByTestId('vault-path').innerText()) === vault, 'vault path shown');
  await page.getByTestId('master').fill(MASTER);
  await page.getByTestId('master2').fill(MASTER + 'x');
  assert(await page.locator('.ov-unlock').isDisabled(), 'mismatch blocks create');
  assert((await page.locator('.ov-lockbox').innerText()).includes('The passwords differ'), 'mismatch shown');
  await page.getByRole('button', { name: 'Key derivation parameters' }).click();
  await page.getByLabel('Memory (MiB)').fill('16');
  await page.locator('.ov-lockbox .ov-check', { hasText: 'weaker protection' }).waitFor();
  await page.getByLabel('Memory (MiB)').fill('64');
  await eventually(async () => await page.locator('.ov-lockbox .ov-check', { hasText: 'weaker protection' }).count() === 0, 'default KDF needs no confirmation');
  await page.getByTestId('master2').fill(MASTER);
  await page.getByTestId('strength').filter({ hasText: 'Strong' }).waitFor();
  if (shots) await shot('openvault-create-light-1280.png');
  await page.locator('.ov-unlock').click();
  await page.locator('.ou-empty', { hasText: 'The vault is empty' }).waitFor({ timeout: 30000 });
  let sb;
  await eventually(async () => { sb = await page.locator('.ou-statusbar').innerText(); return sb.includes('Unlocked') && sb.includes('0 items') && sb.includes('Argon2id 64 MiB, 3 passes'); }, async () => sb);
  assert(existsSync(vault) && readFileSync(vault).subarray(0, 4).toString() === 'OVLT', 'vault file written');
});

await check('adds a login with generated strength, TOTP preview, folder and tags', async () => {
  await page.keyboard.press('Control+n');
  const d = dialog('item');
  await d.waitFor();
  await d.getByLabel('Title').fill('Synthetic Mail');
  await d.getByLabel('Username').fill('anna@example.test');
  await d.getByTestId('item-password').fill('password');
  await d.getByTestId('strength').filter({ hasText: 'Very weak' }).waitFor();
  await d.getByTestId('item-password').fill(PW);
  await d.getByTestId('strength').filter({ hasText: /Strong|Good/ }).waitFor();
  await d.getByLabel('Addresses').fill('https://mail.example.test/login');
  await d.getByTestId('item-totp').fill(`otpauth://totp/Example%20Mail:anna?secret=${SECRET}&issuer=Example%20Mail`);
  await d.getByTestId('totp-preview').filter({ hasText: 'Issuer Example Mail' }).waitFor();
  await d.getByLabel('Folder').fill('Mail');
  await d.getByLabel('Tags').fill('work, private');
  if (shots) await shot('openvault-item-dialog-light-1280.png');
  await save('item');
  await d.waitFor({ state: 'detached' });
  await row('Synthetic Mail').waitFor();
  let r;
  await eventually(async () => { r = await row('Synthetic Mail').innerText(); return r.includes('anna@example.test') && r.includes('mail.example.test') && r.includes('Mail') && r.includes('2FA'); }, async () => r);
  assert((await nav('Mail').innerText()).includes('1'), 'folder in navigation');
  await eventually(async () => await page.locator('.ou-nav button', { hasText: 'private' }).count() === 1, 'tag in navigation');
});

await check('details mask the password until revealed and keep secrets out of the list', async () => {
  await row('Synthetic Mail').click();
  await details().locator('b', { hasText: 'Synthetic Mail' }).waitFor();
  const pw = page.getByTestId('password');
  assert(!(await pw.innerText()).includes(PW), 'masked');
  assert(!(await page.content()).includes(PW), 'password not in the DOM before reveal');
  await details().getByRole('button', { name: 'Show', exact: true }).first().click();
  await page.waitForFunction((p) => document.querySelector('[data-testid="password"]')?.textContent === p, PW);
  await page.getByTestId('detail-code').waitFor();
  const code = (await page.getByTestId('detail-code').locator('b').innerText()).replace(/\s/g, '');
  assert(validCodes().includes(code), `TOTP ${code} matches RFC 6238 computation`);
  if (shots) await shot('openvault-details-light-1280.png');
  await details().getByRole('button', { name: 'Hide', exact: true }).first().click();
  await page.waitForFunction((p) => !document.body.innerHTML.includes(p), PW);
});

await check('copy puts the value on the clipboard, shows the clear countdown and keyboard shortcuts work', async () => {
  await details().getByRole('button', { name: 'Copy password' }).click();
  await toastHas('Password copied');
  const c = await bridge('clipboard_test');
  assert(c.ok === PW, 'clipboard holds the password');
  await page.getByTestId('clip-in').waitFor();
  assert(/Clipboard clears in \d+ s/.test(await page.getByTestId('clip-in').innerText()), 'countdown');
  await page.locator('.ov-tablewrap').focus();
  await page.keyboard.press('Control+b');
  await toastHas('Username copied');
  assert((await bridge('clipboard_test')).ok === 'anna@example.test', 'username copied');
  await page.keyboard.press('Control+t');
  await toastHas('TOTP code copied');
  assert(validCodes().includes((await bridge('clipboard_test')).ok), 'totp copied');
});

await check('adds a secure note that stays hidden until shown', async () => {
  await page.keyboard.press('Control+Shift+N');
  const d = dialog('item');
  await d.waitFor();
  assert(await d.getByTestId('item-password').count() === 0, 'note has no password field');
  await d.getByLabel('Title').fill('Synthetic Alarm Code');
  await d.getByTestId('item-notes').fill('Code 4711 (synthetic)\nsecond line');
  await save('item');
  await d.waitFor({ state: 'detached' });
  await row('Synthetic Alarm Code').click();
  await details().getByText('Hidden until you show them.').waitFor();
  assert(!(await page.content()).includes('4711'), 'note text not in DOM');
  await details().getByRole('button', { name: 'Show notes' }).click();
  await eventually(async () => (await page.getByTestId('notes').innerText()).includes('Code 4711 (synthetic)'), 'note shown');
  await nav('Secure notes').click();
  await page.waitForFunction(() => document.querySelectorAll('.ov-items tbody tr').length === 1);
  await nav('All items').click();
});

await check('generator makes passwords and passphrases of the requested size', async () => {
  await page.keyboard.press('Control+g');
  const out = page.getByTestId('generated');
  await page.waitForFunction(() => (document.querySelector('[data-testid="generated"]')?.textContent ?? '').length > 0);
  await page.getByLabel('Length (number)').fill('32');
  await page.waitForFunction(() => document.querySelector('[data-testid="generated"]')?.textContent?.length === 32);
  const a = await out.innerText();
  await page.getByRole('button', { name: 'New password' }).click();
  await page.waitForFunction((x) => { const t = document.querySelector('[data-testid="generated"]')?.textContent; return t && t !== x && t.length === 32; }, a);
  assert((await page.getByTestId('entropy').innerText()).includes('bits'), 'entropy shown');
  await page.getByTestId('strength').filter({ hasText: 'Strong' }).waitFor();
  if (shots) await shot('openvault-generator-light-1280.png');
  await page.getByRole('radio', { name: 'Passphrase' }).click();
  await page.getByLabel('Words (number)').fill('7');
  await page.getByLabel('Separator').fill('-');
  await page.waitForFunction(() => (document.querySelector('[data-testid="generated"]')?.textContent ?? '').split('-').length === 7);
  let ent;
  await eventually(async () => { ent = await page.getByTestId('entropy').innerText(); return ent.includes('About 74 bits') && ent.includes('1,500'); }, async () => ent);
  await page.getByRole('radio', { name: 'Characters' }).click();
});

await check('imports a user-selected CSV after a preview with problems listed', async () => {
  await nav('All items').click();
  await page.getByRole('button', { name: 'Import' }).first().click();
  const d = dialog('import');
  await d.waitFor();
  await d.getByTestId('import-path').fill(csvPath);
  await d.getByRole('button', { name: 'Check file' }).click();
  let s;
  await eventually(async () => { s = await d.getByTestId('import-summary').innerText(); return s.includes('Bitwarden CSV: 4 items (3 logins, 1 notes, 0 with TOTP)') && s.includes('2 rows with problems'); }, async () => s);
  assert(s.includes('No title, address or username') && s.includes('TOTP value not valid'), s);
  if (shots) await shot('openvault-import-light-1280.png');
  await d.getByRole('button', { name: 'Import 4 items' }).click();
  await d.waitFor({ state: 'detached' });
  await toastHas('4 items imported');
  await page.waitForFunction(() => document.querySelectorAll('.ov-items tbody tr').length === 6);
  await page.getByRole('button', { name: 'Import' }).first().click();
  await dialog('import').getByTestId('import-path').fill(csvPath);
  await dialog('import').getByRole('button', { name: 'Check file' }).click();
  await eventually(async () => (await dialog('import').getByTestId('import-summary').innerText()).includes('0 items'), 'second import finds duplicates');
  await dialog('import').getByRole('button', { name: 'Cancel' }).click();
});

await check('search, folder and tag views filter the list', async () => {
  await page.keyboard.press('Control+f');
  await page.keyboard.type('forum');
  await page.waitForFunction(() => document.querySelectorAll('.ov-items tbody tr').length === 1);
  assert((await rows().first().innerText()).includes('Synthetic Forum'), 'search hit');
  await page.getByLabel('Search').fill('');
  await nav('Shop').click();
  await page.waitForFunction(() => document.querySelectorAll('.ov-items tbody tr').length === 2);
  await page.locator('.ou-nav button', { hasText: 'work' }).click();
  await page.waitForFunction(() => document.querySelectorAll('.ov-items tbody tr').length === 1);
  await nav('All items').click();
  await page.waitForFunction(() => document.querySelectorAll('.ov-items tbody tr').length === 6);
});

await check('security report finds weak, reused and unencrypted entries locally', async () => {
  await nav('Security report').click();
  await page.getByTestId('report-summary').waitFor();
  const weak = await page.locator('[data-section="weak"]').innerText();
  const reused = await page.locator('[data-section="reused"]').innerText();
  const http = await page.locator('[data-section="http"]').innerText();
  assert(weak.includes('Synthetic Shop') && weak.includes('Synthetic Forum') && !weak.includes('Synthetic Mail'), weak);
  assert(reused.includes('Group 1: 2 items'), reused);
  assert(http.includes('Synthetic Forum'), http);
  assert((await page.locator('.ov-report').innerText()).includes('no online breach check'), 'local note');
  if (shots) await shot('openvault-report-light-1280.png');
  await page.locator('[data-section="http"] tbody tr').first().click();
  await details().locator('b', { hasText: 'Synthetic Forum' }).waitFor();
});

await check('TOTP view lists codes with a countdown', async () => {
  await nav('TOTP codes').click();
  await page.locator('.ov-totp tbody tr').first().waitFor();
  const r = await page.locator('.ov-totp tbody tr').first().innerText();
  const code = (await page.locator('.ov-totp .ov-codecell').first().innerText()).replace(/\s/g, '');
  assert(r.includes('Synthetic Mail') && validCodes().includes(code), r);
  assert(/\d+ s/.test(r), 'countdown');
  await nav('All items').click();
});

await check('edit keeps an unchanged password, records history and delete asks first', async () => {
  await row('Synthetic Shop').click();
  await page.locator('.ov-tablewrap').focus();
  await page.keyboard.press('F2');
  const d = dialog('item');
  await d.waitFor();
  assert((await d.getByTestId('item-password').inputValue()) === '', 'password not loaded into the edit form');
  await d.getByLabel('Title').fill('Synthetic Shop Renamed');
  await save('item');
  await d.waitFor({ state: 'detached' });
  await row('Synthetic Shop Renamed').click();
  await eventually(async () => (await bridge('reveal', { id: await row('Synthetic Shop Renamed').getAttribute('data-id'), field: 'password' })).ok.value === 'password1', 'unchanged');
  await page.locator('.ov-tablewrap').focus();
  await page.keyboard.press('F2');
  await d.waitFor();
  await d.getByTestId('item-password').fill('Zr4-synthetic-new-Shop-pw');
  await save('item');
  await d.waitFor({ state: 'detached' });
  await details().getByRole('button', { name: 'Show 1' }).click();
  await details().locator('.ov-hist', { hasText: 'password1' }).waitFor();
  await page.locator('.ov-tablewrap').focus();
  await page.keyboard.press('Delete');
  const c = page.locator('dialog[open]', { hasText: 'Delete Synthetic Shop Renamed?' });
  await c.waitFor();
  await c.getByRole('button', { name: 'Delete' }).click();
  await toastHas('Synthetic Shop Renamed deleted');
  await page.waitForFunction(() => document.querySelectorAll('.ov-items tbody tr').length === 5);
});

await check('backup writes an encrypted file and plaintext export needs confirmation', async () => {
  await page.getByRole('button', { name: 'Backup and export' }).click();
  const d = dialog('export');
  await d.waitFor();
  const bak = join(dir, 'backup.ovault');
  await d.getByTestId('backup-path').fill(bak);
  await d.getByRole('button', { name: 'Write backup' }).click();
  await d.getByTestId('export-done').filter({ hasText: '5 items' }).waitFor();
  const b = readFileSync(bak);
  assert(b.subarray(0, 4).toString() === 'OVLT' && !b.includes(Buffer.from('Synthetic Mail')), 'backup encrypted');
  await d.getByRole('button', { name: 'Write backup' }).click();
  await d.getByRole('alert').filter({ hasText: 'The file exists already' }).waitFor();
  const csv = join(dir, 'export.csv');
  await d.getByTestId('csv-path').fill(csv);
  assert(await d.getByRole('button', { name: 'Export plaintext' }).isDisabled(), 'needs confirmation');
  await d.getByTestId('csv-confirm').check();
  if (shots) await shot('openvault-export-light-1280.png');
  await d.getByRole('button', { name: 'Export plaintext' }).click();
  await d.getByTestId('export-done').filter({ hasText: 'Plaintext export written' }).waitFor();
  assert(readFileSync(csv, 'utf8').includes(PW), 'csv has the password');
  await d.getByRole('button', { name: 'Close' }).click();
});

await check('settings save locking options and German uses Swiss formats', async () => {
  await page.getByRole('button', { name: 'Settings' }).click();
  const d = dialog('settings');
  await d.waitFor();
  await d.getByLabel('Lock after inactivity (minutes)').fill('7');
  await d.getByLabel('Clear clipboard after (seconds)').fill('12');
  await d.getByTestId('save-settings').click();
  await toastHas('Settings saved');
  assert((await bridge('settings')).ok.settings.lock_minutes === 7, 'saved in the vault');
  if (shots) await shot('openvault-settings-light-1280.png');
  await d.getByLabel('Language').selectOption('de');
  await d.getByRole('button', { name: 'Schliessen' }).click();
  await nav('Alle Einträge').waitFor();
  let sb;
  await eventually(async () => { sb = await page.locator('.ou-statusbar').innerText(); return sb.includes('Entsperrt') && sb.includes('5 Einträge') && sb.includes('Sperrt in'); }, async () => sb);
  await row('Synthetic Mail').click();
  let props;
  await eventually(async () => { props = await details().innerText(); return /\d\d\.\d\d\.\d{4}/.test(props) && props.includes('Erstellt'); }, async () => props);
  await nav('Generator').click();
  await page.getByRole('radio', { name: 'Passphrase' }).click();
  await page.getByTestId('entropy').filter({ hasText: '1’500' }).waitFor({ timeout: 15000 });
  await page.getByTestId('strength').filter({ hasText: 'Stark' }).waitFor();
  if (shots) await shot('openvault-de-light-1280.png');
  await page.getByRole('radio', { name: 'Zeichen' }).click();
  await nav('Alle Einträge').click();
  await page.getByRole('button', { name: 'Einstellungen' }).click();
  await dialog('settings').getByLabel('Sprache').selectOption('en');
  await dialog('settings').getByRole('button', { name: 'Close' }).click();
});

await check('lock, wrong password and unlock', async () => {
  await page.locator('.ov-tablewrap').focus();
  await page.keyboard.press('Control+l');
  await page.locator('form[aria-label="Unlock vault"]').waitFor();
  assert((await bridge('clipboard_test')).ok === null, 'locking cleared the clipboard');
  assert((await bridge('list')).err?.includes('locked'), 'service locked');
  await page.getByTestId('master').fill('not the synthetic master');
  await page.locator('.ov-unlock').click();
  await page.getByTestId('lock-error').filter({ hasText: 'Wrong master password, or the vault file is damaged.' }).waitFor({ timeout: 30000 });
  if (shots) await shot('openvault-lock-light-1280.png');
  await page.getByTestId('master').fill(MASTER);
  await page.locator('.ov-unlock').click();
  await unlockedUi();
  await page.waitForFunction(() => document.querySelectorAll('.ov-items tbody tr').length === 5);
});

await check('locks automatically after inactivity and shows why', async () => {
  await bridge('test_idle', { ms: 2000 });
  await page.getByTestId('lock-note').filter({ hasText: 'Locked after the set time without activity.' }).waitFor({ timeout: 15000 });
  await bridge('test_idle', { ms: null });
  await page.getByTestId('master').fill(MASTER);
  await page.locator('.ov-unlock').click();
  await unlockedUi();
});

await check('no console errors', async () => { assert(errors.length === 0, errors.join(' | ')); });

if (shots) {
  await page.waitForFunction(() => document.querySelectorAll('.ov-items tbody tr').length === 5);
  await row('Synthetic Mail').click();
  await details().locator('b', { hasText: 'Synthetic Mail' }).waitFor();
  await page.mouse.move(0, 0);
  await shot('openvault-light-1280.png');
  await page.evaluate(() => { localStorage.setItem('openvault.theme', 'dark'); });
  for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
    await page.setViewportSize({ width: w, height: h });
    await page.reload();
    await page.waitForFunction(() => document.querySelectorAll('.ov-items tbody tr').length === 5);
    await row('Synthetic Mail').click();
    await details().locator('b', { hasText: 'Synthetic Mail' }).waitFor();
    await page.mouse.move(0, 0);
    await page.screenshot({ path: join(shots, `openvault-dark-${w}.png`) });
  }
}

console.log(`\n${passed} passed, ${failures.length} failed`);
await browser.close();
await server.close();
const { stop } = await import('./bridge.mjs');
stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
process.exit(failures.length ? 1 : 0);
