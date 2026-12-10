import { execFileSync, spawn } from 'node:child_process';
import { join } from 'node:path';
import { createInterface } from 'node:readline';

const devEnv = () => ({ ...process.env, OPENHUB_DEV_TOOLS: '1' });

export function controlledCatalogue(bin, dir) {
  const cat = join(dir, 'controlled');
  const state = join(dir, 'controlled-server');
  const info = JSON.parse(execFileSync(bin, ['--root', join(dir, 'dev-hub'), 'dev', 'test-catalogue', cat], { env: devEnv() }).toString());
  let server = null;
  let base = null;
  const cli = (root, args) => execFileSync(bin, ['--root', root, ...args], { env: { ...process.env, OPENHUB_DEV_TOOLS: '' }, stdio: ['ignore', 'pipe', 'pipe'] }).toString();
  return {
    info,
    caFile: join(state, 'ca.pem'),
    get base() { return base; },
    async serve() {
      server = spawn(bin, ['dev', 'serve', cat, '--state', state], { env: devEnv(), stdio: ['ignore', 'pipe', 'ignore'] });
      const rl = createInterface({ input: server.stdout });
      base = await new Promise((res, rej) => {
        rl.once('line', (l) => res(l.trim()));
        server.once('exit', (c) => rej(new Error(`dev serve exited with ${c}`)));
      });
      rl.close();
      return base;
    },
    stop() {
      if (!server) return Promise.resolve();
      const s = server;
      server = null;
      return new Promise((res) => { s.once('exit', () => res()); s.kill(); });
    },
    repo() { return `${base}/valid/repo`; },
    initHub(root) {
      cli(root, ['init', '--source', `${base}/valid/repo`, '--root-file', info.root_file]);
      cli(root, ['config', '--ca-file', join(state, 'ca.pem'), '--proxy', 'off']);
      return cli(root, ['refresh']);
    },
    initLocal(root) {
      cli(root, ['init', '--source', info.repository, '--root-file', info.root_file]);
    },
    expireSoon(seconds) {
      return new Date(execFileSync(bin, ['dev', 'test-catalogue-expire', cat, '--seconds', String(seconds)], { env: devEnv() }).toString().trim());
    },
    cli,
  };
}
