import { createHash } from 'node:crypto';
import { mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { crc32, deflateSync } from 'node:zlib';

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td) >>> 0);
  return Buffer.concat([len, td, crc]);
}

function rgb(w, h, pixel) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = 2;
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) {
    const o = y * (w * 3 + 1);
    for (let x = 0; x < w; x++) pixel(x, y).forEach((v, i) => { raw[o + 1 + i + x * 3] = v & 255; });
  }
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

export const png = (w, h, seed = 0) => rgb(w, h, (x, y) => [x * 255 / Math.max(1, w - 1) + seed, y * 255 / Math.max(1, h - 1), (x ^ y) * 4 + seed * 7]);

const SCENES = {
  lake: { ground: [150, 200, 240], boxes: [[0, 0.62, 1, 0.38, [20, 70, 190]], [0.12, 0.3, 0.3, 0.34, [60, 130, 70]], [0.72, 0.08, 0.14, 0.2, [250, 220, 60]]] },
  barn: { ground: [235, 225, 200], boxes: [[0.3, 0.25, 0.5, 0.55, [190, 40, 35]], [0.46, 0.5, 0.16, 0.3, [80, 40, 25]], [0, 0.8, 1, 0.2, [70, 150, 60]]] },
};

export function scene(name, w, h) {
  const { ground, boxes } = SCENES[name];
  return rgb(w, h, (x, y) => boxes.findLast(([bx, by, bw, bh]) => x >= bx * w && x < (bx + bw) * w && y >= by * h && y < (by + bh) * h)?.[4] ?? ground);
}

export const plain = (w, h, c) => rgb(w, h, () => c);

export function wav(ms, rate = 22050, ch = 1, freq = 440) {
  const n = Math.round(rate * ms / 1000);
  const data = Buffer.alloc(n * ch * 2);
  for (let i = 0; i < n; i++) {
    const v = Math.round(Math.sin(2 * Math.PI * freq * i / rate) * 12000);
    for (let c = 0; c < ch; c++) data.writeInt16LE(v, (i * ch + c) * 2);
  }
  const h = Buffer.alloc(44);
  h.write('RIFF', 0); h.writeUInt32LE(36 + data.length, 4); h.write('WAVE', 8); h.write('fmt ', 12);
  h.writeUInt32LE(16, 16); h.writeUInt16LE(1, 20); h.writeUInt16LE(ch, 22); h.writeUInt32LE(rate, 24);
  h.writeUInt32LE(rate * ch * 2, 28); h.writeUInt16LE(ch * 2, 32); h.writeUInt16LE(16, 34); h.write('data', 36); h.writeUInt32LE(data.length, 40);
  return Buffer.concat([h, data]);
}

const CUBE_V = [[-1, -1, -1], [1, -1, -1], [1, 1, -1], [-1, 1, -1], [-1, -1, 1], [1, -1, 1], [1, 1, 1], [-1, 1, 1]];
const CUBE_F = [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [2, 3, 7], [2, 7, 6], [1, 2, 6], [1, 6, 5], [0, 4, 7], [0, 7, 3]];

export const OBJ = `mtllib crate.mtl\no crate\n${CUBE_V.map((v) => `v ${v.join(' ')}`).join('\n')}\nusemtl Wood\n${CUBE_F.map((f) => `f ${f.map((i) => i + 1).join(' ')}`).join('\n')}\n`;
export const MTL = 'newmtl Wood\nKd 0.6 0.4 0.2\nmap_Kd textures/wood_albedo.png\nmap_Bump textures/wood_normal.png\n';

export function stl() {
  const b = Buffer.alloc(84 + CUBE_F.length * 50);
  b.write('synthetic cube', 0);
  b.writeUInt32LE(CUBE_F.length, 80);
  CUBE_F.forEach((f, i) => {
    const o = 84 + i * 50 + 12;
    f.forEach((vi, k) => CUBE_V[vi].forEach((c, j) => b.writeFloatLE(c * 2, o + k * 12 + j * 4)));
  });
  return b;
}

export function glb() {
  const pos = Buffer.alloc(CUBE_V.length * 12);
  CUBE_V.forEach((v, i) => v.forEach((c, j) => pos.writeFloatLE(c, i * 12 + j * 4)));
  const idx = Buffer.alloc(CUBE_F.length * 6);
  CUBE_F.flat().forEach((v, i) => idx.writeUInt16LE(v, i * 2));
  const bin = Buffer.concat([pos, idx]);
  const json = {
    asset: { version: '2.0', generator: 'OpenAsset e2e fixture' },
    scene: 0, scenes: [{ nodes: [0] }], nodes: [{ mesh: 0, name: 'Barrel' }],
    meshes: [{ primitives: [{ attributes: { POSITION: 0 }, indices: 1, material: 0 }] }],
    materials: [{ name: 'Rusty Steel', pbrMetallicRoughness: { baseColorFactor: [0.5, 0.3, 0.2, 1], metallicFactor: 0.6, roughnessFactor: 0.5 } }],
    buffers: [{ byteLength: bin.length }],
    bufferViews: [{ buffer: 0, byteOffset: 0, byteLength: pos.length }, { buffer: 0, byteOffset: pos.length, byteLength: idx.length }],
    accessors: [
      { bufferView: 0, componentType: 5126, count: 8, type: 'VEC3', min: [-1, -1, -1], max: [1, 1, 1] },
      { bufferView: 1, componentType: 5123, count: 36, type: 'SCALAR' },
    ],
  };
  let js = Buffer.from(JSON.stringify(json));
  if (js.length % 4) js = Buffer.concat([js, Buffer.alloc(4 - (js.length % 4), 0x20)]);
  const header = Buffer.alloc(12);
  header.write('glTF', 0); header.writeUInt32LE(2, 4); header.writeUInt32LE(12 + 8 + js.length + 8 + bin.length, 8);
  const jh = Buffer.alloc(8); jh.writeUInt32LE(js.length, 0); jh.write('JSON', 4);
  const bh = Buffer.alloc(8); bh.writeUInt32LE(bin.length, 0); bh.write('BIN\0', 4);
  return Buffer.concat([header, jh, js, bh, bin]);
}

function put(root, rel, data) {
  const p = join(root, rel);
  mkdirSync(dirname(p), { recursive: true });
  writeFileSync(p, data);
}

export const FILES = {
  'photos/harbour.png': () => png(320, 240, 3),
  'photos/panorama.png': () => png(1200, 16, 9),
  'backup/harbour copy.png': () => png(320, 240, 3),
  'materials/textures/wood_albedo.png': () => png(64, 64, 40),
  'materials/textures/wood_normal.png': () => png(64, 64, 80),
  'materials/brick_roughness.png': () => png(32, 32, 120),
  'photos/gone.png': () => png(16, 16, 200),
  'sounds/chime.wav': () => wav(500, 22050, 1, 660),
  'sounds/hum.wav': () => wav(1500, 8000, 2, 110),
  'models/crate.obj': () => OBJ,
  'models/crate.mtl': () => MTL,
  'models/plinth.stl': () => stl(),
  'models/barrel.glb': () => glb(),
  'broken/garbage.png': () => Buffer.from('this is not a png file at all'),
  'broken/cut.stl': () => stl().subarray(0, 120),
  'broken/empty.glb': () => Buffer.from('glTF'),
  'notes/readme.txt': () => 'not an asset',
};

export const SUPPORTED = Object.keys(FILES).filter((f) => !/\.(txt|mtl)$/.test(f)).length;

export function makeLibrary(root) {
  for (const [rel, f] of Object.entries(FILES)) put(root, rel, f());
}

export function snapshot(root) {
  const out = {};
  for (const f of readdirSync(root, { recursive: true }).sort()) {
    const p = join(root, f);
    const s = statSync(p);
    if (s.isFile()) out[relative(root, p)] = `${createHash('sha256').update(readFileSync(p)).digest('hex')}:${s.mtimeMs}`;
  }
  return out;
}
