import { execFile } from 'node:child_process';
import { existsSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const BIN = process.env.OPENHUB_BIN;
const ROOT = process.env.OPENHUB_BRIDGE_ROOT;

function cli(args) {
  return new Promise((resolve, reject) => {
    execFile(BIN, ['--root', ROOT, ...args], { maxBuffer: 32 << 20 }, (err, stdout, stderr) => {
      if (err) reject(new Error((stderr || err.message).replace(/^error: /, '').trim()));
      else resolve(stdout);
    });
  });
}

async function status() {
  if (!existsSync(join(ROOT, 'config.json'))) return { state: 'setup', root: ROOT };
  return { state: 'ready', root: ROOT, overview: JSON.parse(await cli(['overview'])) };
}

export async function handle(cmd, a) {
  switch (cmd) {
    case 'get_status': return status();
    case 'setup': {
      const f = join(mkdtempSync(join(tmpdir(), 'openhub-key-')), 'key.pub');
      writeFileSync(f, a.publicKey);
      await cli(['init', '--source', a.source, '--trust', f, '--channel', a.channel]);
      return status();
    }
    case 'refresh': await cli(['refresh']); return status();
    case 'install': {
      const out = await cli(['install', a.id, '--yes', ...(a.version ? ['--version', a.version] : [])]);
      const inst = /installed and verified: (.*)/.exec(out);
      const setup = /verified installer saved to (.*)/.exec(out);
      return inst ? inst[1].trim() : `installer:${setup?.[1].trim() ?? ''}`;
    }
    case 'rollback': return (/now runs (.*)/.exec(await cli(['rollback', a.id, '--yes']))?.[1] ?? '').trim();
    case 'uninstall': await cli(['uninstall', a.id, '--yes']); return null;
    case 'launch': throw new Error('Starting programs is only available in the desktop app');
    case 'history': return JSON.parse(await cli(['history', '--json']));
    case 'set_channel': await cli(['channel', a.channel]); return status();
    default: throw new Error(`unknown command ${cmd}`);
  }
}
