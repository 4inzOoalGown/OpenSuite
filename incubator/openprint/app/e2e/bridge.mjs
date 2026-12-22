import { spawn } from 'node:child_process';

const BIN = process.env.OPENPRINT_BIN;
const DATA = process.env.OPENPRINT_BRIDGE_DATA;
const desktopOnly = JSON.stringify({ code: 'desktop_only', message: 'Only available in the desktop app', params: {} });

export function handle(cmd, args) {
  if (cmd === 'pick_file' || cmd === 'pick_folder') return Promise.reject(new Error(desktopOnly));
  if (cmd === 'notify') return Promise.resolve(false);
  if (cmd !== 'call') return Promise.reject(new Error(`unknown bridge command ${cmd}`));
  return new Promise((resolve, reject) => {
    const c = spawn(BIN, ['--data', DATA, 'ipc', String(args.cmd), JSON.stringify(args.args ?? {})], { stdio: ['ignore', 'pipe', 'pipe'] });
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
        reject(new Error(`openprint ipc exited with ${code}: ${err.trim()}`));
      }
    });
  });
}
