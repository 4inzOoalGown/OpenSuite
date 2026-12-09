import { spawn } from 'node:child_process';

const BIN = process.env.OPENGARAGE_BIN;

const DESKTOP = new Set(['open_document', 'open_export', 'pick_file', 'pick_backup', 'pick_folder', 'pick_save', 'data_folder']);

export function handle(cmd, args) {
  if (DESKTOP.has(cmd)) return Promise.reject(new Error(JSON.stringify({ code: 'desktop_only', msg: 'Only available in the desktop app', params: {} })));
  return new Promise((resolve, reject) => {
    const c = spawn(BIN, ['--data', process.env.OPENGARAGE_BRIDGE_DATA, 'ipc', cmd, JSON.stringify(args ?? {})], { stdio: ['ignore', 'pipe', 'pipe'] });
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
        reject(new Error(`opengarage ipc exited with ${code}: ${err.trim()}`));
      }
    });
  });
}
