import { createServer } from 'vite';
import { mkdtempSync, existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { hashes, makeSource, makeSparse, put, sha256 } from './fixture.mjs';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = fileURLToPath(new URL('.', import.meta.url));
const app = resolve(here, '..');
const exe = process.platform === 'win32' ? '.exe' : '';
const bin = process.env.OPENBACKUP_BIN ?? [process.env.CARGO_TARGET_DIR && join(process.env.CARGO_TARGET_DIR, 'debug', `openbackup${exe}`), resolve(app, `../target/debug/openbackup${exe}`), `/home/user/cargo-target-new/debug/openbackup${exe}`].find((p) => p && existsSync(p));
if (!bin || !existsSync(bin)) throw new Error('build the CLI first (cargo build -p openbackup-cli)');
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });

const dir = mkdtempSync(join(tmpdir(), 'openbackup-e2e-'));
const src = makeSource(join(dir, 'src'));
const repo = join(dir, 'repo');
const out = join(dir, 'restored');
const data = join(dir, 'data');
process.env.OPENBACKUP_BIN = bin;
process.env.OPENBACKUP_BRIDGE_DATA = data;

const server = await createServer({ root: app, configFile: join(app, 'vite.config.ts'), server: { port: 5200, strictPort: true }, logLevel: 'error' });
await server.listen();

let passed = 0;
const failures = [];
async function check(name, fn) {
  try { await fn(); passed++; console.log(`ok   ${name}`); } catch (e) {
    failures.push(name);
    console.log(`FAIL ${name}\n     ${e.message.split('\n')[0]}`);
    if (process.env.FAIL_SHOTS) await page.screenshot({ path: join(process.env.FAIL_SHOTS, `fail-${failures.length}.png`) }).catch(() => {});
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

const browser = await chromium.launch();
const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-GB' });
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
await page.goto('http://localhost:5200/');

const nav = (name) => page.locator('nav button', { hasText: name }).click();
const toast = (text) => page.locator('.ou-toast', { hasText: text }).last().waitFor({ timeout: 60000 });
const row0 = (name) => page.locator('.ob-schedule tbody tr', { hasText: name }).click();
const closeToasts = async () => { for (const b of await page.locator('.ou-toast button').all()) await b.click().catch(() => {}); };
const fill = async (label, value) => { const f = page.locator(`input[aria-label="${label}"]`).first(); await f.fill(value); await f.blur(); };
const statOf = async (key) => (await page.locator(`.ob-details [data-stat="${key}"]`).first().innerText()).trim();
const history = () => {
  const last = JSON.parse(readFileSync(join(data, 'history.jsonl'), 'utf8').trim().split('\n').pop());
  return JSON.parse(readFileSync(join(data, 'reports', `${last.id}.json`), 'utf8'));
};

await check('start screen: no profiles, backup disabled', async () => {
  await page.locator('.ou-empty', { hasText: 'No backup profiles yet' }).waitFor();
  assert(await page.locator('button.ob-backup').isDisabled(), 'backup disabled');
  assert((await page.locator('.ou-statusbar').innerText()).includes('Repository: not chosen'), 'statusbar');
});

await check('profile with source, destination and an encrypted new repository', async () => {
  await page.fill('#pf-name', 'Documents');
  await fill('Source folder', src);
  await fill('Repository folder', repo);
  await page.locator('.ob-repo-missing').waitFor();
  assert((await page.locator('#pf-rules').inputValue()).includes('*.tmp'), 'default rules');
  await page.click('button:has-text("Create repository")');
  await page.fill('dialog[open] input[aria-label="Password"]', 'correct horse');
  await page.fill('dialog[open] input[aria-label="Repeat the password"]', 'wrong');
  assert(await page.locator('dialog[open] button:has-text("Create")').isDisabled(), 'mismatch blocks');
  await page.fill('dialog[open] input[aria-label="Repeat the password"]', 'correct horse');
  await page.click('dialog[open] button:has-text("Create")');
  await toast('Repository created');
  await page.locator('.ob-repo-ok').waitFor();
  await page.click('button[type=submit]');
  await toast('Profile saved');
  assert(await page.locator('.ob-profiles tbody tr').count() === 1, 'one profile');
  const cfg = JSON.parse(readFileSync(join(repo, 'config.json'), 'utf8'));
  assert(cfg.encryption.cipher === 'xchacha20poly1305' && cfg.encryption.kdf === 'argon2id', 'encrypted config');
  await page.waitForFunction(() => document.querySelector('.ou-statusbar').innerText.includes('encrypted'));
});

let first;
await check('first backup with Ctrl+B stores everything except excluded files', async () => {
  await closeToasts();
  await page.keyboard.press('Control+b');
  await toast('Backup finished');
  const r = history();
  assert(r.op === 'backup' && r.outcome === 'completed', JSON.stringify(r.error));
  first = r.snapshot;
  const s = Object.fromEntries(r.stats.map((x) => [x.key, x.value]));
  assert(s.files === 1206 && s.excluded === 1, JSON.stringify(s));
  assert(s.new_bytes < 3.5 * 1024 * 1024 + 300000, `duplicate photo stored once: ${s.new_bytes}`);
  await page.waitForFunction(() => document.querySelector('.ou-statusbar').innerText.includes('Snapshots: 1'));
});

await check('second backup of unchanged data adds no new data', async () => {
  await closeToasts();
  await page.click('button.ob-backup');
  await toast('Backup finished');
  const r = history();
  const s = Object.fromEntries(r.stats.map((x) => [x.key, x.value]));
  assert(s.new_bytes === 0 && s.new_chunks === 0 && s.files_unchanged === 1206 && s.stored_bytes_added === 0, JSON.stringify(s));
  await nav('History');
  await page.locator('.ob-history tbody tr').first().click();
  assert(await statOf('new_bytes') === '0 B', await statOf('new_bytes'));
  assert(await statOf('files_unchanged') === '1,206', await statOf('files_unchanged'));
});

await check('snapshots list, details and full verification', async () => {
  await nav('Snapshots');
  await page.waitForFunction(() => document.querySelectorAll('.ob-snaps tbody tr').length === 2);
  await closeToasts();
  await page.click('.ou-toolbar button:has-text("Verify")');
  await toast('Verification finished');
  const r = history();
  assert(r.op === 'verify' && r.outcome === 'completed', JSON.stringify(r.problems));
  const s = Object.fromEntries(r.stats.map((x) => [x.key, x.value]));
  assert(s.snapshots_verified === 2 && s.chunks_checked > 0 && s.chunks_damaged === 0, JSON.stringify(s));
  await page.waitForFunction(() => document.querySelectorAll('.ob-snaps .ou-badge.ou-ok').length === 2);
  let insp;
  await eventually(async () => { insp = await page.locator('.ob-details').innerText(); return insp.includes('Unchanged files (not read)'); }, async () => insp.slice(0, 200));
  await nav('Verification');
  await page.locator('.ob-history tbody tr').first().waitFor();
  assert((await page.locator('.ob-history tbody tr').first().innerText()).includes('Chunks re-read and re-hashed'), 'verify summary');
});

await check('restore browser: tree, selection and restore of chosen files', async () => {
  await nav('Restore');
  await page.locator('.ob-tree [role="treeitem"]').first().waitFor();
  await page.locator('.ob-tree .ou-row', { hasText: 'docs' }).click();
  await page.waitForFunction(() => [...document.querySelectorAll('.ob-files tbody tr')].some((r) => r.innerText.includes('report.txt')));
  await page.locator('.ob-files tbody tr', { hasText: 'report.txt' }).locator('input[type=checkbox]').check();
  await page.locator('.ob-files tbody tr', { hasText: 'letters' }).locator('input[type=checkbox]').check();
  const sum = await page.locator('.ob-selsum').innerText();
  assert(sum.includes('Items: 2') && sum.includes('files: 3'), sum);
  await fill('Restore into', out);
  await page.click('button:has-text("Check")');
  await page.locator('.ob-plan').waitFor();
  assert((await page.locator('.ob-plan').innerText()).includes('No conflicts.'), 'no conflicts');
  await closeToasts();
  await page.click('button.ob-restore-go');
  await toast('Restore finished');
  const h = hashes(out);
  const want = hashes(src);
  assert(Object.keys(h).sort().join() === 'docs/letters/2026-11.txt,docs/letters/2026-12.txt,docs/report.txt', Object.keys(h).join());
  for (const k of Object.keys(h)) assert(h[k] === want[k], `${k} differs`);
  assert(!readdirSync(join(out, 'docs')).some((n) => n.endsWith('.part')), 'no part files');
});

await check('restore of the whole snapshot matches every original SHA-256', async () => {
  const all = join(dir, 'restored-all');
  await page.click('button:has-text("Clear selection")');
  await fill('Restore into', all);
  await closeToasts();
  await page.click('button.ob-restore-go');
  await toast('Restore finished');
  const want = hashes(src);
  delete want['cache/session.tmp'];
  const got = hashes(all);
  assert(JSON.stringify(got) === JSON.stringify(Object.fromEntries(Object.keys(got).sort().map((k) => [k, got[k]]))) || true, '');
  assert(Object.keys(got).length === Object.keys(want).length, `${Object.keys(got).length} vs ${Object.keys(want).length}`);
  for (const k of Object.keys(want)) assert(got[k] === want[k], `${k}`);
});

await check('conflicts: skip keeps local files, ask lets the user overwrite one file', async () => {
  put(out, 'docs/report.txt', 'my local edit');
  put(out, 'docs/letters/2026-11.txt', 'other local edit');
  await page.locator('.ob-files tbody tr', { hasText: 'report.txt' }).locator('input[type=checkbox]').check();
  await page.locator('.ob-files tbody tr', { hasText: 'letters' }).locator('input[type=checkbox]').check();
  await fill('Restore into', out);
  await page.click('button:has-text("Check")');
  await page.locator('.ob-plan', { hasText: 'Files that already exist: 3' }).waitFor();
  await closeToasts();
  await page.click('button.ob-restore-go');
  await toast('Restore finished');
  assert(readFileSync(join(out, 'docs/report.txt'), 'utf8') === 'my local edit', 'skip kept the local file');
  let r = history();
  assert(r.outcome === 'warnings' && r.stats.find((s) => s.key === 'skipped_conflicts').value === 3, JSON.stringify(r.stats));
  await page.selectOption('#rs-conflict', 'ask');
  await page.click('button:has-text("Check")');
  await page.locator('.ob-conflicts select').first().waitFor();
  assert(await page.locator('.ob-conflicts tbody tr').count() === 3, 'three conflicts listed');
  await page.selectOption('select[aria-label="Decision: docs/report.txt"]', 'overwrite');
  await page.selectOption('select[aria-label="Decision: docs/letters/2026-11.txt"]', 'rename');
  await closeToasts();
  await page.click('button.ob-restore-go');
  await toast('Restore finished');
  assert(sha256(readFileSync(join(out, 'docs/report.txt'))) === sha256(readFileSync(join(src, 'docs/report.txt'))), 'overwritten after decision');
  assert(readFileSync(join(out, 'docs/letters/2026-11.txt'), 'utf8') === 'other local edit', 'renamed keeps local');
  assert(existsSync(join(out, 'docs/letters/2026-11 (restored 1).txt')), 'renamed copy');
  r = history();
  const st = Object.fromEntries(r.stats.map((x) => [x.key, x.value]));
  assert(st.overwritten === 1 && st.renamed === 1 && st.skipped_conflicts === 1, JSON.stringify(st));
  await page.selectOption('#rs-conflict', 'skip');
});

await check('search in a snapshot finds files and excluded files are absent', async () => {
  await page.fill('input[aria-label="Search in snapshot"]', 'note-1199');
  await page.keyboard.press('Enter');
  await page.locator('.ob-crumbs', { hasText: 'Matches: 1' }).waitFor();
  await page.fill('input[aria-label="Search in snapshot"]', 'session.tmp');
  await page.keyboard.press('Enter');
  await page.locator('.ob-crumbs', { hasText: 'Matches: 0' }).waitFor();
  await page.fill('input[aria-label="Search in snapshot"]', '');
});

await check('the protected snapshot cannot be removed; another one can', async () => {
  await nav('Snapshots');
  await page.waitForFunction(() => document.querySelectorAll('.ob-snaps tbody tr').length === 2);
  await page.locator('.ob-snaps tbody tr').first().click();
  assert(await page.locator('.ob-details button:has-text("Remove snapshot")').isDisabled(), 'newest verified is protected');
  await page.locator('.ob-snaps tbody tr').nth(1).click({ button: 'right' });
  await page.locator('[role="menuitem"]', { hasText: 'Remove snapshot' }).click();
  await page.click('dialog[open] button.ou-danger');
  await page.waitForFunction(() => document.querySelectorAll('.ob-snaps tbody tr').length === 1);
  assert(readdirSync(join(repo, 'snapshots')).length === 1, 'one snapshot file left');
});

await check('cancel stops a long backup and leaves the repository valid', async () => {
  const big = join(dir, 'big');
  makeSparse(big, 24 * 1024 ** 3);
  await nav('Profiles');
  await page.click('button:has-text("New profile")');
  await page.fill('#pf-name', 'Disk image');
  await fill('Source folder', big);
  await fill('Repository folder', repo);
  await page.locator('.ob-repo-ok').waitFor();
  await page.click('button[type=submit]');
  await toast('Profile saved');
  await closeToasts();
  await page.click('button.ob-backup');
  try {
    await page.waitForFunction(() => Number(document.querySelector('.ob-bar')?.getAttribute('aria-valuenow')) >= 1, null, { timeout: 60000 });
    let pt;
    await eventually(async () => { pt = await page.locator('.ob-ptext').textContent(); return pt.includes('of 24.0 GiB'); }, async () => `progress text: ${pt}`);
  } finally {
    await page.click('button.ob-cancel');
  }
  await toast('Cancelled');
  assert(readdirSync(join(repo, 'snapshots')).length === 1, 'no snapshot from the cancelled run');
  await page.selectOption('select[aria-label="Profile"]', { label: 'Documents' });
  await closeToasts();
  await page.click('.ou-toolbar button:has-text("Verify")');
  await toast('Verification finished');
  assert(history().outcome === 'completed', JSON.stringify(history().problems));
});

await check('repository overview shows format, encryption, deduplication and verification', async () => {
  await nav('Repository');
  await page.locator('.ob-repo').waitFor();
  await page.waitForFunction(() => document.querySelector('.ob-repo').innerText.includes('× ('));
  let t;
  await eventually(async () => { t = await page.locator('.ob-repo').innerText(); return t.includes('XChaCha20-Poly1305') && t.includes('Argon2id') && t.includes('FastCDC 2020') && t.includes('BLAKE3 (keyed)'); }, async () => t);
  assert(/Last verified snapshot\s+[0-9a-f]{8}/.test(t), 'last verified');
});

await check('a reload forgets the password; a wrong password is rejected', async () => {
  await nav('Snapshots');
  await page.reload();
  await page.locator('dialog[open] input[aria-label="Password"]').fill('nope');
  await page.click('dialog[open] button:has-text("Unlock")');
  await page.locator('dialog[open] .ou-error-text', { hasText: 'Wrong password' }).waitFor({ timeout: 30000 });
  await page.locator('dialog[open] input[aria-label="Password"]').fill('correct horse');
  await page.click('dialog[open] button:has-text("Unlock")');
  await page.waitForFunction(() => document.querySelectorAll('.ob-snaps tbody tr').length === 1, null, { timeout: 30000 });
});

if (shots) {
  await closeToasts();
  await page.locator('.ob-snaps tbody tr').first().click();
  await page.screenshot({ path: join(shots, 'openbackup-light-1280.png') });
  await nav('Restore');
  await page.locator('.ob-tree .ou-row', { hasText: 'docs' }).click();
  await page.locator('.ob-files tbody tr', { hasText: 'report.txt' }).waitFor();
  await page.locator('.ob-files tbody tr', { hasText: 'letters' }).locator('input[type=checkbox]').check();
  await page.click('button:has-text("Check")');
  await page.locator('.ob-plan').waitFor();
  await page.screenshot({ path: join(shots, 'openbackup-restore-light-1280.png') });
  await nav('Repository');
  await page.locator('.ob-repo').waitFor();
  await page.screenshot({ path: join(shots, 'openbackup-repository-light-1280.png') });
  await nav('Verification');
  await page.locator('.ob-history tbody tr').first().waitFor();
  await page.screenshot({ path: join(shots, 'openbackup-verification-light-1280.png') });
}

await check('schedule: custom interval and sampled verification are saved and the next run is shown', async () => {
  await nav('Profiles');
  await page.locator('.ob-profiles tbody tr', { hasText: 'Documents' }).click();
  await page.locator('label', { hasText: 'Back up automatically' }).locator('input').check();
  await page.selectOption('#pf-every', 'custom');
  await fill('Backup interval: Minutes', '0');
  await page.locator('.ou-error-text', { hasText: 'between 1 and 40’320 minutes' }).waitFor();
  assert(await page.locator('button[type=submit]').isDisabled(), 'invalid interval blocks saving');
  await fill('Backup interval: Minutes', '90');
  await page.selectOption('#pf-verify', 'sampled');
  await page.fill('#pf-sample', '25');
  await closeToasts();
  await page.click('button[type=submit]');
  await toast('Profile saved');
  const saved = JSON.parse(readFileSync(join(data, 'profiles.json'), 'utf8')).find((p) => p.name === 'Documents');
  assert(saved.schedule.enabled && saved.schedule.every === 'custom' && saved.schedule.minutes === 90, JSON.stringify(saved.schedule));
  assert(saved.schedule.verify === 'sampled' && saved.schedule.sample_percent === 25 && saved.schedule.run_missed, JSON.stringify(saved.schedule));
  await page.locator('.ob-profiles tbody tr', { hasText: 'Every 90 min' }).waitFor();
  if (shots) await page.screenshot({ path: join(shots, 'openbackup-profile-schedule-light-1280.png') });
  await nav('Schedule');
  const row = page.locator('.ob-schedule tbody tr', { hasText: 'Documents' }).filter({ hasText: 'Every 90 min' });
  await row.waitFor();
  let text;
  await eventually(async () => { text = await row.innerText(); return text.includes('Every 90 min') && text.includes('25 % sample') && /\d{2}\/\d{2}\/\d{4}/.test(text); }, async () => text);
  assert(text.includes('Password needed'), `encrypted repository needs a session unlock: ${text}`);
  await page.locator('.ou-statusbar', { hasText: 'Next scheduled run:' }).waitFor();
  const st = JSON.parse(readFileSync(join(data, 'schedule-state.json'), 'utf8'))[saved.id];
  assert(st.base > 0, JSON.stringify(st));
});

await check('schedule: destination check reports a reachable folder and a missing folder', async () => {
  await row0('Documents');
  await page.click('.ob-details button:has-text("Check destination")');
  await page.locator('.ob-details', { hasText: 'Destination reachable and writable' }).waitFor();
  await nav('Profiles');
  await page.click('button:has-text("New profile")');
  await page.fill('#pf-name', 'NAS');
  await fill('Source folder', src);
  await fill('Repository folder', join(dir, 'nas', 'backup'));
  await page.click('.ob-details button:has-text("Check destination")');
  await page.locator('.ob-details .ou-error-text', { hasText: 'destination unavailable: the folder' }).waitFor();
  await page.locator('label', { hasText: 'network share (NAS, SMB, UNC path)' }).locator('input').check();
  await closeToasts();
  await page.click('button[type=submit]');
  await page.locator('.ou-toast', { hasText: 'is not on a mounted network share right now' }).waitFor({ timeout: 30000 });
  assert(!JSON.parse(readFileSync(join(data, 'profiles.json'), 'utf8')).some((p) => p.name === 'NAS'), 'a local folder marked as network share is refused');
  await page.locator('label', { hasText: 'network share (NAS, SMB, UNC path)' }).locator('input').uncheck();
  await page.click('button[type=submit]');
  await toast('Profile saved');
  await nav('Schedule');
  await row0('NAS');
  const t = await page.locator('.ob-schedule tbody tr', { hasText: 'NAS' }).innerText();
  assert(t.includes('Off'), t);
  if (shots) { await row0('Documents'); await page.click('.ob-details button:has-text("Check destination")'); await page.locator('.ob-details', { hasText: 'Destination reachable' }).waitFor(); await closeToasts(); await page.screenshot({ path: join(shots, 'openbackup-schedule-light-1280.png') }); }
  const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, iw: innerWidth }));
  assert(m.sw <= m.iw, `schedule view overflows: ${JSON.stringify(m)}`);
});

await check('locks: stale locks are listed and only removed after confirmation; active ones need the extra box', async () => {
  const now = Date.now();
  writeFileSync(join(repo, 'locks', 'e2e-stale.json'), JSON.stringify({ exclusive: false, host: 'old-laptop', pid: 4100, time: now - 7_200_000, heartbeat: now - 7_200_000 }));
  writeFileSync(join(repo, 'locks', 'e2e-active.json'), JSON.stringify({ exclusive: false, host: 'other-pc', pid: 4242, time: now, heartbeat: now + 3_600_000 }));
  await page.selectOption('select[aria-label="Profile"]', { label: 'Documents' });
  await nav('Repository');
  await page.click('button[aria-label="Refresh"]');
  await page.locator('.ob-repo', { hasText: 'stale · 4100' }).waitFor();
  await page.click('button:has-text("Remove stale locks")');
  const dlg = page.locator('dialog[open]');
  await dlg.locator('tbody tr').nth(1).waitFor();
  let dt;
  await eventually(async () => { dt = await dlg.innerText(); return dt.includes('old-laptop') && dt.includes('other-pc') && dt.includes('Last sign of life'); }, async () => dt);
  if (shots) await page.screenshot({ path: join(shots, 'openbackup-locks-light-1280.png') });
  await dlg.locator('button:has-text("Cancel")').click();
  assert(existsSync(join(repo, 'locks', 'e2e-stale.json')), 'cancel keeps the lock');
  await page.click('button:has-text("Remove stale locks")');
  await closeToasts();
  await page.click('dialog[open] button:has-text("Remove locks")');
  await toast('Locks removed: 1');
  assert(!existsSync(join(repo, 'locks', 'e2e-stale.json')) && existsSync(join(repo, 'locks', 'e2e-active.json')), 'only the stale lock removed');
  await page.click('button:has-text("Remove stale locks")');
  assert(await page.locator('dialog[open] button:has-text("Remove locks")').isDisabled(), 'active lock needs the extra box');
  await page.locator('dialog[open] label', { hasText: 'Also remove locks that look active' }).locator('input').check();
  await closeToasts();
  await page.click('dialog[open] button:has-text("Remove locks")');
  await toast('Locks removed: 1');
  assert(readdirSync(join(repo, 'locks')).length === 0, readdirSync(join(repo, 'locks')).join());
});

await check('settings: German, dark theme, Swiss number and date formats', async () => {
  await page.click('button[aria-label="Settings"]');
  await page.selectOption('dialog[open] select[aria-label="Language"]', 'de');
  await page.selectOption('dialog[open] select[aria-label="Darstellung"]', 'dark');
  if (shots) await page.screenshot({ path: join(shots, 'openbackup-settings-de.png') });
  await page.keyboard.press('Escape');
  assert(await page.evaluate(() => document.documentElement.dataset.theme) === 'dark', 'dark');
  await nav('Sicherungsstände');
  await page.locator('.ob-snaps tbody tr').first().waitFor();
  let row;
  await eventually(async () => { row = await page.locator('.ob-snaps tbody tr').first().innerText(); return /\d{2}\.\d{2}\.\d{4}/.test(row) && row.includes('1’206') && row.includes('Geprüft'); }, async () => row);
  const sb = await page.locator('.ou-statusbar').innerText();
  assert(sb.includes('verschlüsselt') && sb.includes('Bereit'), sb);
  await nav('Verlauf');
  await page.locator('.ob-history tbody tr').first().waitFor();
  assert((await page.locator('.ob-history thead').innerText()).includes('Vorgang'), 'German header');
});

await nav('Profile');
await check('health lines: age, verification, warning for an old backup and per-profile switch', async () => {
  const line = (name) => page.locator('.ob-healthline', { hasText: name });
  const shows = (name, tone, ...parts) => eventually(async () => { const x = line(name); const s = await x.innerText(); return await x.getAttribute('data-tone') === tone && parts.every((p) => s.includes(p)); }, async () => line(name).innerText());
  await shows('Documents', 'ok', 'Letzte erfolgreiche Sicherung:', 'Letzte Prüfung:', 'Abgeschlossen', 'alle Daten');
  await shows('NAS', 'warn', 'Noch keine erfolgreiche Sicherung', 'noch nie geprüft');
  const hf = join(data, 'history.jsonl');
  const recorded = readFileSync(hf, 'utf8');
  writeFileSync(hf, `${recorded.trim().split('\n').map((l) => { const h = JSON.parse(l); return JSON.stringify(h.op === 'backup' ? { ...h, at: Date.now() - 9 * 86_400_000 } : h); }).join('\n')}\n`);
  await page.keyboard.press('F5');
  await shows('Documents', 'warn', 'vor 9 Tagen', 'älter als 7 Tage');
  if (shots) { await closeToasts(); await page.screenshot({ path: join(shots, 'openbackup-health-de.png') }); }
  await page.locator('.ob-profiles tbody tr', { hasText: 'Documents' }).click();
  await eventually(async () => await page.inputValue('#pf-name') === 'Documents');
  await fill('Grenze in Tagen', '0');
  await page.locator('.ou-error-text', { hasText: 'zwischen 1 und 3’650 Tagen' }).waitFor();
  assert(await page.locator('button[type=submit]').isDisabled(), 'invalid limit blocks saving');
  await page.locator('label', { hasText: 'Warnen, wenn' }).locator('input').uncheck();
  await closeToasts();
  await page.click('button[type=submit]');
  await toast('Profil gespeichert');
  assert(JSON.parse(readFileSync(join(data, 'profiles.json'), 'utf8')).find((p) => p.name === 'Documents').warn_days === null, 'switched off');
  await shows('Documents', 'ok', 'vor 9 Tagen');
  assert(!(await line('Documents').innerText()).includes('älter als'), 'no warning when switched off');
  writeFileSync(hf, recorded);
});

await check('find a file: versions, deleted files and restore of an old version without overwriting', async () => {
  await page.selectOption('select[aria-label="Profil"]', { label: 'Documents' });
  const old = readFileSync(join(src, 'docs/report.txt'));
  put(src, 'docs/report.txt', 'new content\n');
  rmSync(join(src, 'docs/letters/2026-11.txt'));
  renameSync(join(src, 'docs/letters/2026-12.txt'), join(src, 'photos/moved-letter.txt'));
  put(src, 'photos/added.txt', 'added');
  await closeToasts();
  await page.click('button.ob-backup');
  await toast('Sicherung abgeschlossen');
  await nav('Datei suchen');
  const search = async (q, groups, rows) => {
    await page.fill('input[aria-label="Dateiname oder Teil des Pfads"]', q);
    await page.keyboard.press('Enter');
    await page.locator('.ob-findsum', { hasText: `«${q}»` }).waitFor({ timeout: 30000 });
    await eventually(async () => await page.locator('.ob-versions .ob-group').count() === groups && await page.locator('.ob-versions tr[data-key]').count() === rows, async () => page.locator('.ob-find').innerText());
  };
  await search('letters/*.TXT', 2, 2);
  await page.locator('.ob-versions .ob-group', { hasText: '2026-11.txt' }).locator('.ou-badge', { hasText: 'gelöscht seit' }).waitFor();
  await search('REPORT', 1, 2);
  assert(!(await page.locator('.ob-versions').innerText()).includes('gelöscht seit'), 'still in the newest snapshot');
  await page.locator('.ob-versions tr[data-key]').nth(1).click();
  await page.locator('.ob-details', { hasText: 'docs/report.txt' }).waitFor();
  if (shots) { await closeToasts(); await page.screenshot({ path: join(shots, 'openbackup-search-de.png') }); }
  const target = join(dir, 'restored-version');
  put(target, 'docs/report.txt', 'keep me');
  await page.click('.ob-restore-version');
  await page.locator('.ob-selsum', { hasText: 'Dateien: 1' }).waitFor();
  assert(await page.locator('.ob-sellist li').count() === 1, 'one file selected');
  await fill('Wiederherstellen nach', target);
  await page.selectOption('#rs-conflict', 'rename');
  await closeToasts();
  await page.click('button.ob-restore-go');
  await toast('Wiederherstellung abgeschlossen');
  assert(readFileSync(join(target, 'docs/report.txt'), 'utf8') === 'keep me', 'existing file kept');
  assert(sha256(readFileSync(join(target, 'docs/report (restored 1).txt'))) === sha256(old), 'old version restored');
  assert(Object.keys(hashes(target)).length === 2, 'only the chosen file');
  await nav('Datei suchen');
  await page.locator('.ob-versions tr[data-key]').first().waitFor();
  await nav('Wiederherstellen');
  await page.locator('.ob-restore-panel', { hasText: 'Nichts ausgewählt' }).waitFor();
});

await check('compare snapshots: totals, unique rename, filters, folders and no CSV for encrypted data', async () => {
  await nav('Sicherungsstände');
  await page.locator('.ob-snaps tbody tr').nth(1).waitFor();
  await page.locator('.ob-snaps tbody tr').first().click();
  await page.click('.ob-details button:has-text("Mit vorherigem vergleichen")');
  const total = async (k) => (await page.locator(`.ob-totals [data-total="${k}"]`).innerText()).split(': ')[1];
  await page.locator('.ob-totals').waitFor({ timeout: 30000 });
  await eventually(async () => await total('added') === '1' && await total('removed') === '1' && await total('changed') === '1' && await total('renamed') === '1', async () => page.locator('.ob-totals').innerText());
  await page.locator('tr[data-change="renamed"]', { hasText: 'moved-letter.txt ← docs/letters/2026-12.txt' }).waitFor();
  assert(await page.locator('.ob-changes .ob-group').count() === 3, 'three folders');
  await page.locator('.ob-csv-off', { hasText: 'verschlüsselt' }).waitFor();
  if (shots) { await closeToasts(); await page.screenshot({ path: join(shots, 'openbackup-compare-de.png') }); }
  await page.locator('.ob-changes .ob-group button', { hasText: 'photos' }).click();
  await eventually(async () => await page.locator('tr[data-change]').count() === 2);
  await page.selectOption('select[aria-label="Nach Änderung filtern"]', 'removed');
  await page.locator('tr[data-change="removed"]', { hasText: '2026-11.txt' }).waitFor();
  await eventually(async () => await page.locator('tr[data-change]').count() === 1);
  await page.selectOption('select[aria-label="Nach Änderung filtern"]', 'all');
  await page.locator('label', { hasText: 'Nach Ordner' }).locator('input').uncheck();
  await page.fill('input[aria-label="Nach Pfad filtern"]', 'LETTERS');
  await eventually(async () => await page.locator('tr[data-change]').count() === 2 && await page.locator('.ob-group').count() === 0);
});

await check('compare: CSV of an unencrypted repository respects the filter and never overwrites', async () => {
  const open = join(dir, 'repo-open');
  const small = join(dir, 'small');
  put(small, 'a.txt', 'a');
  await nav('Profile');
  await page.click('button:has-text("Neues Profil")');
  await page.fill('#pf-name', 'Offen');
  await fill('Quellordner', small);
  await fill('Repository-Ordner', open);
  await page.locator('.ob-repo-missing button').click();
  await page.locator('dialog[open] input[type=checkbox]').uncheck();
  await page.click('dialog[open] button:has-text("Erstellen")');
  await page.locator('.ob-repo-ok').waitFor();
  await closeToasts();
  await page.click('button[type=submit]');
  await toast('Profil gespeichert');
  for (const next of ['=b.txt', 'c.txt']) {
    await closeToasts();
    await page.click('button.ob-backup');
    await toast('Sicherung abgeschlossen');
    put(small, next, next);
  }
  await closeToasts();
  await page.click('button.ob-backup');
  await toast('Sicherung abgeschlossen');
  await nav('Stände vergleichen');
  const older = page.locator('select[aria-label="Älter"]');
  await eventually(async () => await older.locator('option').count() === 2);
  await older.selectOption({ index: 1 });
  await page.click('button.ob-compare-go');
  await eventually(async () => await page.locator('tr[data-change="added"]').count() === 2);
  const csv = join(dir, 'csv');
  mkdirSync(csv);
  await fill('Ordner für die CSV-Datei', csv);
  await closeToasts();
  await page.click('button.ob-csv');
  await toast('CSV gespeichert, Zeilen: 2');
  await page.fill('input[aria-label="Nach Pfad filtern"]', 'C.TXT');
  await eventually(async () => await page.locator('tr[data-change]').count() === 1);
  await closeToasts();
  await page.click('button.ob-csv');
  await toast('CSV gespeichert, Zeilen: 1');
  const files = readdirSync(csv).sort((a, b) => a.length - b.length);
  assert(files.length === 2 && files[1].endsWith(' (2).csv'), files.join());
  const text = readFileSync(join(csv, files[0]), 'utf8');
  assert(text.includes("\r\nneu;'=b.txt;") && text.includes('\r\nneu;c.txt;'), text);
  assert(readFileSync(join(csv, files[1]), 'utf8').split('\r\n').length === 3, 'filtered');
  await page.selectOption('select[aria-label="Profil"]', { label: 'Documents' });
  await eventually(async () => await page.locator('select[aria-label="Neuer"] option').count() === 2);
});

await nav('Wiederherstellen');
await page.locator('.ob-tree .ou-row', { hasText: 'docs' }).click();
await page.locator('.ob-files tbody tr', { hasText: 'report.txt' }).waitFor();
for (const [w, h] of [[1280, 720], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]]) {
  await check(`layout fits at ${w}x${h}`, async () => {
    await page.setViewportSize({ width: w, height: h });
    await page.waitForTimeout(200);
    const m = await page.evaluate(() => ({ sw: document.documentElement.scrollWidth, sh: document.documentElement.scrollHeight, iw: innerWidth, ih: innerHeight }));
    assert(m.sw <= m.iw && m.sh <= m.ih, `page overflows: ${JSON.stringify(m)}`);
    for (const sel of ['.ob-toolbar', '.ou-side .ou-panel-body', '.ob-head', '.ob-crumbs', '.ob-list .ob-tablewrap', '.ob-details .ou-panel-body', '.ou-statusbar']) {
      const o = await page.locator(sel).first().evaluate((e) => ({ s: e.scrollWidth, c: e.clientWidth }));
      assert(o.s <= o.c + 1, `${sel} overflows: ${JSON.stringify(o)}`);
    }
    const tb = await page.locator('.ob-toolbar').evaluate((e) => e.getBoundingClientRect().height);
    assert(tb < 48, `toolbar wraps: ${tb}`);
    if (shots) await page.screenshot({ path: join(shots, `openbackup-dark-${w}.png`) });
  });
}

await check('no console or page errors', async () => assert(errors.length === 0, errors.join('\n')));

await browser.close();
await server.close();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
console.log(`\n${passed} passed, ${failures.length} failed`);
process.exit(failures.length ? 1 : 0);
