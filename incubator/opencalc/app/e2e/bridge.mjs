import { spawn } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const BIN = process.env.OPENCALC_BIN;
const DATA = process.env.OPENCALC_BRIDGE_DATA;
let exportDir = process.env.OPENCALC_BRIDGE_EXPORT;

export function handle(cmd, args) {
  if (cmd === 'export_dir') {
    exportDir ??= mkdtempSync(join(tmpdir(), 'opencalc-export-'));
    return Promise.resolve(exportDir);
  }
  if (cmd === 'pick_pdf' || cmd === 'pick_csv') return Promise.reject(new Error('Only available in the desktop app'));
  return new Promise((resolve, reject) => {
    const c = spawn(BIN, ['--data', DATA, 'ipc', cmd, JSON.stringify(args ?? {})], { stdio: ['ignore', 'pipe', 'pipe'] });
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
        reject(new Error(`opencalc ipc exited with ${code}: ${err.trim()}`));
      }
    });
  });
}
