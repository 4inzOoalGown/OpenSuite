// Punktwolken und Scan-Modelle: lesen (PLY, XYZ/PTS/TXT/CSV, LAS, OBJ, STL, GLB), ausdünnen, als PLY schreiben.
import * as THREE from 'three';

export interface Cloud { kind: 'punkte' | 'netz'; object: THREE.Object3D; points: number; tris: number; hasColor: boolean }
export const SCAN_EXT = ['ply', 'xyz', 'pts', 'txt', 'csv', 'las', 'obj', 'stl', 'glb', 'gltf'];

function pointsObject(pos: Float32Array, col: Float32Array | null): THREE.Points {
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(pos, 3));
  if (col) g.setAttribute('color', new THREE.BufferAttribute(col, 3));
  g.computeBoundingBox();
  const m = new THREE.PointsMaterial({ size: 2, sizeAttenuation: false, vertexColors: !!col, color: col ? 0xffffff : 0x3a6ea5 });
  return new THREE.Points(g, m);
}

/** Text: x y z [r g b] je Zeile (Leerzeichen, Komma, Semikolon, Tab) */
function readXyz(text: string): Cloud {
  const pos: number[] = [], col: number[] = [];
  let colored = true;
  for (const line of text.split(/\r?\n/)) {
    const t = line.trim();
    if (!t || /^[#/a-z]/i.test(t)) continue;
    const v = t.split(/[\s,;]+/).map(Number);
    if (v.length < 3 || v.slice(0, 3).some(isNaN)) continue;
    pos.push(v[0], v[1], v[2]);
    // PTS: x y z intensität r g b
    const rgb = v.length >= 7 ? v.slice(4, 7) : v.length >= 6 ? v.slice(3, 6) : null;
    if (rgb && rgb.every((c) => c >= 0 && c <= 255)) col.push(rgb[0] / 255, rgb[1] / 255, rgb[2] / 255); else colored = false;
  }
  if (!pos.length) throw new Error('Keine Punkte gefunden (erwartet: x y z pro Zeile)');
  const c = colored && col.length === pos.length ? new Float32Array(col) : null;
  return { kind: 'punkte', object: pointsObject(new Float32Array(pos), c), points: pos.length / 3, tris: 0, hasColor: !!c };
}

/** LAS 1.0–1.4, Punktformate 0–3 und 6–8 */
function readLas(buf: ArrayBuffer): Cloud {
  const dv = new DataView(buf);
  if (String.fromCharCode(dv.getUint8(0), dv.getUint8(1), dv.getUint8(2), dv.getUint8(3)) !== 'LASF') throw new Error('Keine LAS-Datei');
  const minor = dv.getUint8(25), offset = dv.getUint32(96, true), fmt = dv.getUint8(104) & 0x3f, recLen = dv.getUint16(105, true);
  let n = dv.getUint32(107, true);
  if (minor >= 4 && !n) n = Number(dv.getBigUint64(247, true));
  const sx = dv.getFloat64(131, true), sy = dv.getFloat64(139, true), sz = dv.getFloat64(147, true);
  const ox = dv.getFloat64(155, true), oy = dv.getFloat64(163, true), oz = dv.getFloat64(171, true);
  const colorAt = ({ 2: 20, 3: 28, 7: 30, 8: 30 } as Record<number, number>)[fmt];
  const step = Math.max(1, Math.ceil(n / 5_000_000)); // höchstens 5 Mio. Punkte anzeigen
  const m = Math.floor(n / step);
  const pos = new Float32Array(m * 3), col = colorAt ? new Float32Array(m * 3) : null;
  // erst den Mittelpunkt abziehen (Landeskoordinaten sind für float32 zu gross)
  const cx = ox, cy = oy, cz = oz;
  let maxC = 255;
  if (col) for (let i = 0; i < Math.min(n, 1000); i++) { const o = offset + i * recLen + colorAt!; maxC = Math.max(maxC, dv.getUint16(o, true), dv.getUint16(o + 2, true), dv.getUint16(o + 4, true)); }
  const div = maxC > 255 ? 65535 : 255;
  for (let k = 0; k < m; k++) {
    const o = offset + k * step * recLen;
    pos[k * 3] = dv.getInt32(o, true) * sx + ox - cx; pos[k * 3 + 1] = dv.getInt32(o + 4, true) * sy + oy - cy; pos[k * 3 + 2] = dv.getInt32(o + 8, true) * sz + oz - cz;
    if (col) { const c = o + colorAt!; col[k * 3] = dv.getUint16(c, true) / div; col[k * 3 + 1] = dv.getUint16(c + 2, true) / div; col[k * 3 + 2] = dv.getUint16(c + 4, true) / div; }
  }
  return { kind: 'punkte', object: pointsObject(pos, col), points: m, tris: 0, hasColor: !!col };
}

export async function readScan(file: File | { name: string; data: Uint8Array }): Promise<Cloud> {
  const ext = file.name.split('.').pop()!.toLowerCase();
  const buf = 'data' in file ? (file.data.buffer.slice(file.data.byteOffset, file.data.byteOffset + file.data.byteLength) as ArrayBuffer) : await file.arrayBuffer();
  const text = () => new TextDecoder().decode(buf);
  if (['xyz', 'pts', 'txt', 'csv'].includes(ext)) return readXyz(text());
  if (ext === 'las') return readLas(buf);
  if (ext === 'ply') {
    const { PLYLoader } = await import('three/examples/jsm/loaders/PLYLoader.js');
    const g = new PLYLoader().parse(buf);
    const hasColor = !!g.attributes.color;
    if (g.index && g.index.count) {
      g.computeVertexNormals();
      const mesh = new THREE.Mesh(g, new THREE.MeshStandardMaterial({ vertexColors: hasColor, color: hasColor ? 0xffffff : 0xb8bcc4, roughness: 0.8, side: THREE.DoubleSide }));
      return { kind: 'netz', object: mesh, points: g.attributes.position.count, tris: g.index.count / 3, hasColor };
    }
    return { kind: 'punkte', object: pointsObject(g.attributes.position.array as Float32Array, hasColor ? (g.attributes.color.array as Float32Array) : null), points: g.attributes.position.count, tris: 0, hasColor };
  }
  let obj: THREE.Object3D;
  if (ext === 'obj') { const { OBJLoader } = await import('three/examples/jsm/loaders/OBJLoader.js'); obj = new OBJLoader().parse(text()); }
  else if (ext === 'stl') { const { STLLoader } = await import('three/examples/jsm/loaders/STLLoader.js'); const g = new STLLoader().parse(buf); g.computeVertexNormals(); obj = new THREE.Mesh(g, new THREE.MeshStandardMaterial({ color: 0xb8bcc4, roughness: 0.8 })); }
  else if (ext === 'glb' || ext === 'gltf') { const { GLTFLoader } = await import('three/examples/jsm/loaders/GLTFLoader.js'); obj = (await new GLTFLoader().parseAsync(ext === 'glb' ? buf : text(), '')).scene; }
  else throw new Error('Format nicht unterstützt');
  let pts = 0, tris = 0;
  obj.traverse((o: any) => {
    if (o.isMesh) { pts += o.geometry.attributes.position.count; tris += (o.geometry.index?.count ?? o.geometry.attributes.position.count) / 3; if (o.material && !o.material.map && !o.geometry.attributes.color && ext === 'obj') o.material = new THREE.MeshStandardMaterial({ color: 0xb8bcc4, roughness: 0.8, side: THREE.DoubleSide }); }
  });
  return { kind: 'netz', object: obj, points: pts, tris, hasColor: false };
}

/** Punkte auf ein Raster ausdünnen: ein Punkt pro Würfel der Kantenlänge `cell` */
export function voxelDown(p: THREE.Points, cell: number): THREE.Points {
  const pos = p.geometry.attributes.position.array as Float32Array, col = p.geometry.attributes.color?.array as Float32Array | undefined;
  const seen = new Map<string, number>();
  const outP: number[] = [], outC: number[] = [];
  for (let i = 0; i < pos.length; i += 3) {
    const k = `${Math.floor(pos[i] / cell)},${Math.floor(pos[i + 1] / cell)},${Math.floor(pos[i + 2] / cell)}`;
    if (seen.has(k)) continue;
    seen.set(k, 1);
    outP.push(pos[i], pos[i + 1], pos[i + 2]);
    if (col) outC.push(col[i], col[i + 1], col[i + 2]);
  }
  const np = pointsObject(new Float32Array(outP), col ? new Float32Array(outC) : null);
  (np.material as THREE.PointsMaterial).size = (p.material as THREE.PointsMaterial).size;
  return np;
}

/** Punkte nach Höhe einfärben (wenn keine Farben da sind) */
export function colorByHeight(p: THREE.Points, axis: 1 | 2) {
  const pos = p.geometry.attributes.position.array as Float32Array;
  let lo = Infinity, hi = -Infinity;
  for (let i = axis; i < pos.length; i += 3) { lo = Math.min(lo, pos[i]); hi = Math.max(hi, pos[i]); }
  const col = new Float32Array(pos.length), c = new THREE.Color();
  for (let i = 0; i < pos.length; i += 3) { c.setHSL(0.66 - 0.66 * ((pos[i + axis] - lo) / (hi - lo || 1)), 0.75, 0.5); col[i] = c.r; col[i + 1] = c.g; col[i + 2] = c.b; }
  p.geometry.setAttribute('color', new THREE.BufferAttribute(col, 3));
  (p.material as THREE.PointsMaterial).vertexColors = true; (p.material as THREE.PointsMaterial).color.set(0xffffff); (p.material as THREE.PointsMaterial).needsUpdate = true;
}

/** Binäres PLY (Punkte mit Farbe) */
export function pointsToPly(p: THREE.Points): Uint8Array {
  const pos = p.geometry.attributes.position.array as Float32Array, col = p.geometry.attributes.color?.array as Float32Array | undefined;
  const n = pos.length / 3;
  const head = `ply\nformat binary_little_endian 1.0\ncomment OpenSuite 3D-Scanning\nelement vertex ${n}\nproperty float x\nproperty float y\nproperty float z\n${col ? 'property uchar red\nproperty uchar green\nproperty uchar blue\n' : ''}end_header\n`;
  const hb = new TextEncoder().encode(head), rec = col ? 15 : 12;
  const out = new Uint8Array(hb.length + n * rec), dv = new DataView(out.buffer);
  out.set(hb);
  let o = hb.length;
  for (let i = 0; i < n; i++) {
    dv.setFloat32(o, pos[i * 3], true); dv.setFloat32(o + 4, pos[i * 3 + 1], true); dv.setFloat32(o + 8, pos[i * 3 + 2], true); o += 12;
    if (col) { out[o++] = Math.round(col[i * 3] * 255); out[o++] = Math.round(col[i * 3 + 1] * 255); out[o++] = Math.round(col[i * 3 + 2] * 255); }
  }
  return out;
}
