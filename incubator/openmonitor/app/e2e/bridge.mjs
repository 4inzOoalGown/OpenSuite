import { spawn } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const BIN = process.env.OPENMONITOR_BIN;
const DATA = process.env.OPENMONITOR_BRIDGE_DATA || mkdtempSync(join(tmpdir(), 'openmonitor-bridge-'));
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
    for (const p of pending.values()) p.reject(new Error('openmonitor serve exited'));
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
  if (cmd === 'save_csv') return Promise.reject(new Error('Only available in the desktop app'));
  const c = ensure();
  const id = ++seq;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    c.stdin.write(JSON.stringify({ id, cmd, args: args ?? {} }) + '\n');
  });
}
