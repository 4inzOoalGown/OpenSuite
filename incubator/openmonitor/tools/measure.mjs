import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, readdirSync, readlinkSync, realpathSync, statSync } from 'node:fs';
import { cpus, tmpdir, totalmem } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as sleep } from 'node:timers/promises';

if (process.platform !== 'linux') throw new Error('reads /proc; Linux only');
const here = fileURLToPath(new URL('.', import.meta.url));
const { startDriver, openSession } = await import(new URL(existsSync(join(here, '../vendor/openui')) ? '../vendor/openui/tools/webdriver.mjs' : '../../openui/tools/webdriver.mjs', import.meta.url));

const exe = realpathSync(process.env.OPENMONITOR_APP ?? resolve(here, '../target/release/openmonitor-app'));
const marks = (process.env.MEASURE_AT ?? '1,5,10').split(',').map(Number).filter((n) => n > 0);
const hiddenSec = Number(process.env.MEASURE_HIDDEN ?? 120);
const views = (process.env.MEASURE_VIEWS ?? 'overview,processes').split(',');
const display = process.env.MEASURE_DISPLAY ?? ':53';
const port = Number(process.env.WEBDRIVER_PORT ?? 4530);
const python = process.env.PYTHON ?? 'python3';
const extraEnv = Object.fromEntries((process.env.MEASURE_ENV ?? '').split(',').filter(Boolean).map((kv) => [kv.slice(0, kv.indexOf('=')), kv.slice(kv.indexOf('=') + 1)]));
const HZ = Number(spawnSync('getconf', ['CLK_TCK'], { encoding: 'utf8' }).stdout.trim()) || 100;
const btime = Number(readFileSync('/proc/stat', 'utf8').match(/^btime (\d+)/m)[1]);

const read = (p) => { try { return readFileSync(p, 'utf8'); } catch { return ''; } };
const field = (txt, key) => Number(txt.match(new RegExp(`^${key}:\\s+(\\d+)`, 'm'))?.[1] ?? 0);
const stat = (pid) => {
  const s = read(`/proc/${pid}/stat`);
  if (!s) return null;
  const f = s.slice(s.lastIndexOf(')') + 2).split(' ');
  return { ppid: Number(f[1]), ticks: Number(f[11]) + Number(f[12]), start: Number(f[19]) };
};
const comm = (pid) => read(`/proc/${pid}/comm`).trim() || '?';
const pids = () => readdirSync('/proc').filter((d) => /^\d+$/.test(d)).map(Number);
const tree = (root) => {
  const kids = new Map();
  for (const p of pids()) { const s = stat(p); if (s) kids.set(s.ppid, [...(kids.get(s.ppid) ?? []), p]); }
  const out = [];
  const walk = (p) => { out.push(p); for (const c of kids.get(p) ?? []) walk(c); };
  walk(root);
  return out;
};
const findApp = () => pids().find((p) => { try { return readlinkSync(`/proc/${p}/exe`) === exe; } catch { return false; } });
const mem = (pid) => {
  const st = read(`/proc/${pid}/status`);
  const sm = read(`/proc/${pid}/smaps_rollup`);
  return { rss: field(st, 'VmRSS'), hwm: field(st, 'VmHWM'), anon: field(st, 'RssAnon'), file: field(st, 'RssFile'), shmem: field(st, 'RssShmem'), pss: field(sm, 'Pss'), pssAnon: field(sm, 'Pss_Anon') };
};
const mb = (kb) => (kb / 1024).toFixed(1).padStart(7);
const role = (name) => (/^WebKitWebProc/.test(name) ? 'web' : /^WebKitNetwork/.test(name) ? 'network' : /^openmonitor/.test(name) ? 'app' : name);

function snapshot(root) {
  const list = tree(root).map((p) => ({ pid: p, name: comm(p), ticks: stat(p)?.ticks ?? 0, ...mem(p) }));
  return { at: Date.now(), list };
}

function report(label, a, b, extra) {
  const wall = (b.at - a.at) / 1000;
  console.log(`  ${label}${extra ? `  (${extra})` : ''}`);
  const sum = { rss: 0, pss: 0, anon: 0, file: 0, pssAnon: 0 };
  let cpuAll = 0;
  for (const p of b.list) {
    const prev = a.list.find((x) => x.pid === p.pid);
    const cpu = a === b || !prev ? null : ((p.ticks - prev.ticks) / HZ / wall) * 100;
    if (cpu !== null) cpuAll += cpu;
    for (const k of Object.keys(sum)) sum[k] += p[k];
    console.log(`    ${String(p.pid).padStart(7)} ${role(p.name).padEnd(8)} RSS ${mb(p.rss)} MB  PSS ${mb(p.pss)} MB  anon RSS ${mb(p.anon)} MB  file RSS ${mb(p.file)} MB  peak RSS ${mb(p.hwm)} MB  CPU ${cpu === null ? '      –' : `${cpu.toFixed(2).padStart(6)} %`}`);
  }
  console.log(`    total            RSS ${mb(sum.rss)} MB  PSS ${mb(sum.pss)} MB  anon RSS ${mb(sum.anon)} MB  file RSS ${mb(sum.file)} MB${a === b ? '' : `  CPU ${cpuAll.toFixed(2)} % of one core over ${wall.toFixed(0)} s`}`);
  return { label, wall, cpu: a === b ? null : cpuAll, procs: b.list.map(({ pid, name, rss, pss, anon, file, hwm }) => ({ pid, role: role(name), rss, pss, anon, file, hwm })) };
}

function hide() {
  const r = spawnSync(python, ['-c', `
from Xlib import display, X
d = display.Display()
def walk(w):
    n = 0
    for c in w.query_tree().children:
        if (c.get_wm_name() or '') == 'OpenMonitor' and c.get_attributes().map_state == X.IsViewable:
            c.unmap(); n += 1
        n += walk(c)
    return n
print(walk(d.screen().root)); d.sync()
`], { env: { ...process.env, DISPLAY: display }, encoding: 'utf8' });
  return r.status === 0 && Number(r.stdout.trim()) > 0 ? null : (r.stderr || r.stdout || 'no window').trim().split('\n').pop();
}

const waitUntil = async (at) => { while (Date.now() < at) await sleep(Math.min(1000, at - Date.now())); };
const loadavg = () => read('/proc/loadavg').split(' ').slice(0, 3).join(' ');

async function scenario(view) {
  const tmp = mkdtempSync(join(tmpdir(), 'openmonitor-measure-'));
  const env = { DISPLAY: display, OPENMONITOR_DATA: join(tmp, 'data'), XDG_DATA_HOME: join(tmp, 'xdg-data'), XDG_CONFIG_HOME: join(tmp, 'xdg-config'), XDG_CACHE_HOME: join(tmp, 'xdg-cache'), ...extraEnv };
  console.log(`\nscenario: ${view} view, load average before start ${loadavg()}`);
  const driver = await startDriver({ port, env });
  const s = await openSession(driver, exe);
  let pid;
  for (let i = 0; i < 100 && !pid; i++) { pid = findApp(); if (!pid) await sleep(50); }
  if (!pid) throw new Error('app process not found');
  const started = (btime + stat(pid).start / HZ) * 1000;
  const probe = () => s.exec("const b = document.querySelector('.ou-statusbar'); const m = b && b.innerText.match(/([\\d,'’]+) samples/); return { toolbar: !!document.querySelector('.ou-toolbar'), samples: m ? Number(m[1].replace(/\\D/g, '')) : 0 }");
  let rendered = null;
  let ready = null;
  for (const end = Date.now() + 60000; Date.now() < end && ready === null;) {
    const p = await probe().catch(() => ({ toolbar: false, samples: 0 }));
    if (p.toolbar && rendered === null) rendered = Date.now();
    if (p.samples >= 1) ready = Date.now();
    else await sleep(50);
  }
  if (ready === null) throw new Error('UI did not show a sample within 60 s');
  console.log(`  startup: process start → toolbar rendered ${((rendered - started) / 1000).toFixed(2)} s, → first sample shown ${((ready - started) / 1000).toFixed(2)} s (polled every 50 ms through WebDriver)`);
  if (view === 'processes') {
    await (await s.find('nav button[data-view="processes"]')).click();
    await s.find('table[aria-label="Processes"] tbody tr:not(.om-spacer)', 20000);
    console.log(`  process view showing rows ${((Date.now() - started) / 1000).toFixed(2)} s after process start`);
  }
  const dom = async () => s.exec("return document.getElementsByTagName('*').length + ' DOM elements, ' + (document.querySelectorAll('table[aria-label=\"Processes\"] tbody tr:not(.om-spacer)').length) + ' process rows rendered, visibility ' + document.visibilityState").catch((e) => `no answer (${e.message})`);
  const results = [];
  const t0 = snapshot(pid);
  results.push(report('at start', t0, t0, await dom()));
  let prev = t0;
  for (const m of marks) {
    await waitUntil(t0.at + m * 60000);
    const cur = snapshot(pid);
    results.push(report(`after ${m} min`, prev, cur, await dom()));
    prev = cur;
  }
  const rate = (a, b, k) => ((b.list.filter((x) => role(x.name) === 'web').reduce((n, x) => n + x[k], 0) - a.list.filter((x) => role(x.name) === 'web').reduce((n, x) => n + x[k], 0)) / 1024 / ((b.at - a.at) / 60000));
  const tot = (a, b, k) => ((b.list.reduce((n, x) => n + x[k], 0) - a.list.reduce((n, x) => n + x[k], 0)) / 1024 / ((b.at - a.at) / 60000));
  if (marks.length) console.log(`  growth start → ${marks[marks.length - 1]} min: web RSS ${rate(t0, prev, 'rss').toFixed(2)} MB/min, web PSS ${rate(t0, prev, 'pss').toFixed(2)} MB/min, total RSS ${tot(t0, prev, 'rss').toFixed(2)} MB/min, total PSS ${tot(t0, prev, 'pss').toFixed(2)} MB/min`);
  if (hiddenSec > 0) {
    const why = hide();
    if (why) console.log(`  window hidden: not measured (${why})`);
    else {
      const h0 = snapshot(pid);
      await sleep(hiddenSec * 1000);
      const h1 = snapshot(pid);
      results.push(report(`window hidden (unmapped through Xlib) for ${hiddenSec} s`, h0, h1, await dom()));
    }
  }
  await s.close();
  driver.stop();
  for (const p of tree(pid).reverse()) { try { process.kill(p, 'SIGTERM'); } catch { /* gone */ } }
  return { view, startup_s: (ready - started) / 1000, rendered_s: (rendered - started) / 1000, results };
}

const xvfb = spawn('Xvfb', [display, '-screen', '0', '1920x1080x24', '-nolisten', 'tcp'], { stdio: 'ignore' });
for (let i = 0; i < 100 && !existsSync(`/tmp/.X11-unix/X${display.slice(1)}`); i++) await sleep(100);
const st = statSync(exe);
const ua = spawnSync('dpkg-query', ['-W', '-f=${Version}', 'libwebkit2gtk-4.1-0'], { encoding: 'utf8' }).stdout || 'unknown';
console.log(`openmonitor measure, ${new Date().toISOString()}`);
console.log(`app ${exe}, ${(st.size / 1e6).toFixed(1)} MB, built ${st.mtime.toISOString()}`);
console.log(`system: ${cpus()[0]?.model} × ${cpus().length}, ${(totalmem() / 1e9).toFixed(1)} GB RAM, ${read('/proc/version').split(' ').slice(0, 3).join(' ')}, ${read('/etc/os-release').match(/^PRETTY_NAME="?([^"\n]*)/m)?.[1] ?? ''}`);
console.log(`WebKitGTK ${ua}; Xvfb ${display} 1920x1080x24, no window manager, software rendering; driven through tauri-driver/WebKitWebDriver on port ${port}`);
if (Object.keys(extraEnv).length) console.log(`extra environment for the app: ${JSON.stringify(extraEnv)}`);
console.log(`marks ${marks.join(', ')} min after the UI was ready; CPU is utime+stime from /proc/<pid>/stat at ${HZ} Hz, in % of one core; RSS from /proc/<pid>/status, PSS from /proc/<pid>/smaps_rollup`);
const all = [];
try {
  for (const v of views) all.push(await scenario(v));
} finally {
  xvfb.kill();
}
console.log(`\njson ${JSON.stringify(all)}`);
process.exit(0);
