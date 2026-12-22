// Gemeinsame 3D-Ansicht (three.js) für 3D-Druck, 3D-Scanning und IFC.
// Drehen: linke Maus, Verschieben: rechte Maus, Zoom: Mausrad. Messen: zwei Punkte anklicken.
import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';

export type Pick = { point: THREE.Vector3; object: THREE.Object3D; faceIndex?: number; index?: number };

export class Viewer3D {
  scene = new THREE.Scene();
  camera: THREE.PerspectiveCamera;
  renderer: THREE.WebGLRenderer;
  controls: OrbitControls;
  root = new THREE.Group();
  helpers = new THREE.Group();
  grid: THREE.GridHelper | null = null;
  private ro: ResizeObserver;
  private frame = 0;
  private measure: { on: boolean; pts: THREE.Vector3[]; cb?: (d: number | null, pts: THREE.Vector3[]) => void } = { on: false, pts: [] };
  private measureGroup = new THREE.Group();
  onPick?: (p: Pick | null) => void;
  /** Z nach oben (3D-Druck, CAD) statt Y nach oben (glTF, IFC) */
  constructor(private host: HTMLElement, opts: { zUp?: boolean; background?: number } = {}) {
    this.camera = new THREE.PerspectiveCamera(45, 1, 0.1, 1e7);
    if (opts.zUp) this.camera.up.set(0, 0, 1);
    this.renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
    this.renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
    this.renderer.setClearColor(opts.background ?? 0xeef0f2);
    host.appendChild(this.renderer.domElement);
    this.renderer.domElement.style.cssText = 'width:100%;height:100%;display:block;outline:none';
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.enableDamping = true;
    this.controls.addEventListener('change', () => this.render());
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0x8a8f99, 1.6));
    const sun = new THREE.DirectionalLight(0xffffff, 1.6);
    sun.position.set(1, -1.5, 2);
    this.camera.add(sun); // Licht folgt der Kamera
    this.scene.add(this.camera, this.root, this.helpers, this.measureGroup);
    this.ro = new ResizeObserver(() => this.resize());
    this.ro.observe(host);
    this.resize();
    let down = { x: 0, y: 0 };
    this.renderer.domElement.addEventListener('pointerdown', (e) => { down = { x: e.clientX, y: e.clientY }; });
    this.renderer.domElement.addEventListener('pointerup', (e) => {
      if (e.button !== 0 || Math.hypot(e.clientX - down.x, e.clientY - down.y) > 4) return;
      const p = this.pick(e.clientX, e.clientY);
      if (this.measure.on) this.addMeasurePoint(p?.point ?? null);
      else this.onPick?.(p);
    });
    const loop = () => { this.frame = requestAnimationFrame(loop); if (this.controls.update()) this.render(); };
    loop();
  }

  resize() {
    const w = this.host.clientWidth || 1, h = this.host.clientHeight || 1;
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.renderer.setSize(w, h, false);
    this.render();
  }
  render() { this.renderer.render(this.scene, this.camera); }

  /** Objekte ersetzen; fit = Kamera auf das Objekt ausrichten */
  set(obj: THREE.Object3D | null, fit = true) {
    for (const c of [...this.root.children]) { this.root.remove(c); dispose(c); }
    if (obj) this.root.add(obj);
    if (fit) this.fit();
    this.render();
  }

  box(): THREE.Box3 { return new THREE.Box3().setFromObject(this.root); }

  fit(dir = new THREE.Vector3(1, -1.4, 0.9)) {
    const b = this.box();
    if (b.isEmpty()) return;
    const size = b.getSize(new THREE.Vector3()), c = b.getCenter(new THREE.Vector3());
    const r = Math.max(size.length() / 2, 1e-3);
    const up = this.camera.up.z === 1 ? dir : new THREE.Vector3(dir.x, dir.z, -dir.y);
    const dist = r / Math.sin((this.camera.fov * Math.PI) / 360);
    this.camera.position.copy(c).add(up.normalize().multiplyScalar(dist * 1.05));
    this.camera.near = Math.max(dist / 1000, 1e-3); this.camera.far = dist * 100;
    this.camera.updateProjectionMatrix();
    this.controls.target.copy(c);
    this.controls.update();
    this.setGrid(b);
    this.render();
  }

  /** Raster unter dem Objekt, in runden Schritten */
  setGrid(b: THREE.Box3 | null, show = true) {
    if (this.grid) { this.helpers.remove(this.grid); this.grid.geometry.dispose(); this.grid = null; }
    if (!b || b.isEmpty() || !show) return;
    const size = b.getSize(new THREE.Vector3()), c = b.getCenter(new THREE.Vector3());
    const span = Math.max(size.x, size.y, size.z) * 2;
    const step = Math.pow(10, Math.floor(Math.log10(span / 10)));
    const n = Math.ceil(span / step);
    this.grid = new THREE.GridHelper(n * step, n, 0x9aa0a8, 0xd0d3d7);
    const zUp = this.camera.up.z === 1;
    if (zUp) { this.grid.rotation.x = Math.PI / 2; this.grid.position.set(c.x, c.y, b.min.z); }
    else this.grid.position.set(c.x, b.min.y, c.z);
    this.helpers.add(this.grid);
  }

  pick(cx: number, cy: number): Pick | null {
    const r = this.renderer.domElement.getBoundingClientRect();
    const ray = new THREE.Raycaster();
    const b = this.box(); const size = b.isEmpty() ? 1 : b.getSize(new THREE.Vector3()).length();
    ray.params.Points = { threshold: size / 400 };
    ray.setFromCamera(new THREE.Vector2(((cx - r.left) / r.width) * 2 - 1, -((cy - r.top) / r.height) * 2 + 1), this.camera);
    const hit = ray.intersectObject(this.root, true).find((h) => (h.object as THREE.Mesh).visible !== false);
    return hit ? { point: hit.point.clone(), object: hit.object, faceIndex: hit.faceIndex ?? undefined, index: hit.index ?? undefined } : null;
  }

  // ---------- Messen ----------
  setMeasure(on: boolean, cb?: (d: number | null, pts: THREE.Vector3[]) => void) {
    this.measure = { on, pts: [], cb };
    this.clearMeasure();
  }
  clearMeasure() { for (const c of [...this.measureGroup.children]) { this.measureGroup.remove(c); dispose(c); } this.render(); }
  private addMeasurePoint(p: THREE.Vector3 | null) {
    if (!p) return;
    const m = this.measure;
    if (m.pts.length >= 2) { m.pts = []; this.clearMeasure(); }
    m.pts.push(p);
    const b = this.box(); const s = (b.isEmpty() ? 1 : b.getSize(new THREE.Vector3()).length()) / 150;
    const dot = new THREE.Mesh(new THREE.SphereGeometry(s, 12, 8), new THREE.MeshBasicMaterial({ color: 0xc2410c, depthTest: false }));
    dot.position.copy(p); dot.renderOrder = 10;
    this.measureGroup.add(dot);
    if (m.pts.length === 2) {
      const line = new THREE.Line(new THREE.BufferGeometry().setFromPoints(m.pts), new THREE.LineBasicMaterial({ color: 0xc2410c, depthTest: false }));
      line.renderOrder = 10;
      this.measureGroup.add(line);
      m.cb?.(m.pts[0].distanceTo(m.pts[1]), m.pts);
    } else m.cb?.(null, m.pts);
    this.render();
  }

  screenshot(): string { this.render(); return this.renderer.domElement.toDataURL('image/png'); }

  dispose() {
    cancelAnimationFrame(this.frame);
    this.ro.disconnect();
    this.set(null, false);
    this.controls.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }
}

export function dispose(o: THREE.Object3D) {
  o.traverse((x: any) => {
    x.geometry?.dispose?.();
    const m = x.material;
    (Array.isArray(m) ? m : m ? [m] : []).forEach((mm: any) => { mm.map?.dispose?.(); mm.dispose?.(); });
  });
}

/** React-Helfer: Viewer an ein div hängen */
import { useEffect, useRef, useState } from 'react';
export function useViewer(opts: { zUp?: boolean; background?: number } = {}) {
  const ref = useRef<HTMLDivElement>(null);
  const [v, setV] = useState<Viewer3D | null>(null);
  useEffect(() => {
    if (!ref.current) return;
    let viewer: Viewer3D;
    try { viewer = new Viewer3D(ref.current, opts); } catch {
      const p = document.createElement('p');
      p.className = 'empty';
      p.textContent = '3D-Ansicht nicht verfügbar: Die Grafikkarte oder der Treiber unterstützt kein WebGL. Alles andere funktioniert.';
      ref.current.replaceChildren(p);
      return;
    }
    setV(viewer);
    (window as any).__viewer = viewer; // für die automatischen Prüfungen
    return () => viewer.dispose();
  }, []);
  return [ref, v] as const;
}
