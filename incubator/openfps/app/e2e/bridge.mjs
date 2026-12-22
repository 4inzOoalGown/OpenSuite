import { spawn } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const BIN = process.env.OPENFPS_BIN;
const DATA = process.env.OPENFPS_BRIDGE_DATA || mkdtempSync(join(tmpdir(), 'openfps-bridge-'));
const DESKTOP_ONLY = ['pick_file', 'pick_folder', 'overlay_show', 'overlay_hide', 'overlay_state', 'overlay_move'];
let child = null;
let seq = 0;
const pending = new Map();

function ensure() {
  if (child) return child;
  const c = spawn(BIN, ['--data', DATA, 'serve'], { stdio: ['pipe', 'pipe', 'ignore'] });
  let buf = '';
  c.stdout.on('data', (d) => {
    buf += d;
    let i;
    while ((i = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, i);
      buf = buf.slice(i + 1);
      if (!line.trim()) continue;
      const r = JSON.parse(line);
      const p = pending.get(r.id);
      if (!p) continue;
      pending.delete(r.id);
      if ('err' in r) p.reject(new Error(r.err));
      else p.resolve(r.ok);
    }
  });
  c.on('exit', () => {
    for (const p of pending.values()) p.reject(new Error('openfps serve exited'));
    pending.clear();
    if (child === c) child = null;
  });
  child = c;
  return c;
}

export function stopAll() {
  if (child) { child.stdin.end(); child.kill(); child = null; }
}

export function handle(cmd, args) {
  if (DESKTOP_ONLY.includes(cmd)) return Promise.reject(new Error(JSON.stringify({ code: 'desktop_only', message: 'Only available in the desktop app', params: {} })));
  if (cmd !== 'call') return Promise.reject(new Error(`unknown bridge command ${cmd}`));
  const c = ensure();
  const id = ++seq;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    c.stdin.write(JSON.stringify({ id, cmd: String(args.cmd), args: args.args ?? {} }) + '\n');
  });
}
