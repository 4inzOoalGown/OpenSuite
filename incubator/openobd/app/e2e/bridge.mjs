import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';

const BIN = process.env.OPENOBD_BIN;
const DATA = process.env.OPENOBD_BRIDGE_DATA;
const desktopOnly = JSON.stringify({ code: 'desktop_only', message: 'Only available in the desktop app', params: {} });
let child = null;
let next = 1;
const waiting = new Map();

function start() {
  child = spawn(BIN, ['--data', DATA, 'ipc-serve'], { stdio: ['pipe', 'pipe', 'inherit'] });
  createInterface({ input: child.stdout }).on('line', (l) => {
    const r = JSON.parse(l);
    const w = waiting.get(r.id);
    if (!w) return;
    waiting.delete(r.id);
    if ('err' in r) w.reject(new Error(r.err));
    else w.resolve(r.ok);
  });
  child.on('exit', () => {
    for (const w of waiting.values()) w.reject(new Error('openobd ipc-serve exited'));
    waiting.clear();
    child = null;
  });
}

export function handle(cmd, args) {
  if (cmd === 'pick_folder') return Promise.reject(new Error(desktopOnly));
  if (cmd !== 'call') return Promise.reject(new Error(`unknown bridge command ${cmd}`));
  if (!child) start();
  const id = next++;
  return new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    child.stdin.write(`${JSON.stringify({ id, cmd: String(args.cmd), args: args.args ?? {} })}\n`);
  });
}

export function close() {
  if (child) child.stdin.end();
}
