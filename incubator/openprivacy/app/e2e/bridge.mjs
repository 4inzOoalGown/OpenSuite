import { spawn } from 'node:child_process';

const BIN = process.env.OPENPRIVACY_BIN;
const DESKTOP = new Set(['pick_save', 'pick_fixture']);

export function handle(cmd, args) {
  if (DESKTOP.has(cmd)) return Promise.reject(new Error('Only available in the desktop app'));
  return new Promise((resolve, reject) => {
    const c = spawn(BIN, ['--data', process.env.OPENPRIVACY_BRIDGE_DATA, 'ipc', cmd, JSON.stringify(args ?? {})], { stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '';
    let err = '';
    c.stdout.on('data', (d) => (out += d));
    c.stderr.on('data', (d) => (err += d));
    c.on('error', reject);
    c.on('close', (code) => {
      try {
        const r = JSON.parse(out);
        if ('err' in r) reject(new Error(r.err));
        else resolve(r.ok);
      } catch {
        reject(new Error(`openprivacy ipc exited with ${code}: ${err.trim()}`));
      }
    });
  });
}
