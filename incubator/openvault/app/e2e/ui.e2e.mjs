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

const fixture = (name) => join(here, 'fixtures', name);
const pasteImage = async (name) => {
  await page.evaluate(async (b64) => {
    const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': new Blob([bytes], { type: 'image/png' }) })]);
  }, readFileSync(fixture(name)).toString('base64'));
  await page.keyboard.press('Control+v');
};
const itemCount = (n) => page.waitForFunction((x) => document.querySelectorAll('.ov-items tbody tr').length === x, n);
const removeByUser = async (names) => {
  const items = (await bridge('list')).ok.items.filter((i) => names.includes(i.username));
  await bridge('delete', { ids: items.map((i) => i.id) });
};

await check('reads a TOTP secret from a pasted or picked QR image and saves it only with the item', async () => {
  await ctx.grantPermissions(['clipboard-read', 'clipboard-write']);
  const file = readFileSync(vault);
  await page.keyboard.press('Control+n');
  const d = dialog('item');
  await d.waitFor();
  const field = d.getByTestId('item-totp');
  await d.getByLabel('Title').fill('Synthetic QR');
  await pasteImage('migration.png');
  await d.getByRole('alert').filter({ hasText: 'export of an authenticator app' }).waitFor();
  await pasteImage('two.png');
  await d.getByRole('alert').filter({ hasText: 'shows 2 different QR codes' }).waitFor();
  assert((await field.inputValue()) === '' && (await d.getByLabel('Title').inputValue()) === 'Synthetic QR', 'refused codes change nothing');
  await pasteImage('totp.png');
  await d.getByTestId('totp-preview').filter({ hasText: 'Issuer Example Shop' }).waitFor();
  await eventually(async () => (await field.inputValue()).includes(`secret=${SECRET}`), 'secret in the field');
  await eventually(async () => await d.getByRole('alert').count() === 0, 'message gone');
  await field.fill('');
  await d.getByTestId('totp-preview').waitFor({ state: 'detached' });
  let picked = csvPath;
  await page.route('**/__bridge/pick_file', (r) => r.fulfill({ json: { ok: picked } }));
  await d.getByTestId('totp-qr').click();
  await d.getByRole('alert').filter({ hasText: 'Only PNG and JPEG images' }).waitFor();
  picked = fixture('totp.jpg');
  await d.getByTestId('totp-qr').click();
  await d.getByTestId('totp-preview').filter({ hasText: 'Issuer Example Shop' }).waitFor();
  await page.unroute('**/__bridge/pick_file');
  assert(readFileSync(vault).equals(file), 'nothing written before saving');
  assert((await bridge('list')).ok.items.length === 5, 'no item before saving');
  await d.getByLabel('Username').fill('qr-user');
  await save('item');
  await d.waitFor({ state: 'detached' });
  await row('Synthetic QR').click();
  await eventually(async () => validCodes().includes((await page.getByTestId('detail-code').locator('b').innerText()).replace(/\s/g, '')), 'code from the QR secret');
  await page.evaluate(() => navigator.clipboard.writeText('plain text'));
  await page.keyboard.press('Control+n');
  await d.waitFor();
  await d.getByLabel('Title').focus();
  await page.keyboard.press('Control+v');
  await eventually(async () => (await d.getByLabel('Title').inputValue()) === 'plain text', 'text paste unchanged');
  await d.getByRole('button', { name: 'Cancel' }).click();
});

await check('imports browser exports by name, lists skipped rows and reminds of the file', async () => {
  const files = {
    chrome: ['name,url,username,password,note', 'chrome.example.test,https://chrome.example.test/,c-user,Pw-chrome-synthetic-1,hello'],
    firefox: ['"url","username","password","httpRealm","formActionOrigin","guid","timeCreated","timeLastUsed","timePasswordChanged"',
      '"chrome://FirefoxAccounts","0123","{""token"":""synthetic""}","Firefox Accounts credentials",,"{1}","1700000000000","1700000000000","1700000000000"',
      '"https://firefox.example.test","f-user","Pw-firefox-synthetic-2",,"https://firefox.example.test","{2}","1700000000000","1700000000000","1705000000000"'],
    safari: ['Title,URL,Username,Password,Notes,OTPAuth', `Apple Example,https://apple.example.test/,a-user,Pw-apple-synthetic-3,,otpauth://totp/Apple:a?secret=${SECRET}&issuer=Apple`],
  };
  const paths = {};
  for (const [k, v] of Object.entries(files)) { paths[k] = join(dir, `${k}.csv`); writeFileSync(paths[k], v.join('\n') + '\n'); }
  const d = dialog('import');
  for (const [k, want] of [['chrome', 'Chrome, Edge, Brave, Opera CSV: 1 items (1 logins, 0 notes, 0 with TOTP)'], ['firefox', 'Firefox CSV: 1 items'], ['safari', 'Safari / Apple Passwords CSV: 1 items (1 logins, 0 notes, 1 with TOTP)']]) {
    await page.getByRole('button', { name: 'Import' }).first().click();
    await d.waitFor();
    if (k === 'chrome') {
      await d.getByRole('button', { name: 'Where do I find the export of my browser?' }).click();
      await d.getByTestId('import-where').filter({ hasText: 'Google Password Manager' }).waitFor();
    }
    await d.getByTestId('import-path').fill(paths[k]);
    await d.getByRole('button', { name: 'Check file' }).click();
    await d.getByTestId('import-summary').filter({ hasText: want }).waitFor();
    const s = await d.getByTestId('import-summary').innerText();
    assert(s.includes('internal entry of the browser') === (k === 'firefox') && !s.includes('synthetic'), s);
    await d.getByRole('button', { name: 'Import 1 item' }).click();
    await d.waitFor({ state: 'detached' });
    await toastHas(paths[k]);
    assert(existsSync(paths[k]), 'file is left alone');
  }
  await itemCount(9);
  await page.waitForTimeout(4500);
  assert((await page.locator('.ou-toast').last().innerText()).includes('still on the disk and not protected'), 'reminder stays');
  assert((await bridge('list')).ok.items.find((i) => i.username === 'f-user').password_changed === 1705000000000, 'password date kept');
  await row('firefox.example.test').click();
  await eventually(async () => (await details().innerText()).includes('11/01/2024'), async () => details().innerText());
  await page.evaluate(() => document.querySelectorAll('.ou-toast button').forEach((b) => b.click()));
  await eventually(async () => await page.locator('.ou-toast').count() === 0, 'reminder can be closed');
});

if (shots) {
  await page.evaluate(() => { localStorage.setItem('openvault.theme', 'dark'); localStorage.setItem('openvault.lang', 'de'); });
  await page.reload();
  await page.locator('.ov-items tbody tr').first().waitFor();
  await page.keyboard.press('Control+n');
  await dialog('item').getByLabel('Titel').fill('Synthetic Shop');
  await pasteImage('totp.png');
  await dialog('item').getByTestId('totp-preview').waitFor();
  await page.screenshot({ path: join(shots, 'openvault-qr-de-dark-1280.png') });
  await pasteImage('migration.png');
  await dialog('item').getByRole('alert').waitFor();
  await page.screenshot({ path: join(shots, 'openvault-qr-refused-de-dark-1280.png') });
  await dialog('item').getByRole('button', { name: 'Abbrechen' }).click();
  await page.getByRole('button', { name: 'Import' }).first().click();
  await dialog('import').locator('.ov-linkbtn').click();
  await dialog('import').getByTestId('import-path').fill(join(dir, 'firefox.csv'));
  await page.screenshot({ path: join(shots, 'openvault-import-where-de-dark-1280.png') });
  await dialog('import').locator('.ov-linkbtn').click();
  await dialog('import').getByRole('checkbox').uncheck();
  await dialog('import').getByRole('button', { name: 'Datei prüfen' }).click();
  await dialog('import').getByTestId('import-summary').waitFor();
  await page.screenshot({ path: join(shots, 'openvault-import-firefox-de-dark-1280.png') });
  await dialog('import').getByRole('button', { name: '1 Eintrag importieren' }).click();
  await toastHas('ungeschützt');
  await page.screenshot({ path: join(shots, 'openvault-import-reminder-de-dark-1280.png') });
  await page.evaluate(() => { localStorage.setItem('openvault.theme', 'light'); localStorage.setItem('openvault.lang', 'en'); });
}
await removeByUser(['qr-user', 'c-user', 'f-user', 'a-user']);
await page.reload();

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
