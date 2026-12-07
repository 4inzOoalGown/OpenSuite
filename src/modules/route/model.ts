// Trassenplaner: Kabeltrassen als 3D-Polylinien (Plan X/Y in m, Höhe Z in m ab Boden).
// Aus den Punkten entstehen Formteile (Winkel/Bögen horizontal, Steig-/Fallbögen vertikal),
// gerade Stücke, Verbinder, Abhänger, T-Stücke und die Stückliste.

export type V3 = [number, number, number];
export type Corner = 'eck' | 'bogen';
export interface RPoint { x: number; y: number; z: number; corner?: Corner }
export interface Cable { name: string; d: number; n: number }
export interface Route {
  id: string; name: string; kind: string;
  B: number; H: number;          // Breite, Höhe der Trasse in mm
  corner: Corner; R: number;     // Standard für Ecken, Bogenradius in mm (Innenradius der Mitte)
  pts: RPoint[];
  cables: Cable[];
  color: string;
}
export interface Project {
  version: number; name: string;
  pieceLen: number;              // Länge eines geraden Stücks in m
  hangerDist: number;            // Abstand der Abhänger/Konsolen in m
  lid: boolean;                  // Deckel mitbestellen
  routes: Route[];
}

export const KINDS = ['Kabelrinne', 'Gitterrinne', 'Kabelleiter', 'Kabelkanal'];
export const WIDTHS = [50, 60, 100, 150, 200, 300, 400, 500, 600];
export const HEIGHTS = [35, 50, 60, 85, 110];
const COLORS = ['#c0622b', '#2b6cc0', '#2f8a4a', '#8a2bc0', '#c02b5a', '#7a6a1d'];

let n = 0;
export const uid = () => 'r' + Date.now().toString(36) + (n++).toString(36);
export function newRoute(i: number, pts: RPoint[] = []): Route {
  return { id: uid(), name: `Trasse ${i + 1}`, kind: 'Kabelrinne', B: 200, H: 60, corner: 'bogen', R: 200, pts, cables: [], color: COLORS[i % COLORS.length] };
}
export const EXAMPLE: Project = {
  version: 1, name: 'Beispiel Erschliessung UG', pieceLen: 3, hangerDist: 1.5, lid: false,
  routes: [
    { ...newRoute(0, [{ x: 0, y: 0, z: 2.6 }, { x: 12, y: 0, z: 2.6 }, { x: 12, y: 8, z: 2.6, corner: 'eck' }, { x: 20, y: 8, z: 2.6 }]), name: 'Hauptverteilung – Technik', cables: [{ name: 'GKN 5×16', d: 21, n: 2 }, { name: 'TT 5×2.5', d: 11, n: 12 }] },
    { ...newRoute(1, [{ x: 6, y: 0, z: 2.6 }, { x: 6, y: -7, z: 2.6 }]), name: 'Abgang Keller', B: 100, R: 100 },
  ],
};
// Ausweichung im Beispiel: unter einem Lüftungskanal durch
EXAMPLE.routes[0].pts.splice(1, 0, { x: 3, y: 0, z: 2.6 }, { x: 3.4, y: 0, z: 2.2 }, { x: 5.4, y: 0, z: 2.2 }, { x: 5.8, y: 0, z: 2.6 });

const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const len = (a: V3) => Math.hypot(a[0], a[1], a[2]);
const norm = (a: V3): V3 => { const l = len(a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };
const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const P3 = (p: RPoint): V3 => [p.x, p.y, p.z];
const deg = (r: number) => (r * 180) / Math.PI;
/** gängige Formteilwinkel; andere Winkel → Gelenkstück */
const roundAngle = (a: number) => { for (const s of [15, 30, 45, 60, 90]) if (Math.abs(a - s) < 2) return s; return Math.round(a); };

export interface Fitting {
  i: number;           // Punktindex
  type: 'horizontal' | 'steig' | 'fall' | 'raum';
  angle: number;       // Grad (gerundet)
  corner: Corner;
  t: number;           // Schenkellänge (m), die der Formteil von jedem Abschnitt braucht
  label: string;
  warn?: string;
}

/** Formteile an den inneren Punkten einer Trasse */
export function fittings(r: Route): Fitting[] {
  const out: Fitting[] = [];
  for (let i = 1; i < r.pts.length - 1; i++) {
    const a = sub(P3(r.pts[i]), P3(r.pts[i - 1])), b = sub(P3(r.pts[i + 1]), P3(r.pts[i]));
    const la = len(a), lb = len(b);
    if (la < 1e-6 || lb < 1e-6) continue;
    const ua = norm(a), ub = norm(b);
    const ang = deg(Math.acos(Math.max(-1, Math.min(1, dot(ua, ub)))));
    if (ang < 1) continue; // gerade weiter
    const corner = r.pts[i].corner ?? r.corner;
    // Plan-Richtung und Steigung vergleichen
    const ha = Math.hypot(ua[0], ua[1]), hb = Math.hypot(ub[0], ub[1]);
    const planTurn = ha > 1e-6 && hb > 1e-6 ? deg(Math.acos(Math.max(-1, Math.min(1, (ua[0] * ub[0] + ua[1] * ub[1]) / (ha * hb))))) : 0;
    const pitchA = Math.atan2(ua[2], ha), pitchB = Math.atan2(ub[2], hb);
    let type: Fitting['type'];
    if (planTurn < 1) type = pitchB > pitchA ? 'steig' : 'fall';
    else if (Math.abs(pitchA) < 0.01 && Math.abs(pitchB) < 0.01) type = 'horizontal';
    else if (ha < 1e-6 || hb < 1e-6) type = pitchB > pitchA ? 'steig' : 'fall'; // senkrechter Abschnitt
    else type = 'raum';
    const A = roundAngle(ang);
    // Schenkellänge: Bogen = Radius · tan(θ/2), Winkel/Eckstück ≈ halbe Breite (horizontal) bzw. halbe Höhe (vertikal)
    const Rm = r.R / 1000, half = (type === 'horizontal' ? r.B : r.H) / 2000;
    let t = corner === 'bogen' ? Rm * Math.tan((ang * Math.PI) / 360) : half;
    let warn: string | undefined;
    if (t > Math.min(la, lb) / 2 + 1e-9) { warn = `Abschnitt zu kurz für ${corner === 'bogen' ? `Bogen R ${r.R}` : 'Eckstück'} (${(t * 1000).toFixed(0)} mm je Seite nötig)`; t = Math.min(la, lb) / 2; }
    const nice = A % 15 === 0;
    const label = type === 'horizontal' ? (corner === 'bogen' ? `Bogen ${A}°` : `Winkel ${A}°`)
      : type === 'steig' ? `Steigbogen ${A}°${corner === 'eck' ? ' (Eck)' : ''}` : type === 'fall' ? `Fallbogen ${A}°${corner === 'eck' ? ' (Eck)' : ''}` : `Gelenkstück ${A}° (räumlich)`;
    out.push({ i, type, angle: A, corner, t, label: nice || type === 'raum' ? label : `Gelenkstück ${A}°`, warn: type === 'raum' ? warn || 'Richtung und Höhe ändern sich am gleichen Punkt: besser zwei Punkte setzen' : warn });
  }
  return out;
}

/** Mittellinie mit Bögen (für 3D und DXF): Punkte in m */
export function centerline(r: Route, seg = 8): V3[] {
  const P = r.pts.map(P3);
  if (P.length < 2) return P;
  const fit = new Map(fittings(r).map((f) => [f.i, f]));
  const out: V3[] = [P[0]];
  for (let i = 1; i < P.length - 1; i++) {
    const f = fit.get(i);
    if (!f) { out.push(P[i]); continue; }
    const ua = norm(sub(P[i], P[i - 1])), ub = norm(sub(P[i + 1], P[i]));
    const a: V3 = [P[i][0] - ua[0] * f.t, P[i][1] - ua[1] * f.t, P[i][2] - ua[2] * f.t];
    const b: V3 = [P[i][0] + ub[0] * f.t, P[i][1] + ub[1] * f.t, P[i][2] + ub[2] * f.t];
    if (f.corner === 'eck') { out.push(a, P[i], b); continue; }
    // quadratische Bézierkurve a → P → b (nahe am Kreisbogen, tangential an beide Abschnitte)
    for (let k = 0; k <= seg; k++) {
      const s = k / seg, u = 1 - s;
      out.push([u * u * a[0] + 2 * u * s * P[i][0] + s * s * b[0], u * u * a[1] + 2 * u * s * P[i][1] + s * s * b[1], u * u * a[2] + 2 * u * s * P[i][2] + s * s * b[2]]);
    }
  }
  out.push(P[P.length - 1]);
  return out;
}

export const routeLength = (r: Route) => { let s = 0; for (let i = 1; i < r.pts.length; i++) s += len(sub(P3(r.pts[i]), P3(r.pts[i - 1]))); return s; };

/** Abstand Punkt → Strecke in der Draufsicht */
function distSeg(p: [number, number], a: [number, number], b: [number, number]) {
  const dx = b[0] - a[0], dy = b[1] - a[1], l2 = dx * dx + dy * dy;
  const t = l2 ? Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)) : 0;
  return { d: Math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy), t };
}

/** Anfang/Ende einer Trasse auf einer anderen Trasse → T-Stück bei der anderen */
export function junctions(pr: Project): { route: string; on: string; seg: number; p: RPoint; end: 'Anfang' | 'Ende' }[] {
  const out: ReturnType<typeof junctions> = [];
  for (const r of pr.routes) for (const [p, end] of [[r.pts[0], 'Anfang'], [r.pts[r.pts.length - 1], 'Ende']] as const) {
    if (!p) continue;
    for (const o of pr.routes) {
      if (o.id === r.id) continue;
      for (let i = 1; i < o.pts.length; i++) {
        const a = o.pts[i - 1], b = o.pts[i];
        const { d, t } = distSeg([p.x, p.y], [a.x, a.y], [b.x, b.y]);
        const z = a.z + (b.z - a.z) * t;
        // nicht an den Enden der anderen Trasse (dort wäre es eine Verlängerung)
        if (d < 0.05 && Math.abs(z - p.z) < 0.05 && t > 0.001 && t < 0.999) { out.push({ route: r.id, on: o.id, seg: i, p, end }); break; }
      }
    }
  }
  return out;
}

export interface BomLine { pos: string; text: string; qty: number; unit: string; route?: string }

/** Stückliste je Trasse und gesamt */
export function bom(pr: Project): { lines: BomLine[]; perRoute: Record<string, { length: number; straight: number; pieces: number; warns: string[] }> } {
  const lines = new Map<string, BomLine>();
  const add = (text: string, qty: number, unit = 'Stk') => { if (!qty) return; const k = text + '|' + unit; const l = lines.get(k); if (l) l.qty += qty; else lines.set(k, { pos: '', text, qty, unit }); };
  const perRoute: ReturnType<typeof bom>['perRoute'] = {};
  const juncs = junctions(pr);
  for (const r of pr.routes) {
    if (r.pts.length < 2) continue;
    const typ = `${r.kind} ${r.B}×${r.H}`;
    const fit = fittings(r), byI = new Map(fit.map((f) => [f.i, f]));
    let straight = 0, pieces = 0, joints = 0;
    for (let i = 1; i < r.pts.length; i++) {
      const L = len(sub(P3(r.pts[i]), P3(r.pts[i - 1])));
      const s = Math.max(0, L - (byI.get(i - 1)?.t ?? 0) - (byI.get(i)?.t ?? 0));
      straight += s;
      if (s > 0.001) { const k = Math.ceil(s / pr.pieceLen - 1e-9); pieces += k; joints += k - 1; }
    }
    add(`${typ}, gerades Stück ${pr.pieceLen} m`, pieces);
    for (const f of fit) add(`${typ}, ${f.label}${f.corner === 'bogen' && f.type === 'horizontal' ? ` R ${r.R}` : ''}`, 1);
    const tees = juncs.filter((j) => j.on === r.id).length;
    add(`${typ}, T-Stück`, tees);
    const freeEnds = 2 - juncs.filter((j) => j.route === r.id).length;
    add(`${typ}, Endstück`, Math.max(0, freeEnds));
    // Verbinder: zwischen geraden Stücken und an jedem Formteil auf beiden Seiten
    add(`Verbinder ${r.kind} ${r.H}`, joints + fit.length * 2 + tees * 3);
    const length = routeLength(r);
    add(`Abhänger/Konsole ${r.B}`, Math.ceil(length / pr.hangerDist) + 1);
    if (pr.lid) add(`Deckel ${r.B}, ${pr.pieceLen} m`, pieces);
    perRoute[r.id] = { length, straight, pieces, warns: fit.filter((f) => f.warn).map((f) => `Punkt ${f.i + 1}: ${f.warn}`) };
  }
  const list = [...lines.values()];
  list.forEach((l, i) => (l.pos = String(i + 1).padStart(2, '0')));
  return { lines: list, perRoute };
}

/** Füllgrad: Kabelquerschnitte (als Quadrat d², wie in der Praxis gerechnet) / Nutzquerschnitt B×H */
export function fill(r: Route) {
  const used = r.cables.reduce((s, c) => s + c.n * c.d * c.d, 0);
  const pct = (used / (r.B * r.H)) * 100;
  return { used, pct, ok: pct <= 50, text: pct <= 50 ? 'Reserve vorhanden' : pct <= 70 ? 'knapp, wenig Reserve' : 'zu voll, breitere oder zweite Trasse' };
}

/** Ausweichung in Abschnitt seg (zwischen Punkt seg-1 und seg) einfügen */
export function insertBypass(r: Route, seg: number, o: { at: number; dz: number; length: number; ramp: number }): Route {
  const a = r.pts[seg - 1], b = r.pts[seg];
  const dx = b.x - a.x, dy = b.y - a.y, L = Math.hypot(dx, dy);
  if (L < 1e-6) throw new Error('Abschnitt ist senkrecht.');
  const need = o.at + 2 * o.ramp + o.length;
  if (o.at < 0 || need > L + 1e-9) throw new Error(`Die Ausweichung braucht ${need.toFixed(2).replace(".", ",")} m, der Abschnitt ist ${L.toFixed(2).replace(".", ",")} m lang. Start, Länge oder Rampe verkleinern.`);
  const ux = dx / L, uy = dy / L, z0 = a.z + ((b.z - a.z) * o.at) / L;
  const at = (s: number, z: number): RPoint => ({ x: +(a.x + ux * s).toFixed(4), y: +(a.y + uy * s).toFixed(4), z: +z.toFixed(4) });
  const ins: RPoint[] = [at(o.at, z0), at(o.at + o.ramp, z0 + o.dz), at(o.at + o.ramp + o.length, z0 + o.dz), at(o.at + 2 * o.ramp + o.length, z0)];
  // senkrechte Rampe: Punkte liegen übereinander – erlaubt (Steig-/Fallbogen 90°)
  const pts = [...r.pts.slice(0, seg), ...ins.filter((p, i) => !(i === 0 && o.at < 1e-6)), ...r.pts.slice(seg)];
  return { ...r, pts };
}
