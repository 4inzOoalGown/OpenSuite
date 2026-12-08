import { PART } from './parts.ts';
import { uid, type Conn, type Part, type Project, type Rot } from './model.ts';

export interface BBPart { x: number; y: number; x2?: number; y2?: number; rot?: Rot }
export interface Jumper { id: string; x1: number; y1: number; x2: number; y2: number; color: string }
export interface Breadboard { cols: number; parts: Record<string, BBPart>; jumpers: Jumper[] }

export const ROWS = 17;
export const MIN_COLS = 30;
export const RAILS: Record<number, '+' | '−'> = { 0: '−', 1: '+', 15: '+', 16: '−' };
const LETTERS = 'abcdefghij';

export const emptyBoard = (): Breadboard => ({ cols: MIN_COLS, parts: {}, jumpers: [] });

export function stripAt(cols: number, x: number, y: number): string | null {
  if (!Number.isInteger(x) || !Number.isInteger(y) || x < 0 || x >= cols) return null;
  if (y === 0) return 'R0';
  if (y === 1) return 'R1';
  if (y === 15) return 'R15';
  if (y === 16) return 'R16';
  if (y >= 3 && y <= 7) return `A${x}`;
  if (y >= 9 && y <= 13) return `B${x}`;
  return null;
}
export const isHole = (cols: number, x: number, y: number) => stripAt(cols, x, y) !== null;
export const rowLetter = (y: number) => (y >= 3 && y <= 7 ? LETTERS[y - 3] : y >= 9 && y <= 13 ? LETTERS[y - 4] : '');

export function holeName(x: number, y: number): string {
  if (y in RAILS) return `Schiene ${RAILS[y]} ${y < 8 ? 'oben' : 'unten'}, Spalte ${x + 1}`;
  const l = rowLetter(y);
  return l ? `${l}${x + 1}` : `(${x + 1}, ${y})`;
}

export type Kind = 'axial' | 'to92' | 'to220' | 'pot' | 'dip8' | 'module' | 'none';
const AXIAL = new Set(['R', 'C', 'L', 'D', 'Z', 'LED', 'switch', 'button', 'fuse', 'ntc', 'ldr']);
const SYMMETRIC = new Set(['R', 'C', 'L', 'switch', 'button', 'fuse', 'ntc', 'ldr', 'lamp']);
const TO92: Record<string, number[]> = { npn: [2, 0, 1], pnp: [1, 0, 2], nmos: [2, 0, 1], pmos: [1, 0, 2] };
const TO92_LEGS: Record<string, string[]> = { npn: ['E', 'B', 'C'], pnp: ['E', 'B', 'C'], nmos: ['S', 'G', 'D'], pmos: ['S', 'G', 'D'] };

export function kindOf(type: string): Kind {
  if (type === 'gnd' || type === 'label') return 'none';
  if (AXIAL.has(type)) return 'axial';
  if (type in TO92) return 'to92';
  if (type === 'reg') return 'to220';
  if (type === 'pot') return 'pot';
  if (type === 'opamp') return 'dip8';
  return 'module';
}
export const isPhysical = (p: Part) => kindOf(p.type) !== 'none' && !!PART[p.type];
export const isElko = (p: Part) => p.type === 'C' && Number(p.p.c) >= 1e-6;
export const elkoR = (p: Part) => Math.min(1.5, 0.6 + 0.25 * Math.log10(Number(p.p.c) / 1e-6 + 1));
export const moduleWidth = (n: number) => Math.max(2 * (n - 1) + 2.6, 7);
const LONG = new Set(['R', 'D', 'Z', 'L', 'fuse', 'ntc']);

export function defaultSpan(p: Part): number {
  switch (p.type) {
    case 'LED': return 1;
    case 'C': return isElko(p) ? 1 : 2;
    case 'switch': case 'button': case 'ldr': return 2;
    case 'ntc': return 3;
    default: return 4;
  }
}

const DIR: [number, number][] = [[1, 0], [0, 1], [-1, 0], [0, -1]];
const turn = (dx: number, dy: number, rot: number): [number, number] => { let a = dx, b = dy; for (let r = 0; r < (rot & 3); r++) [a, b] = [-b, a]; return [a, b]; };

export interface Lead { x: number; y: number; pin: number | null; label: string }

export function physLeads(p: Part, bp: BBPart): Lead[] {
  const k = kindOf(p.type), d = PART[p.type], rot = bp.rot ?? 0;
  const at = (i: number): [number, number] => { const [dx, dy] = DIR[rot]; return [bp.x + i * dx, bp.y + i * dy]; };
  if (k === 'axial') {
    const [dx, dy] = DIR[rot], s = defaultSpan(p);
    return [{ x: bp.x, y: bp.y, pin: 0, label: d.pins[0].id }, { x: bp.x2 ?? bp.x + s * dx, y: bp.y2 ?? bp.y + s * dy, pin: 1, label: d.pins[1].id }];
  }
  if (k === 'to92') return TO92[p.type].map((pin, i) => { const [x, y] = at(i); return { x, y, pin, label: TO92_LEGS[p.type][i] }; });
  if (k === 'to220') return [0, 1, 2].map((pin, i) => { const [x, y] = at(i); return { x, y, pin, label: d.pins[pin].id }; });
  if (k === 'pot') return [0, 2, 1].map((pin, i) => { const [x, y] = at(i); return { x, y, pin, label: d.pins[pin].id }; });
  if (k === 'dip8') {
    const map: Record<number, number> = { 1: 2, 2: 0, 3: 1 };
    const out: Lead[] = [];
    for (let n = 1; n <= 8; n++) {
      const [lx, ly] = n <= 4 ? [n - 1, 0] : [8 - n, -2];
      const [dx, dy] = turn(lx, ly, rot);
      out.push({ x: bp.x + dx, y: bp.y + dy, pin: map[n] ?? null, label: String(n) });
    }
    return out;
  }
  if (k === 'module') return d.pins.map((pin, i) => ({ x: bp.x + 2 * i, y: bp.y, pin: i, label: pin.id }));
  return [];
}

export function leads(p: Part, bp: BBPart): [number, number][] {
  const out: [number, number][] = [];
  for (const l of physLeads(p, bp)) if (l.pin !== null) out[l.pin] = [l.x, l.y];
  return out;
}

export interface BBIssue { level: 'error' | 'warning' | 'info'; text: string; parts?: string[]; holes?: [number, number][] }
export interface BBCheck { ok: boolean; complete: boolean; issues: BBIssue[]; unplaced: string[]; reversed: string[]; netAt: (x: number, y: number) => string | undefined; nodeAt: (x: number, y: number) => string | null }

class UF {
  p = new Map<string, string>();
  find(a: string): string { let r = this.p.get(a) ?? a; if (r !== a) { r = this.find(r); this.p.set(a, r); } return r; }
  union(a: string, b: string) { const x = this.find(a), y = this.find(b); if (x !== y) this.p.set(x, y); }
}

export const netTitle = (n: string) => (n === '0' ? 'Masse' : /^N\d+$/.test(n) ? `Knoten ${n}` : n);
const hk = (x: number, y: number) => `${x},${y}`;

function nodeResolver(pr: Project, bb: Breadboard) {
  const term = new Map<string, string>();
  for (const p of pr.parts) {
    const bp = bb.parts[p.id];
    if (!bp || kindOf(p.type) !== 'module' || !PART[p.type]) continue;
    for (const l of physLeads(p, bp)) term.set(hk(l.x, l.y), `M:${p.id}:${l.pin}`);
  }
  return (x: number, y: number) => term.get(hk(x, y)) ?? stripAt(bb.cols, x, y);
}

export function validate(pr: Project, conn: Conn): BBCheck {
  const bb = pr.bb ?? emptyBoard();
  const issues: BBIssue[] = [];
  const nodeOf = nodeResolver(pr, bb);
  const uf = new UF();
  const phys = pr.parts.filter((p) => isPhysical(p) && conn.pinNets.has(p.id));
  const unplaced = phys.filter((p) => !bb.parts[p.id]).map((p) => p.id);
  const name = (id: string) => pr.parts.find((p) => p.id === id)?.name ?? id;

  const occ = new Map<string, string[]>();
  const use = (x: number, y: number, what: string) => { if (!isHole(bb.cols, x, y)) return; const k = hk(x, y); (occ.get(k) || occ.set(k, []).get(k)!).push(what); };

  interface PinAt { part: Part; pin: number; label: string; x: number; y: number; node: string | null }
  const pins: PinAt[] = [];
  for (const p of phys) {
    const bp = bb.parts[p.id];
    if (!bp) continue;
    const mod = kindOf(p.type) === 'module';
    for (const l of physLeads(p, bp)) {
      if (!mod) use(l.x, l.y, `${p.name} ${l.label}`);
      const node = nodeOf(l.x, l.y);
      if (!mod && !isHole(bb.cols, l.x, l.y)) issues.push({ level: 'error', text: `${p.name}: Anschluss ${l.label} steckt in keinem Loch.`, parts: [p.id], holes: [[l.x, l.y]] });
      if (l.pin !== null) pins.push({ part: p, pin: l.pin, label: l.label, x: l.x, y: l.y, node });
    }
    if (p.type === 'opamp') issues.push({ level: 'info', text: `${p.name}: Versorgung (Pin 4 und 8) ist im Modell nicht nachgebildet. Im echten Aufbau ±U anschließen.`, parts: [p.id] });
  }
  for (const j of bb.jumpers) {
    use(j.x1, j.y1, 'Drahtbrücke'); use(j.x2, j.y2, 'Drahtbrücke');
    const a = nodeOf(j.x1, j.y1), b = nodeOf(j.x2, j.y2);
    if (!a || !b) { issues.push({ level: 'warning', text: 'Eine Drahtbrücke hat ein loses Ende.', holes: [a ? [j.x2, j.y2] : [j.x1, j.y1]] }); continue; }
    uf.union(a, b);
  }
  for (const [k, who] of occ) if (who.length > 1) { const [x, y] = k.split(',').map(Number); issues.push({ level: 'error', text: `Loch ${holeName(x, y)} ist doppelt belegt (${who.join(', ')}).`, holes: [[x, y]] }); }

  const root = (pa: PinAt) => (pa.node ? uf.find(pa.node) : null);
  const netOf = (pa: PinAt) => conn.pinNets.get(pa.part.id)![pa.pin];
  const byPart = new Map<string, PinAt[]>();
  for (const pa of pins) (byPart.get(pa.part.id) || byPart.set(pa.part.id, []).get(pa.part.id)!).push(pa);
  const two = phys.filter((p) => bb.parts[p.id] && kindOf(p.type) !== 'module' && PART[p.type].pins.length === 2);
  const fixed = new Set(pins.filter((pa) => !two.includes(pa.part)).map((pa) => pa));
  const swapped = new Set<string>();
  const decided = new Set<string>();
  for (let pass = 0; pass < 4; pass++) {
    const maj = new Map<string, Map<string, number>>();
    for (const pa of fixed) { const r = root(pa); if (!r) continue; const n = netOf(pa); const m = maj.get(n) || maj.set(n, new Map()).get(n)!; m.set(r, (m.get(r) || 0) + 1); }
    const has = (n: string, r: string | null) => !!r && (maj.get(n)?.get(r) || 0) > 0;
    let changed = false;
    for (const p of two) {
      if (decided.has(p.id)) continue;
      const pp = byPart.get(p.id)!.sort((a, b) => a.pin - b.pin);
      const [a, b] = conn.pinNets.get(p.id)!, r0 = root(pp[0]), r1 = root(pp[1]);
      if (!maj.has(a) && !maj.has(b) && pass < 3) continue;
      const straight = +has(a, r0) + +has(b, r1), cross = +has(a, r1) + +has(b, r0);
      if (cross > straight) swapped.add(p.id);
      decided.add(p.id); changed = true;
      for (const pa of pp) fixed.add(pa);
    }
    if (!changed && pass >= 3) break;
  }
  const reversed: string[] = [];
  for (const id of swapped) {
    const p = pr.parts.find((q) => q.id === id)!;
    if (SYMMETRIC.has(p.type)) continue;
    reversed.push(id);
    const d = PART[p.type];
    issues.push({ level: 'error', text: `${p.name} steckt verkehrt herum (${d.pins[0].id} und ${d.pins[1].id} vertauscht).`, parts: [id], holes: byPart.get(id)!.map((pa) => [pa.x, pa.y]) });
  }
  const effNet = (pa: PinAt) => (swapped.has(pa.part.id) ? conn.pinNets.get(pa.part.id)![1 - pa.pin] : netOf(pa));

  const netRoots = new Map<string, Map<string, PinAt[]>>(), rootNets = new Map<string, Map<string, PinAt[]>>();
  const add = (m: Map<string, Map<string, PinAt[]>>, a: string, b: string, pa: PinAt) => { const x = m.get(a) || m.set(a, new Map()).get(a)!; (x.get(b) || x.set(b, []).get(b)!).push(pa); };
  for (const pa of pins) { const r = root(pa); if (!r) continue; const n = effNet(pa); add(netRoots, n, r, pa); add(rootNets, r, n, pa); }
  const list = (ps: PinAt[]) => ps.map((pa) => `${pa.part.name} ${pa.label}`).join(', ');
  for (const [n, rs] of netRoots) {
    if (rs.size < 2) continue;
    const groups = [...rs.values()];
    issues.push({ level: 'error', text: `Verbindung fehlt (${netTitle(n)}): ${groups.map((g) => `[${list(g)}]`).join(' und ')} sind auf dem Steckbrett nicht verbunden.`, parts: [...new Set(groups.flat().map((pa) => pa.part.id))], holes: groups.flat().map((pa) => [pa.x, pa.y]) });
  }
  const rootNet = new Map<string, string>();
  for (const [r, ns] of rootNets) {
    if (ns.size === 1) { rootNet.set(r, [...ns.keys()][0]); continue; }
    const groups = [...ns.entries()];
    issues.push({ level: 'error', text: `Falsche Verbindung: ${groups.map(([n, g]) => `[${list(g)}] (${netTitle(n)})`).join(' und ')} sind auf dem Steckbrett verbunden, im Schaltplan nicht.`, parts: [...new Set(groups.flatMap(([, g]) => g.map((pa) => pa.part.id)))], holes: groups.flatMap(([, g]) => g.map((pa) => [pa.x, pa.y] as [number, number])) });
  }
  for (const p of phys) {
    if (!bb.parts[p.id]) continue;
    const ac = p.type === 'vac' ? Number(p.p.amp) / Math.SQRT2 : p.type === 'fgen' ? Math.abs(Number(p.p.amp)) / Math.SQRT2 + Math.abs(Number(p.p.off || 0)) : 0;
    const dc = ['vdc', 'battery', 'psu'].includes(p.type) ? Math.abs(Number(p.p.v)) : 0;
    if (ac > 50 || dc > 120) issues.push({ level: 'warning', text: `${p.name} liefert ${ac > 50 ? `${Math.round(ac)} V Wechselspannung` : `${Math.round(dc)} V Gleichspannung`}. Das ist keine Kleinspannung: so etwas nie offen oder auf einem Steckbrett aufbauen. Die Darstellung ist kein Aufbauvorschlag.`, parts: [p.id] });
  }
  if (unplaced.length) issues.unshift({ level: 'warning', text: `Noch nicht gesteckt: ${unplaced.map(name).join(', ')}.`, parts: unplaced });
  const errors = issues.some((i) => i.level === 'error');
  return {
    ok: !errors && !unplaced.length, complete: !unplaced.length, issues, unplaced, reversed,
    nodeAt: (x, y) => { const n = nodeOf(x, y); return n ? uf.find(n) : null; },
    netAt: (x, y) => { const n = nodeOf(x, y); return n ? rootNet.get(uf.find(n)) : undefined; },
  };
}

const PALETTE = ['#e8b100', '#2a9d4b', '#2f6fd6', '#e86a17', '#8e44ad', '#16a2a2', '#c2185b', '#7a5c2e'];

export function autoLayout(pr: Project, conn: Conn): Breadboard {
  const phys = pr.parts.filter((p) => isPhysical(p) && conn.pinNets.has(p.id));
  const used = new Set<string>();
  const out: Record<string, BBPart> = {};
  const jumpers: Jumper[] = [];
  const colA = new Set<number>(), colB = new Set<number>();
  const slots = new Map<string, { h: 'A' | 'B'; x: number }[]>();
  const color = new Map<string, string>();
  let cursor = 1, maxX = MIN_COLS - 1;

  const count = new Map<string, number>();
  for (const p of phys) for (const n of conn.pinNets.get(p.id)!) count.set(n, (count.get(n) || 0) + 1);
  const rail = new Map<string, number>();
  if (count.has('0') && count.get('0')! > 1) rail.set('0', 0);
  const supply = new Map<string, number>();
  for (const p of phys) {
    const nets = conn.pinNets.get(p.id)!;
    if (['vdc', 'battery', 'psu'].includes(p.type)) supply.set(nets[0], (supply.get(nets[0]) || 0) + 10);
    if (p.type === 'D') supply.set(nets[1], (supply.get(nets[1]) || 0) + 1);
  }
  const big = [...count.entries()].filter(([n, c]) => n !== '0' && c >= 3 && (supply.get(n) || 0) >= 2).sort((a, b) => (supply.get(b[0])! - supply.get(a[0])!) || b[1] - a[1])[0];
  if (big) rail.set(big[0], 1);
  let pal = 0;
  const colorOf = (n: string) => color.get(n) || color.set(n, n === '0' ? '#262626' : rail.get(n) === 1 ? '#d63a2f' : PALETTE[pal++ % PALETTE.length]).get(n)!;

  const free = (x: number, y: number) => x >= 0 && !used.has(hk(x, y));
  const take = (x: number, y: number) => { used.add(hk(x, y)); if (x > maxX) maxX = x; };
  const rowsOf = (h: 'A' | 'B') => (h === 'A' ? [3, 4, 5, 6, 7] : [9, 10, 11, 12, 13]);
  const holeIn = (s: { h: 'A' | 'B'; x: number }, pref?: number[]) => { const y = (pref ?? rowsOf(s.h)).find((r) => free(s.x, r)); return y === undefined ? null : [s.x, y] as [number, number]; };
  const jump = (a: [number, number], b: [number, number], n: string) => { take(...a); take(...b); jumpers.push({ id: uid('j'), x1: a[0], y1: a[1], x2: b[0], y2: b[1], color: colorOf(n) }); };
  const railHole = (y: number, near: number) => { for (let d = 0; d < 400; d++) for (const x of [near + d, near - d]) if (x >= 0 && free(x, y)) return [x, y] as [number, number]; return [near, y] as [number, number]; };
  const newCol = () => { while (colA.has(cursor) || colA.has(cursor + 1)) cursor++; const x = cursor; colA.add(x); cursor += 4; return x; };

  const linkToRail = (s: { h: 'A' | 'B'; x: number }, n: string) => {
    const a = holeIn(s, s.h === 'A' ? [3, 4, 5, 6, 7] : [9, 10, 11, 12, 13]);
    if (a) jump(a, railHole(rail.get(n)!, s.x), n);
  };
  const linkSlots = (s: { h: 'A' | 'B'; x: number }, t: { h: 'A' | 'B'; x: number }, n: string) => {
    const pa = s.h === 'A' ? [7, 6, 5, 4, 3] : [9, 10, 11, 12, 13], pb = t.h === 'A' ? [7, 6, 5, 4, 3] : [9, 10, 11, 12, 13];
    const a = holeIn(s, pa), b = holeIn(t, pb);
    if (a && b) jump(a, b, n);
  };
  const home = (n: string) => { let s = slots.get(n); if (!s) { s = [{ h: 'A', x: newCol() }]; slots.set(n, s); } return s; };
  const extend = (n: string, wantA: boolean) => {
    const s = home(n), h = s[0];
    if (!wantA && !colB.has(h.x)) { colB.add(h.x); const t = { h: 'B' as const, x: h.x }; s.push(t); linkSlots(h, t, n); return; }
    const cand = [h.x + 1, h.x - 1].find((x) => x >= 0 && !colA.has(x));
    const x = cand ?? newCol();
    colA.add(x);
    const t = { h: 'A' as const, x };
    s.push(t); linkSlots(s[s.length - 2], t, n);
  };
  const attach = (s: { h: 'A' | 'B'; x: number }, n: string) => {
    if (rail.has(n)) { linkToRail(s, n); return; }
    const cur = slots.get(n);
    if (!cur) { slots.set(n, [s]); return; }
    linkSlots(s, cur[0], n); cur.push(s);
  };

  const sx = (p: Part) => p.x * 1e4 + p.y;
  const boardParts = phys.filter((p) => kindOf(p.type) !== 'module').sort((a, b) => sx(a) - sx(b));
  for (const p of boardParts) {
    const k = kindOf(p.type), nets = conn.pinNets.get(p.id)!;
    if (k === 'axial') { for (const n of nets) if (!rail.has(n)) home(n); continue; }
    if (k === 'dip8') {
      while ([0, 1, 2, 3].some((i) => colA.has(cursor + i) || colB.has(cursor + i))) cursor++;
      const c = cursor; cursor += 6;
      const bp: BBPart = { x: c, y: 9, rot: 0 };
      out[p.id] = bp;
      for (let i = 0; i < 4; i++) { colA.add(c + i); colB.add(c + i); }
      for (const l of physLeads(p, bp)) take(l.x, l.y);
      for (const l of physLeads(p, bp)) {
        if (l.pin === null) continue;
        const n = nets[l.pin], s = { h: 'B' as const, x: l.x };
        if (rail.has(n)) linkToRail(s, n);
        else { const hs = home(n); linkSlots(s, hs[0], n); hs.push(s); }
      }
      continue;
    }
    while ([0, 1, 2].some((i) => colA.has(cursor + i))) cursor++;
    const c = cursor; cursor += 5;
    const bp: BBPart = { x: c, y: 6, rot: 0 };
    out[p.id] = bp;
    for (const l of physLeads(p, bp)) { take(l.x, l.y); take(l.x, 5); if (k === 'pot') take(l.x, 4); colA.add(l.x); }
    for (const l of physLeads(p, bp)) attach({ h: 'A', x: l.x }, nets[l.pin!]);
  }

  const standing: [number, number][] = [];
  const axial = boardParts.filter((p) => kindOf(p.type) === 'axial');
  const railFirst = [...axial].sort((a, b) => {
    const ra = conn.pinNets.get(a.id)!.some((n) => rail.has(n)) ? 0 : 1, rb = conn.pinNets.get(b.id)!.some((n) => rail.has(n)) ? 0 : 1;
    return ra - rb || sx(a) - sx(b);
  });
  for (const p of railFirst) {
    const [a, b] = conn.pinNets.get(p.id)!;
    const ra = rail.get(a), rb = rail.get(b);
    if (ra !== undefined && rb !== undefined) {
      const hw = isElko(p) ? Math.ceil(elkoR(p)) : 1;
      let x = Math.max(cursor, 1);
      for (; ; x++) if (free(x, ra) && free(x, rb) && !standing.some(([s, w]) => Math.abs(s - x) <= w + hw) && (ra !== rb || free(x + 1, ra))) break;
      standing.push([x, hw]);
      const p2: [number, number] = ra === rb ? [x + 1, rb] : [x, rb];
      take(x, ra); take(...p2);
      out[p.id] = { x, y: ra, x2: p2[0], y2: p2[1] };
      continue;
    }
    if (ra !== undefined || rb !== undefined) {
      const rn = ra !== undefined ? a : b, sn = ra !== undefined ? b : a, ry = rail.get(rn)!;
      const sy = LONG.has(p.type) ? 4 : 3;
      const clear = (x: number) => free(x, ry) && (ry === 1 || free(x, 1)) && [3, 4].filter((y) => y <= sy).every((y) => free(x, y));
      let spot: number | null = null;
      for (let tries = 0; tries < 6 && spot === null; tries++) {
        for (const s of home(sn)) if (s.h === 'A' && clear(s.x)) { spot = s.x; break; }
        if (spot === null) extend(sn, true);
      }
      if (spot === null) continue;
      for (let y = 3; y <= sy; y++) take(spot, y);
      take(spot, ry); if (ry === 0) take(spot, 1);
      const railPt: [number, number] = [spot, ry], stripPt: [number, number] = [spot, sy];
      const [p0, p1] = ra !== undefined ? [railPt, stripPt] : [stripPt, railPt];
      out[p.id] = { x: p0[0], y: p0[1], x2: p1[0], y2: p1[1] };
      continue;
    }
    if (a === b) {
      const s = home(a)[0];
      const y = [4, 5, 6].find((r) => free(s.x, r) && free(s.x, r + 1));
      if (y === undefined) continue;
      take(s.x, y); take(s.x, y + 1);
      out[p.id] = { x: s.x, y, x2: s.x, y2: y + 1 };
      continue;
    }
    let best = null as { x1: number; x2: number; y: number } | null;
    const minSpan = LONG.has(p.type) ? 3 : 1;
    const score = (d: number) => (Math.abs(d) < minSpan ? 100 + minSpan - Math.abs(d) : Math.abs(d));
    for (let tries = 0; tries < 6 && !best; tries++) {
      for (const s1 of home(a)) for (const s2 of home(b)) {
        if (s1.h !== s2.h || s1.x === s2.x) continue;
        const rows = s1.h === 'A' ? [5, 4, 6] : [11, 10, 12];
        for (const y of rows) {
          const lo = Math.min(s1.x, s2.x), hi = Math.max(s1.x, s2.x);
          let ok = true;
          for (let x = lo; x <= hi && ok; x++) ok = free(x, y);
          if (ok && (!best || score(s1.x - s2.x) < score(best.x1 - best.x2))) best = { x1: s1.x, x2: s2.x, y };
          if (ok) break;
        }
      }
      if (best && score(best.x1 - best.x2) >= 100 && tries === 0) { best = null; extend(a, true); continue; }
      if (!best) extend(tries % 2 ? b : a, tries < 2);
    }
    if (!best) continue;
    for (let x = Math.min(best.x1, best.x2); x <= Math.max(best.x1, best.x2); x++) take(x, best.y);
    out[p.id] = { x: best.x1, y: best.y, x2: best.x2, y2: best.y };
  }

  const mods = phys.filter((p) => kindOf(p.type) === 'module').sort((a, b) => sx(a) - sx(b));
  let mx = 0;
  const modPins = new Map<string, [number, number][]>();
  for (const p of mods) {
    const bp: BBPart = { x: mx, y: -3 };
    out[p.id] = bp;
    mx += Math.ceil(moduleWidth(PART[p.type].pins.length)) + 2;
    physLeads(p, bp).forEach((l) => { const n = conn.pinNets.get(p.id)![l.pin!]; (modPins.get(n) || modPins.set(n, []).get(n)!).push([l.x, l.y]); });
  }
  for (const [n, ts] of modPins) {
    const onBoard = (count.get(n) || 0) > ts.length;
    if (!onBoard) { for (let i = 0; i + 1 < ts.length; i++) jumpers.push({ id: uid('j'), x1: ts[i][0], y1: ts[i][1], x2: ts[i + 1][0], y2: ts[i + 1][1], color: colorOf(n) }); continue; }
    for (const t of ts) {
      if (rail.has(n)) { jump(t, railHole(rail.get(n)!, t[0]), n); used.delete(hk(...t)); continue; }
      let h: [number, number] | null = null;
      for (let tries = 0; tries < 3 && !h; tries++) { for (const s of home(n)) { h = holeIn(s, s.h === 'A' ? [3, 4, 5, 6, 7] : [13, 12, 11, 10, 9]); if (h) break; } if (!h) extend(n, false); }
      if (h) { jump(t, h, n); used.delete(hk(...t)); }
    }
  }
  return { cols: Math.max(MIN_COLS, maxX + 3, mx - 1), parts: out, jumpers };
}

export function syncBoard(pr: Project): Breadboard | undefined {
  if (!pr.bb) return pr.bb;
  const ids = new Set(pr.parts.map((p) => p.id));
  const parts = Object.fromEntries(Object.entries(pr.bb.parts).filter(([id]) => ids.has(id)));
  return Object.keys(parts).length === Object.keys(pr.bb.parts).length ? pr.bb : { ...pr.bb, parts };
}

const BANDS = ['#111', '#7b4a12', '#d42a20', '#f08a1c', '#f2d21b', '#2f9a3c', '#2457c5', '#7d3fb5', '#888', '#f4f4f4'];
export function resistorBands(r: number): string[] {
  if (!(r > 0) || !Number.isFinite(r)) return [];
  let e = Math.floor(Math.log10(r)) - 1;
  let m = Math.round(r / 10 ** e);
  if (m >= 100) { m = Math.round(m / 10); e++; }
  const mult = e < -2 ? null : e === -1 ? '#c9a227' : e === -2 ? '#c0c0c0' : BANDS[e] ?? null;
  return mult ? [BANDS[Math.floor(m / 10)], BANDS[m % 10], mult, '#c9a227'] : [];
}
