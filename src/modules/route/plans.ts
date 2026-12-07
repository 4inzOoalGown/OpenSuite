// Grundrisse als Vektorlinien für den Trassenplaner: IFC (Schnitt durch ein Geschoss) und DXF/DWG.
// Ergebnis: Strecken in Plan-Koordinaten (m), x nach rechts, y nach oben.
import * as THREE from 'three';
import type { Model } from '../bim/ifc';

export interface VecPlan { name: string; segs: Float32Array; note: string }
export interface Storey { id: number; name: string; base: number; top: number }

// Bauteile, die im Grundriss geschnitten werden (keine Decken, Räume, Öffnungskörper)
const CUT = /^IFC(WALL|WALLSTANDARDCASE|COLUMN|CURTAINWALL|DOOR|WINDOW|STAIR|STAIRFLIGHT|RAILING|BUILDINGELEMENTPROXY|MEMBER|PLATE|FURNISHINGELEMENT|FURNITURE|FLOWTERMINAL|DISTRIBUTIONBOARD|ELECTRICAPPLIANCE)$/;

/** Geschosse mit Fussboden-Höhe (aus der Geometrie, robust gegen verschobene Koordinaten) */
export function storeys(m: Model): Storey[] {
  const byStorey = new Map<number, number[]>();
  for (const [eid, st] of m.storeyOf) {
    const t = m.typeOf.get(eid) || '';
    if (!/^IFC(WALL|WALLSTANDARDCASE|COLUMN|SLAB)$/.test(t)) continue;
    for (const mesh of m.meshes.get(eid) || []) {
      mesh.geometry.computeBoundingBox();
      const b = mesh.geometry.boundingBox!;
      let a = byStorey.get(st); if (!a) byStorey.set(st, (a = []));
      a.push(t === 'IFCSLAB' ? b.max.y : b.min.y);
    }
  }
  const names = new Map<number, string>();
  const walk = (n: Model['tree']) => { if (n.type === 'IFCBUILDINGSTOREY') names.set(n.id, n.name || `Geschoss ${names.size + 1}`); n.children.forEach(walk); };
  walk(m.tree);
  const list = [...names].map(([id, name]) => {
    const v = (byStorey.get(id) || []).sort((a, b) => a - b);
    // häufigster tiefer Wert: Unterkante Wände ≈ Oberkante Boden
    return { id, name, base: v.length ? v[Math.floor(v.length * 0.2)] : 0, top: 0 };
  }).sort((a, b) => a.base - b.base);
  list.forEach((s, i) => (s.top = list[i + 1]?.base ?? s.base + 3));
  return list;
}

/** Horizontaler Schnitt durch alle Bauteile auf Höhe h (web-ifc: Y oben) */
export function ifcSection(m: Model, h: number): Float32Array {
  const out: number[] = [];
  const v = [new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3()];
  for (const [eid, list] of m.meshes) {
    if (!CUT.test(m.typeOf.get(eid) || '')) continue;
    for (const mesh of list) {
      const g = mesh.geometry;
      g.computeBoundingBox();
      if (g.boundingBox!.min.y > h || g.boundingBox!.max.y < h) continue;
      const P = g.attributes.position.array as ArrayLike<number>, I = g.index ? (g.index.array as ArrayLike<number>) : null;
      const nT = I ? I.length / 3 : P.length / 9;
      for (let t = 0; t < nT; t++) {
        for (let k = 0; k < 3; k++) { const i = I ? I[t * 3 + k] : t * 3 + k; v[k].set(P[i * 3], P[i * 3 + 1], P[i * 3 + 2]); }
        const pts: [number, number][] = [];
        for (let k = 0; k < 3; k++) {
          const a = v[k], b = v[(k + 1) % 3], da = a.y - h, db = b.y - h;
          if ((da < 0) !== (db < 0) && da !== db) { const s = da / (da - db); pts.push([a.x + (b.x - a.x) * s, -(a.z + (b.z - a.z) * s)]); }
        }
        if (pts.length === 2 && Math.hypot(pts[1][0] - pts[0][0], pts[1][1] - pts[0][1]) > 1e-4) out.push(pts[0][0], pts[0][1], pts[1][0], pts[1][1]);
      }
    }
  }
  return new Float32Array(out);
}

/** Gebäude eines Geschosses für die 3D-Ansicht (Z oben, Fussboden auf 0), halbdurchsichtig */
export function ifcStorey3D(m: Model, st: Storey): THREE.Group {
  const g = new THREE.Group();
  const mat = new THREE.MeshStandardMaterial({ color: 0xb8bcc0, transparent: true, opacity: 0.28, depthWrite: false, side: THREE.DoubleSide, roughness: 0.9 });
  const pos: number[] = [];
  for (const [eid, list] of m.meshes) {
    const t = m.typeOf.get(eid) || '';
    if (t === 'IFCSPACE' || t === 'IFCOPENINGELEMENT') continue;
    for (const mesh of list) {
      const geo = mesh.geometry; geo.computeBoundingBox();
      const b = geo.boundingBox!;
      if (b.max.y < st.base - 0.05 || b.min.y > st.top + 0.05) continue; // nur dieses Geschoss (mit Decke darüber)
      const P = geo.attributes.position.array as ArrayLike<number>, I = geo.index ? (geo.index.array as ArrayLike<number>) : null;
      const n = I ? I.length : P.length / 3;
      for (let k = 0; k < n; k++) { const i = I ? I[k] : k; pos.push(P[i * 3], -P[i * 3 + 2], P[i * 3 + 1] - st.base); }
    }
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.computeVertexNormals();
  g.add(new THREE.Mesh(geo, mat));
  return g;
}

/** DXF-Zeichnung → Strecken in m (Einheit der Zeichnung: Faktor zu m) */
export function drawingSegs(d: { polys: { pts: [number, number][]; closed: boolean }[]; circles: { c: [number, number]; r: number }[]; arcs: { c: [number, number]; r: number; a0: number; a1: number }[] }, k: number): Float32Array {
  const out: number[] = [];
  for (const p of d.polys) {
    for (let i = 1; i < p.pts.length; i++) out.push(p.pts[i - 1][0] * k, p.pts[i - 1][1] * k, p.pts[i][0] * k, p.pts[i][1] * k);
    if (p.closed && p.pts.length > 2) { const a = p.pts[p.pts.length - 1], b = p.pts[0]; out.push(a[0] * k, a[1] * k, b[0] * k, b[1] * k); }
  }
  const arc = (c: [number, number], r: number, a0: number, a1: number) => {
    let s = (a0 * Math.PI) / 180, e = (a1 * Math.PI) / 180; if (e <= s) e += 2 * Math.PI;
    const n = Math.max(6, Math.ceil(((e - s) * 24) / Math.PI));
    for (let i = 0; i < n; i++) { const t0 = s + ((e - s) * i) / n, t1 = s + ((e - s) * (i + 1)) / n; out.push((c[0] + r * Math.cos(t0)) * k, (c[1] + r * Math.sin(t0)) * k, (c[0] + r * Math.cos(t1)) * k, (c[1] + r * Math.sin(t1)) * k); }
  };
  for (const c of d.circles) arc(c.c, c.r, 0, 360);
  for (const a of d.arcs) arc(a.c, a.r, a.a0, a.a1);
  return new Float32Array(out);
}

/** Einheit einer DXF raten: Ausdehnung > 2000 → mm, > 200 → cm, sonst m */
export function guessUnit(segs: Float32Array): number {
  let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
  for (let i = 0; i < segs.length; i += 2) { x0 = Math.min(x0, segs[i]); x1 = Math.max(x1, segs[i]); y0 = Math.min(y0, segs[i + 1]); y1 = Math.max(y1, segs[i + 1]); }
  const ext = Math.max(x1 - x0, y1 - y0);
  return ext > 2000 ? 0.001 : ext > 200 ? 0.01 : 1;
}

export function bounds(segs: Float32Array): [number, number, number, number] | null {
  if (!segs.length) return null;
  let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
  for (let i = 0; i < segs.length; i += 2) { x0 = Math.min(x0, segs[i]); x1 = Math.max(x1, segs[i]); y0 = Math.min(y0, segs[i + 1]); y1 = Math.max(y1, segs[i + 1]); }
  return [x0, y0, x1, y1];
}

/** Rasterindex der Endpunkte für schnellen Fang */
export function snapIndex(segs: Float32Array, cell = 0.5) {
  const grid = new Map<string, number[]>();
  for (let i = 0; i < segs.length; i += 2) {
    const k = Math.floor(segs[i] / cell) + ',' + Math.floor(segs[i + 1] / cell);
    let a = grid.get(k); if (!a) grid.set(k, (a = [])); a.push(segs[i], segs[i + 1]);
  }
  return (x: number, y: number, tol: number): [number, number] | null => {
    let best: [number, number] | null = null, bd = tol;
    const r = Math.ceil(tol / cell), cx = Math.floor(x / cell), cy = Math.floor(y / cell);
    for (let i = -r; i <= r; i++) for (let j = -r; j <= r; j++) {
      const a = grid.get(cx + i + ',' + (cy + j)); if (!a) continue;
      for (let k = 0; k < a.length; k += 2) { const d = Math.hypot(a[k] - x, a[k + 1] - y); if (d < bd) { bd = d; best = [a[k], a[k + 1]]; } }
    }
    return best;
  };
}
