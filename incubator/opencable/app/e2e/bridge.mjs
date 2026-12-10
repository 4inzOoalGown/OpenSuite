import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';

const BIN = process.env.OPENCABLE_BIN;
const DATA = process.env.OPENCABLE_BRIDGE_DATA;
const desktopOnly = JSON.stringify({ code: 'desktop_only', message: 'Only available in the desktop app', params: {} });
let child = null;
let next = 1;
const waiting = new Map();

function server() {
  if (child) return child;
  child = spawn(BIN, ['--data', DATA, 'serve'], { stdio: ['pipe', 'pipe', 'inherit'] });
  createInterface({ input: child.stdout }).on('line', (line) => {
    let r;
    try { r = JSON.parse(line); } catch { return; }
    const w = waiting.get(r.id);
    if (!w) return;
    waiting.delete(r.id);
    if ('err' in r) w.reject(new Error(r.err));
    else w.resolve(r.ok);
  });
  child.on('exit', (code) => {
    for (const w of waiting.values()) w.reject(new Error(`opencable serve exited with ${code}`));
    waiting.clear();
    child = null;
  });
  return child;
}

export function stop() {
  if (child) child.kill();
}

export function handle(cmd, args) {
  if (cmd === 'pick_file' || cmd === 'pick_save') return Promise.reject(new Error(desktopOnly));
  if (cmd !== 'call') return Promise.reject(new Error(`unknown bridge command ${cmd}`));
  const id = next++;
  return new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    server().stdin.write(`${JSON.stringify({ id, cmd: String(args.cmd), args: args.args ?? {} })}\n`);
  });
}
