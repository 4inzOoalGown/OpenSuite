import { spawn } from 'node:child_process';

const BIN = process.env.OPENSEARCH_BIN;
const DATA = process.env.OPENSEARCH_BRIDGE_DATA;
const running = new Set();

export function handle(cmd, args) {
  if (cmd === 'cancel_index') {
    for (const c of running) c.stdin.write('cancel\n');
    return Promise.resolve(null);
  }
  if (cmd === 'open_path' || cmd === 'reveal_path' || cmd === 'pick_folder')
    return Promise.reject(new Error('Only available in the desktop app'));
  return new Promise((resolve, reject) => {
    const c = spawn(BIN, ['--data', DATA, 'ipc', cmd, JSON.stringify(args ?? {})], { stdio: ['pipe', 'pipe', 'pipe'] });
    running.add(c);
    let out = '';
    let err = '';
    c.stdout.on('data', (d) => (out += d));
    c.stderr.on('data', (d) => (err += d));
    c.on('error', reject);
    c.on('close', (code) => {
      running.delete(c);
      c.stdin.destroy();
      try {
        const r = JSON.parse(out);
        if ('err' in r) reject(new Error(r.err));
        else resolve(r.ok);
      } catch {
        reject(new Error(`opensearch ipc exited with ${code}: ${err.trim()}`));
      }
    });
  });
}
