// Steuerungen simulieren: Strompfade zwischen L und N, je eine Folge von Gliedern (in Reihe),
// jedes Glied hat einen oder mehrere parallele Kontakte. Am Ende steht ein Ausgang (Spule, Lampe, Motor …).
export type CKind = 'S_NO' | 'S_NC' | 'SW' | 'ESTOP' | 'K_NO' | 'K_NC' | 'KT_NO' | 'KT_NC' | 'F' | 'F_NO' | 'B_NO' | 'B_NC';
export type OKind = 'K' | 'KT_ON' | 'KT_OFF' | 'H' | 'M' | 'P';
export interface Contact { id: string; kind: CKind; ref: string; label?: string }
export interface Path { id: string; groups: Contact[][]; out: { kind: OKind; ref: string; time?: number; color?: string; label?: string } }
export interface Circuit { name: string; paths: Path[] }

export const CKINDS: Record<CKind, string> = {
  S_NO: 'Taster Schliesser', S_NC: 'Taster Öffner', SW: 'Schalter (rastend)', ESTOP: 'Not-Aus', K_NO: 'Schütz Schliesser', K_NC: 'Schütz Öffner',
  KT_NO: 'Zeitrelais Schliesser', KT_NC: 'Zeitrelais Öffner', F: 'Motorschutz Öffner', F_NO: 'Motorschutz Meldekontakt', B_NO: 'Endschalter Schliesser', B_NC: 'Endschalter Öffner',
};
export const OKINDS: Record<OKind, string> = { K: 'Schützspule', KT_ON: 'Zeitrelais anzugverzögert', KT_OFF: 'Zeitrelais abfallverzögert', H: 'Meldeleuchte', M: 'Motor', P: 'Hupe' };
/** Kontakte, die man anklicken kann (Bedienelemente) */
export const isInput = (k: CKind) => ['S_NO', 'S_NC', 'SW', 'ESTOP', 'F', 'F_NO', 'B_NO', 'B_NC'].includes(k);

let n = 0;
export const cid = () => `c${Date.now().toString(36)}${(n++).toString(36)}`;
const C = (kind: CKind, ref: string, label?: string): Contact => ({ id: cid(), kind, ref, label });
const P = (groups: Contact[][], out: Path['out']): Path => ({ id: cid(), groups, out });

export interface State {
  pressed: Set<string>;   // Taster gedrückt (solange Maus unten)
  latched: Set<string>;   // rastende Schalter ein, Not-Aus gedrückt, Motorschutz ausgelöst, Endschalter betätigt
  coil: Map<string, boolean>;
  timer: Map<string, { on: boolean; since: number; out: boolean }>;
  outs: Map<string, boolean>;   // Ausgänge nach Pfad-ID
  live: Map<string, boolean[]>; // je Pfad: ist der Knoten unter Glied i unter Spannung?
  unstable: boolean;
}
export const initState = (): State => ({ pressed: new Set(), latched: new Set(), coil: new Map(), timer: new Map(), outs: new Map(), live: new Map(), unstable: false });

export function closed(c: Contact, s: State): boolean {
  const k = c.ref;
  switch (c.kind) {
    case 'S_NO': return s.pressed.has(k);
    case 'S_NC': return !s.pressed.has(k);
    case 'SW': return s.latched.has(k);
    case 'ESTOP': return !s.latched.has(k);
    case 'K_NO': return !!s.coil.get(k);
    case 'K_NC': return !s.coil.get(k);
    case 'KT_NO': return !!s.timer.get(k)?.out;
    case 'KT_NC': return !s.timer.get(k)?.out;
    case 'F': return !s.latched.has(k);
    case 'F_NO': return s.latched.has(k);
    case 'B_NO': return s.latched.has(k);
    case 'B_NC': return !s.latched.has(k);
  }
}

/** Ein Rechenschritt: Spulen und Zeitrelais so lange nachführen, bis alles stabil ist */
export function step(c: Circuit, s: State, now: number, timeScale = 1): State {
  const next: State = { ...s, coil: new Map(s.coil), timer: new Map(s.timer), outs: new Map(), live: new Map(), unstable: false };
  let stable = false;
  for (let it = 0; it < 40 && !stable; it++) {
    const coilOn = new Map<string, boolean>();
    for (const p of c.paths) {
      const live: boolean[] = [];
      let v = true;
      for (const g of p.groups) { v = v && g.some((x) => closed(x, next)); live.push(v); }
      next.live.set(p.id, live);
      next.outs.set(p.id, v);
      if (p.out.kind === 'K' || p.out.kind === 'KT_ON' || p.out.kind === 'KT_OFF') coilOn.set(p.out.ref, (coilOn.get(p.out.ref) || false) || v);
    }
    stable = true;
    for (const p of c.paths) {
      const r = p.out.ref, on = !!coilOn.get(r);
      if (p.out.kind === 'K') { if (!!next.coil.get(r) !== on) { next.coil.set(r, on); stable = false; } }
      else if (p.out.kind === 'KT_ON' || p.out.kind === 'KT_OFF') {
        const t = next.timer.get(r) || { on: false, since: now, out: false };
        const nt = { ...t };
        if (on !== t.on) { nt.on = on; nt.since = now; }
        const el = (now - nt.since) / 1000 * timeScale, T = p.out.time ?? 3;
        // anzugverzögert: Kontakt schaltet T Sekunden nach dem Einschalten der Spule
        // abfallverzögert: Kontakt schaltet sofort und bleibt T Sekunden nach dem Ausschalten
        nt.out = p.out.kind === 'KT_ON' ? nt.on && el >= T : nt.on || ((t.out || t.on) && el < T);
        if (nt.out !== t.out || nt.on !== t.on) stable = false;
        next.timer.set(r, nt);
      }
    }
  }
  next.unstable = !stable;
  return next;
}

/** Verbleibende Zeit eines Zeitrelais in s (für die Anzeige) */
export function remaining(p: Path, s: State, now: number, timeScale = 1): number | null {
  if (p.out.kind !== 'KT_ON' && p.out.kind !== 'KT_OFF') return null;
  const t = s.timer.get(p.out.ref); if (!t) return null;
  const T = p.out.time ?? 3, el = ((now - t.since) / 1000) * timeScale;
  if (p.out.kind === 'KT_ON' && t.on && !t.out) return Math.max(0, T - el);
  if (p.out.kind === 'KT_OFF' && !t.on && t.out) return Math.max(0, T - el);
  return null;
}

/** Hinweise: fehlende Spulen, doppelte Ausgänge, leere Glieder */
export function check(c: Circuit): string[] {
  const w: string[] = [];
  const coils = new Map<string, number>();
  for (const p of c.paths) if (['K', 'KT_ON', 'KT_OFF'].includes(p.out.kind)) coils.set(p.out.ref, (coils.get(p.out.ref) || 0) + 1);
  for (const p of c.paths) for (const g of p.groups) for (const x of g) {
    if ((x.kind.startsWith('K_') || x.kind.startsWith('KT_')) && !coils.has(x.ref)) w.push(`Kontakt ${x.ref} hat keine Spule (Ausgang ${x.ref} fehlt).`);
  }
  for (const [r, k] of coils) if (k > 1) w.push(`Spule ${r} ist ${k}-mal als Ausgang eingetragen (die Pfade wirken wie parallel geschaltet).`);
  return [...new Set(w)];
}

// ---------- Beispiele ----------
export const EXAMPLES: { name: string; info: string; make: () => Circuit }[] = [
  {
    name: 'Selbsthaltung', info: 'S2 einschalten, S1 ausschalten. K1 hält sich über seinen eigenen Schliesser. F1 (Motorschutz) anklicken löst aus.',
    make: () => ({ name: 'Selbsthaltung', paths: [
      P([[C('ESTOP', 'S0', 'Not-Aus')], [C('F', 'F1')], [C('S_NC', 'S1', 'Aus')], [C('S_NO', 'S2', 'Ein'), C('K_NO', 'K1')]], { kind: 'K', ref: 'K1' }),
      P([[C('K_NO', 'K1')]], { kind: 'H', ref: 'H1', color: '#2fa45a', label: 'Betrieb' }),
      P([[C('F_NO', 'F1')]], { kind: 'H', ref: 'H2', color: '#e0482f', label: 'Störung' }),
      P([[C('K_NO', 'K1', 'Hauptkontakt')], [C('F', 'F1')]], { kind: 'M', ref: 'M1' }),
    ] }),
  },
  {
    name: 'Wendeschaltung', info: 'S2 Rechtslauf, S3 Linkslauf, S1 Aus. Schütz- und Tasterverriegelung verhindern, dass K1 und K2 gleichzeitig anziehen.',
    make: () => ({ name: 'Wendeschaltung', paths: [
      P([[C('ESTOP', 'S0', 'Not-Aus')], [C('F', 'F1')], [C('S_NC', 'S1', 'Aus')], [C('S_NO', 'S2', 'Rechts'), C('K_NO', 'K1')], [C('S_NC', 'S3', 'Links')], [C('K_NC', 'K2')]], { kind: 'K', ref: 'K1', label: 'Rechts' }),
      P([[C('ESTOP', 'S0', 'Not-Aus')], [C('F', 'F1')], [C('S_NC', 'S1', 'Aus')], [C('S_NO', 'S3', 'Links'), C('K_NO', 'K2')], [C('S_NC', 'S2', 'Rechts')], [C('K_NC', 'K1')]], { kind: 'K', ref: 'K2', label: 'Links' }),
      P([[C('K_NO', 'K1')]], { kind: 'H', ref: 'H1', color: '#2fa45a', label: 'Rechts' }),
      P([[C('K_NO', 'K2')]], { kind: 'H', ref: 'H2', color: '#2f7bf6', label: 'Links' }),
    ] }),
  },
  {
    name: 'Stern-Dreieck', info: 'S2 startet in Stern (K1 + K2). Nach 5 s schaltet KT1 auf Dreieck (K1 + K3). K2 und K3 sind gegeneinander verriegelt.',
    make: () => ({ name: 'Stern-Dreieck', paths: [
      P([[C('ESTOP', 'S0', 'Not-Aus')], [C('F', 'F1')], [C('S_NC', 'S1', 'Aus')], [C('S_NO', 'S2', 'Ein'), C('K_NO', 'K1')]], { kind: 'K', ref: 'K1', label: 'Netz' }),
      P([[C('K_NO', 'K1')]], { kind: 'KT_ON', ref: 'KT1', time: 5 }),
      P([[C('K_NO', 'K1')], [C('KT_NC', 'KT1')], [C('K_NC', 'K3')]], { kind: 'K', ref: 'K2', label: 'Stern' }),
      P([[C('K_NO', 'K1')], [C('KT_NO', 'KT1')], [C('K_NC', 'K2')]], { kind: 'K', ref: 'K3', label: 'Dreieck' }),
      P([[C('K_NO', 'K2')]], { kind: 'H', ref: 'H1', color: '#f2c94c', label: 'Stern' }),
      P([[C('K_NO', 'K3')]], { kind: 'H', ref: 'H2', color: '#2fa45a', label: 'Dreieck' }),
    ] }),
  },
  {
    name: 'Treppenhausautomat', info: 'Einer der Taster S1–S3 schaltet das Licht ein. Es geht nach 10 s von selbst aus (abfallverzögert).',
    make: () => ({ name: 'Treppenhausautomat', paths: [
      P([[C('S_NO', 'S1', 'EG'), C('S_NO', 'S2', '1. OG'), C('S_NO', 'S3', '2. OG')]], { kind: 'KT_OFF', ref: 'KT1', time: 10 }),
      P([[C('KT_NO', 'KT1')]], { kind: 'H', ref: 'E1', color: '#ffd166', label: 'Licht' }),
    ] }),
  },
  {
    name: 'Tor mit Endschaltern', info: 'S2 öffnet, S3 schliesst. Die Endschalter B1 (offen) und B2 (zu) anklicken, um das Tor ankommen zu lassen.',
    make: () => ({ name: 'Tor', paths: [
      P([[C('ESTOP', 'S0', 'Not-Aus')], [C('S_NC', 'S1', 'Halt')], [C('S_NO', 'S2', 'Auf'), C('K_NO', 'K1')], [C('B_NC', 'B1', 'Endlage auf')], [C('K_NC', 'K2')]], { kind: 'K', ref: 'K1', label: 'Auf' }),
      P([[C('ESTOP', 'S0', 'Not-Aus')], [C('S_NC', 'S1', 'Halt')], [C('S_NO', 'S3', 'Zu'), C('K_NO', 'K2')], [C('B_NC', 'B2', 'Endlage zu')], [C('K_NC', 'K1')]], { kind: 'K', ref: 'K2', label: 'Zu' }),
      P([[C('K_NO', 'K1'), C('K_NO', 'K2')]], { kind: 'P', ref: 'P1', label: 'Warnung' }),
    ] }),
  },
];
