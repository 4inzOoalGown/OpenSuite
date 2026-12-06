// 3D-Druck: Körper aus Grundformen zusammensetzen (vereinigen, Löcher abziehen) mit manifold-3d.
// Ergebnis ist immer ein geschlossener Körper, direkt druckbar. Einheit mm, Z nach oben.
import Module from 'manifold-3d/manifold';
import wasmUrl from 'manifold-3d/manifold.wasm?url';

export type Kind = 'quader' | 'zylinder' | 'kugel' | 'kegel' | 'rohr' | 'prisma' | 'import';
export interface Shape {
  id: string; kind: Kind; name: string; hole: boolean;
  x: number; y: number; z: number; rx: number; ry: number; rz: number;
  p: Record<string, number>;
  /** importiertes Modell (Dreiecke) */
  mesh?: { pos: number[]; idx: number[] };
}

export const KINDS: Record<Kind, { label: string; params: [string, string, number][] }> = {
  quader: { label: 'Quader', params: [['L', 'Länge X', 40], ['B', 'Breite Y', 30], ['H', 'Höhe Z', 20]] },
  zylinder: { label: 'Zylinder', params: [['D', 'Durchmesser', 20], ['H', 'Höhe', 20]] },
  kugel: { label: 'Kugel', params: [['D', 'Durchmesser', 20]] },
  kegel: { label: 'Kegel', params: [['D1', 'Durchmesser unten', 30], ['D2', 'Durchmesser oben', 0], ['H', 'Höhe', 25]] },
  rohr: { label: 'Rohr', params: [['Da', 'Aussen-Ø', 20], ['Di', 'Innen-Ø', 12], ['H', 'Höhe', 20]] },
  prisma: { label: 'Prisma', params: [['n', 'Ecken', 6], ['D', 'Umkreis-Ø', 20], ['H', 'Höhe', 10]] },
  import: { label: 'Importiert', params: [['S', 'Massstab %', 100]] },
};

let uidN = 0;
export const uid = () => `s${Date.now().toString(36)}${(uidN++).toString(36)}`;
export function shape(kind: Kind, o: Partial<Shape> = {}): Shape {
  return { id: uid(), kind, name: KINDS[kind].label, hole: false, x: 0, y: 0, z: 0, rx: 0, ry: 0, rz: 0, p: Object.fromEntries(KINDS[kind].params.map(([k, , v]) => [k, v])), ...o };
}

// ---------- Vorlagen ----------
export const TEMPLATES: { name: string; params: [string, string, number][]; make: (v: Record<string, number>) => Shape[] }[] = [
  {
    name: 'Box mit Deckel', params: [['L', 'Länge', 80], ['B', 'Breite', 60], ['H', 'Höhe', 40], ['w', 'Wand', 2], ['t', 'Spiel Deckel', 0.3]],
    make: ({ L, B, H, w, t }) => [
      shape('quader', { name: 'Box', p: { L, B, H } }),
      shape('quader', { name: 'Box innen', hole: true, z: w, p: { L: L - 2 * w, B: B - 2 * w, H } }),
      shape('quader', { name: 'Deckel', x: L + 15, p: { L, B, H: w } }),
      shape('quader', { name: 'Deckel-Rand', x: L + 15, z: w, p: { L: L - 2 * w - 2 * t, B: B - 2 * w - 2 * t, H: 4 } }),
      shape('quader', { name: 'Deckel-Rand innen', hole: true, x: L + 15, z: w, p: { L: L - 4 * w - 2 * t, B: B - 4 * w - 2 * t, H: 5 } }),
    ],
  },
  {
    name: 'Distanzhülse', params: [['Da', 'Aussen-Ø', 12], ['Di', 'Loch-Ø (Schraube + 0.3)', 6.3], ['H', 'Länge', 15]],
    make: ({ Da, Di, H }) => [shape('rohr', { name: 'Hülse', p: { Da, Di, H } })],
  },
  {
    name: 'Platte mit Löchern', params: [['L', 'Länge', 100], ['B', 'Breite', 40], ['T', 'Dicke', 3], ['n', 'Anzahl Löcher', 2], ['D', 'Loch-Ø', 4.5], ['a', 'Randabstand', 10]],
    make: ({ L, B, T, n, D, a }) => {
      const k = Math.max(1, Math.round(n));
      const holes = Array.from({ length: k }, (_, i) => shape('zylinder', { name: `Loch ${i + 1}`, hole: true, x: k === 1 ? 0 : -L / 2 + a + ((L - 2 * a) * i) / (k - 1), z: -1, p: { D, H: T + 2 } }));
      return [shape('quader', { name: 'Platte', p: { L, B, H: T } }), ...holes];
    },
  },
  {
    name: 'Winkel mit Schraublöchern', params: [['L', 'Breite', 40], ['A', 'Schenkel', 30], ['T', 'Dicke', 4], ['D', 'Loch-Ø', 4.5]],
    make: ({ L, A, T, D }) => [
      shape('quader', { name: 'Schenkel liegend', y: A / 2, p: { L, B: A, H: T } }),
      shape('quader', { name: 'Schenkel stehend', y: T / 2, p: { L, B: T, H: A } }),
      shape('zylinder', { name: 'Loch liegend', hole: true, y: A / 2 + T / 2, z: -1, p: { D, H: T + 2 } }),
      shape('zylinder', { name: 'Loch stehend', hole: true, y: -1, z: A / 2 + T / 2, rx: -90, p: { D, H: T + 2 } }),
    ],
  },
  {
    name: 'Kabeldurchführung', params: [['Da', 'Aussen-Ø (Bohrung)', 25], ['Di', 'Kabel-Ø', 10], ['H', 'Höhe', 12], ['K', 'Kragen-Ø', 32]],
    make: ({ Da, Di, H, K }) => [
      shape('zylinder', { name: 'Kragen', p: { D: K, H: 2 } }),
      shape('zylinder', { name: 'Hals', p: { D: Da, H } }),
      shape('zylinder', { name: 'Kabelloch', hole: true, z: -1, p: { D: Di, H: H + 2 } }),
    ],
  },
];

// ---------- Rechnen ----------
type M = any;
let wasm: Promise<any> | null = null;
export function manifold() {
  if (!wasm) wasm = Module({ locateFile: () => wasmUrl }).then((w: any) => { w.setup(); return w; });
  return wasm;
}

const SEG = 96;
function build(w: any, s: Shape): M {
  const { Manifold } = w;
  const p = s.p;
  const pos = (v: number, min = 0.01) => Math.max(min, Number(v) || 0);
  let m: M;
  switch (s.kind) {
    case 'quader': m = Manifold.cube([pos(p.L), pos(p.B), pos(p.H)], false).translate([-pos(p.L) / 2, -pos(p.B) / 2, 0]); break;
    case 'zylinder': m = Manifold.cylinder(pos(p.H), pos(p.D) / 2, pos(p.D) / 2, SEG); break;
    case 'kugel': m = Manifold.sphere(pos(p.D) / 2, SEG).translate([0, 0, pos(p.D) / 2]); break;
    case 'kegel': m = Manifold.cylinder(pos(p.H), pos(p.D1) / 2, Math.max(0, Number(p.D2) || 0) / 2, SEG); break;
    case 'rohr': {
      const inner = Math.min(pos(p.Di, 0), pos(p.Da) - 0.2);
      m = Manifold.cylinder(pos(p.H), pos(p.Da) / 2, pos(p.Da) / 2, SEG);
      if (inner > 0.05) m = m.subtract(Manifold.cylinder(pos(p.H) + 0.2, inner / 2, inner / 2, SEG).translate([0, 0, -0.1]));
      break;
    }
    case 'prisma': m = Manifold.cylinder(pos(p.H), pos(p.D) / 2, pos(p.D) / 2, Math.max(3, Math.round(p.n || 6))); break;
    case 'import': {
      const mesh = new w.Mesh({ numProp: 3, vertProperties: new Float32Array(s.mesh!.pos), triVerts: new Uint32Array(s.mesh!.idx) });
      mesh.merge();
      m = new Manifold(mesh);
      const k = (Number(p.S) || 100) / 100;
      if (k !== 1) m = m.scale(k);
      break;
    }
  }
  return m.rotate([s.rx || 0, s.ry || 0, s.rz || 0]).translate([s.x || 0, s.y || 0, s.z || 0]);
}

export interface Result {
  pos: Float32Array; idx: Uint32Array; volume: number; area: number;
  min: [number, number, number]; max: [number, number, number]; tris: number; errors: string[];
}

export async function compute(shapes: Shape[]): Promise<Result | null> {
  const w = await manifold();
  const errors: string[] = [];
  const parts: { m: M; hole: boolean }[] = [];
  for (const s of shapes) {
    try {
      const m = build(w, s);
      if (s.kind === 'import' && m.isEmpty()) throw new Error('nicht geschlossen');
      parts.push({ m, hole: s.hole });
    } catch (e: any) { errors.push(`${s.name}: ${s.kind === 'import' ? 'Modell ist nicht geschlossen (Löcher in der Oberfläche) und kann nicht verrechnet werden' : String(e?.message || e)}`); }
  }
  const adds = parts.filter((x) => !x.hole).map((x) => x.m), holes = parts.filter((x) => x.hole).map((x) => x.m);
  if (!adds.length) return null;
  let r = adds.length === 1 ? adds[0] : w.Manifold.union(adds);
  if (holes.length) r = r.subtract(holes.length === 1 ? holes[0] : w.Manifold.union(holes));
  if (r.isEmpty()) return { pos: new Float32Array(), idx: new Uint32Array(), volume: 0, area: 0, min: [0, 0, 0], max: [0, 0, 0], tris: 0, errors: [...errors, 'Es bleibt nichts übrig (alles abgezogen).'] };
  const mesh = r.getMesh();
  const np = mesh.numProp;
  const pos = new Float32Array((mesh.vertProperties.length / np) * 3);
  for (let i = 0, j = 0; i < mesh.vertProperties.length; i += np) { pos[j++] = mesh.vertProperties[i]; pos[j++] = mesh.vertProperties[i + 1]; pos[j++] = mesh.vertProperties[i + 2]; }
  const bb = r.boundingBox();
  const out: Result = {
    pos, idx: new Uint32Array(mesh.triVerts), volume: r.volume(), area: r.surfaceArea(),
    min: [bb.min[0], bb.min[1], bb.min[2]], max: [bb.max[0], bb.max[1], bb.max[2]], tris: mesh.triVerts.length / 3, errors,
  };
  for (const x of [...adds, ...holes, r]) try { x.delete?.(); } catch { /* schon frei */ }
  return out;
}

// ---------- Export ----------
export function toStl(r: Result, name = 'OpenSuite'): Uint8Array {
  const n = r.idx.length / 3;
  const buf = new ArrayBuffer(84 + n * 50), dv = new DataView(buf);
  const head = new TextEncoder().encode(`${name} – OpenSuite 3D-Druck, mm`.slice(0, 79));
  new Uint8Array(buf).set(head, 0);
  dv.setUint32(80, n, true);
  let o = 84;
  for (let t = 0; t < n; t++) {
    const a = r.idx[t * 3] * 3, b = r.idx[t * 3 + 1] * 3, c = r.idx[t * 3 + 2] * 3, P = r.pos;
    const ux = P[b] - P[a], uy = P[b + 1] - P[a + 1], uz = P[b + 2] - P[a + 2], vx = P[c] - P[a], vy = P[c + 1] - P[a + 1], vz = P[c + 2] - P[a + 2];
    let nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
    const l = Math.hypot(nx, ny, nz) || 1; nx /= l; ny /= l; nz /= l;
    for (const v of [nx, ny, nz]) { dv.setFloat32(o, v, true); o += 4; }
    for (const i of [a, b, c]) for (let k = 0; k < 3; k++) { dv.setFloat32(o, P[i + k], true); o += 4; }
    o += 2;
  }
  return new Uint8Array(buf);
}

export async function to3mf(r: Result, name = 'OpenSuite'): Promise<Blob> {
  const { default: JSZip } = await import('jszip');
  const z = new JSZip();
  const v: string[] = [], t: string[] = [];
  for (let i = 0; i < r.pos.length; i += 3) v.push(`<vertex x="${+r.pos[i].toFixed(4)}" y="${+r.pos[i + 1].toFixed(4)}" z="${+r.pos[i + 2].toFixed(4)}"/>`);
  for (let i = 0; i < r.idx.length; i += 3) t.push(`<triangle v1="${r.idx[i]}" v2="${r.idx[i + 1]}" v3="${r.idx[i + 2]}"/>`);
  const esc = (s: string) => s.replace(/[<&"]/g, (c) => ({ '<': '&lt;', '&': '&amp;', '"': '&quot;' })[c]!);
  z.file('[Content_Types].xml', '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>');
  z.file('_rels/.rels', '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>');
  z.file('3D/3dmodel.model', `<?xml version="1.0" encoding="UTF-8"?>\n<model unit="millimeter" xml:lang="de-CH" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><metadata name="Title">${esc(name)}</metadata><metadata name="Application">OpenSuite</metadata><resources><object id="1" type="model" name="${esc(name)}"><mesh><vertices>${v.join('')}</vertices><triangles>${t.join('')}</triangles></mesh></object></resources><build><item objectid="1"/></build></model>`);
  return z.generateAsync({ type: 'blob', compression: 'DEFLATE', mimeType: 'model/3mf' });
}

export const CAD_EXT = ['step', 'stp', 'iges', 'igs'];
export const MODEL_EXT = ['stl', 'obj', '3mf', 'ply', 'glb', 'gltf', ...CAD_EXT];

/** STEP/IGES (CAD) mit OpenCascade in Dreiecke umwandeln, Einheit mm */
let occt: Promise<any> | null = null;
async function readCad(file: File, ext: string): Promise<{ pos: number[]; idx: number[] }> {
  if (!occt) occt = Promise.all([import('occt-import-js'), import('occt-import-js/dist/occt-import-js.wasm?url')])
    .then(([m, w]) => ((m as any).default || m)({ locateFile: () => (w as any).default }));
  const o = await occt;
  const data = new Uint8Array(await file.arrayBuffer());
  const params = { linearUnit: 'millimeter', linearDeflectionType: 'bounding_box_ratio', linearDeflection: 0.001, angularDeflection: 0.3 };
  const r = ext.startsWith('st') ? o.ReadStepFile(data, params) : o.ReadIgesFile(data, params);
  if (!r?.success || !r.meshes?.length) throw new Error('CAD-Datei konnte nicht gelesen werden (beschädigt oder keine Volumenkörper)');
  const pos: number[] = [], idx: number[] = [];
  for (const m of r.meshes) {
    const base = pos.length / 3;
    const p = m.attributes.position.array as number[];
    for (let i = 0; i < p.length; i++) pos.push(p[i]);
    const ix = m.index.array as number[];
    for (let i = 0; i < ix.length; i++) idx.push(base + ix[i]);
  }
  return placeOnBed(pos, idx);
}

function placeOnBed(pos: number[], idx: number[]) {
  let x0 = Infinity, y0 = Infinity, z0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (let i = 0; i < pos.length; i += 3) { x0 = Math.min(x0, pos[i]); x1 = Math.max(x1, pos[i]); y0 = Math.min(y0, pos[i + 1]); y1 = Math.max(y1, pos[i + 1]); z0 = Math.min(z0, pos[i + 2]); }
  const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
  for (let i = 0; i < pos.length; i += 3) { pos[i] -= cx; pos[i + 1] -= cy; pos[i + 2] -= z0; }
  return { pos, idx };
}

/** 3D-Datei einlesen → Dreiecke für eine Import-Form */
export async function readModel(file: File): Promise<{ pos: number[]; idx: number[] }> {
  const THREE = await import('three');
  const ext = file.name.split('.').pop()!.toLowerCase();
  let obj: any;
  if (ext === 'stl') { const { STLLoader } = await import('three/examples/jsm/loaders/STLLoader.js'); obj = new THREE.Mesh(new STLLoader().parse(await file.arrayBuffer())); }
  else if (ext === 'obj') { const { OBJLoader } = await import('three/examples/jsm/loaders/OBJLoader.js'); obj = new OBJLoader().parse(await file.text()); }
  else if (ext === '3mf') { const { ThreeMFLoader } = await import('three/examples/jsm/loaders/3MFLoader.js'); obj = new ThreeMFLoader().parse(await file.arrayBuffer()); }
  else if (ext === 'ply') { const { PLYLoader } = await import('three/examples/jsm/loaders/PLYLoader.js'); obj = new THREE.Mesh(new PLYLoader().parse(await file.arrayBuffer())); }
  else if (ext === 'glb' || ext === 'gltf') { const { GLTFLoader } = await import('three/examples/jsm/loaders/GLTFLoader.js'); obj = (await new GLTFLoader().parseAsync((ext === 'glb' ? await file.arrayBuffer() : await file.text()) as any, '')).scene; obj.scale.setScalar(1000); obj.rotation.x = Math.PI / 2; }
  else if (CAD_EXT.includes(ext)) return readCad(file, ext);
  else throw new Error('Nicht unterstützt. Möglich: ' + MODEL_EXT.map((e) => e.toUpperCase()).join(', '));
  obj.updateMatrixWorld(true);
  const pos: number[] = [], idx: number[] = [];
  obj.traverse((m: any) => {
    if (!m.isMesh) return;
    const g = m.geometry.index ? m.geometry.toNonIndexed() : m.geometry;
    const a = g.attributes.position, v = new THREE.Vector3();
    const base = pos.length / 3;
    for (let i = 0; i < a.count; i++) { v.fromBufferAttribute(a, i).applyMatrix4(m.matrixWorld); pos.push(v.x, v.y, v.z); idx.push(base + i); }
  });
  if (!idx.length) throw new Error('Keine Dreiecke im Modell');
  return placeOnBed(pos, idx); // auf die Druckplatte stellen, mittig
}

export const MATERIALS: [string, number][] = [['PLA', 1.24], ['PETG', 1.27], ['ABS', 1.04], ['ASA', 1.07], ['TPU', 1.21]];
