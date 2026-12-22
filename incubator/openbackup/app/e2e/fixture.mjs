import { mkdirSync, writeFileSync, readFileSync, readdirSync, lstatSync, openSync, closeSync, ftruncateSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { join, dirname, relative, sep } from 'node:path';

export const sha256 = (b) => createHash('sha256').update(b).digest('hex');

function rng(seed) {
  let x = seed >>> 0 || 1;
  return (n) => {
    const b = Buffer.alloc(n);
    for (let i = 0; i < n; i++) { x ^= x << 13; x ^= x >>> 17; x ^= x << 5; b[i] = x & 0xff; }
    return b;
  };
}

export function put(root, rel, data) {
  const p = join(root, ...rel.split('/'));
  mkdirSync(dirname(p), { recursive: true });
  writeFileSync(p, data);
  return p;
}

export function makeSource(root, { small = 1200 } = {}) {
  const r = rng(0x5eed);
  put(root, 'docs/report.txt', 'Quarterly report\n'.repeat(500));
  put(root, 'docs/letters/2026-11.txt', r(9000));
  put(root, 'docs/letters/2026-12.txt', r(12000));
  put(root, 'photos/holiday.raw', r(3 * 1024 * 1024));
  put(root, 'photos/holiday-copy.raw', readFileSync(join(root, 'photos/holiday.raw')));
  put(root, 'cache/session.tmp', 'temporary');
  put(root, 'empty.txt', '');
  for (let i = 0; i < small; i++) put(root, `notes/${String(i % 12).padStart(2, '0')}/note-${i}.md`, `# Note ${i}\n${'text '.repeat(i % 50)}\n`);
  return root;
}

export function makeSparse(root, bytes) {
  mkdirSync(root, { recursive: true });
  const p = join(root, 'disk.img');
  const fd = openSync(p, 'w');
  ftruncateSync(fd, bytes);
  closeSync(fd);
  return p;
}

export function hashes(root) {
  const out = {};
  const walk = (d) => {
    for (const n of readdirSync(d)) {
      const p = join(d, n);
      const s = lstatSync(p);
      if (s.isDirectory()) walk(p);
      else if (s.isFile()) out[relative(root, p).split(sep).join('/')] = sha256(readFileSync(p));
    }
  };
  walk(root);
  return out;
}
