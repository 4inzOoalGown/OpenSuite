import { mkdtempSync, existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { hashes, makeSource, put } from './fixture.mjs';
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession, screenGrab, harness } = await import(new URL(existsSync(join(here, '../../vendor/openui')) ? '../../vendor/openui/tools/webdriver.mjs' : '../../../openui/tools/webdriver.mjs', import.meta.url));
const appBin = process.env.NATIVE_APP ?? process.env.OPENBACKUP_APP ?? resolve(here, '../../target/debug/openbackup-app' + (process.platform === 'win32' ? '.exe' : ''));
if (!existsSync(appBin)) throw new Error(`missing ${appBin}: run "npx tauri build --debug --no-bundle"`);
const shots = process.env.SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
const { check, assert, done } = harness();

const dir = mkdtempSync(join(tmpdir(), 'openbackup-native-'));
const src = makeSource(join(dir, 'src'), { small: 300 });
const repo = join(dir, 'repo');
const out = join(dir, 'restored');
const data = process.env.OPENBACKUP_DATA ?? join(dir, 'data');
const TAB = '';
const PW = 'native test password';

const driver = await startDriver({ port: 4500, env: { OPENBACKUP_DATA: data, OPENBACKUP_SCHEDULER_TICK_MS: '1000' } });
const s = await openSession(driver, appBin);
const diag = () => s.exec("return JSON.stringify({ msgs: [...document.querySelectorAll('.ou-toast, [role=alert], .ou-error, [class*=summary], [class*=error], .ob-plan')].map((e) => e.innerText.slice(0, 300)), inputs: [...document.querySelectorAll('input')].filter((i) => i.value).map((i) => `${i.getAttribute('aria-label') ?? i.id}=${i.value}`) })").catch((e) => String(e));
const waitFor = async (script, timeout = 60000) => {
  const end = Date.now() + timeout;
  while (!(await s.exec(script))) {
    if (Date.now() > end) { console.log(`     ui: ${await diag()}`); throw new Error(`timed out: ${script}`); }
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
const pasteValue = (css, value) => s.exec(`const e = document.querySelector(${JSON.stringify(css)}); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(e, ${JSON.stringify(value)}); e.dispatchEvent(new Event('input', { bubbles: true })); return e.value`);
const typeChecked = async (css, value) => {
  for (let i = 1; ; i++) {
    const e = await s.find(css);
    await e.clear();
    await pasteValue(css, '');
    await e.type(`${value}${TAB}`);
    const got = await s.exec(`return document.querySelector(${JSON.stringify(css)}).value`);
    if (got === value) return;
    console.log(`     typing into ${css} gave ${JSON.stringify(got)} (attempt ${i})`);
    if (i === 2) {
      const pasted = await pasteValue(css, value);
      if (pasted !== value) throw new Error(`could not enter ${JSON.stringify(value)} into ${css}`);
      await new Promise((r) => setTimeout(r, 200));
      await s.exec(`const e = document.querySelector(${JSON.stringify(css)}); e.focus(); e.blur(); return null`);
      console.log(`     entered the value as a paste (input event) instead`);
      return;
    }
  }
};
const closeToasts = () => s.exec("document.querySelectorAll('.ou-toast button').forEach((b) => b.click()); return null");
const submit = async () => { await closeToasts(); await new Promise((r) => setTimeout(r, 300)); await (await s.find('button[type=submit]')).click(); };
const nav = async (name) => (await s.findText('nav button', name)).click();
const lastReport = () => {
  const last = JSON.parse(readFileSync(join(data, 'history.jsonl'), 'utf8').trim().split('\n').pop());
  const r = JSON.parse(readFileSync(join(data, 'reports', `${last.id}.json`), 'utf8'));
  r.s = Object.fromEntries(r.stats.map((x) => [x.key, x.value]));
  return r;
};
const runs = () => (existsSync(join(data, 'history.jsonl')) ? readFileSync(join(data, 'history.jsonl'), 'utf8').trim().split('\n').length : 0);
const untilRuns = async (n) => {
  const end = Date.now() + 120000;
  while (runs() < n) {
    if (Date.now() > end) { console.log(`     ui: ${await diag()}`); throw new Error(`expected ${n} history entries, have ${runs()}`); }
    await new Promise((r) => setTimeout(r, 200));
  }
  await waitFor("return !document.querySelector('.ob-progress')");
};

await check('native window starts with Tauri IPC and no profiles', async () => {
  await s.find('.ob-app', 20000);
  await s.exec('window.__reloading = 1; localStorage.clear(); setTimeout(() => location.reload(), 0); return null');
  await waitForReload();
  await s.find('#pf-name', 20000);
  assert(await s.exec('return !!window.__TAURI_INTERNALS__'), 'Tauri IPC is present');
  assert((await text('.ou-statusbar')).includes('Repository: not chosen'), await text('.ou-statusbar'));
  console.log(`     webview: ${await s.exec('return navigator.userAgent')}`);
});

await check('profile and encrypted repository are created through the native commands', async () => {
  await (await s.find('#pf-name')).type('Native');
  await typeChecked('input[aria-label="Source folder"]', src);
  await typeChecked('input[aria-label="Repository folder"]', repo);
  await s.find('.ob-repo-missing', 20000);
  await (await s.findText('button', 'Create repository')).click();
  await (await s.find('dialog[open] input[aria-label="Password"]')).type(PW);
  await (await s.find('dialog[open] input[aria-label="Repeat the password"]')).type(PW);
  await (await s.findText('dialog[open] button', 'Create')).click();
  await s.find('.ob-repo-ok', 60000);
  await submit();
  await waitFor("return document.querySelectorAll('.ob-profiles tbody tr').length === 1");
  const cfg = JSON.parse(readFileSync(join(repo, 'config.json'), 'utf8'));
  assert(cfg.encryption?.kdf === 'argon2id' && cfg.encryption.m_cost === 65536, JSON.stringify(cfg.encryption));
  assert(existsSync(join(data, 'profiles.json')), 'profiles in OPENBACKUP_DATA');
});

await check('first and unchanged second backup through Tauri IPC', async () => {
  await waitFor("return !document.querySelector('button.ob-backup').disabled");
  await (await s.find('button.ob-backup')).click();
  await untilRuns(2);
  const a = lastReport();
  assert(a.op === 'backup' && a.outcome === 'completed' && a.s.files === 306 && a.s.excluded === 1, JSON.stringify(a.s));
  await (await s.find('button.ob-backup')).click();
  await untilRuns(3);
  const b = lastReport();
  assert(b.outcome === 'completed' && b.s.new_bytes === 0 && b.s.files_unchanged === 306, JSON.stringify(b.s));
  await waitFor("return document.querySelector('.ou-statusbar').innerText.includes('Snapshots: 2')");
  console.log(`     first: ${a.s.files} files, ${a.s.new_bytes} new bytes in ${a.duration_ms} ms; second: ${b.s.new_bytes} new bytes in ${b.duration_ms} ms`);
});

await check('verification re-reads every chunk and marks the snapshots', async () => {
  await (await s.findText('.ou-toolbar button', 'Verify')).click();
  await untilRuns(4);
  const v = lastReport();
  assert(v.op === 'verify' && v.outcome === 'completed' && v.s.snapshots_verified === 2 && v.s.chunks_damaged === 0, JSON.stringify(v.s));
  await nav('Snapshots');
  await waitFor("return document.querySelectorAll('.ob-snaps .ou-badge.ou-ok').length === 2");
});

await check('restore of the whole snapshot matches every SHA-256 and leaves no .part files', async () => {
  await nav('Restore');
  await s.find('.ob-tree [role="treeitem"]', 30000);
  await typeChecked('input[aria-label="Restore into"]', out);
  await (await s.find('button.ob-restore-go')).click();
  await untilRuns(5);
  const r = lastReport();
  assert(r.op === 'restore' && r.outcome === 'completed', JSON.stringify(r.s));
  const want = hashes(src);
  delete want['cache/session.tmp'];
  const got = hashes(out);
  assert(Object.keys(got).length === Object.keys(want).length, `${Object.keys(got).length} files`);
  for (const k of Object.keys(want)) assert(got[k] === want[k], k);
  assert(!Object.keys(got).some((k) => k.endsWith('.part')), 'no .part');
});

await check('a second restore keeps a locally changed file (default: skip)', async () => {
  put(out, 'docs/report.txt', 'changed locally');
  await (await s.find('button.ob-restore-go')).click();
  await untilRuns(6);
  const r = lastReport();
  assert(r.outcome === 'warnings' && r.s.skipped_conflicts === 306 && r.s.overwritten === 0, JSON.stringify(r.s));
  assert(readFileSync(join(out, 'docs/report.txt'), 'utf8') === 'changed locally', 'local file kept');
});

await check('the scheduler in the app process runs a due backup with the session key and reports it', async () => {
  await nav('Profiles');
  await s.exec("document.querySelector('.ob-profiles tbody tr')?.click(); return null");
  await s.find('#pf-name', 20000);
  await s.exec("[...document.querySelectorAll('label.ou-check')].find((l) => l.innerText.includes('Back up automatically')).querySelector('input').click(); return null");
  await s.find('#pf-every', 20000);
  await s.exec("const e = document.querySelector('#pf-every'); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(e, 'custom'); e.dispatchEvent(new Event('change', { bubbles: true })); return null");
  await typeChecked('input[aria-label="Backup interval: Minutes"]', '1');
  const before = runs();
  const saved = Date.now();
  await submit();
  await waitFor("return document.querySelector('.ob-profiles tbody tr')?.innerText.includes('Every 1 min')");
  await waitFor("return [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes('Scheduled run started'))", 120000);
  await untilRuns(before + 1);
  const r = lastReport();
  assert(r.op === 'backup' && r.outcome === 'completed' && r.profile === 'Native', JSON.stringify({ op: r.op, outcome: r.outcome, profile: r.profile, error: r.error }));
  await waitFor("return [...document.querySelectorAll('.ou-toast')].some((t) => t.innerText.includes('Scheduled run finished'))", 30000);
  const st = Object.values(JSON.parse(readFileSync(join(data, 'schedule-state.json'), 'utf8')))[0];
  assert(st.last_backup?.outcome === 'completed' && st.last_backup.reason === 'scheduled' && st.destination?.code === 'ok', JSON.stringify(st));
  console.log(`     scheduled backup started ${Math.round((st.last_backup.at - saved) / 1000)} s after saving a 1-minute schedule`);
  await nav('Schedule');
  await waitFor("return document.querySelector('.ob-schedule tbody tr')?.innerText.includes('OK')");
});

if (shots) {
  await nav('Snapshots');
  await s.exec("document.querySelector('.ob-snaps tbody tr')?.click(); return null");
  await new Promise((r) => setTimeout(r, 300));
  await s.screenshot(join(shots, `openbackup-native-${process.platform === 'win32' ? 'windows' : 'linux'}-webdriver.png`));
  if (process.env.DISPLAY && process.platform !== 'win32') screenGrab(join(shots, 'openbackup-native-linux-xvfb.png'));
}
await s.close();
driver.stop();
if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });

process.exit(done() ? 0 : 1);
