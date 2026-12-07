// Platinenhalter: Parameter, Prüfregeln und Geometrieplan.
// Koordinaten (gilt für Draufsicht, 3D, STL und OpenSCAD gleich):
//   Ursprung (0 | 0) = linke untere Ecke der Platine in der Draufsicht,
//   +X nach rechts (Platinenlänge), +Y nach oben (Platinenbreite),
//   Z = 0 = Unterseite der Grundplatte, +Z nach oben. Alles in mm.
// plan() beschreibt die Geometrie als Liste einfacher Körper. Daraus entstehen
// das Netz (manifold-3d) und die OpenSCAD-Datei, mit denselben Formeln.
import { manifold, type Result } from '../print/model';

export interface Hole { x: number; y: number; d: number }
export interface Params {
  version: number;
  name: string;
  pcb: { length: number; width: number; thickness: number };
  holes: Hole[];
  base: { thickness: number; margin: number; corner_r: number };
  standoff: { height: number; outer_d: number };
  screw: { mode: 'pilot' | 'through'; drill_d: number; pilot_depth: number; pilot_depth_auto: boolean; nut_trap: boolean; nut_af: number; nut_h: number };
  mount: { enabled: boolean; d: number; inset: number; head_d: number };
  quality: { segments: number; min_wall: number };
}

export const EXAMPLE_HOLES: Hole[] = [{ x: 4, y: 4, d: 3.2 }, { x: 76, y: 4, d: 3.2 }, { x: 76, y: 46, d: 3.2 }, { x: 4, y: 46, d: 3.2 }];

export const DEFAULTS: Params = {
  version: 2,
  name: 'platinenhalter',
  pcb: { length: 80, width: 50, thickness: 1.6 },
  holes: EXAMPLE_HOLES,
  base: { thickness: 2.5, margin: 5, corner_r: 0 },
  standoff: { height: 6, outer_d: 7 },
  screw: { mode: 'pilot', drill_d: 2.5, pilot_depth: 6, pilot_depth_auto: true, nut_trap: false, nut_af: 5.8, nut_h: 2.6 },
  mount: { enabled: false, d: 3.4, inset: 4, head_d: 6.5 },
  quality: { segments: 64, min_wall: 1.2 },
};

/** Schrauben: Pilotloch für selbstschneidende Schrauben in Kunststoff, Durchgangsloch, Mutter (Schlüsselweite + Spiel, Höhe + Spiel) */
export const SCREWS: Record<string, { pilot: number; through: number; nut_af: number; nut_h: number; head: number }> = {
  M2: { pilot: 1.6, through: 2.4, nut_af: 4.3, nut_h: 1.9, head: 4.2 },
  'M2.5': { pilot: 2.0, through: 2.9, nut_af: 5.3, nut_h: 2.3, head: 5.0 },
  M3: { pilot: 2.5, through: 3.4, nut_af: 5.8, nut_h: 2.6, head: 6.5 },
  M4: { pilot: 3.3, through: 4.5, nut_af: 7.3, nut_h: 3.5, head: 8.0 },
};

/** Bekannte Platinen (Masse laut Hersteller-Zeichnung, vor dem Druck am Datenblatt prüfen) */
export const BOARDS: { name: string; pcb: [number, number, number]; holes: Hole[]; screw: string }[] = [
  { name: 'Testbeispiel 80 × 50', pcb: [80, 50, 1.6], holes: EXAMPLE_HOLES, screw: 'M3' },
  { name: 'Raspberry Pi 3/4/5', pcb: [85, 56, 1.4], holes: [[3.5, 3.5], [61.5, 3.5], [61.5, 52.5], [3.5, 52.5]].map(([x, y]) => ({ x, y, d: 2.7 })), screw: 'M2.5' },
  { name: 'Raspberry Pi Zero', pcb: [65, 30, 1.4], holes: [[3.5, 3.5], [61.5, 3.5], [61.5, 26.5], [3.5, 26.5]].map(([x, y]) => ({ x, y, d: 2.75 })), screw: 'M2.5' },
  { name: 'Arduino Uno', pcb: [68.6, 53.3, 1.6], holes: [[13.97, 2.54], [15.24, 50.8], [66.04, 7.62], [66.04, 35.56]].map(([x, y]) => ({ x, y, d: 3.2 })), screw: 'M3' },
];

export const LABELS: Record<string, string> = {
  'pcb.length': 'Platinenlänge', 'pcb.width': 'Platinenbreite', 'pcb.thickness': 'Platinendicke',
  'base.thickness': 'Grundplattendicke', 'base.margin': 'Randzugabe', 'base.corner_r': 'Eckenradius',
  'standoff.height': 'Abstandshalterhöhe', 'standoff.outer_d': 'Aussen-Ø Abstandshalter',
  'screw.drill_d': 'Bohr-Ø im Halter', 'screw.pilot_depth': 'Pilotloch-Tiefe',
  'screw.nut_af': 'Mutter Schlüsselweite', 'screw.nut_h': 'Mutter Höhe',
  'mount.d': 'Befestigungsloch-Ø', 'mount.inset': 'Abstand Befestigungsloch vom Rand', 'mount.head_d': 'Schraubenkopf-Ø (Befestigung)',
  'quality.segments': 'Kreissegmente', 'quality.min_wall': 'Mindestwandstärke',
};

// [Pfad, Minimum, Maximum, Ganzzahl]
const NUMBER_FIELDS: [string, number, number, boolean][] = [
  ['pcb.length', 1, 1000, false], ['pcb.width', 1, 1000, false], ['pcb.thickness', 0.2, 10, false],
  ['base.thickness', 0.4, 50, false], ['base.margin', 0, 200, false], ['base.corner_r', 0, 100, false],
  ['standoff.height', 0.5, 200, false], ['standoff.outer_d', 1, 100, false],
  ['screw.drill_d', 0.3, 50, false], ['screw.pilot_depth', 0.1, 400, false], ['screw.nut_af', 1, 50, false], ['screw.nut_h', 0.3, 50, false],
  ['mount.d', 0.5, 50, false], ['mount.inset', 0, 200, false], ['mount.head_d', 0.5, 100, false],
  ['quality.segments', 12, 256, true], ['quality.min_wall', 0.2, 10, false],
];
const MAX_HOLES = 64;
export const MOUNT_CORNERS = ['unten links', 'unten rechts', 'oben rechts', 'oben links'];

export interface Issue { level: 'error' | 'warning'; paths: string[]; msg: string; fix: string }

/** Zahl für Meldungen: höchstens 2 Nachkommastellen, Dezimalkomma */
export const fmt = (v: number) => { let s = v.toFixed(2).replace(/0+$/, '').replace(/\.$/, ''); if (s === '-0' || !s) s = '0'; return s.replace('.', ','); };

export function parseNumber(v: unknown): number | null {
  if (typeof v === 'boolean') return null;
  let f: number;
  if (typeof v === 'number') f = v;
  else if (typeof v === 'string') {
    const t = v.trim().replace(/\s/g, '').replace(',', '.');
    if (!/^[+-]?(\d+(\.\d*)?|\.\d+)$/.test(t)) return null;
    f = parseFloat(t);
  } else return null;
  return Number.isFinite(f) ? f : null;
}

const getP = (o: any, path: string) => path.split('.').reduce((c, k) => (c && typeof c === 'object' && k in c ? c[k] : undefined), o);
const setP = (o: any, path: string, v: unknown) => { const ks = path.split('.'); let c = o; for (const k of ks.slice(0, -1)) c = c[k] ??= {}; c[ks[ks.length - 1]] = v; };

/** Rohe Eingaben (Oberfläche oder JSON) prüfen und mit Vorgaben ergänzen */
export function normalize(raw: any): { p: Params; issues: Issue[]; ok: boolean } {
  const issues: Issue[] = [];
  const err = (paths: string | string[], msg: string, fix: string) => issues.push({ level: 'error', paths: ([] as string[]).concat(paths), msg, fix });
  raw = raw && typeof raw === 'object' ? raw : {};
  const p: Params = structuredClone(DEFAULTS);
  p.name = String(raw.name || DEFAULTS.name).slice(0, 80);
  let ok = true;
  for (const [path, lo, hi, isInt] of NUMBER_FIELDS) {
    const rv = getP(raw, path);
    if (rv === undefined || rv === null) continue;
    if (rv === '') { err(path, `${LABELS[path]}: kein Wert eingegeben.`, `Trage bei «${LABELS[path]}» eine Zahl ein.`); ok = false; continue; }
    let v = parseNumber(rv);
    if (v === null) { err(path, `${LABELS[path]}: «${rv}» ist keine gültige Zahl.`, `Trage bei «${LABELS[path]}» eine Zahl ein (z. B. 2,5).`); ok = false; continue; }
    if (isInt) v = Math.round(v);
    if (v < lo || v > hi) { err(path, `${LABELS[path]} = ${fmt(v)} liegt ausserhalb des erlaubten Bereichs.`, `Setze «${LABELS[path]}» auf einen Wert zwischen ${fmt(lo)} und ${fmt(hi)}.`); ok = false; }
    setP(p, path, v);
  }
  const mode = getP(raw, 'screw.mode');
  if (mode !== undefined) {
    if (mode !== 'pilot' && mode !== 'through') { err('screw.mode', `Unbekannte Lochart «${mode}».`, 'Wähle «Pilotloch» oder «Durchgangsloch».'); ok = false; }
    else p.screw.mode = mode;
  }
  for (const k of ['mount.enabled', 'screw.pilot_depth_auto', 'screw.nut_trap']) { const v = getP(raw, k); if (v !== undefined) setP(p, k, !!v); }
  if (p.screw.pilot_depth_auto) p.screw.pilot_depth = p.standoff.height; // Pilotloch bis Oberkante Grundplatte
  let rh = raw.holes ?? DEFAULTS.holes;
  if (!Array.isArray(rh)) { rh = []; err('holes', 'Lochliste fehlt oder ist ungültig.', 'Lege mindestens ein Loch an.'); ok = false; }
  if (rh.length > MAX_HOLES) { err('holes', `Zu viele Löcher (${rh.length}).`, `Höchstens ${MAX_HOLES} Löcher sind möglich.`); rh = rh.slice(0, MAX_HOLES); ok = false; }
  p.holes = rh.map((h: any, i: number) => {
    h = h && typeof h === 'object' ? h : {};
    const out: any = {};
    for (const [key, lo, hi, name] of [['x', -1000, 1000, 'X'], ['y', -1000, 1000, 'Y'], ['d', 0.3, 50, 'Ø']] as const) {
      const path = `holes.${i}.${key}`;
      let v = parseNumber(h[key]);
      if (v === null) { err(path, `Loch ${i + 1}: ${name} = «${h[key] ?? ''}» ist keine gültige Zahl.`, `Trage bei Loch ${i + 1} für ${name} eine Zahl in mm ein.`); ok = false; v = 0; }
      else if (v < lo || v > hi) { err(path, `Loch ${i + 1}: ${name} = ${fmt(v)} liegt ausserhalb des erlaubten Bereichs.`, `Setze ${name} von Loch ${i + 1} auf ${fmt(lo)} … ${fmt(hi)} mm.`); ok = false; }
      out[key] = v;
    }
    return out as Hole;
  });
  p.version = DEFAULTS.version;
  return { p, issues, ok };
}

export const plateRect = (p: Params): [number, number, number, number] => { const m = p.base.margin; return [-m, -m, p.pcb.length + m, p.pcb.width + m]; };
export function mountPositions(p: Params): [number, number][] {
  const [x0, y0, x1, y1] = plateRect(p), i = p.mount.inset;
  return [[x0 + i, y0 + i], [x1 - i, y0 + i], [x1 - i, y1 - i], [x0 + i, y1 - i]];
}
export const topZ = (p: Params) => p.base.thickness + p.standoff.height;
/** Umkreis einer Sechskantmutter aus der Schlüsselweite */
export const hexR = (af: number) => af / Math.sqrt(3);

/** Geometrische Prüfungen; jede Meldung sagt, welches Mass zu ändern ist */
export function check(p: Params, issues: Issue[]) {
  const err = (paths: string | string[], msg: string, fix: string) => issues.push({ level: 'error', paths: ([] as string[]).concat(paths), msg, fix });
  const warn = (paths: string | string[], msg: string, fix: string) => issues.push({ level: 'warning', paths: ([] as string[]).concat(paths), msg, fix });
  const { length: L, width: W } = p.pcb, tb = p.base.thickness, m = p.base.margin, H = p.standoff.height, Do = p.standoff.outer_d, R = Do / 2;
  const drill = p.screw.drill_d, mode = p.screw.mode, wmin = p.quality.min_wall, holes = p.holes;
  if (!holes.length) warn('holes', 'Keine Löcher gesetzt – es entsteht nur eine flache Grundplatte.', 'Füge mit «+ Loch» mindestens ein Befestigungsloch der Platine hinzu.');
  // 1) Platinenlöcher innerhalb der Platine
  holes.forEach((h, i) => {
    const r = h.d / 2, n = i + 1;
    for (const [key, size, axis] of [['x', L, 'Platinenlänge'], ['y', W, 'Platinenbreite']] as const) {
      const v = h[key];
      if (2 * r >= size) err(`holes.${i}.d`, `Loch ${n}: Ø ${fmt(h.d)} ist grösser als die ${axis} (${fmt(size)}).`, `Verringere den Ø von Loch ${n}.`);
      else if (v - r < 0 || v + r > size) err(`holes.${i}.${key}`, `Loch ${n} liegt ausserhalb der Platine: ${key.toUpperCase()} = ${fmt(v)}, der Lochrand reicht bis ${fmt(v - r)} … ${fmt(v + r)} (Platine: 0 … ${fmt(size)}).`, `Setze ${key.toUpperCase()} von Loch ${n} auf ${fmt(r)} … ${fmt(size - r)} mm oder vergrössere die ${axis}.`);
    }
  });
  // 2) überlappende Platinenlöcher
  for (let i = 0; i < holes.length; i++) for (let j = i + 1; j < holes.length; j++) {
    const a = holes[i], b = holes[j], dist = Math.hypot(a.x - b.x, a.y - b.y);
    if (dist < (a.d + b.d) / 2) err([`holes.${j}.x`, `holes.${j}.y`], `Loch ${i + 1} und Loch ${j + 1} überlappen (Mittenabstand ${fmt(dist)} mm).`, `Verschiebe Loch ${j + 1} oder lösche einen der beiden Einträge.`);
  }
  // 3) Abstandshalter auf der Grundplatte (bei runden Ecken genauer: Abstand zur Eckrundung)
  holes.forEach((h, i) => {
    let need = Math.max(R - h.x, R - h.y, h.x + R - L, h.y + R - W);
    const cr = Math.min(p.base.corner_r, (L + 2 * m) / 2, (W + 2 * m) / 2);
    if (cr > 0) {
      const [x0, y0, x1, y1] = plateRect(p);
      // nur Abstandshalter, die in ein Eckfeld (cr × cr) hineinragen, können über die Rundung stehen
      for (const [cx, cy, sx, sy] of [[x0 + cr, y0 + cr, -1, -1], [x1 - cr, y0 + cr, 1, -1], [x1 - cr, y1 - cr, 1, 1], [x0 + cr, y1 - cr, -1, 1]]) {
        if ((h.x - cx) * sx <= 0 || (h.y - cy) * sy <= 0) continue;
        const d = Math.hypot(h.x - cx, h.y - cy) + R - cr;
        if (d > 1e-9) need = Math.max(need, m + d);
      }
    }
    if (need > m + 1e-9) err(['base.margin', `holes.${i}.x`, `holes.${i}.y`], `Abstandshalter ${i + 1} ragt über die Grundplatte hinaus (Aussen-Ø ${fmt(Do)} bei X ${fmt(h.x)} / Y ${fmt(h.y)}).`, `Erhöhe die Randzugabe auf mindestens ${fmt(Math.ceil(need * 10) / 10)} mm, verringere den Eckenradius oder den Aussen-Ø.`);
  });
  // 4) überlappende Abstandshalter
  for (let i = 0; i < holes.length; i++) for (let j = i + 1; j < holes.length; j++) {
    const a = holes[i], b = holes[j], dist = Math.hypot(a.x - b.x, a.y - b.y);
    if (dist >= (a.d + b.d) / 2 && dist <= Do) {
      let fix = `Verringere den Aussen-Ø auf unter ${fmt(dist)} mm`;
      if (dist - drill < 2 * wmin) fix = `Verschiebe Loch ${j + 1} (Mittenabstand mindestens ${fmt(drill + 2 * wmin)} mm) und verringere den Aussen-Ø`;
      err(['standoff.outer_d', `holes.${j}.x`, `holes.${j}.y`], `Abstandshalter ${i + 1} und ${j + 1} überlappen: Mittenabstand ${fmt(dist)} mm, Aussen-Ø ${fmt(Do)} mm.`, fix + ` oder vergrössere den Abstand zwischen Loch ${i + 1} und ${j + 1}.`);
    }
  }
  // 5) Wandstärke der Abstandshalter
  const wall = (Do - drill) / 2;
  if (drill >= Do) err(['screw.drill_d', 'standoff.outer_d'], `Die Bohrung (Ø ${fmt(drill)}) ist so gross wie oder grösser als der Abstandshalter (Ø ${fmt(Do)}).`, `Erhöhe den Aussen-Ø auf mindestens ${fmt(drill + 2 * wmin)} mm oder verringere den Bohr-Ø.`);
  else if (wall < wmin - 1e-9) err(['standoff.outer_d', 'screw.drill_d'], `Wand der Abstandshalter zu dünn: ${fmt(wall)} mm (Minimum ${fmt(wmin)} mm).`, `Erhöhe den Aussen-Ø auf mindestens ${fmt(drill + 2 * wmin)} mm oder verringere den Bohr-Ø auf höchstens ${fmt(Do - 2 * wmin)} mm.`);
  // 6) Grundplatte
  if (tb < wmin - 1e-9) err('base.thickness', `Grundplatte zu dünn: ${fmt(tb)} mm (Minimum ${fmt(wmin)} mm).`, `Erhöhe die Grundplattendicke auf mindestens ${fmt(wmin)} mm.`);
  // 7) Pilotloch bzw. Durchgangsloch
  if (mode === 'pilot') {
    const depth = p.screw.pilot_depth, floor = tb + H - depth;
    if (floor < wmin - 1e-9) err('screw.pilot_depth', `Pilotloch zu tief: darunter bleiben nur ${fmt(Math.max(floor, 0))} mm Material (Minimum ${fmt(wmin)} mm).`, `Setze die Pilotloch-Tiefe auf höchstens ${fmt(tb + H - wmin)} mm oder wähle «Durchgangsloch».`);
    else if (depth < 2 * drill) warn('screw.pilot_depth', `Pilotloch nur ${fmt(depth)} mm tief – die Schraube greift evtl. schlecht.`, `Empfohlen: Pilotloch-Tiefe mindestens ${fmt(2 * drill)} mm (dazu ggf. die Abstandshalterhöhe erhöhen).`);
    const i = holes.findIndex((h) => drill >= h.d);
    if (i >= 0) warn(['screw.drill_d', `holes.${i}.d`], `Pilotloch Ø ${fmt(drill)} ist nicht kleiner als Platinenloch ${i + 1} (Ø ${fmt(holes[i].d)}) – eine passende Schraube schneidet kein Gewinde.`, 'Verringere den Bohr-Ø (für M3 typischerweise 2,5 mm).');
  } else {
    const i = holes.findIndex((h) => drill < h.d - 0.4);
    if (i >= 0) warn(['screw.drill_d', `holes.${i}.d`], `Durchgangsloch Ø ${fmt(drill)} ist deutlich kleiner als Platinenloch ${i + 1} (Ø ${fmt(holes[i].d)}) – die Schraube passt evtl. nicht durch.`, 'Erhöhe den Bohr-Ø (für M3 typischerweise 3,4 mm).');
    // Mutterfalle: Sechskant von unten in Grundplatte und Abstandshalter
    if (p.screw.nut_trap) {
      const af = p.screw.nut_af, nh = p.screw.nut_h, corner = 2 * hexR(af);
      if (af <= drill) err(['screw.nut_af', 'screw.drill_d'], `Mutter-Schlüsselweite ${fmt(af)} ist nicht grösser als die Bohrung (Ø ${fmt(drill)}).`, `Setze die Schlüsselweite auf die Mutter + 0,3 mm Spiel (M3: 5,8 mm).`);
      if ((Do - corner) / 2 < wmin - 1e-9) err(['standoff.outer_d', 'screw.nut_af'], `Die Mutter (über Eck ${fmt(corner)} mm) passt nicht in den Abstandshalter: Restwand ${fmt((Do - corner) / 2)} mm (Minimum ${fmt(wmin)} mm).`, `Erhöhe den Aussen-Ø auf mindestens ${fmt(Math.ceil((corner + 2 * wmin) * 10) / 10)} mm.`);
      if (nh > tb + H - wmin) err('screw.nut_h', `Mutter ${fmt(nh)} mm hoch – darüber bleibt zu wenig Material bis zur Platine.`, `Erhöhe die Abstandshalterhöhe auf mindestens ${fmt(nh + wmin - tb)} mm.`);
      if (p.mount.enabled) mountPositions(p).forEach(([mx, my], k) => holes.forEach((h, i) => {
        if (Math.hypot(mx - h.x, my - h.y) < hexR(af) + p.mount.d / 2 + wmin) warn(['mount.inset'], `Befestigungsloch ${MOUNT_CORNERS[k]} liegt sehr nah an der Mutterfalle ${i + 1}.`, 'Verschiebe das Loch oder erhöhe die Randzugabe.');
      }));
    }
  }
  const small = holes.findIndex((h) => Do < h.d + 1);
  if (small >= 0) warn(['standoff.outer_d', `holes.${small}.d`], `Aussen-Ø ${fmt(Do)} ist kaum grösser als Platinenloch ${small + 1} (Ø ${fmt(holes[small].d)}) – kleine Auflagefläche für die Platine.`, `Empfohlen: Aussen-Ø mindestens ${fmt(holes[small].d + 2)} mm.`);
  // 8) Befestigungslöcher in der Grundplatte
  if (p.mount.enabled) {
    const { d: md, inset, head_d: head } = p.mount;
    const [x0, y0, x1, y1] = plateRect(p);
    if (head < md) err('mount.head_d', `Schraubenkopf-Ø (${fmt(head)}) ist kleiner als der Befestigungsloch-Ø (${fmt(md)}).`, `Setze den Schraubenkopf-Ø auf mindestens ${fmt(md)} mm.`);
    if (inset - md / 2 < wmin - 1e-9) err('mount.inset', `Befestigungslöcher zu nah am Plattenrand: Restwand ${fmt(inset - md / 2)} mm (Minimum ${fmt(wmin)} mm).`, `Erhöhe den Abstand vom Rand auf mindestens ${fmt(md / 2 + wmin)} mm.`);
    if (Math.min(x1 - x0, y1 - y0) - 2 * inset < Math.max(head, md + wmin)) err(['mount.inset', 'base.margin'], 'Die Grundplatte ist zu klein für vier Befestigungslöcher mit diesem Randabstand.', 'Verringere den Abstand vom Rand oder erhöhe die Randzugabe.');
    const cr = p.base.corner_r;
    if (cr > 0 && inset < cr) {
      // Lochmitte liegt im Eckfeld: Restwand zur Rundung
      const rest = cr - Math.SQRT2 * (cr - inset) - md / 2;
      if (rest < wmin - 1e-9) err(['mount.inset', 'base.corner_r'], `Befestigungslöcher schneiden in die abgerundeten Ecken (Restwand ${fmt(Math.max(0, rest))} mm, Minimum ${fmt(wmin)} mm).`, `Erhöhe den Abstand vom Rand oder verringere den Eckenradius.`);
    }
    const collisions = (margin: number) => {
      const q = { ...p, base: { ...p.base, margin } };
      const out: [number, number, number, number][] = [];
      mountPositions(q).forEach(([mx, my], k) => holes.forEach((h, i) => { const dist = Math.hypot(mx - h.x, my - h.y), need = head / 2 + R; if (dist < need - 1e-9) out.push([k, i, dist, need]); }));
      return out;
    };
    const coll = collisions(m);
    if (coll.length) {
      let best: number | null = null;
      for (let step = 1; step <= 2000; step++) { const c = m + step * 0.1; if (!collisions(c).length) { best = c; break; } }
      for (const [k, i, dist, need] of coll) err(['base.margin', 'mount.inset'], `Befestigungsloch ${MOUNT_CORNERS[k]} kollidiert mit Abstandshalter ${i + 1}: Mittenabstand ${fmt(dist)} mm, nötig ${fmt(need)} mm (Schraubenkopf Ø ${fmt(head)} + Abstandshalter Ø ${fmt(Do)}).`, (best != null ? `Erhöhe die Randzugabe auf mindestens ${fmt(best)} mm` : 'Erhöhe die Randzugabe') + ' oder verringere den Schraubenkopf-Ø bzw. Aussen-Ø.');
    }
  }
  const cmax = Math.min(p.pcb.length + 2 * m, p.pcb.width + 2 * m) / 2;
  if (p.base.corner_r > cmax) err('base.corner_r', `Eckenradius ${fmt(p.base.corner_r)} mm ist grösser als die halbe Plattenbreite.`, `Setze den Eckenradius auf höchstens ${fmt(Math.floor(cmax * 10) / 10)} mm.`);
}

export function validate(raw: any) {
  const { p, issues, ok } = normalize(raw);
  if (ok) check(p, issues);
  return { p, issues, ok, errors: issues.filter((i) => i.level === 'error') };
}

// ---------- Geometrieplan ----------
export type Solid =
  | { kind: 'box'; pos: [number, number, number]; size: [number, number, number] }
  | { kind: 'rbox'; pos: [number, number, number]; size: [number, number, number]; r: number; fn: number }
  | { kind: 'cyl'; pos: [number, number, number]; h: number; r: number; fn: number };

export function plan(p: Params): { add: Solid[]; sub: Solid[] } {
  const fn = Math.round(p.quality.segments), tb = p.base.thickness, H = p.standoff.height, top = topZ(p);
  const [x0, y0, x1, y1] = plateRect(p);
  const cr = Math.min(p.base.corner_r, (x1 - x0) / 2 - 0.01, (y1 - y0) / 2 - 0.01);
  const add: Solid[] = [cr > 0.01
    ? { kind: 'rbox', pos: [x0, y0, 0], size: [x1 - x0, y1 - y0, tb], r: cr, fn }
    : { kind: 'box', pos: [x0, y0, 0], size: [x1 - x0, y1 - y0, tb] }];
  // Abstandshalter beginnen in der Mitte der Grundplatte (keine deckungsgleichen Flächen)
  for (const h of p.holes) add.push({ kind: 'cyl', pos: [h.x, h.y, tb / 2], h: H + tb / 2, r: p.standoff.outer_d / 2, fn });
  const sub: Solid[] = [];
  const rd = p.screw.drill_d / 2;
  for (const h of p.holes) {
    const z0 = p.screw.mode === 'through' ? -1 : top - p.screw.pilot_depth;
    sub.push({ kind: 'cyl', pos: [h.x, h.y, z0], h: top + 1 - z0, r: rd, fn });
    if (p.screw.mode === 'through' && p.screw.nut_trap) sub.push({ kind: 'cyl', pos: [h.x, h.y, -1], h: p.screw.nut_h + 1, r: hexR(p.screw.nut_af), fn: 6 });
  }
  if (p.mount.enabled) for (const [mx, my] of mountPositions(p)) sub.push({ kind: 'cyl', pos: [mx, my, -1], h: tb + 2, r: p.mount.d / 2, fn });
  return { add, sub };
}

/** Plan mit manifold-3d rechnen → geschlossenes Netz */
export async function build(p: Params): Promise<Result> {
  const w = await manifold();
  const { Manifold } = w;
  const made: any[] = [];
  const keep = (m: any) => { made.push(m); return m; };
  const solid = (s: Solid): any => {
    if (s.kind === 'box') return keep(keep(Manifold.cube(s.size, false)).translate(s.pos));
    if (s.kind === 'cyl') return keep(keep(Manifold.cylinder(s.h, s.r, s.r, s.fn)).translate(s.pos));
    // abgerundete Platte: Hülle aus vier Eckzylindern (in OpenSCAD genauso)
    const [sx, sy, sz] = s.size, r = s.r;
    const cs = [[r, r], [sx - r, r], [sx - r, sy - r], [r, sy - r]].map(([x, y]) => keep(keep(Manifold.cylinder(sz, r, r, s.fn)).translate([s.pos[0] + x, s.pos[1] + y, s.pos[2]])));
    return keep(Manifold.hull(cs));
  };
  const pl = plan(p);
  let body = keep(Manifold.union(pl.add.map(solid)));
  if (pl.sub.length) body = keep(body.subtract(keep(Manifold.union(pl.sub.map(solid)))));
  const mesh = body.getMesh(), np = mesh.numProp;
  const pos = new Float32Array((mesh.vertProperties.length / np) * 3);
  for (let i = 0, j = 0; i < mesh.vertProperties.length; i += np) { pos[j++] = mesh.vertProperties[i]; pos[j++] = mesh.vertProperties[i + 1]; pos[j++] = mesh.vertProperties[i + 2]; }
  const bb = body.boundingBox();
  const res: Result = { pos, idx: new Uint32Array(mesh.triVerts), volume: body.volume(), area: body.surfaceArea(), min: [bb.min[0], bb.min[1], bb.min[2]], max: [bb.max[0], bb.max[1], bb.max[2]], tris: mesh.triVerts.length / 3, errors: [] };
  (res as any).genus = body.genus();
  for (const m of made) try { m.delete?.(); } catch { /* schon frei */ }
  return res;
}

/** Netz prüfen wie ein Slicer: jede Kante genau zweimal (in Gegenrichtung), keine entarteten Dreiecke, Volumen > 0 */
export function analyze(r: Result) {
  const P = r.pos, I = r.idx, key = new Map<string, number>(), ids: number[] = [];
  for (let i = 0; i < P.length; i += 3) { const k = `${P[i]},${P[i + 1]},${P[i + 2]}`; let v = key.get(k); if (v === undefined) { v = key.size; key.set(k, v); } ids.push(v); }
  const edges = new Map<string, number>();
  let degenerate = 0, vol = 0;
  for (let t = 0; t < I.length; t += 3) {
    const a = ids[I[t]], b = ids[I[t + 1]], c = ids[I[t + 2]];
    if (a === b || b === c || a === c) degenerate++;
    for (const [u, v] of [[a, b], [b, c], [c, a]]) edges.set(u + '>' + v, (edges.get(u + '>' + v) || 0) + 1);
    const A = I[t] * 3, B = I[t + 1] * 3, C = I[t + 2] * 3;
    vol += (P[A] * (P[B + 1] * P[C + 2] - P[B + 2] * P[C + 1]) - P[A + 1] * (P[B] * P[C + 2] - P[B + 2] * P[C]) + P[A + 2] * (P[B] * P[C + 1] - P[B + 1] * P[C])) / 6;
  }
  let open = 0, dup = 0;
  for (const [k, n] of edges) { if (n > 1) dup++; const [u, v] = k.split('>'); if (!edges.has(v + '>' + u)) open++; }
  return { degenerate, open, dup, volume: vol, closed: !degenerate && !open && !dup && vol > 0 };
}

/** Liegt ein Punkt im Körper? (Strahl in +X, Schnitte zählen) – für die Lochprüfung */
export function inside(r: Result, x: number, y: number, z: number): boolean {
  const P = r.pos, I = r.idx;
  // Strahl minimal versetzen: genau auf Lochmitten liegen Eckpunkte der Kreise, das würde doppelt zählen
  y += 1.234e-4; z += 2.345e-4;
  let n = 0;
  for (let t = 0; t < I.length; t += 3) {
    const a = I[t] * 3, b = I[t + 1] * 3, c = I[t + 2] * 3;
    // Schnitt des Strahls (y, z fest) mit dem Dreieck in der YZ-Projektion
    const y0 = P[a + 1] - y, z0 = P[a + 2] - z, y1 = P[b + 1] - y, z1 = P[b + 2] - z, y2 = P[c + 1] - y, z2 = P[c + 2] - z;
    const d0 = y0 * z1 - z0 * y1, d1 = y1 * z2 - z1 * y2, d2 = y2 * z0 - z2 * y0;
    if (!((d0 > 0 && d1 > 0 && d2 > 0) || (d0 < 0 && d1 < 0 && d2 < 0))) continue;
    const s = d0 + d1 + d2;
    const xi = (d1 * P[a] + d2 * P[b] + d0 * P[c]) / s;
    if (xi > x) n++;
  }
  return n % 2 === 1;
}

// ---------- OpenSCAD ----------
const num = (v: number) => { const s = v.toFixed(4).replace(/0+$/, '').replace(/\.$/, ''); return s === '-0' || !s ? '0' : s; };

export function scadText(p: Params): string {
  const holes = p.holes.map((h) => `[${num(h.x)}, ${num(h.y)}, ${num(h.d)}]`).join(',\n    ');
  return `// Platinenhalter: ${p.name}
// Erzeugt mit OpenSuite (Platinenhalter, Version ${p.version}). Alle Masse in mm.
// Koordinaten: Ursprung = linke untere Ecke der Platine (Draufsicht),
// +X = Platinenlänge, +Y = Platinenbreite, Z = 0 = Unterseite der Grundplatte.
// Die STL aus OpenSuite entsteht aus denselben Werten und Formeln.

/* [Platine] */
pcb_length    = ${num(p.pcb.length)};
pcb_width     = ${num(p.pcb.width)};
pcb_thickness = ${num(p.pcb.thickness)};   // nur für die Vorschau (show_pcb)
// Befestigungslöcher der Platine: [X, Y, Loch-Ø der Platine]
pcb_holes = [
    ${holes}
];

/* [Grundplatte] */
base_thickness = ${num(p.base.thickness)};
margin         = ${num(p.base.margin)};   // Randzugabe rund um die Platine
corner_r       = ${num(p.base.corner_r)};   // Eckenradius, 0 = eckig

/* [Abstandshalter] */
standoff_height = ${num(p.standoff.height)};
standoff_d      = ${num(p.standoff.outer_d)};   // Aussendurchmesser

/* [Schraubloch im Halter] */
hole_mode   = "${p.screw.mode}";   // "pilot" = Pilotloch (selbstschneidend), "through" = Durchgangsloch
drill_d     = ${num(p.screw.drill_d)};   // Bohr-Ø im Halter (unabhängig vom Platinenloch)
pilot_depth = ${p.screw.pilot_depth_auto ? 'standoff_height' : num(p.screw.pilot_depth)};   // ab Oberkante Abstandshalter, nur bei "pilot"
nut_trap    = ${p.screw.nut_trap ? 'true' : 'false'};   // Sechskant-Mutter von unten, nur bei "through"
nut_af      = ${num(p.screw.nut_af)};   // Schlüsselweite inkl. Spiel
nut_h       = ${num(p.screw.nut_h)};

/* [Befestigung der Grundplatte] */
mount_holes = ${p.mount.enabled ? 'true' : 'false'};
mount_d     = ${num(p.mount.d)};
mount_inset = ${num(p.mount.inset)};   // Lochmitte ab Plattenrand

/* [Qualität] */
segments = ${Math.round(p.quality.segments)};
show_pcb = false;

// ---------------------------------------------------------------------------
function top_z() = base_thickness + standoff_height;
function plate_min() = [-margin, -margin];
function plate_max() = [pcb_length + margin, pcb_width + margin];
function mount_positions() = [
    [plate_min()[0] + mount_inset, plate_min()[1] + mount_inset],
    [plate_max()[0] - mount_inset, plate_min()[1] + mount_inset],
    [plate_max()[0] - mount_inset, plate_max()[1] - mount_inset],
    [plate_min()[0] + mount_inset, plate_max()[1] - mount_inset]
];
function drill_z0() = hole_mode == "through" ? -1 : top_z() - pilot_depth;
function cr() = min(corner_r, (pcb_length + 2 * margin) / 2 - 0.01, (pcb_width + 2 * margin) / 2 - 0.01);

module plate() {
    sx = pcb_length + 2 * margin; sy = pcb_width + 2 * margin;
    translate([plate_min()[0], plate_min()[1], 0])
        if (cr() > 0.01)
            hull() for (c = [[cr(), cr()], [sx - cr(), cr()], [sx - cr(), sy - cr()], [cr(), sy - cr()]])
                translate([c[0], c[1], 0]) cylinder(h = base_thickness, r = cr(), $fn = segments);
        else
            cube([sx, sy, base_thickness]);
}

module holder() {
    difference() {
        union() {
            plate();
            // Abstandshalter beginnen in der Plattenmitte (keine deckungsgleichen Flächen)
            for (h = pcb_holes)
                translate([h[0], h[1], base_thickness / 2])
                    cylinder(h = standoff_height + base_thickness / 2, r = standoff_d / 2, $fn = segments);
        }
        for (h = pcb_holes) {
            translate([h[0], h[1], drill_z0()])
                cylinder(h = top_z() + 1 - drill_z0(), r = drill_d / 2, $fn = segments);
            if (hole_mode == "through" && nut_trap)
                translate([h[0], h[1], -1]) cylinder(h = nut_h + 1, r = nut_af / sqrt(3), $fn = 6);
        }
        if (mount_holes)
            for (m = mount_positions())
                translate([m[0], m[1], -1])
                    cylinder(h = base_thickness + 2, r = mount_d / 2, $fn = segments);
    }
}

module pcb() {
    color("green", 0.4)
    translate([0, 0, top_z()])
        difference() {
            cube([pcb_length, pcb_width, pcb_thickness]);
            for (h = pcb_holes)
                translate([h[0], h[1], -1]) cylinder(h = pcb_thickness + 2, r = h[2] / 2, $fn = segments);
        }
}

holder();
if (show_pcb) %pcb();
`;
}
