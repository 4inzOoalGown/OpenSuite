import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import type { Camera, MeshData, Plane, V3 } from './api';
import { b64f32, b64u32 } from './model';

export interface Pick { model: string; index: number; point: V3 }
export interface Section { id: number; axis: 'x' | 'y' | 'z'; value: number; flip: boolean }
export interface Measure { id: number; a: V3; b: V3 }

interface Loaded {
  id: string;
  mesh: THREE.Mesh;
  pos: Float32Array;
  idx: Uint32Array;
  ranges: Uint32Array;
  boxes: Float32Array;
  base: Uint8Array;
  colors: THREE.BufferAttribute;
  hidden: Uint8Array;
  origin: V3;
  world: number[];
  visible: boolean;
  count: number;
}

const HIGHLIGHT: V3 = [0.86, 0.12, 0.74];

function mul(a: number[], b: number[]) {
  const r = new Array(16).fill(0);
  for (let c = 0; c < 4; c++) for (let row = 0; row < 4; row++) for (let k = 0; k < 4; k++) r[c * 4 + row] += a[k * 4 + row] * b[c * 4 + k];
  return r;
}
const translate = (x: number, y: number, z: number) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1];

function fillBase(base: Uint8Array, ranges: Uint32Array, n: number, colorOf: (i: number) => V3) {
  for (let e = 0; e < n; e++) {
    const c = colorOf(e);
    const vs = ranges[e * 4], vc = ranges[e * 4 + 1];
    for (let v = vs; v < vs + vc; v++) { base[v * 3] = c[0] * 255; base[v * 3 + 1] = c[1] * 255; base[v * 3 + 2] = c[2] * 255; }
  }
}

export class Viewer {
  readonly renderer: THREE.WebGLRenderer;
  readonly scene = new THREE.Scene();
  readonly camera: THREE.PerspectiveCamera;
  readonly controls: OrbitControls;
  readonly models = new Map<string, Loaded>();
  origin: V3 | null = null;
  sections: Section[] = [];
  measures: Measure[] = [];
  selection: { model: string; index: number }[] = [];
  lastRenderMs = 0;
  frames = 0;
  userMoved = false;
  onRender: (() => void) | null = null;
  private material: THREE.MeshPhongMaterial;
  private faint: THREE.MeshPhongMaterial;
  private ghost: Map<string, Set<number>> | null = null;
  private measureGroup = new THREE.Group();
  private roomGroup = new THREE.Group();
  private labels: HTMLDivElement;
  private dirty = true;
  private raf = 0;
  private host: HTMLElement;
  private ro: ResizeObserver;
  private tint = new Map<string, Map<number, V3>>();
  private pending: V3 | null = null;
  private pendingMarker: THREE.Mesh | null = null;

  constructor(host: HTMLElement, labels: HTMLDivElement) {
    this.host = host;
    this.labels = labels;
    this.renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: false });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.renderer.localClippingEnabled = true;
    host.appendChild(this.renderer.domElement);
    this.camera = new THREE.PerspectiveCamera(50, 1, 0.05, 5000);
    this.camera.up.set(0, 0, 1);
    this.camera.position.set(20, -20, 15);
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.enableDamping = false;
    this.controls.screenSpacePanning = true;
    this.controls.addEventListener('change', () => this.invalidate());
    this.controls.addEventListener('start', () => { this.userMoved = true; });
    this.material = new THREE.MeshPhongMaterial({ vertexColors: true, flatShading: true, side: THREE.DoubleSide, shininess: 12, clippingPlanes: [] });
    this.faint = new THREE.MeshPhongMaterial({ vertexColors: true, flatShading: true, side: THREE.DoubleSide, transparent: true, opacity: 0.12, depthWrite: false, clippingPlanes: [] });
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0x8a8a8a, 2.2));
    const sun = new THREE.DirectionalLight(0xffffff, 1.4);
    sun.position.set(0.4, -0.6, 1);
    this.camera.add(sun);
    this.scene.add(this.camera);
    this.scene.add(this.measureGroup);
    this.scene.add(this.roomGroup);
    this.setTheme(false);
    this.ro = new ResizeObserver(() => this.resize());
    this.ro.observe(host);
    this.resize();
  }

  dispose() {
    cancelAnimationFrame(this.raf);
    this.ro.disconnect();
    this.controls.dispose();
    for (const m of this.models.values()) m.mesh.geometry.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }

  setTheme(dark: boolean) {
    this.scene.background = new THREE.Color(dark ? 0x1c1d20 : 0xeef0f3);
    this.invalidate();
  }

  resize() {
    const w = Math.max(1, this.host.clientWidth);
    const h = Math.max(1, this.host.clientHeight);
    this.renderer.setSize(w, h, false);
    this.renderer.domElement.style.width = `${w}px`;
    this.renderer.domElement.style.height = `${h}px`;
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.invalidate();
  }

  invalidate() {
    this.dirty = true;
    if (!this.raf) this.raf = requestAnimationFrame(() => { this.raf = 0; this.renderNow(); });
  }

  renderNow() {
    if (!this.dirty) return;
    this.dirty = false;
    const t0 = performance.now();
    this.renderer.render(this.scene, this.camera);
    this.lastRenderMs = performance.now() - t0;
    this.frames++;
    this.updateLabels();
    this.onRender?.();
  }

  toView(p: V3): THREE.Vector3 {
    const o = this.origin ?? [0, 0, 0];
    return new THREE.Vector3(p[0] - o[0], p[1] - o[1], p[2] - o[2]);
  }
  toWorld(v: THREE.Vector3): V3 {
    const o = this.origin ?? [0, 0, 0];
    return [v.x + o[0], v.y + o[1], v.z + o[2]];
  }

  setModel(id: string, data: MeshData, transform: number[], visible: boolean, colorOf: (i: number) => V3) {
    this.removeModel(id);
    if (!this.origin) this.origin = data.origin;
    const pos = b64f32(data.positions);
    const idx = b64u32(data.indices);
    const ranges = b64u32(data.ranges);
    const boxes = b64f32(data.boxes);
    const n = ranges.length / 4;
    const base = new Uint8Array(pos.length);
    fillBase(base, ranges, n, colorOf);
    const geom = new THREE.BufferGeometry();
    geom.setAttribute('position', new THREE.BufferAttribute(pos, 3));
    const colors = new THREE.BufferAttribute(base.slice(), 3, true);
    geom.setAttribute('color', colors);
    geom.setIndex(new THREE.BufferAttribute(idx, 1));
    geom.computeBoundingSphere();
    const mesh = new THREE.Mesh(geom, this.ghost ? [this.material, this.faint] : this.material);
    mesh.matrixAutoUpdate = false;
    mesh.frustumCulled = false;
    const l: Loaded = { id, mesh, pos, idx, ranges, boxes, base, colors, hidden: new Uint8Array(n), origin: data.origin, world: transform, visible, count: n };
    this.models.set(id, l);
    if (this.ghost) this.rebuildIndex(l);
    this.applyMatrix(l);
    mesh.visible = visible;
    this.scene.add(mesh);
    this.invalidate();
  }

  removeModel(id: string) {
    const l = this.models.get(id);
    if (!l) return;
    this.scene.remove(l.mesh);
    l.mesh.geometry.dispose();
    this.models.delete(id);
    this.selection = this.selection.filter((s) => s.model !== id);
    if (!this.models.size) this.origin = null;
    this.invalidate();
  }

  private applyMatrix(l: Loaded) {
    const o = this.origin ?? [0, 0, 0];
    const m = mul(translate(-o[0], -o[1], -o[2]), mul(l.world, translate(l.origin[0], l.origin[1], l.origin[2])));
    l.mesh.matrix.fromArray(m);
    l.mesh.matrixWorldNeedsUpdate = true;
  }

  setTransform(id: string, world: number[]) {
    const l = this.models.get(id);
    if (!l) return;
    l.world = world;
    this.applyMatrix(l);
    this.updateMeasures();
    this.invalidate();
  }

  setVisible(id: string, v: boolean) {
    const l = this.models.get(id);
    if (!l) return;
    l.visible = v;
    l.mesh.visible = v;
    this.invalidate();
  }

  private rebuildIndex(l: Loaded) {
    const g = this.ghost?.get(l.id);
    const geom = l.mesh.geometry;
    geom.clearGroups();
    if (!this.ghost) {
      let total = 0;
      for (let e = 0; e < l.count; e++) if (!l.hidden[e]) total += l.ranges[e * 4 + 3];
      if (total === l.idx.length) { geom.setIndex(new THREE.BufferAttribute(l.idx, 1)); return; }
    }
    const solid: number[] = [], faint: number[] = [];
    let ns = 0, nf = 0;
    for (let e = 0; e < l.count; e++) {
      if (l.hidden[e]) continue;
      const c = l.ranges[e * 4 + 3];
      if (!this.ghost || g?.has(e)) { solid.push(e); ns += c; } else { faint.push(e); nf += c; }
    }
    const out = new Uint32Array(ns + nf);
    let o = 0;
    for (const e of [...solid, ...faint]) {
      const s0 = l.ranges[e * 4 + 2], c = l.ranges[e * 4 + 3];
      out.set(l.idx.subarray(s0, s0 + c), o);
      o += c;
    }
    geom.setIndex(new THREE.BufferAttribute(out, 1));
    if (this.ghost) { geom.addGroup(0, ns, 0); geom.addGroup(ns, nf, 1); }
  }

  setGhost(items: { model: string; index: number }[] | null) {
    if (!items && !this.ghost) return;
    if (items) {
      this.ghost = new Map();
      for (const it of items) {
        let s = this.ghost.get(it.model);
        if (!s) { s = new Set(); this.ghost.set(it.model, s); }
        s.add(it.index);
      }
    } else this.ghost = null;
    for (const l of this.models.values()) {
      l.mesh.material = this.ghost ? [this.material, this.faint] : this.material;
      this.rebuildIndex(l);
    }
    this.invalidate();
  }

  ghosted() { return !!this.ghost; }

  hide(items: { model: string; index: number }[]) {
    const touched = new Set<Loaded>();
    for (const it of items) {
      const l = this.models.get(it.model);
      if (!l) continue;
      l.hidden[it.index] = 1;
      touched.add(l);
    }
    touched.forEach((l) => this.rebuildIndex(l));
    this.invalidate();
  }

  show(items: { model: string; index: number }[]) {
    const touched = new Set<Loaded>();
    for (const it of items) {
      const l = this.models.get(it.model);
      if (!l || !l.hidden[it.index]) continue;
      l.hidden[it.index] = 0;
      touched.add(l);
    }
    touched.forEach((l) => this.rebuildIndex(l));
    this.invalidate();
  }

  isolate(items: { model: string; index: number }[]) {
    const keep = new Map<string, Set<number>>();
    for (const it of items) {
      let s = keep.get(it.model);
      if (!s) { s = new Set(); keep.set(it.model, s); }
      s.add(it.index);
    }
    for (const l of this.models.values()) {
      const k = keep.get(l.id);
      for (let e = 0; e < l.count; e++) l.hidden[e] = k?.has(e) ? 0 : 1;
      this.rebuildIndex(l);
    }
    this.invalidate();
  }

  showAll() {
    for (const l of this.models.values()) {
      l.hidden.fill(0);
      this.rebuildIndex(l);
    }
    this.invalidate();
  }

  hiddenItems() {
    const out: { model: string; index: number }[] = [];
    for (const l of this.models.values()) for (let e = 0; e < l.count; e++) if (l.hidden[e]) out.push({ model: l.id, index: e });
    return out;
  }

  screenOf(p: V3) {
    const v = this.toView(p).project(this.camera);
    const r = this.renderer.domElement.getBoundingClientRect();
    return { x: r.left + ((v.x + 1) / 2) * r.width, y: r.top + ((1 - v.y) / 2) * r.height };
  }

  centerOf(model: string, index: number): V3 | null {
    const b = this.boxOf([{ model, index }]);
    return b ? [(b.min[0] + b.max[0]) / 2, (b.min[1] + b.max[1]) / 2, (b.min[2] + b.max[2]) / 2] : null;
  }

  visibleCount() {
    let n = 0;
    for (const l of this.models.values()) if (l.visible) for (let e = 0; e < l.count; e++) if (!l.hidden[e] && l.ranges[e * 4 + 3] > 0) n++;
    return n;
  }
  hiddenCount() {
    let n = 0;
    for (const l of this.models.values()) for (let e = 0; e < l.count; e++) if (l.hidden[e]) n++;
    return n;
  }
  triangles() {
    let n = 0;
    for (const l of this.models.values()) if (l.visible) n += (l.mesh.geometry.index?.count ?? 0) / 3;
    return n;
  }

  private paint(l: Loaded, e: number, c: V3 | null) {
    const vs = l.ranges[e * 4], vc = l.ranges[e * 4 + 1];
    const arr = l.colors.array as Uint8Array;
    for (let v = vs; v < vs + vc; v++) {
      if (c) { arr[v * 3] = c[0] * 255; arr[v * 3 + 1] = c[1] * 255; arr[v * 3 + 2] = c[2] * 255; }
      else { arr[v * 3] = l.base[v * 3]; arr[v * 3 + 1] = l.base[v * 3 + 1]; arr[v * 3 + 2] = l.base[v * 3 + 2]; }
    }
    l.colors.needsUpdate = true;
  }

  private repaint() {
    for (const l of this.models.values()) {
      (l.colors.array as Uint8Array).set(l.base);
      const t = this.tint.get(l.id);
      if (t) for (const [e, c] of t) this.paint(l, e, c);
      l.colors.needsUpdate = true;
    }
    for (const s of this.selection) {
      const l = this.models.get(s.model);
      if (l) this.paint(l, s.index, HIGHLIGHT);
    }
    this.invalidate();
  }

  recolor(id: string, colorOf: (i: number) => V3) {
    const l = this.models.get(id);
    if (!l) return;
    fillBase(l.base, l.ranges, l.count, colorOf);
    this.repaint();
  }

  setColors(items: { model: string; index: number; color: V3 }[]) {
    this.tint.clear();
    for (const it of items) {
      let m = this.tint.get(it.model);
      if (!m) { m = new Map(); this.tint.set(it.model, m); }
      m.set(it.index, it.color);
    }
    this.repaint();
  }

  select(items: { model: string; index: number }[]) {
    this.selection = items.filter((i) => this.models.has(i.model));
    this.repaint();
  }

  setSections(s: Section[]) {
    this.sections = s;
    this.material.clippingPlanes = s.map((p) => {
      const n = new THREE.Vector3(p.axis === 'x' ? 1 : 0, p.axis === 'y' ? 1 : 0, p.axis === 'z' ? 1 : 0);
      const o = this.origin ?? [0, 0, 0];
      const k = p.axis === 'x' ? 0 : p.axis === 'y' ? 1 : 2;
      const local = p.value - o[k];
      return p.flip ? new THREE.Plane(n, -local) : new THREE.Plane(n.negate(), local);
    });
    this.faint.clippingPlanes = this.material.clippingPlanes;
    this.material.needsUpdate = true;
    this.faint.needsUpdate = true;
    this.invalidate();
  }

  private clipped(v: THREE.Vector3) {
    return (this.material.clippingPlanes ?? []).some((p) => p.distanceToPoint(v) < 0);
  }

  worldBox(onlyVisible = true): { min: V3; max: V3 } | null {
    const b = new THREE.Box3();
    let any = false;
    for (const l of this.models.values()) {
      if (onlyVisible && !l.visible) continue;
      for (let e = 0; e < l.count; e++) {
        if (onlyVisible && l.hidden[e]) continue;
        if (l.ranges[e * 4 + 3] === 0) continue;
        const eb = this.elementBox(l, e);
        b.union(eb);
        any = true;
      }
    }
    if (!any) return null;
    return { min: this.toWorld(b.min), max: this.toWorld(b.max) };
  }

  private elementBox(l: Loaded, e: number) {
    const bx = l.boxes;
    const box = new THREE.Box3(new THREE.Vector3(bx[e * 6], bx[e * 6 + 1], bx[e * 6 + 2]), new THREE.Vector3(bx[e * 6 + 3], bx[e * 6 + 4], bx[e * 6 + 5]));
    return box.applyMatrix4(l.mesh.matrix);
  }

  boxOf(items: { model: string; index: number }[]): { min: V3; max: V3 } | null {
    const b = new THREE.Box3();
    let any = false;
    for (const it of items) {
      const l = this.models.get(it.model);
      if (!l || l.ranges[it.index * 4 + 3] === 0) continue;
      b.union(this.elementBox(l, it.index));
      any = true;
    }
    return any ? { min: this.toWorld(b.min), max: this.toWorld(b.max) } : null;
  }

  fit(box: { min: V3; max: V3 } | null, dir: V3 = [1, -1, 0.75]) {
    if (!box) return;
    const min = this.toView(box.min), max = this.toView(box.max);
    const c = min.clone().add(max).multiplyScalar(0.5);
    const r = Math.max(min.distanceTo(max) / 2, 0.5);
    const d = new THREE.Vector3(...dir).normalize();
    const dist = r / Math.sin((this.camera.fov * Math.PI) / 360) * 1.05;
    this.camera.position.copy(c).addScaledVector(d, dist);
    this.camera.near = Math.max(0.01, dist / 1000);
    this.camera.far = dist * 20 + r * 4;
    this.camera.updateProjectionMatrix();
    this.controls.target.copy(c);
    this.controls.update();
    this.invalidate();
  }

  fitAll(dir?: V3) {
    this.fit(this.worldBox(), dir);
  }

  ray(x: number, y: number) {
    const rect = this.renderer.domElement.getBoundingClientRect();
    const ndc = new THREE.Vector2(((x - rect.left) / rect.width) * 2 - 1, -((y - rect.top) / rect.height) * 2 + 1);
    const rc = new THREE.Raycaster();
    rc.setFromCamera(ndc, this.camera);
    return rc.ray;
  }

  pick(x: number, y: number): Pick | null {
    const ray = this.ray(x, y);
    let best: { t: number; model: string; index: number; p: THREE.Vector3 } | null = null;
    const v0 = new THREE.Vector3(), v1 = new THREE.Vector3(), v2 = new THREE.Vector3(), hit = new THREE.Vector3();
    for (const l of this.models.values()) {
      if (!l.visible) continue;
      const inv = l.mesh.matrix.clone().invert();
      const lr = ray.clone().applyMatrix4(inv);
      const cands: { e: number; t: number }[] = [];
      const box = new THREE.Box3();
      const bx = l.boxes;
      for (let e = 0; e < l.count; e++) {
        if (l.hidden[e] || l.ranges[e * 4 + 3] === 0 || (this.ghost && !this.ghost.get(l.id)?.has(e))) continue;
        box.min.set(bx[e * 6], bx[e * 6 + 1], bx[e * 6 + 2]);
        box.max.set(bx[e * 6 + 3], bx[e * 6 + 4], bx[e * 6 + 5]);
        const p = lr.intersectBox(box.expandByScalar(1e-4), hit);
        if (p) cands.push({ e, t: lr.origin.distanceTo(p) });
      }
      cands.sort((a, b) => a.t - b.t);
      let lbest = Infinity;
      for (const c of cands) {
        if (c.t > lbest) break;
        const s = l.ranges[c.e * 4 + 2], n = l.ranges[c.e * 4 + 3];
        for (let i = s; i < s + n; i += 3) {
          const a = l.idx[i] * 3, b = l.idx[i + 1] * 3, d = l.idx[i + 2] * 3;
          v0.set(l.pos[a], l.pos[a + 1], l.pos[a + 2]);
          v1.set(l.pos[b], l.pos[b + 1], l.pos[b + 2]);
          v2.set(l.pos[d], l.pos[d + 1], l.pos[d + 2]);
          const p = lr.intersectTriangle(v0, v1, v2, false, hit);
          if (!p) continue;
          const t = lr.origin.distanceTo(p);
          if (t >= lbest) continue;
          const pv = p.clone().applyMatrix4(l.mesh.matrix);
          if (this.clipped(pv)) continue;
          lbest = t;
          const tw = ray.origin.distanceTo(pv);
          if (!best || tw < best.t) best = { t: tw, model: l.id, index: c.e, p: pv };
        }
      }
    }
    return best ? { model: best.model, index: best.index, point: this.toWorld(best.p) } : null;
  }

  getCamera(): Camera {
    const d = new THREE.Vector3();
    this.camera.getWorldDirection(d);
    const up = this.camera.up.clone().projectOnPlane(d).normalize();
    return { position: this.toWorld(this.camera.position), direction: [d.x, d.y, d.z], up: [up.x, up.y, up.z], fov: this.camera.fov, aspect: this.camera.aspect };
  }

  setCamera(c: Camera) {
    const p = this.toView(c.position);
    const d = new THREE.Vector3(...c.direction).normalize();
    this.camera.position.copy(p);
    const box = this.worldBox();
    const span = box ? this.toView(box.min).distanceTo(this.toView(box.max)) : 20;
    this.controls.target.copy(p.clone().addScaledVector(d, Math.max(2, span * 0.25)));
    if (c.fov > 1 && c.fov < 170) this.camera.fov = c.fov;
    this.camera.near = 0.02;
    this.camera.far = span * 20 + 100;
    this.camera.updateProjectionMatrix();
    this.controls.update();
    this.invalidate();
  }

  clippingPlanes(): Plane[] {
    return this.sections.map((s) => {
      const k = s.axis === 'x' ? 0 : s.axis === 'y' ? 1 : 2;
      const loc: V3 = [0, 0, 0];
      const c = this.worldBox()?.min ?? [0, 0, 0];
      loc[0] = c[0]; loc[1] = c[1]; loc[2] = c[2];
      loc[k] = s.value;
      const dir: V3 = [0, 0, 0];
      dir[k] = s.flip ? -1 : 1;
      return { location: loc, direction: dir };
    });
  }

  snapshot(): string {
    this.dirty = true;
    this.renderNow();
    return this.renderer.domElement.toDataURL('image/png');
  }

  setRoom(points: V3[]) {
    for (const o of [...this.roomGroup.children] as (THREE.Mesh | THREE.LineSegments)[]) {
      this.roomGroup.remove(o);
      o.geometry.dispose();
      (o.material as THREE.Material).dispose();
    }
    this.invalidate();
    if (!points.length) return null;
    const v = points.map((p) => this.toView(p));
    const g = new THREE.BufferGeometry().setFromPoints(v);
    const line = new THREE.LineSegments(new THREE.EdgesGeometry(g, 20), new THREE.LineBasicMaterial({ color: 0xe8590c, depthTest: false }));
    line.renderOrder = 9;
    this.roomGroup.add(new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color: 0xe8590c, transparent: true, opacity: 0.18, side: THREE.DoubleSide, depthWrite: false })), line);
    const b = new THREE.Box3().setFromPoints(v);
    return { min: this.toWorld(b.min), max: this.toWorld(b.max) };
  }
  roomShown() { return this.roomGroup.children.length > 0; }

  setPending(p: V3 | null) {
    this.pending = p;
    if (this.pendingMarker) { this.measureGroup.remove(this.pendingMarker); this.pendingMarker = null; }
    if (p) {
      this.pendingMarker = this.marker(p);
      this.measureGroup.add(this.pendingMarker);
    }
    this.invalidate();
  }

  private marker(p: V3) {
    const r = Math.max(0.03, this.camera.position.distanceTo(this.controls.target) / 250);
    const m = new THREE.Mesh(new THREE.SphereGeometry(r, 12, 8), new THREE.MeshBasicMaterial({ color: 0xe8590c, depthTest: false }));
    m.renderOrder = 10;
    m.position.copy(this.toView(p));
    return m;
  }

  setMeasures(list: Measure[], label: (m: Measure) => string) {
    this.measures = list;
    this.labelText = label;
    this.updateMeasures();
  }
  private labelText: (m: Measure) => string = () => '';

  private updateMeasures() {
    for (const c of [...this.measureGroup.children]) if (c !== this.pendingMarker) { this.measureGroup.remove(c); }
    this.labels.replaceChildren();
    for (const m of this.measures) {
      const g = new THREE.BufferGeometry().setFromPoints([this.toView(m.a), this.toView(m.b)]);
      const line = new THREE.Line(g, new THREE.LineBasicMaterial({ color: 0xe8590c, depthTest: false }));
      line.renderOrder = 10;
      this.measureGroup.add(line, this.marker(m.a), this.marker(m.b));
      const d = document.createElement('div');
      d.className = 'ob-mlabel';
      d.dataset.id = String(m.id);
      d.textContent = this.labelText(m);
      this.labels.appendChild(d);
    }
    if (this.pending && !this.pendingMarker) this.setPending(this.pending);
    this.invalidate();
  }

  private updateLabels() {
    const rect = this.renderer.domElement.getBoundingClientRect();
    for (const el of Array.from(this.labels.children) as HTMLDivElement[]) {
      const m = this.measures.find((x) => String(x.id) === el.dataset.id);
      if (!m) continue;
      const mid = this.toView([(m.a[0] + m.b[0]) / 2, (m.a[1] + m.b[1]) / 2, (m.a[2] + m.b[2]) / 2]).project(this.camera);
      const vis = mid.z < 1 && mid.z > -1;
      el.style.display = vis ? '' : 'none';
      el.style.transform = `translate(${((mid.x + 1) / 2) * rect.width}px, ${((1 - mid.y) / 2) * rect.height}px) translate(-50%, -130%)`;
    }
  }
}
