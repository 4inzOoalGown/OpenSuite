import { spawn } from 'node:child_process';

const BIN = process.env.OPENBENCH_BIN;
const DATA = process.env.OPENBENCH_BRIDGE_DATA;
const running = new Set();
let progress = null;

export function handle(cmd, args) {
  if (cmd === 'cancel') {
    for (const c of running) c.stdin.write('cancel\n');
    return Promise.resolve(null);
  }
  if (cmd === 'progress') return Promise.resolve(progress);
  if (cmd === 'pick_folder' || cmd === 'pick_save') return Promise.reject(new Error('Only available in the desktop app'));
  if (cmd === 'run') progress = null;
  return new Promise((resolve, reject) => {
    const c = spawn(BIN, ['--data', DATA, ...(process.env.OPENBENCH_FAKE_TEMP_C ? ['--fake-temp', process.env.OPENBENCH_FAKE_TEMP_C] : []), 'ipc', cmd, JSON.stringify(args ?? {})], { stdio: ['pipe', 'pipe', 'pipe'] });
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
        try { progress = JSON.parse(l).progress ?? progress; } catch { err += `${l}\n`; }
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
        reject(new Error(`openbench ipc exited with ${code}: ${err.trim()}`));
      }
    });
  });
}
