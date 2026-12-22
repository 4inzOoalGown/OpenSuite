import { spawn, spawnSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

if (process.platform !== 'linux') throw new Error('reads /proc; Linux only');
const here = fileURLToPath(new URL('.', import.meta.url));
const exe = process.env.OPENMONITOR_APP ?? resolve(here, '../../target/release/openmonitor-app');
if (!existsSync(exe)) throw new Error(`build the desktop app first (npx tauri build --no-bundle), missing ${exe}`);
const seconds = Number(process.env.PERF_SECONDS ?? 60);
const python = process.env.PYTHON ?? 'python3';
const display = ':97';

const stat = (pid) => {
  try {
    const s = readFileSync(`/proc/${pid}/stat`, 'utf8');
    const f = s.slice(s.lastIndexOf(')') + 2).split(' ');
    return { ppid: Number(f[1]), ticks: Number(f[11]) + Number(f[12]) };
  } catch { return null; }
};
const kb = (pid, file, key) => {
  try { return Number(readFileSync(`/proc/${pid}/${file}`, 'utf8').match(new RegExp(`^${key}:\\s+(\\d+)`, 'm'))[1]); } catch { return 0; }
};
const name = (pid) => { try { return readFileSync(`/proc/${pid}/comm`, 'utf8').trim(); } catch { return '?'; } };
const tree = (root) => {
  const kids = new Map();
  for (const p of readdirSync('/proc').filter((d) => /^\d+$/.test(d)).map(Number)) {
    const s = stat(p);
    if (s) kids.set(s.ppid, [...(kids.get(s.ppid) ?? []), p]);
  }
  const out = [];
  const walk = (p) => { out.push(p); for (const c of kids.get(p) ?? []) walk(c); };
  walk(root);
  return out;
};
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

const xvfb = spawn('Xvfb', [display, '-screen', '0', '1920x1080x24', '-nolisten', 'tcp'], { stdio: 'ignore' });
await wait(1500);
const env = { ...process.env, DISPLAY: display };
const app = spawn(exe, [], { stdio: 'ignore', env });
await wait(10000);

async function phase(label) {
  const t0 = Date.now();
  const before = tree(app.pid);
  const ticks0 = before.reduce((n, p) => n + (stat(p)?.ticks ?? 0), 0);
  await wait(seconds * 1000);
  const procs = tree(app.pid);
  const ticks = procs.reduce((n, p) => n + (stat(p)?.ticks ?? 0), 0) - ticks0;
  const wall = (Date.now() - t0) / 1000;
  let rss = 0;
  let pss = 0;
  console.log(`${label}, ${wall.toFixed(0)} s`);
  for (const p of procs) {
    const r = kb(p, 'status', 'VmRSS');
    const s = kb(p, 'smaps_rollup', 'Pss');
    rss += r;
    pss += s;
    console.log(`  ${String(p).padStart(7)} ${name(p).padEnd(16)} RSS ${(r / 1024).toFixed(1).padStart(7)} MB  PSS ${(s / 1024).toFixed(1).padStart(7)} MB`);
  }
  console.log(`  total                    RSS ${(rss / 1024).toFixed(1).padStart(7)} MB  PSS ${(pss / 1024).toFixed(1).padStart(7)} MB`);
  console.log(`  CPU of these processes   ${(ticks / wall).toFixed(2)} % of one core (100 Hz clock ticks)`);
}

console.log(`desktop app ${exe}`);
console.log('Xvfb 1920x1080, no window manager, default settings (overview, 1 s interval)');
if (process.env.SHOT) spawnSync('import', ['-window', 'root', process.env.SHOT], { env });
await phase('window shown');
const hide = spawnSync(python, ['-c', `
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
`], { env, encoding: 'utf8' });
if (hide.status === 0 && Number(hide.stdout.trim()) > 0) await phase('window hidden (unmapped through Xlib)');
else console.log(`window hidden: not measured (${(hide.stderr || hide.stdout || 'no window').trim().split('\n').pop()})`);
for (const p of tree(app.pid).reverse()) { try { process.kill(p, 'SIGTERM'); } catch { /* gone */ } }
xvfb.kill();
