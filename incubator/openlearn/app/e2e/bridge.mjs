import { spawn } from 'node:child_process';

const BIN = process.env.OPENLEARN_BIN;
const DATA = process.env.OPENLEARN_BRIDGE_DATA;

export function handle(cmd, body) {
  if (cmd === 'save_file') return Promise.reject(new Error('Only available in the desktop app'));
  if (cmd !== 'run') return Promise.reject(new Error(`unknown bridge command ${cmd}`));
  return new Promise((resolve, reject) => {
    const c = spawn(BIN, ['--data', DATA, 'ipc', body.cmd, '-'], { stdio: ['pipe', 'pipe', 'pipe'], env: { ...process.env, RUST_BACKTRACE: '0' } });
    c.stdin.end(JSON.stringify(body.args ?? {}));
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
        reject(new Error(`openlearn ipc exited with ${code}: ${err.trim()}`));
      }
    });
  });
}
