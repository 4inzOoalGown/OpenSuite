import { spawn } from 'node:child_process';

const BIN = process.env.OPENHUB_BIN;
const ROOT = process.env.OPENHUB_BRIDGE_ROOT;
const running = new Set();

export function handle(cmd, args) {
  if (cmd === 'cancel') {
    for (const c of running) c.stdin.write('cancel\n');
    return Promise.resolve(null);
  }
  if (cmd === 'launch') return Promise.reject(new Error('Starting programs is only available in the desktop app'));
  return new Promise((resolve, reject) => {
    const c = spawn(BIN, ['--root', ROOT, 'ipc', cmd, JSON.stringify(args ?? {})], { stdio: ['pipe', 'pipe', 'pipe'] });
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
        reject(new Error(`openhub ipc exited with ${code}: ${err.trim()}`));
      }
    });
  });
}
