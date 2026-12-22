import { spawn } from 'node:child_process';

const running = new Set();
let latest = null;

export class BridgeError extends Error {
  constructor(message, code = null, retryable = false) {
    super(message);
    this.code = code;
    this.retryable = retryable;
  }
}

export function handle(cmd, args) {
  if (cmd === 'cancel') {
    for (const c of running) c.stdin.write('cancel\n');
    return Promise.resolve(null);
  }
  if (cmd === 'progress') return Promise.resolve(running.size ? latest : null);
  if (cmd === 'launch_local') return Promise.reject(new BridgeError('Starting programs is only available in the desktop app', 'OH-REFUSED'));
  if (cmd === 'launch') return Promise.reject(new BridgeError('Starting programs is only available in the desktop app', 'OH-REFUSED'));
  if (cmd === 'open_folder') return Promise.reject(new BridgeError('Opening folders is only available in the desktop app', 'OH-REFUSED'));
  return new Promise((resolve, reject) => {
    const c = spawn(process.env.OPENHUB_BIN, ['--root', process.env.OPENHUB_BRIDGE_ROOT, 'ipc', cmd, JSON.stringify(args ?? {})], { stdio: ['pipe', 'pipe', 'pipe'] });
    running.add(c);
    latest = null;
    let out = '';
    let err = '';
    let line = '';
    c.stdout.on('data', (d) => (out += d));
    c.stderr.on('data', (d) => {
      err += d;
      line += d;
      const parts = line.split('\n');
      line = parts.pop();
      for (const p of parts) {
        try { const j = JSON.parse(p); if (j && typeof j.stage === 'string') latest = j; } catch { }
      }
    });
    c.on('error', reject);
    c.on('close', (code) => {
      running.delete(c);
      c.stdin.destroy();
      try {
        const r = JSON.parse(out);
        if ('err' in r) reject(new BridgeError(r.err, r.code ?? null, r.retryable === true));
        else resolve(r.ok);
      } catch {
        reject(new BridgeError(`openhub ipc exited with ${code}: ${err.trim()}`, 'OH-IO'));
      }
    });
  });
}
