import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';

const BIN = process.env.OPENMESH3D_BIN;
const DATA = process.env.OPENMESH3D_BRIDGE_DATA;
const desktopOnly = JSON.stringify({ code: 'desktop_only', message: 'Only available in the desktop app', params: {} });

let child = null;
let lines = null;
const waiting = [];
let chain = Promise.resolve();

function start() {
  child = spawn(BIN, ['--data', DATA, 'ipc-serve'], { stdio: ['pipe', 'pipe', 'inherit'] });
  lines = createInterface({ input: child.stdout });
  lines.on('line', (l) => waiting.shift()?.resolve(l));
  child.on('exit', (code) => {
    child = null;
    for (const w of waiting.splice(0)) w.reject(new Error(`openmesh3d ipc-serve exited with ${code}`));
  });
}

function send(cmd, args) {
  const run = () => new Promise((resolve, reject) => {
    if (!child) start();
    waiting.push({ resolve, reject });
    child.stdin.write(`${JSON.stringify({ cmd, args: args ?? {} })}\n`);
  });
  const p = chain.then(run, run);
  chain = p.catch(() => {});
  return p.then((l) => JSON.parse(l));
}

const errText = (e) => (typeof e === 'string' ? e : JSON.stringify(e));

export async function handle(path, args) {
  if (path === 'pick_file') return { err: desktopOnly };
  if (path === 'call') {
    const r = await send(String(args.cmd), args.args);
    return 'err' in r ? { err: errText(r.err) } : { ok: r.ok ?? null };
  }
  if (path.startsWith('binary/')) {
    const r = await send(path.slice(7), args);
    if ('err' in r) return { err: errText(r.err) };
    return { bytes: Buffer.from(r.ok.b64, 'base64') };
  }
  return { err: `unknown bridge command ${path}` };
}

export function stop() {
  child?.stdin.end();
}
