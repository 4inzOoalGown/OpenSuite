import type { Diagnostic, El, Netlist, Node } from './types.ts';

class UF {
  p = new Map<Node, Node>();
  find(a: Node): Node { let r = this.p.get(a) ?? a; if (r !== a) { r = this.find(r); this.p.set(a, r); } return r; }
  union(a: Node, b: Node): boolean { const x = this.find(a), y = this.find(b); if (x === y) return false; this.p.set(x, y); return true; }
}

export function dcEdges(e: El, uic = false): [Node, Node][] {
  const n = e.n as Node[];
  switch (e.t) {
    case 'R': case 'D': case 'V': case 'L': case 'SW': case 'FUSE': case 'DCM': case 'PSU': return [[n[0], n[1]]];
    case 'C': return uic ? [[n[0], n[1]]] : [];
    case 'I': return [];
    case 'Q': return [[n[1], n[2]], [n[1], n[0]]];
    case 'M': return [[n[0], n[2]]];
    case 'E': return [[n[0], n[1]]];
    case 'OA': return [[n[2], '0']];
    case 'K': return [[n[0], n[1]], [n[2], n[3]]];
    case 'RELAY': return [[n[0], n[1]], [n[2], n[3]], [n[2], n[4]]];
    case 'REG': return [[n[2], n[1]]];
  }
}

export function vEdges(e: El): [Node, Node][] {
  const n = e.n as Node[];
  switch (e.t) {
    case 'V': case 'PSU': case 'L': case 'E': return [[n[0], n[1]]];
    case 'OA': return e.m.rout > 0 ? [] : [[n[2], '0']];
    case 'K': return [...(e.r1 > 0 ? [] : [[n[0], n[1]] as [Node, Node]]), ...(e.r2 > 0 ? [] : [[n[2], n[3]] as [Node, Node]])];
    case 'REG': return [[n[2], n[1]]];
    default: return [];
  }
}

const KIND: Record<string, string> = { V: 'Spannungsquelle', PSU: 'Netzgerät', L: 'Spule', E: 'gesteuerte Quelle', OA: 'Operationsverstärker', K: 'Transformator', REG: 'Spannungsregler' };

export function checkTopology(nl: Netlist, uic = false): Diagnostic[] {
  const d: Diagnostic[] = [];
  const nodes = new Set<Node>();
  const degree = new Map<Node, number>();
  for (const e of nl.els) for (const x of e.n) { nodes.add(x); degree.set(x, (degree.get(x) || 0) + 1); }
  if (!nl.els.length) { d.push({ level: 'error', code: 'empty', text: 'Die Schaltung enthält keine Bauteile.' }); return d; }
  if (!nodes.has('0')) { d.push({ level: 'error', code: 'noground', text: 'Kein Massepunkt (Bezugspotential 0 V). Setze ein Masse-Symbol an die Schaltung.' }); return d; }

  for (const e of nl.els) {
    const bad = (what: string) => d.push({ level: 'error', code: 'badvalue', text: `${e.name}: ${what}`, elements: [e.name] });
    if (e.t === 'R' && !(e.r > 0)) bad('Widerstand muss grösser als 0 Ω sein (für eine Verbindung eine Leitung zeichnen).');
    if (e.t === 'C' && !(e.c > 0)) bad('Kapazität muss grösser als 0 F sein.');
    if (e.t === 'L' && !(e.l > 0)) bad('Induktivität muss grösser als 0 H sein.');
    if (e.t === 'K' && (!(e.l1 > 0) || !(e.l2 > 0) || !(e.k > 0 && e.k < 1))) bad('Induktivitäten > 0 und Kopplung 0 < k < 1 erforderlich.');
    if (e.t === 'D' && !(e.m.is > 0 && e.m.n > 0)) bad('Diodenmodell ungültig (IS und N müssen positiv sein).');
    if (e.t === 'Q' && !(e.m.is > 0 && e.m.bf > 0 && e.m.br > 0)) bad('Transistormodell ungültig (IS, BF, BR müssen positiv sein).');
    if (e.t === 'M' && !(e.m.kp > 0)) bad('MOSFET-Modell ungültig (KP muss positiv sein).');
    if (e.t === 'SW' && !(e.ron > 0 && e.roff > e.ron)) bad('Schalterwiderstände ungültig.');
    if (e.t === 'FUSE' && !(e.r > 0 && e.i2t > 0)) bad('Sicherung: Widerstand und I²t müssen positiv sein.');
    if (e.t === 'DCM' && !(e.ra > 0 && e.la > 0 && e.j > 0 && e.b > 0 && e.ke > 0)) bad('Motorparameter müssen positiv sein.');
    if (e.t === 'RELAY' && !(e.rc > 0 && e.lc > 0 && e.ipull > e.idrop && e.idrop >= 0)) bad('Relais: Spulenwerte positiv, Anzugsstrom grösser als Abfallstrom.');
    if (e.t === 'PSU' && !(e.ilim > 0)) bad('Netzgerät: Strombegrenzung muss positiv sein.');
    if (e.t === 'OA' && !(e.m.a > 0 && e.m.vhi > e.m.vlo)) bad('Operationsverstärker: Verstärkung positiv, obere Grenze über der unteren.');
    for (const [a, b] of vEdges(e)) if (a === b) d.push({ level: 'error', code: 'vshort', text: `${e.name} (${KIND[e.t] || e.t}) ist kurzgeschlossen: beide Anschlüsse liegen am selben Knoten ${a}.`, nodes: [a], elements: [e.name] });
  }
  if (d.some((x) => x.level === 'error')) return d;

  const uf = new UF();
  const adj = new Map<Node, { to: Node; el: string }[]>();
  for (const e of nl.els) for (const [a, b] of vEdges(e)) {
    if (!uf.union(a, b)) {
      const path = findPath(adj, a, b);
      const els = [...new Set([e.name, ...path])];
      d.push({ level: 'error', code: 'vloop', text: `Masche nur aus Spannungsquellen/Spulen ohne Widerstand: ${els.join(', ')}. Ströme sind darin nicht bestimmt; einen Widerstand in Reihe ergänzen.`, elements: els });
      continue;
    }
    (adj.get(a) || adj.set(a, []).get(a)!).push({ to: b, el: e.name });
    (adj.get(b) || adj.set(b, []).get(b)!).push({ to: a, el: e.name });
  }

  const cu = new UF();
  for (const e of nl.els) for (const [a, b] of dcEdges(e, uic)) cu.union(a, b);
  const g = cu.find('0');
  const floating = [...nodes].filter((x) => cu.find(x) !== g);
  if (floating.length) {
    const groups = new Map<Node, Node[]>();
    for (const x of floating) { const r = cu.find(x); (groups.get(r) || groups.set(r, []).get(r)!).push(x); }
    for (const grp of groups.values()) {
      const els = nl.els.filter((e) => e.n.some((x) => grp.includes(x))).map((e) => e.name);
      d.push({ level: 'error', code: 'floating', text: `Schwebender Knoten ohne Gleichstromverbindung zur Masse: ${grp.join(', ')}. Das Potential ist nicht bestimmt (nur über Kondensatoren, Stromquellen oder Eingänge angeschlossen).`, nodes: grp, elements: els });
    }
  }
  for (const [x, k] of degree) if (k === 1 && x !== '0') {
    const el = nl.els.find((e) => e.n.includes(x))!;
    d.push({ level: 'warning', code: 'dangling', text: `Knoten ${x} ist nur an ${el.name} angeschlossen (offenes Ende).`, nodes: [x], elements: [el.name] });
  }
  return d;
}

function findPath(adj: Map<Node, { to: Node; el: string }[]>, a: Node, b: Node): string[] {
  const prev = new Map<Node, { from: Node; el: string }>();
  const q = [a]; const seen = new Set([a]);
  while (q.length) {
    const x = q.shift()!;
    if (x === b) break;
    for (const e of adj.get(x) || []) if (!seen.has(e.to)) { seen.add(e.to); prev.set(e.to, { from: x, el: e.el }); q.push(e.to); }
  }
  const out: string[] = [];
  let x = b;
  while (prev.has(x)) { const p = prev.get(x)!; out.push(p.el); x = p.from; }
  return out;
}
