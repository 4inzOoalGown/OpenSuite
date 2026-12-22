import { spawn } from 'node:child_process';

const BIN = process.env.OPENRECOVER_BIN;
const DATA = process.env.OPENRECOVER_BRIDGE_DATA;
const running = new Set();
let progress = null;
let fresh = [];

export function handle(cmd, args) {
  if (cmd === 'cancel') {
    for (const c of running) c.stdin.write('cancel\n');
    return Promise.resolve(null);
  }
  if (cmd === 'progress') {
    const p = progress && { ...progress, fresh };
    fresh = [];
    return Promise.resolve(p);
  }
  if (cmd.startsWith('pick_')) return Promise.reject(new Error('Only available in the desktop app'));
  if (cmd === 'recover' || cmd === 'scan' || cmd === 'recover_selected' || cmd === 'fs_analyze' || cmd === 'fs_recover' || cmd === 'image_create') { progress = null; fresh = []; }
  return new Promise((resolve, reject) => {
    const c = spawn(BIN, ['--data', DATA, 'ipc', cmd, JSON.stringify(args ?? {})], { stdio: ['pipe', 'pipe', 'pipe'] });
    running.add(c);
    let out = '';
    let err = '';
    let line = '';
    c.stdout.on('data', (d) => (out += d));
    c.stderr.on('data', (d) => {
      line += d;
      const parts = line.split('\n');
      line = parts.pop();
      for (const l of parts) {
        try { progress = JSON.parse(l).progress ?? progress; fresh.push(...(progress?.fresh ?? [])); } catch { err += `${l}\n`; }
      }
    });
    c.on('error', reject);
    c.on('close', (code) => {
      running.delete(c);
      c.stdin.destroy();
      try {
        const r = JSON.parse(out);
        if ('err' in r) reject(new Error(r.err));
        else resolve(r.ok);
      } catch {
        reject(new Error(`openrecover ipc exited with ${code}: ${err.trim()}`));
      }
    });
  });
}
