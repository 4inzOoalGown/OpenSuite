import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';

const BIN = process.env.OPENVAULT_BIN;
const VAULT = process.env.OPENVAULT_BRIDGE_VAULT;
const desktopOnly = JSON.stringify({ code: 'desktop_only', message: 'Only available in the desktop app', params: {} });

let child = null;
let seq = 0;
const waiting = new Map();

function server() {
  if (child) return child;
  child = spawn(BIN, ['--vault', VAULT, 'ipc-serve'], { stdio: ['pipe', 'pipe', 'inherit'], env: { ...process.env, OPENVAULT_TEST_MODE: '1' } });
  createInterface({ input: child.stdout }).on('line', (line) => {
    const r = JSON.parse(line);
    const w = waiting.get(r.id);
    if (!w) return;
    waiting.delete(r.id);
    if ('err' in r) w.reject(new Error(r.err));
    else w.resolve(r.ok);
  });
  child.on('exit', () => { child = null; for (const w of waiting.values()) w.reject(new Error('openvault ipc-serve exited')); waiting.clear(); });
  return child;
}

export function stop() {
  if (child) child.kill();
}

export function handle(cmd, args) {
  if (cmd === 'pick_file' || cmd === 'save_file') return Promise.reject(new Error(desktopOnly));
  if (cmd !== 'call') return Promise.reject(new Error(`unknown bridge command ${cmd}`));
  const c = server();
  const id = ++seq;
  return new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    c.stdin.write(JSON.stringify({ id, cmd: String(args.cmd), args: args.args ?? {} }) + '\n');
  });
}
