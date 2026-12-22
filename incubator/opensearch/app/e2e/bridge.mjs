import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';

const BIN = process.env.OPENSEARCH_BIN;
const DATA = process.env.OPENSEARCH_BRIDGE_DATA;
let child = null;
let next = 1;
const waiting = new Map();

function server() {
  if (child) return child;
  const c = spawn(BIN, ['--data', DATA, 'serve'], { stdio: ['pipe', 'pipe', 'pipe'] });
  let err = '';
  c.stderr.on('data', (d) => (err = (err + d).slice(-2000)));
  createInterface({ input: c.stdout }).on('line', (line) => {
    let msg;
    try { msg = JSON.parse(line); } catch { return; }
    if (msg.id === undefined || !waiting.has(msg.id)) return;
    const { resolve, reject } = waiting.get(msg.id);
    waiting.delete(msg.id);
    if ('err' in msg) reject(new Error(msg.err));
    else resolve(msg.ok);
  });
  c.on('close', (code) => {
    child = null;
    for (const { reject } of waiting.values()) reject(new Error(`opensearch serve exited with ${code}: ${err.trim()}`));
    waiting.clear();
  });
  c.on('error', (e) => {
    child = null;
    for (const { reject } of waiting.values()) reject(e);
    waiting.clear();
  });
  child = c;
  return c;
}

export function handle(cmd, args) {
  if (cmd === 'open_path' || cmd === 'reveal_path' || cmd === 'pick_folder')
    return Promise.reject(new Error('Only available in the desktop app'));
  return new Promise((resolve, reject) => {
    const id = next++;
    waiting.set(id, { resolve, reject });
    server().stdin.write(JSON.stringify({ id, cmd, args: args ?? {} }) + '\n');
  });
}

export function close() {
  if (child) child.stdin.end();
}
