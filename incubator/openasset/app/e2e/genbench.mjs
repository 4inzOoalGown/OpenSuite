import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { glb, png, stl, wav } from './fixture.mjs';

const root = process.argv[2];
if (!root) throw new Error('usage: node e2e/genbench.mjs <empty folder>');

function sphere(n) {
  const v = [];
  const f = [];
  for (let i = 0; i <= n; i++) {
    const th = (i / n) * Math.PI;
    for (let j = 0; j <= n; j++) {
      const ph = (j / n) * 2 * Math.PI;
      v.push([Math.sin(th) * Math.cos(ph), Math.cos(th), Math.sin(th) * Math.sin(ph)]);
    }
  }
  for (let i = 0; i < n; i++) {
    for (let j = 0; j < n; j++) {
      const a = i * (n + 1) + j;
      f.push([a, a + n + 1, a + 1], [a + 1, a + n + 1, a + n + 2]);
    }
  }
  return { v, f };
}

function objText({ v, f }) {
  return `o sphere\n${v.map((p) => `v ${p.map((x) => x.toFixed(5)).join(' ')}`).join('\n')}\n${f.map((t) => `f ${t.map((i) => i + 1).join(' ')}`).join('\n')}\n`;
}

function stlBin({ v, f }) {
  const b = Buffer.alloc(84 + f.length * 50);
  b.writeUInt32LE(f.length, 80);
  f.forEach((t, i) => t.forEach((vi, k) => v[vi].forEach((c, j) => b.writeFloatLE(c, 84 + i * 50 + 12 + k * 12 + j * 4))));
  return b;
}

const put = (rel, data) => {
  const p = join(root, rel);
  mkdirSync(join(p, '..'), { recursive: true });
  writeFileSync(p, data);
};

let n = 0;
for (let i = 0; i < 1150; i++) {
  const w = 64 + (i % 7) * 64;
  put(`images/set${i % 20}/img_${i}.png`, png(w, Math.round(w * 0.75), i));
  n++;
}
for (let i = 0; i < 50; i++) { put(`images/copies/img_${i}_copy.png`, png(64 + (i % 7) * 64, Math.round((64 + (i % 7) * 64) * 0.75), i)); n++; }
for (let i = 0; i < 100; i++) { put(`textures/brick_${i}_normal.png`, png(256, 256, 500 + i)); n++; }
for (let i = 0; i < 300; i++) { put(`audio/take_${i}.wav`, wav(500 + (i % 6) * 500, 22050, 1 + (i % 2), 110 + i)); n++; }
const s = sphere(32);
const obj = objText(s);
const sb = stlBin(s);
for (let i = 0; i < 150; i++) { put(`models/obj/sphere_${i}.obj`, `# ${i}\n${obj}`); n++; }
for (let i = 0; i < 150; i++) { const b = Buffer.from(sb); b.write(`sphere ${i}`, 0); put(`models/stl/sphere_${i}.stl`, b); n++; }
for (let i = 0; i < 100; i++) { put(`models/glb/barrel_${i}.glb`, Buffer.from(glb().toString('latin1').replace('OpenAsset e2e fixture', `bench ${String(i).padStart(15, '0')}`), 'latin1')); n++; }
for (let i = 0; i < 20; i++) { put(`broken/bad_${i}.png`, Buffer.from(`not a png ${i}`)); n++; }
console.log(`${n} files written to ${root}`);
