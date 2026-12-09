import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { createHash, randomBytes } from 'node:crypto';
import { zipSync } from './zip.mjs';

const platform = `${process.platform === 'win32' ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux'}-${process.arch === 'x64' ? 'x86_64' : process.arch === 'arm64' ? 'aarch64' : process.arch}`;

export function makeFixture(dir, bin) {
  const repo = join(dir, 'repo');
  mkdirSync(repo, { recursive: true });
  execFileSync(bin, ['keygen', '--secret', join(dir, 'test.secret'), '--public', join(dir, 'test.pub')]);
  execFileSync(bin, ['keygen', '--secret', join(dir, 'second.secret'), '--public', join(dir, 'second.pub')]);
  const artifact = (name, files, kind = 'zip', entry) => {
    const data = kind === 'zip' ? zipSync(files) : Buffer.from(files);
    writeFileSync(join(repo, name), data);
    return { platform, kind, url: name, size: data.length, sha256: createHash('sha256').update(data).digest('hex'), ...(entry ? { entry } : {}) };
  };
  const rel = (version, channel, notes, art, days = 3) => ({ version, channel, published: new Date(Date.now() - days * 864e5).toISOString(), notes, artifacts: [art] });
  const app = (id, name, category, summary, license, releases) => ({ id, name, category, summary, homepage: `https://github.com/4inzOoalGown/${name}`, license, releases });
  const tool = (v) => ({ 'bin/run.sh': `#!/bin/sh\necho test build ${v}\n`, 'README.txt': `test package ${v}` });

  const base = [
    app('opensearch', 'OpenSearch', 'system', 'Test package: local file search', 'Apache-2.0', [
      rel('0.3.0', 'stable', 'Test release 0.3.0', artifact('opensearch-0.3.0.zip', tool('0.3.0'), 'zip', 'bin/run.sh'), 20),
    ]),
    app('opencalc', 'OpenCalc', 'engineering', 'Test package: electrical calculations', 'GPL-3.0-or-later', [
      rel('0.2.0', 'stable', 'Test release 0.2.0', artifact('opencalc-0.2.0.zip', tool('0.2.0'), 'zip', 'bin/run.sh'), 6),
    ]),
    app('openvault', 'OpenVault', 'security', 'Test package: password manager', 'GPL-3.0-or-later', [
      rel('0.1.0-beta.1', 'experimental', 'Experimental test release', artifact('openvault-0.1.0-beta.1.zip', tool('0.1.0-beta.1')), 2),
    ]),
    app('opendisk', 'OpenDisk', 'system', 'Test package: drive health (installer)', 'Apache-2.0', [
      rel('0.1.0', 'stable', 'Installer test release', artifact('opendisk-0.1.0.msi', 'not a real msi, test bytes', 'msi'), 4),
    ]),
    app('openmesh', 'OpenMesh', 'network', 'Test package: peer-to-peer networking', 'MIT OR Apache-2.0', [
      rel('0.1.0', 'stable', 'Test release 0.1.0', artifact('openmesh-0.1.0.zip', tool('0.1.0'), 'zip', 'bin/run.sh'), 9),
    ]),
  ];
  const publish = (seq, apps) => {
    const cat = { schema: 1, sequence: seq, issued: new Date(Date.now() - 36e5).toISOString(), expires: new Date(Date.now() + 30 * 864e5).toISOString(), apps };
    writeFileSync(join(dir, 'catalog.json'), JSON.stringify(cat, null, 2));
    execFileSync(bin, ['sign', '--key', join(dir, 'test.secret'), join(dir, 'catalog.json'), '--out', join(repo, 'catalog.json')]);
  };
  publish(1, base);
  return {
    source: join(repo, 'catalog.json'),
    publicKey: readFileSync(join(dir, 'test.pub'), 'utf8'),
    publishUpdate() {
      const next = structuredClone(base);
      next[0].releases.push(rel('0.4.0', 'stable', 'Test release 0.4.0: faster indexing', artifact('opensearch-0.4.0.zip', tool('0.4.0'), 'zip', 'bin/run.sh'), 1));
      publish(2, next);
    },
    secondKeyFile: join(dir, 'second.pub'),
    secondKeyId: JSON.parse(readFileSync(join(dir, 'second.pub'), 'utf8')).key_id,
    publishLarge() {
      const next = structuredClone(base);
      next[0].releases.push(rel('0.4.0', 'stable', 'Test release 0.4.0: faster indexing', artifact('opensearch-0.4.0.zip', tool('0.4.0'), 'zip', 'bin/run.sh'), 1));
      next.push(app('openlarge', 'OpenLarge', 'system', 'Test package: large download', 'Apache-2.0', [
        rel('1.0.0', 'stable', 'Large test release', artifact('openlarge-1.0.0.zip', { 'blob.bin': randomBytes(96 << 20) }, 'zip'), 1),
      ]));
      publish(3, next);
    },
    tuf() {
      const env = { ...process.env, OPENHUB_DEV_TOOLS: '1' };
      const tdir = join(dir, 'tuf');
      const dev = (...a) => execFileSync(bin, ['--root', join(dir, 'dev-hub'), 'dev', ...a], { env });
      dev('tuf-init', tdir, '--root-key', join(dir, 'test.secret'));
      const next = structuredClone(base);
      next[0].releases.push(rel('0.4.0', 'stable', 'Test release 0.4.0: faster indexing', artifact('opensearch-0.4.0.zip', tool('0.4.0'), 'zip', 'bin/run.sh'), 1));
      next[0].releases.push(rel('0.5.0', 'stable', 'Test release 0.5.0 from the TUF test repository', artifact('opensearch-0.5.0.zip', tool('0.5.0'), 'zip', 'bin/run.sh'), 0));
      const files = [...new Set(next.flatMap((a) => a.releases.flatMap((r) => r.artifacts.map((x) => x.url))))];
      writeFileSync(join(dir, 'tuf-catalog.json'), JSON.stringify({ schema: 2, issued: new Date(Date.now() - 36e5).toISOString(), apps: next }, null, 2));
      dev('tuf-publish', tdir, '--catalog', join(dir, 'tuf-catalog.json'), ...files.flatMap((f) => ['--target', join(repo, f)]));
      return {
        source: join(tdir, 'repo'),
        rootFile: join(tdir, 'repo', 'metadata', '1.root.json'),
        breakTimestamp() { writeFileSync(join(tdir, 'repo', 'metadata', 'timestamp.json'), '{"signed": {}, "signatures": []}'); },
        newTimestamp() { dev('tuf-timestamp', tdir); },
      };
    },
    tamper() {
      const p = join(repo, 'catalog.json');
      const s = JSON.parse(readFileSync(p, 'utf8'));
      const payload = Buffer.from(s.payload, 'base64').toString().replace('Test package: local file search', 'Test package: local file searcH');
      s.payload = Buffer.from(payload).toString('base64');
      writeFileSync(p, JSON.stringify(s));
    },
  };
}
