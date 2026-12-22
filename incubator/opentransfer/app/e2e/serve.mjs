import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';

export function startServe(bin, data, env = {}) {
  const child = spawn(bin, ['--data', data, 'serve'], { stdio: ['pipe', 'pipe', 'pipe'], env: { ...process.env, ...env } });
  const waiting = new Map();
  let next = 1;
  let stderr = '';
  child.stderr.on('data', (d) => (stderr += d));
  createInterface({ input: child.stdout }).on('line', (line) => {
    let r;
    try { r = JSON.parse(line); } catch { return; }
    const w = waiting.get(r.id);
    if (!w) return;
    waiting.delete(r.id);
    if ('err' in r) w.reject(new Error(typeof r.err === 'string' ? r.err : JSON.stringify(r.err)));
    else w.resolve(r.ok);
  });
  child.on('exit', (code) => {
    for (const w of waiting.values()) w.reject(new Error(`opentransfer serve exited with ${code}: ${stderr.trim()}`));
    waiting.clear();
  });
  return {
    child,
    call(cmd, args = {}) {
      return new Promise((resolve, reject) => {
        if (child.exitCode !== null) return reject(new Error(`opentransfer serve is not running: ${stderr.trim()}`));
        const id = next++;
        waiting.set(id, { resolve, reject });
        child.stdin.write(`${JSON.stringify({ id, cmd, args })}\n`);
      });
    },
    async stop() {
      if (child.exitCode !== null) return;
      const done = new Promise((r) => child.once('exit', r));
      child.stdin.end();
      const timer = setTimeout(() => child.kill(), 5000);
      await done;
      clearTimeout(timer);
    },
  };
}
