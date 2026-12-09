import { spawn } from 'node:child_process';

const BIN = process.env.OPENDISK_BIN;
const DATA = process.env.OPENDISK_BRIDGE_DATA;
const FIXTURE = process.env.OPENDISK_BRIDGE_FIXTURE;
const ALLOWED = new Set(['get_inventory', 'history', 'report']);

export function handle(cmd, args) {
  if (cmd === 'export_report') return Promise.reject(new Error('Only available in the desktop app'));
  if (!ALLOWED.has(cmd)) return Promise.reject(new Error(`unknown command ${cmd}`));
  const extra = FIXTURE ? ['--sysfs', FIXTURE] : [];
  const { fixture: _ignored, ...rest } = args ?? {};
  return new Promise((resolve, reject) => {
    const c = spawn(BIN, ['--data', DATA, ...extra, 'ipc', cmd, JSON.stringify(rest)], { stdio: ['ignore', 'pipe', 'pipe'] });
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
        reject(new Error(`opendisk ipc exited with ${code}: ${err.trim()}`));
      }
    });
  });
}
