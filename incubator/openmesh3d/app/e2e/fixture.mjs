import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const CUBE_V = [[0, 0, 0], [10, 0, 0], [10, 10, 0], [0, 10, 0], [0, 0, 10], [10, 0, 10], [10, 10, 10], [0, 10, 10]];
export const CUBE_F = [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [2, 3, 7], [2, 7, 6], [0, 4, 7], [0, 7, 3], [1, 2, 6], [1, 6, 5]];

function binaryStl(v, f) {
  const b = Buffer.alloc(84 + f.length * 50);
  b.write('synthetic test mesh', 0, 'ascii');
  b.writeUInt32LE(f.length, 80);
  f.forEach((t, i) => {
    const o = 84 + i * 50;
    t.forEach((vi, k) => v[vi].forEach((x, j) => b.writeFloatLE(x, o + 12 + k * 12 + j * 4)));
  });
  return b;
}

function binaryPly(v, f) {
  const head = `ply\nformat binary_little_endian 1.0\ncomment synthetic\nelement vertex ${v.length}\nproperty float x\nproperty float y\nproperty float z\nelement face ${f.length}\nproperty list uchar int vertex_indices\nend_header\n`;
  const b = Buffer.alloc(v.length * 12 + f.length * 13);
  v.forEach((p, i) => p.forEach((x, j) => b.writeFloatLE(x, i * 12 + j * 4)));
  f.forEach((t, i) => { const o = v.length * 12 + i * 13; b.writeUInt8(3, o); t.forEach((x, k) => b.writeInt32LE(x, o + 1 + k * 4)); });
  return Buffer.concat([Buffer.from(head, 'ascii'), b]);
}

export function writeFixtures(dir) {
  const files = {
    holed: join(dir, 'cube-open-top.stl'),
    flipped: join(dir, 'cube-flipped.obj'),
    ply: join(dir, 'cube.ply'),
    broken: join(dir, 'broken.ply'),
  };
  writeFileSync(files.holed, binaryStl(CUBE_V, CUBE_F.filter((_, i) => i !== 2 && i !== 3)));
  const obj = ['# synthetic', 'mtllib cube.mtl', ...CUBE_V.map((p) => `v ${p.join(' ')}`), 'g body', 'usemtl steel',
    ...CUBE_F.map((t, i) => (i >= 10 ? `f ${t[2] + 1} ${t[1] + 1} ${t[0] + 1}` : `f ${t.map((x) => x + 1).join(' ')}`))].join('\n');
  writeFileSync(files.flipped, `${obj}\n`);
  writeFileSync(files.ply, binaryPly(CUBE_V, CUBE_F));
  writeFileSync(files.broken, Buffer.concat([Buffer.from('ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n'), Buffer.alloc(20, 7)]));
  return files;
}
