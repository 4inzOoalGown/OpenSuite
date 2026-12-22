// Oberflächen aller Open-Apps bauen
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..');
const only = process.argv.slice(2);
const ids = JSON.parse(fs.readFileSync(path.join(root, 'apps', 'apps.json'), 'utf8')).map((a) => a.id).filter((id) => !only.length || only.includes(id));

const run = (cmd, cwd) => new Promise((ok, fail) => {
  let log = '';
  const p = spawn(cmd, { cwd, shell: true });
  p.stdout.on('data', (d) => { log += d; });
  p.stderr.on('data', (d) => { log += d; });
  p.on('close', (c) => (c ? fail(new Error(`${cmd} (${cwd})\n${log.slice(-3000)}`)) : ok()));
});

const queue = [...ids];
let failed = 0;
async function worker() {
  for (let id = queue.shift(); id; id = queue.shift()) {
    const dir = path.join(root, 'incubator', id, 'app');
    try {
      if (!fs.existsSync(path.join(dir, 'node_modules'))) await run('npm ci --no-audit --no-fund', dir);
      await run('npm run build', dir);
      console.log(`${id} ok`);
    } catch (e) { failed++; console.error(`${id} FEHLER\n${e.message}`); }
  }
}
await Promise.all(Array.from({ length: Math.min(4, os.cpus().length) }, worker));
process.exit(failed ? 1 : 0);
