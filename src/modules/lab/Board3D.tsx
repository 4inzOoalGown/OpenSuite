import { useEffect, useRef, type ReactNode } from 'react';
import * as THREE from 'three';
import { useViewer } from '../shared/viewer3d';
import { PART } from './parts.ts';
import type { Part, Project } from './model.ts';
import { elkoR, moduleWidth, emptyBoard, isElko, type BBCheck, isHole, isPhysical, kindOf, physLeads, resistorBands, ROWS, type BBPart } from './breadboard.ts';
import { partState, type Sim } from './readings.ts';
import { ledColor } from './Breadboard.tsx';

const MM = 2.54;
const VIEW_DIR = new THREE.Vector3(0.3, -1, 1.5);
const V = (x: number, y: number, z = 0) => new THREE.Vector3(x * MM, -y * MM, z);
const mat = (color: number | string | THREE.Color, o: Partial<THREE.MeshStandardMaterialParameters> = {}) => new THREE.MeshStandardMaterial({ color, roughness: 0.6, metalness: 0, ...o });
const METAL = () => mat(0xb8bcc2, { metalness: 0.7, roughness: 0.35 });

function rod(a: THREE.Vector3, b: THREE.Vector3, r: number, m: THREE.Material): THREE.Mesh {
  const d = new THREE.Vector3().subVectors(b, a), len = d.length() || 1e-3;
  const g = new THREE.CylinderGeometry(r, r, len, 10);
  const mesh = new THREE.Mesh(g, m);
  mesh.position.copy(a).addScaledVector(d, 0.5);
  mesh.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), d.normalize());
  return mesh;
}
function path(pts: THREE.Vector3[], r: number, m: THREE.Material) {
  const g = new THREE.Group();
  for (let i = 0; i + 1 < pts.length; i++) g.add(rod(pts[i], pts[i + 1], r, m));
  for (const p of pts.slice(1, -1)) { const s = new THREE.Mesh(new THREE.SphereGeometry(r, 8, 6), m); s.position.copy(p); g.add(s); }
  return g;
}
function tube(pts: THREE.Vector3[], r: number, m: THREE.Material) {
  return new THREE.Mesh(new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts), 24, r, 8, false), m);
}
function label(lines: string[], w: number, h: number, bg = '#d9dde2', fg = '#222') {
  const c = document.createElement('canvas'); c.width = 512; c.height = Math.round(512 * h / w);
  const x = c.getContext('2d')!;
  x.fillStyle = bg; x.fillRect(0, 0, c.width, c.height);
  x.fillStyle = fg; x.textAlign = 'center'; x.textBaseline = 'middle';
  const lh = c.height / (lines.length + 0.4);
  lines.forEach((t, i) => { x.font = `${i ? 500 : 700} ${Math.round(lh * (i ? 0.5 : 0.62))}px sans-serif`; x.fillText(t, c.width / 2, lh * (i + 0.7), c.width * 0.92); });
  const t = new THREE.CanvasTexture(c); t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = 4;
  return new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshStandardMaterial({ map: t, roughness: 0.8 }));
}

interface Live { leds: Map<string, THREE.MeshStandardMaterial>; lamps: Map<string, THREE.MeshStandardMaterial> }

function buildBoard(cols: number) {
  const g = new THREE.Group();
  const W = (cols + 1) * MM, H = (ROWS + 1) * MM;
  const plate = new THREE.Mesh(new THREE.BoxGeometry(W, H, 8), mat(0xf4f2ec, { roughness: 0.85 }));
  plate.position.set((cols - 1) / 2 * MM, -(ROWS - 1) / 2 * MM, -4);
  g.add(plate);
  const groove = new THREE.Mesh(new THREE.BoxGeometry(W - 2, 1.6, 0.4), mat(0xdcd7ca));
  groove.position.set((cols - 1) / 2 * MM, -8 * MM, 0.05); g.add(groove);
  for (const [y, c] of [[-0.5, 0x2f6fd6], [1.5, 0xd63a2f], [14.5, 0xd63a2f], [16.5, 0x2f6fd6]] as const) {
    const s = new THREE.Mesh(new THREE.BoxGeometry(W - 3, 0.25, 0.05), mat(c)); s.position.set((cols - 1) / 2 * MM, -y * MM, 0.03); g.add(s);
  }
  const holes: [number, number][] = [];
  for (let x = 0; x < cols; x++) for (let y = 0; y < ROWS; y++) if (isHole(cols, x, y)) holes.push([x, y]);
  const im = new THREE.InstancedMesh(new THREE.BoxGeometry(1, 1, 0.1), mat(0x2b2b2b), holes.length);
  const m = new THREE.Matrix4();
  holes.forEach(([x, y], i) => { m.makeTranslation(x * MM, -y * MM, 0.02); im.setMatrixAt(i, m); });
  g.add(im);
  return g;
}

function buildPart(p: Part, bp: BBPart, live: Live): THREE.Object3D | null {
  const k = kindOf(p.type), L = physLeads(p, bp), g = new THREE.Group();
  const wire = METAL();
  if (k === 'module') {
    const n = PART[p.type].pins.length, x0 = bp.x * MM - 1.3 * MM, w = moduleWidth(n) * MM, y0 = -bp.y * MM;
    const box = new THREE.Mesh(new THREE.BoxGeometry(w, 9, 12), mat(0xd3d7dc));
    box.position.set(x0 + w / 2, y0 + 6, 6); g.add(box);
    const val = PART[p.type].value?.(p.p) ?? '';
    const lb = label([p.name, `${PART[p.type].name}${val ? ' · ' + val : ''}`], w - 1.5, 9); lb.rotation.x = Math.PI / 2; lb.position.set(x0 + w / 2, y0 + 1.48, 6.5); g.add(lb);
    if (p.type === 'lamp') { const lm = mat(0xfff2c0, { emissive: 0xffc23a, emissiveIntensity: 0, transparent: true, opacity: 0.9 }); live.lamps.set(p.id, lm); const b = new THREE.Mesh(new THREE.SphereGeometry(3, 16, 12), lm); b.position.set(x0 + w - 4, y0 + 6, 15); g.add(b); }
    L.forEach((l, i) => {
      const id = PART[p.type].pins[i].id;
      const c = /^(\+|~|Out|→|P1|S1|A1)$/.test(id) ? 0xd63a2f : /^(−|⏚|COM|←|P2|S2|A2)$/.test(id) ? 0x222222 : 0xe8b100;
      const j = new THREE.Mesh(new THREE.CylinderGeometry(1.4, 1.4, 4, 16), mat(c)); j.rotation.x = Math.PI / 2; j.position.set(l.x * MM, -l.y * MM, 2); g.add(j);
    });
    return g;
  }
  if (k === 'axial') {
    const a = V(L[0].x, L[0].y), b = V(L[1].x, L[1].y), len = a.distanceTo(b);
    const t = p.type, h = 2;
    const spec: Record<string, [number, number, number]> = { R: [6.2, 1.2, 0xe2c99b], D: [5.2, 1.35, 0x2a2a2a], Z: [3.8, 0.9, 0xe0893d], L: [6, 1.6, 0x3f8a4c], fuse: [7, 1.2, 0xdfeaf0] };
    if (t in spec) {
      const [Lb, r, c] = spec[t];
      const body = new THREE.Group();
      const cyl = new THREE.Mesh(new THREE.CylinderGeometry(r, r, Lb, 18), mat(c, t === 'fuse' ? { transparent: true, opacity: 0.6 } : {}));
      body.add(cyl);
      const band = (pos: number, color: number | string, wdt = 0.55) => { const m = new THREE.Mesh(new THREE.CylinderGeometry(r * 1.03, r * 1.03, wdt, 18), mat(color)); m.position.y = pos; body.add(m); };
      if (t === 'R') resistorBands(Number(p.p.r)).forEach((c2, i) => band(i === 3 ? Lb * 0.3 : -Lb * 0.32 + i * Lb * 0.15, c2));
      if (t === 'D') band(Lb * 0.32, 0xcfcfcf, 0.7);
      if (t === 'Z') band(Lb * 0.3, 0x111111, 0.5);
      if (t === 'fuse') { band(-Lb / 2 + 0.8, 0xb9b9b9, 1.6); band(Lb / 2 - 0.8, 0xb9b9b9, 1.6); }
      if (len >= Lb + 1.5) {
        const dir = new THREE.Vector3().subVectors(b, a).normalize();
        const mid = new THREE.Vector3().addVectors(a, b).multiplyScalar(0.5).setZ(h + r);
        body.position.copy(mid); body.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), dir);
        g.add(body);
        g.add(path([a, a.clone().setZ(h + r), b.clone().setZ(h + r), b], 0.3, wire));
      } else {
        body.rotation.x = Math.PI / 2; body.position.copy(a).setZ(1 + Lb / 2); g.add(body);
        g.add(path([a, a.clone().setZ(1)], 0.3, wire));
        g.add(path([b, b.clone().setZ(Lb + 2), a.clone().setZ(Lb + 2)], 0.3, wire));
      }
      return g;
    }
    const mid = new THREE.Vector3().addVectors(a, b).multiplyScalar(0.5);
    const legs = (z: number) => { g.add(path([a, a.clone().setZ(z)], 0.3, wire)); g.add(path([b, b.clone().setZ(z)], 0.3, wire)); };
    if (t === 'LED') {
      const c = new THREE.Color(ledColor(p));
      const m = mat(c, { transparent: true, opacity: 0.85, emissive: c, emissiveIntensity: 0, roughness: 0.2 });
      live.leds.set(p.id, m);
      legs(2);
      const cyl = new THREE.Mesh(new THREE.CylinderGeometry(2.5, 2.5, 5.5, 24), m); cyl.rotation.x = Math.PI / 2; cyl.position.copy(mid).setZ(4.75); g.add(cyl);
      const dome = new THREE.Mesh(new THREE.SphereGeometry(2.5, 24, 12, 0, Math.PI * 2, 0, Math.PI / 2), m); dome.rotation.x = Math.PI / 2; dome.position.copy(mid).setZ(7.5); g.add(dome);
      const rim = new THREE.Mesh(new THREE.CylinderGeometry(2.9, 2.9, 1, 24), m); rim.rotation.x = Math.PI / 2; rim.position.copy(mid).setZ(2.5); g.add(rim);
      return g;
    }
    if (t === 'C' && isElko(p)) {
      const r = elkoR(p) * MM, hh = r * 2 + 3;
      legs(1);
      const can = new THREE.Mesh(new THREE.CylinderGeometry(r, r, hh, 28), mat(0x1f4fa3, { roughness: 0.4 })); can.rotation.x = Math.PI / 2; can.position.copy(mid).setZ(1 + hh / 2); g.add(can);
      const dir = new THREE.Vector3().subVectors(b, a).normalize();
      const stripe = new THREE.Mesh(new THREE.BoxGeometry(r * 0.5, r * 0.9, hh * 0.98), mat(0xd8dde6)); stripe.position.copy(mid).addScaledVector(dir, r * 0.8).setZ(1 + hh / 2);
      stripe.quaternion.setFromUnitVectors(new THREE.Vector3(1, 0, 0), dir); g.add(stripe);
      const top = new THREE.Mesh(new THREE.CylinderGeometry(r * 0.97, r * 0.97, 0.1, 28), METAL()); top.rotation.x = Math.PI / 2; top.position.copy(mid).setZ(1 + hh + 0.05); g.add(top);
      return g;
    }
    if (t === 'switch' || t === 'button') {
      legs(1.5);
      const box = new THREE.Mesh(new THREE.BoxGeometry(t === 'switch' ? 8 : 6, t === 'switch' ? 3.5 : 6, 3.5), mat(t === 'switch' ? 0x3a3f45 : 0x2b2b2b));
      box.position.copy(mid).setZ(3.25);
      box.rotation.z = Math.atan2(b.y - a.y, b.x - a.x); g.add(box);
      const on = t === 'switch' ? !!p.p.on : !!p.p.pressed;
      const knob = t === 'switch' ? new THREE.Mesh(new THREE.BoxGeometry(2, 1.6, 2.5), mat(on ? 0x4caf50 : 0xd0d3d6)) : new THREE.Mesh(new THREE.CylinderGeometry(1.8, 1.8, on ? 1 : 2.4, 20), mat(0xd63a2f));
      if (t === 'button') knob.rotation.x = Math.PI / 2;
      const dir = new THREE.Vector3().subVectors(b, a).normalize();
      knob.position.copy(mid).addScaledVector(dir, t === 'switch' ? (on ? 1.5 : -1.5) : 0).setZ(t === 'switch' ? 5.5 : 5 + (on ? 0.5 : 1.2));
      knob.rotation.z = Math.atan2(b.y - a.y, b.x - a.x); g.add(knob);
      return g;
    }
    legs(2.5);
    const col = t === 'C' ? 0xe8933a : t === 'ntc' ? 0x262626 : 0xe0b25a;
    const disc = new THREE.Mesh(new THREE.SphereGeometry(2.2, 20, 14), mat(col)); disc.scale.set(1, 0.45, 1); disc.position.copy(mid).setZ(4.5);
    disc.rotation.z = Math.atan2(b.y - a.y, b.x - a.x); g.add(disc);
    return g;
  }
  const c = L.reduce((s, l) => s.add(V(l.x, l.y)), new THREE.Vector3()).multiplyScalar(1 / L.length);
  const rot = -(bp.rot ?? 0) * Math.PI / 2;
  if (k === 'to92') {
    for (const l of L) g.add(path([V(l.x, l.y), V(l.x, l.y, 3)], 0.25, wire));
    const sh = new THREE.Shape(); sh.moveTo(-2.4, -0.6); sh.absarc(0, -0.6, 2.4, Math.PI, 0, false); sh.lineTo(-2.4, -0.6);
    const body = new THREE.Mesh(new THREE.ExtrudeGeometry(sh, { depth: 4.8, bevelEnabled: false, curveSegments: 20 }), mat(0x222222));
    body.position.copy(c).setZ(3); body.rotation.z = rot; g.add(body);
    return g;
  }
  if (k === 'to220') {
    for (const l of L) g.add(path([V(l.x, l.y), V(l.x, l.y, 4)], 0.35, wire));
    const grp = new THREE.Group(); grp.position.copy(c); grp.rotation.z = rot;
    const body = new THREE.Mesh(new THREE.BoxGeometry(10, 4.5, 9), mat(0x222222)); body.position.set(0, 0, 8.5); grp.add(body);
    const tab = new THREE.Mesh(new THREE.BoxGeometry(10, 1.3, 6.5), METAL()); tab.position.set(0, 2.9, 16); grp.add(tab);
    const lb = label([String(p.p.model || p.name)], 9, 3, '#222', '#ddd'); lb.rotation.x = Math.PI / 2; lb.position.set(0, -2.26, 9); grp.add(lb);
    g.add(grp);
    return g;
  }
  if (k === 'pot') {
    for (const l of L) g.add(path([V(l.x, l.y), V(l.x, l.y, 2)], 0.35, wire));
    const grp = new THREE.Group(); grp.position.copy(c); grp.rotation.z = rot;
    const body = new THREE.Mesh(new THREE.BoxGeometry(9.5, 9.5, 5), mat(0x2c5fb8)); body.position.set(0, 3.5, 4.5); grp.add(body);
    const knob = new THREE.Mesh(new THREE.CylinderGeometry(2.8, 2.8, 4, 20), mat(0xe8e8e8)); knob.rotation.x = Math.PI / 2; knob.position.set(0, 3.5, 9); grp.add(knob);
    const mark = new THREE.Mesh(new THREE.BoxGeometry(0.6, 2.4, 0.4), mat(0x333333)); const ang = (-135 + 270 * Number(p.p.pos ?? 50) / 100) * Math.PI / 180;
    mark.position.set(Math.sin(ang) * 1.3, 3.5 + Math.cos(ang) * 1.3, 11.05); mark.rotation.z = -ang; grp.add(mark);
    g.add(grp);
    return g;
  }
  if (k === 'dip8') {
    const top = L.slice(4), bot = L.slice(0, 4);
    const cc = new THREE.Vector3().addVectors(V(bot[0].x, bot[0].y), V(top[3].x, top[3].y)).add(V(bot[3].x, bot[3].y)).add(V(top[0].x, top[0].y)).multiplyScalar(0.25);
    for (const l of L) { const p0 = V(l.x, l.y), toC = new THREE.Vector3().subVectors(cc, p0).setZ(0).normalize(); g.add(path([p0, p0.clone().setZ(2), p0.clone().addScaledVector(toC, 1.2).setZ(2.6)], 0.25, wire)); }
    const body = new THREE.Mesh(new THREE.BoxGeometry(10, 6.2, 3.3), mat(0x222222)); body.position.copy(cc).setZ(3.6); body.rotation.z = rot; g.add(body);
    const lb = label([p.name], 7, 3, '#222', '#ddd'); lb.position.copy(cc).setZ(5.26); lb.rotation.z = rot; g.add(lb);
    return g;
  }
  return null;
}

export default function Board3D(props: { pr: Project; sim: Sim | null; live: boolean; tIdx: number; fitSeq: number; views: ReactNode; check: BBCheck }) {
  const { pr, sim, live, tIdx } = props;
  const [ref, viewer] = useViewer({ zUp: true, background: 0xe4e7ea });
  const liveRef = useRef<Live>({ leds: new Map(), lamps: new Map() });
  const first = useRef(true);
  const bb = pr.bb ?? emptyBoard();

  useEffect(() => {
    if (!viewer) return;
    const root = new THREE.Group();
    const lv: Live = { leds: new Map(), lamps: new Map() };
    root.add(buildBoard(bb.cols));
    for (const p of pr.parts) { const bp = bb.parts[p.id]; if (!bp || !isPhysical(p)) continue; const o = buildPart(p, bp, lv); if (o) root.add(o); }
    for (const j of bb.jumpers) {
      const a = V(j.x1, j.y1), b = V(j.x2, j.y2), len = a.distanceTo(b);
      const onb = isHole(bb.cols, j.x1, j.y1) && isHole(bb.cols, j.x2, j.y2);
      const m = mat(j.color, { roughness: 0.45 });
      if (onb) {
        const hz = 1.2, d = new THREE.Vector3().subVectors(b, a).normalize().multiplyScalar(Math.min(0.8, len / 4));
        root.add(path([a.clone().setZ(-0.5), a.clone().setZ(hz), a.clone().add(d).setZ(hz + 0.4), b.clone().sub(d).setZ(hz + 0.4), b.clone().setZ(hz), b.clone().setZ(-0.5)], 0.32, m));
      } else {
        const mid = new THREE.Vector3().addVectors(a, b).multiplyScalar(0.5).setZ(Math.min(25, 4 + len * 0.3));
        root.add(tube([a.clone().setZ(isHole(bb.cols, j.x1, j.y1) ? 0 : 4), a.clone().setZ(isHole(bb.cols, j.x1, j.y1) ? 3 : 6), mid, b.clone().setZ(isHole(bb.cols, j.x2, j.y2) ? 3 : 6), b.clone().setZ(isHole(bb.cols, j.x2, j.y2) ? 0 : 4)], 0.55, m));
      }
    }
    liveRef.current = lv;
    viewer.set(root, false);
    if (first.current) viewer.fit(VIEW_DIR.clone());
    first.current = false;
    apply();
  }, [viewer, pr.parts, pr.bb]);

  useEffect(() => { if (viewer) viewer.fit(VIEW_DIR.clone()); }, [props.fitSeq]);

  function apply() {
    const lv = liveRef.current;
    for (const [id, m] of lv.leds) { const p = pr.parts.find((q) => q.id === id); const g = live && p ? Math.max(0, Math.min(1, partState(sim, p, tIdx).glow ?? 0)) : 0; m.emissiveIntensity = g * 2.2; m.opacity = 0.75 + 0.25 * g; }
    for (const [id, m] of lv.lamps) { const p = pr.parts.find((q) => q.id === id); const g = live && p ? Math.max(0, Math.min(1, partState(sim, p, tIdx).glow ?? 0)) : 0; m.emissiveIntensity = g * 1.8; }
    viewer?.render();
  }
  useEffect(apply, [sim, live, tIdx, viewer]);

  return <div className="lab-canvas bb-3d">
    <div ref={ref} style={{ position: 'absolute', inset: 0 }} />
    <div className="lab-overlay">{props.views}</div>
    {(() => { const c = props.check, e = c.issues.filter((i) => i.level === 'error').length, w = c.issues.filter((i) => i.level === 'warning');
      return <div className={'card bb-check ' + (c.ok && !w.length ? 'is-ok' : e ? 'is-bad' : 'is-warn')}>
        <div className="bb-check-h">{c.ok ? '✓ Steckbrett entspricht dem Schaltplan' : e ? `${e} Fehler auf dem Steckbrett, Details in der Steckbrett-Ansicht` : 'Steckbrett unvollständig'}</div>
        {w.length > 0 && <div className="bb-check-b">{w.map((i, k) => <div key={k} className="bb-li warning">{i.text}</div>)}</div>}
      </div>; })()}
    <div className="hint">Drehen: linke Maus · Verschieben: rechte Maus · Zoom: Mausrad</div>
  </div>;
}
