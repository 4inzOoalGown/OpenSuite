import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import type { V3 } from './api';
import type { MeshBuffer, Overlay } from './model';

export type ViewMode = 'shaded' | 'wireframe' | 'xray';
export interface Marker { id: string; points: V3[]; label: string; kind: 'distance' | 'angle' | 'thickness' | 'edge' | 'point' }

export const OVERLAY_COLORS: Record<string, number> = {
  boundary: 0xff8c00, nonmanifold: 0xd6336c, inconsistent: 0xf5c400, nm_vertices: 0xd6336c, degenerate: 0x9c36b5,
  duplicate: 0x1c7ed6, intersecting: 0xe03131, thin: 0x0ca678, inward: 0x7048e8, overhang: 0xf76707,
};

interface Obj {
  id: number;
  group: THREE.Group;
  geom: THREE.BufferGeometry;
  front: THREE.Mesh;
  back: THREE.Mesh;
  wire: THREE.Mesh;
  overlays: Map<string, THREE.Object3D>;
  faces: number;
  box: THREE.Box3;
}

export class Viewer {
  renderer: THREE.WebGLRenderer;
  scene = new THREE.Scene();
  camera: THREE.PerspectiveCamera;
  controls: OrbitControls;
  objects = new Map<number, Obj>();
  mode: ViewMode = 'shaded';
  selected: number | null = null;
  onRender?: () => void;
  lastRenderMs = 0;
  frames = 0;
  userMoved = false;
  private host: HTMLElement;
  private labels: HTMLElement;
  private dirty = true;
  private raf = 0;
  private ro: ResizeObserver;
  private light: THREE.DirectionalLight;
  private grid: THREE.Group;
  private markers = new Map<string, { obj: THREE.Object3D; el: HTMLDivElement; anchor: THREE.Vector3 }>();
  private clip: THREE.Plane | null = null;
  private sectionGroup = new THREE.Group();
  private pendingGroup = new THREE.Group();
  private bedGroup = new THREE.Group();
  private bed = '';
  private dark = false;
  private mats: { front: THREE.MeshStandardMaterial; frontSel: THREE.MeshStandardMaterial; back: THREE.MeshBasicMaterial; wire: THREE.MeshBasicMaterial; wireSel: THREE.MeshBasicMaterial; xray: THREE.MeshStandardMaterial; xraySel: THREE.MeshStandardMaterial };

  constructor(host: HTMLElement, labels: HTMLElement) {
    this.host = host;
    this.labels = labels;
    const r = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
    r.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    r.localClippingEnabled = true;
    host.appendChild(r.domElement);
    r.domElement.tabIndex = 0;
    r.domElement.setAttribute('aria-label', '3D view');
    this.renderer = r;
    THREE.Object3D.DEFAULT_UP.set(0, 0, 1);
    this.camera = new THREE.PerspectiveCamera(40, 1, 0.01, 10000);
    this.camera.up.set(0, 0, 1);
    this.camera.position.set(120, -160, 110);
    this.controls = new OrbitControls(this.camera, r.domElement);
    this.controls.enableDamping = false;
    this.controls.screenSpacePanning = true;
    this.controls.addEventListener('change', () => this.invalidate());
    this.controls.addEventListener('start', () => { this.userMoved = true; });
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0x606870, 1.6));
    this.light = new THREE.DirectionalLight(0xffffff, 1.4);
    this.camera.add(this.light);
    this.light.position.set(0.4, 0.8, 1);
    this.scene.add(this.camera);
    this.grid = new THREE.Group();
    this.scene.add(this.grid);
    this.scene.add(this.sectionGroup);
    this.scene.add(this.pendingGroup);
    this.scene.add(this.bedGroup);
    const side = { polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 };
    this.mats = {
      front: new THREE.MeshStandardMaterial({ color: 0xb8bcc2, roughness: 0.75, metalness: 0.05, flatShading: true, side: THREE.FrontSide, ...side }),
      frontSel: new THREE.MeshStandardMaterial({ color: 0x86b7e8, roughness: 0.7, metalness: 0.05, flatShading: true, side: THREE.FrontSide, ...side }),
      back: new THREE.MeshBasicMaterial({ color: 0xc2410c, side: THREE.BackSide, polygonOffset: true, polygonOffsetFactor: 4, polygonOffsetUnits: 8 }),
      wire: new THREE.MeshBasicMaterial({ color: 0x5f6b7a, wireframe: true }),
      wireSel: new THREE.MeshBasicMaterial({ color: 0x1c6ed6, wireframe: true }),
      xray: new THREE.MeshStandardMaterial({ color: 0x9aa4b2, transparent: true, opacity: 0.22, depthWrite: false, side: THREE.DoubleSide, flatShading: true }),
      xraySel: new THREE.MeshStandardMaterial({ color: 0x4f8fd6, transparent: true, opacity: 0.3, depthWrite: false, side: THREE.DoubleSide, flatShading: true }),
    };
    this.buildGrid(200);
    this.ro = new ResizeObserver(() => this.resize());
    this.ro.observe(host);
    this.resize();
    const loop = () => {
      this.raf = requestAnimationFrame(loop);
      this.render();
    };
    loop();
  }

  dispose() {
    cancelAnimationFrame(this.raf);
    this.ro.disconnect();
    this.controls.dispose();
    for (const id of [...this.objects.keys()]) this.remove(id);
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }

  invalidate() { this.dirty = true; }

  setTheme(dark: boolean) {
    this.dark = dark;
    this.scene.background = new THREE.Color(dark ? 0x1d2024 : 0xeef0f3);
    this.buildGrid(this.gridSize);
    this.invalidate();
  }

  private gridSize = 200;
  private buildGrid(size: number) {
    this.gridSize = size;
    this.grid.clear();
    const step = Math.pow(10, Math.floor(Math.log10(Math.max(size, 1e-6) / 10)));
    const n = Math.min(200, Math.ceil(size / step));
    const g = new THREE.GridHelper(n * step, n, this.dark ? 0x4a525c : 0xb4bac2, this.dark ? 0x30363d : 0xd5d9de);
    g.rotation.x = Math.PI / 2;
    this.grid.add(g);
    const ax = new THREE.AxesHelper(step * 2);
    this.grid.add(ax);
  }

  private resize() {
    const w = Math.max(1, this.host.clientWidth);
    const h = Math.max(1, this.host.clientHeight);
    this.renderer.setSize(w, h, false);
    this.renderer.domElement.style.width = `${w}px`;
    this.renderer.domElement.style.height = `${h}px`;
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.invalidate();
  }

  private render() {
    if (!this.dirty) return;
    this.dirty = false;
    const t0 = performance.now();
    this.renderer.render(this.scene, this.camera);
    this.lastRenderMs = performance.now() - t0;
    this.frames++;
    this.updateLabels();
    this.onRender?.();
  }

  private matsFor(id: number) {
    const sel = id === this.selected;
    if (this.mode === 'xray') return { front: sel ? this.mats.xraySel : this.mats.xray, showBack: false, wire: false };
    if (this.mode === 'wireframe') return { front: sel ? this.mats.wireSel : this.mats.wire, showBack: false, wire: true };
    return { front: sel ? this.mats.frontSel : this.mats.front, showBack: true, wire: false };
  }

  private applyMats(o: Obj) {
    const m = this.matsFor(o.id);
    o.front.material = m.front;
    o.back.visible = m.showBack;
    o.wire.visible = false;
    for (const mat of Object.values(this.mats)) mat.clippingPlanes = this.clip ? [this.clip] : [];
  }

  setMode(m: ViewMode) {
    this.mode = m;
    for (const o of this.objects.values()) this.applyMats(o);
    this.invalidate();
  }

  setSelected(id: number | null) {
    this.selected = id;
    for (const o of this.objects.values()) this.applyMats(o);
    this.invalidate();
  }

  setMesh(id: number, b: MeshBuffer, visible: boolean) {
    const old = this.objects.get(id);
    const keep = old ? [...old.overlays.keys()] : [];
    this.remove(id);
    const geom = new THREE.BufferGeometry();
    geom.setAttribute('position', new THREE.BufferAttribute(b.positions, 3));
    geom.setIndex(new THREE.BufferAttribute(b.indices, 1));
    geom.computeBoundingBox();
    geom.computeBoundingSphere();
    const group = new THREE.Group();
    group.position.set(b.origin[0], b.origin[1], b.origin[2]);
    const front = new THREE.Mesh(geom, this.mats.front);
    const back = new THREE.Mesh(geom, this.mats.back);
    const wire = new THREE.Mesh(geom, this.mats.wire);
    front.userData.objectId = id;
    group.add(back, front, wire);
    group.visible = visible;
    this.scene.add(group);
    const box = geom.boundingBox!.clone().translate(new THREE.Vector3(...b.origin));
    const o: Obj = { id, group, geom, front, back, wire, overlays: new Map(), faces: b.faces, box };
    this.objects.set(id, o);
    this.applyMats(o);
    this.updateGridSize();
    this.invalidate();
    return keep;
  }

  private updateGridSize() {
    const box = this.worldBox();
    const size = box ? Math.max(box.size[0], box.size[1], 10) * 2 : 200;
    if (Math.abs(size - this.gridSize) / this.gridSize > 0.25) this.buildGrid(size);
  }

  remove(id: number) {
    const o = this.objects.get(id);
    if (!o) return;
    this.scene.remove(o.group);
    for (const ov of o.overlays.values()) disposeObj(ov);
    o.geom.dispose();
    this.objects.delete(id);
    this.invalidate();
  }

  setVisible(id: number, v: boolean) {
    const o = this.objects.get(id);
    if (o) { o.group.visible = v; this.invalidate(); }
  }

  setOverlay(id: number, kind: string, ov: Overlay | null) {
    const o = this.objects.get(id);
    if (!o) return;
    const old = o.overlays.get(kind);
    if (old) { o.group.remove(old); disposeObj(old); o.overlays.delete(kind); }
    if (!ov || !ov.count) { this.invalidate(); return; }
    const color = OVERLAY_COLORS[kind] ?? 0xe03131;
    const pos = o.geom.getAttribute('position');
    let obj: THREE.Object3D;
    if (kind === 'nm_vertices') {
      const g = new THREE.BufferGeometry();
      g.setAttribute('position', pos);
      g.setIndex(new THREE.BufferAttribute(new Uint32Array(ov.data), 1));
      obj = new THREE.Points(g, new THREE.PointsMaterial({ color, size: 7, sizeAttenuation: false, depthTest: false }));
    } else if (ov.edges) {
      const g = new THREE.BufferGeometry();
      g.setAttribute('position', pos);
      g.setIndex(new THREE.BufferAttribute(new Uint32Array(ov.data), 1));
      obj = new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color, depthTest: false, transparent: true }));
    } else {
      const idx = new Uint32Array(ov.count * 3);
      const src = o.geom.getIndex()!.array as Uint32Array;
      for (let i = 0; i < ov.count; i++) {
        const f = ov.data[i];
        idx[i * 3] = src[f * 3];
        idx[i * 3 + 1] = src[f * 3 + 1];
        idx[i * 3 + 2] = src[f * 3 + 2];
      }
      const g = new THREE.BufferGeometry();
      g.setAttribute('position', pos);
      g.setIndex(new THREE.BufferAttribute(idx, 1));
      obj = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color, side: THREE.DoubleSide, transparent: true, opacity: 0.85, depthTest: true, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 }));
    }
    obj.renderOrder = 10;
    obj.userData.overlay = kind;
    o.group.add(obj);
    o.overlays.set(kind, obj);
    this.invalidate();
  }

  overlayKinds(id: number) {
    return [...(this.objects.get(id)?.overlays.keys() ?? [])];
  }

  clearOverlays(id?: number) {
    for (const o of this.objects.values()) {
      if (id !== undefined && o.id !== id) continue;
      for (const k of [...o.overlays.keys()]) this.setOverlay(o.id, k, null);
    }
  }

  worldBox(): { min: V3; max: V3; size: V3 } | null {
    const b = new THREE.Box3();
    for (const o of this.objects.values()) if (o.group.visible) b.union(o.box);
    if (b.isEmpty()) return null;
    const s = b.getSize(new THREE.Vector3());
    return { min: b.min.toArray() as V3, max: b.max.toArray() as V3, size: s.toArray() as V3 };
  }

  triangles() {
    let n = 0;
    for (const o of this.objects.values()) if (o.group.visible) n += o.faces;
    return n;
  }

  fit(id?: number) {
    const b = new THREE.Box3();
    for (const o of this.objects.values()) if (o.group.visible && (id === undefined || o.id === id)) b.union(o.box);
    if (b.isEmpty()) return;
    const c = b.getCenter(new THREE.Vector3());
    const r = Math.max(b.getSize(new THREE.Vector3()).length() / 2, 1e-6);
    const dir = this.camera.position.clone().sub(this.controls.target).normalize();
    if (dir.lengthSq() < 0.5) dir.set(0.55, -0.7, 0.45).normalize();
    const d = r / Math.sin((this.camera.fov * Math.PI) / 360) * 1.05;
    this.camera.near = Math.max(d / 1000, r / 1000);
    this.camera.far = d + r * 20;
    this.camera.updateProjectionMatrix();
    this.controls.target.copy(c);
    this.camera.position.copy(c.clone().add(dir.multiplyScalar(d)));
    this.controls.update();
    this.invalidate();
  }

  view(preset: 'iso' | 'top' | 'front' | 'right' | 'bottom') {
    const dirs: Record<string, [number, number, number]> = { iso: [0.55, -0.7, 0.45], top: [0, -0.0001, 1], front: [0, -1, 0], right: [1, 0, 0], bottom: [0, 0.0001, -1] };
    const d = new THREE.Vector3(...dirs[preset]).normalize();
    const dist = this.camera.position.distanceTo(this.controls.target);
    this.camera.position.copy(this.controls.target.clone().add(d.multiplyScalar(dist)));
    this.controls.update();
    this.fit();
  }

  ray(clientX: number, clientY: number): { origin: V3; dir: V3 } {
    const rect = this.renderer.domElement.getBoundingClientRect();
    const x = ((clientX - rect.left) / rect.width) * 2 - 1;
    const y = -((clientY - rect.top) / rect.height) * 2 + 1;
    const rc = new THREE.Raycaster();
    rc.setFromCamera(new THREE.Vector2(x, y), this.camera);
    return { origin: rc.ray.origin.toArray() as V3, dir: rc.ray.direction.toArray() as V3 };
  }

  setSection(plane: { origin: V3; normal: V3 } | null, loops: V3[][] | null) {
    this.sectionGroup.clear();
    if (!plane) {
      this.clip = null;
    } else {
      const n = new THREE.Vector3(...plane.normal).normalize();
      this.clip = new THREE.Plane().setFromNormalAndCoplanarPoint(n.clone().negate(), new THREE.Vector3(...plane.origin));
      for (const pts of loops ?? []) {
        if (pts.length < 2) continue;
        const g = new THREE.BufferGeometry().setFromPoints([...pts, pts[0]].map((p) => new THREE.Vector3(...p)));
        const l = new THREE.Line(g, new THREE.LineBasicMaterial({ color: 0xe8590c, depthTest: false }));
        l.renderOrder = 20;
        this.sectionGroup.add(l);
      }
    }
    for (const o of this.objects.values()) this.applyMats(o);
    this.invalidate();
  }

  setBed(size: V3 | null) {
    const key = size?.join() ?? '';
    if (key === this.bed) return;
    this.bed = key;
    for (const c of [...this.bedGroup.children]) { this.bedGroup.remove(c); disposeObj(c); }
    if (size) {
      const box = new THREE.BoxGeometry(...size);
      const l = new THREE.LineSegments(new THREE.EdgesGeometry(box), new THREE.LineBasicMaterial({ color: 0x1c7ed6, transparent: true, opacity: 0.6 }));
      box.dispose();
      l.position.z = size[2] / 2;
      this.bedGroup.add(l);
    }
    this.invalidate();
  }

  addMarker(m: Marker) {
    this.removeMarker(m.id);
    const g = new THREE.Group();
    const pts = m.points.map((p) => new THREE.Vector3(...p));
    const pg = new THREE.BufferGeometry().setFromPoints(pts);
    g.add(new THREE.Points(pg, new THREE.PointsMaterial({ color: 0xe8590c, size: 8, sizeAttenuation: false, depthTest: false })));
    if (pts.length > 1) g.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(pts), new THREE.LineBasicMaterial({ color: 0xe8590c, depthTest: false })));
    g.renderOrder = 30;
    g.children.forEach((c) => { c.renderOrder = 30; });
    this.scene.add(g);
    const el = document.createElement('div');
    el.className = 'om-mlabel';
    el.textContent = m.label;
    el.dataset.marker = m.id;
    this.labels.appendChild(el);
    const anchor = m.kind === 'angle' && pts.length === 3 ? pts[1] : pts.reduce((a, p) => a.add(p), new THREE.Vector3()).multiplyScalar(1 / pts.length);
    this.markers.set(m.id, { obj: g, el, anchor });
    this.invalidate();
  }

  removeMarker(id: string) {
    const m = this.markers.get(id);
    if (!m) return;
    this.scene.remove(m.obj);
    disposeObj(m.obj);
    m.el.remove();
    this.markers.delete(id);
    this.invalidate();
  }

  clearMarkers() {
    for (const id of [...this.markers.keys()]) this.removeMarker(id);
  }

  setPending(points: V3[]) {
    this.pendingGroup.clear();
    if (points.length) {
      const g = new THREE.BufferGeometry().setFromPoints(points.map((p) => new THREE.Vector3(...p)));
      const p = new THREE.Points(g, new THREE.PointsMaterial({ color: 0x1c7ed6, size: 9, sizeAttenuation: false, depthTest: false }));
      p.renderOrder = 31;
      this.pendingGroup.add(p);
    }
    this.invalidate();
  }

  private updateLabels() {
    const w = this.renderer.domElement.clientWidth;
    const h = this.renderer.domElement.clientHeight;
    for (const m of this.markers.values()) {
      const p = m.anchor.clone().project(this.camera);
      const vis = p.z < 1 && p.z > -1;
      m.el.style.display = vis ? '' : 'none';
      m.el.style.transform = `translate(${((p.x + 1) / 2) * w + 8}px, ${((1 - p.y) / 2) * h - 10}px)`;
    }
  }

  snapshot(): string {
    this.dirty = true;
    this.render();
    return this.renderer.domElement.toDataURL('image/png');
  }
}

function disposeObj(o: THREE.Object3D) {
  o.traverse((c) => {
    const x = c as THREE.Mesh;
    if (x.geometry) {
      const pos = x.geometry.getAttribute?.('position');
      x.geometry.deleteAttribute?.('position');
      if (pos) x.geometry.setAttribute?.('position', new THREE.BufferAttribute(new Float32Array(0), 3));
      x.geometry.dispose();
    }
    const m = x.material as THREE.Material | THREE.Material[] | undefined;
    if (Array.isArray(m)) m.forEach((y) => y.dispose());
    else m?.dispose();
  });
}
