import { ignoredParams, parseModelCard, parseSpiceNumber, type ModelCard } from './models.ts';
import type { Analysis, El, Netlist, Src } from './types.ts';

const g = (x: number) => (Number.isFinite(x) ? +x.toPrecision(10) + '' : x > 0 ? '1e30' : '-1e30');
const node = (n: string) => (n === '0' ? '0' : n.replace(/[^\w.+-]/g, '_'));

function srcText(s: Src): string {
  const parts: string[] = [`DC ${g(s.dc)}`];
  if (s.ac) parts.push(`AC ${g(s.ac.mag)} ${g(s.ac.phase)}`);
  const w = s.wave;
  if (w?.kind === 'sine') parts.push(`SIN(${[w.vo, w.va, w.freq, w.td, w.theta, w.phase].map(g).join(' ')})`);
  if (w?.kind === 'pulse') parts.push(`PULSE(${[w.v1, w.v2, w.td, w.tr, w.tf, w.pw, w.per].map(g).join(' ')})`);
  return parts.join(' ');
}

export function toSpice(nl: Netlist, an?: Analysis): { text: string; warnings: string[] } {
  const L: string[] = [`* ${nl.title || 'OpenLab'}`], M: string[] = [], warn: string[] = [];
  const nm = (p: string, name: string) => (name.toUpperCase().startsWith(p) ? name : p + name).replace(/\s/g, '_');
  let mi = 0;
  const model = (kind: string, body: string) => { const id = `M${kind}${++mi}`; M.push(`.model ${id} ${kind}(${body})`); return id; };
  for (const e of nl.els) {
    const n = e.n.map(node);
    switch (e.t) {
      case 'R': L.push(`${nm('R', e.name)} ${n[0]} ${n[1]} ${g(e.r)}`); break;
      case 'C': L.push(`${nm('C', e.name)} ${n[0]} ${n[1]} ${g(e.c)}${e.ic !== undefined ? ` IC=${g(e.ic)}` : ''}`); break;
      case 'L': L.push(`${nm('L', e.name)} ${n[0]} ${n[1]} ${g(e.l)}${e.ic !== undefined ? ` IC=${g(e.ic)}` : ''}`); break;
      case 'V': L.push(`${nm('V', e.name)} ${n[0]} ${n[1]} ${srcText(e.src)}`); break;
      case 'I': L.push(`${nm('I', e.name)} ${n[0]} ${n[1]} ${srcText(e.src)}`); break;
      case 'D': L.push(`${nm('D', e.name)} ${n[0]} ${n[1]} ${model('D', `IS=${g(e.m.is)} N=${g(e.m.n)}${Number.isFinite(e.m.bv) ? ` BV=${g(e.m.bv)} IBV=${g(e.m.ibv)}` : ''}`)}`); break;
      case 'Q': L.push(`${nm('Q', e.name)} ${n[0]} ${n[1]} ${n[2]} ${model(e.m.pol > 0 ? 'NPN' : 'PNP', `IS=${g(e.m.is)} BF=${g(e.m.bf)} BR=${g(e.m.br)} NF=${g(e.m.nf)} NR=${g(e.m.nr)}${Number.isFinite(e.m.vaf) ? ` VAF=${g(e.m.vaf)}` : ''}`)}`); break;
      case 'M': L.push(`${nm('M', e.name)} ${n[0]} ${n[1]} ${n[2]} ${n[2]} ${model(e.m.pol > 0 ? 'NMOS' : 'PMOS', `LEVEL=1 VTO=${g(e.m.vto)} KP=${g(e.m.kp)} LAMBDA=${g(e.m.lambda)}`)} W=1u L=1u`); break;
      case 'E': L.push(`${nm('E', e.name)} ${n[0]} ${n[1]} ${n[2]} ${n[3]} ${g(e.gain)}`); break;
      case 'SW': L.push(`${nm('R', e.name)} ${n[0]} ${n[1]} ${g(e.on ? e.ron : e.roff)} ; Schalter ${e.on ? 'geschlossen' : 'offen'}`); break;
      case 'FUSE': L.push(`${nm('R', e.name)} ${n[0]} ${n[1]} ${g(e.r)} ; Sicherung (I²t-Modell nicht exportierbar)`); warn.push(`${e.name}: Sicherung als Widerstand exportiert, ohne Auslöseverhalten.`); break;
      case 'OA': {
        const vh = (e.m.vhi - e.m.vlo) / 2, vm = (e.m.vhi + e.m.vlo) / 2, b = nm('B', e.name);
        if (e.m.rout > 0) { L.push(`${b} ${b}_o 0 V=${g(vm)}+${g(vh)}*tanh(${g(e.m.a / vh)}*(V(${n[0]})-V(${n[1]})))`); L.push(`R${b}_o ${b}_o ${n[2]} ${g(e.m.rout)}`); }
        else L.push(`${b} ${n[2]} 0 V=${g(vm)}+${g(vh)}*tanh(${g(e.m.a / vh)}*(V(${n[0]})-V(${n[1]})))`);
        break;
      }
      case 'K': {
        const a = nm('L', e.name) + 'P', b = nm('L', e.name) + 'S';
        L.push(`R${a} ${n[0]} ${a}_i ${g(Math.max(e.r1, 1e-9))}`, `${a} ${a}_i ${n[1]} ${g(e.l1)}`, `R${b} ${n[2]} ${b}_i ${g(Math.max(e.r2, 1e-9))}`, `${b} ${b}_i ${n[3]} ${g(e.l2)}`, `${nm('K', e.name)} ${a} ${b} ${g(e.k)}`);
        break;
      }
      case 'RELAY': {
        const r = nm('R', e.name);
        L.push(`${r}_c ${n[0]} ${r}_ci ${g(e.rc)}`, `L${e.name}_c ${r}_ci ${n[1]} ${g(e.lc)}`, `${r}_no ${n[2]} ${n[3]} ${g(e.roff)}`, `${r}_nc ${n[2]} ${n[4]} ${g(e.ron)}`);
        warn.push(`${e.name}: Relais mit abgefallenem Kontakt exportiert (Schaltlogik nicht exportierbar).`);
        break;
      }
      case 'PSU': L.push(`${nm('V', e.name)} ${n[0]} ${n[1]} DC ${g(e.v)} ; Netzgerät, Strombegrenzung ${g(e.ilim)} A nicht exportiert`); warn.push(`${e.name}: Strombegrenzung nicht exportiert.`); break;
      case 'REG': {
        const b = nm('B', e.name), s = 0.05;
        const mn = `((${g(e.m.vset)}+V(${n[0]},${n[1]})-${g(e.m.vdrop)}-sqrt((${g(e.m.vset)}-V(${n[0]},${n[1]})+${g(e.m.vdrop)})^2+${s * s}))/2)`;
        L.push(`${b} ${n[2]} ${n[1]} V=(${mn}+sqrt(${mn}^2+${s * s}))/2`);
        warn.push(`${e.name}: Ruhestrom des Reglers nicht exportiert.`);
        break;
      }
      case 'DCM': warn.push(`${e.name}: Gleichstrommotor hat kein SPICE-Gegenstück und wurde nicht exportiert.`); L.push(`* ${e.name}: Gleichstrommotor nicht exportiert`); break;
    }
  }
  if (an?.kind === 'op') L.push('.op');
  if (an?.kind === 'ac') L.push(`.ac dec ${an.ppd} ${g(an.fstart)} ${g(an.fstop)}`);
  if (an?.kind === 'tran') L.push(`.tran ${g(an.tstep)} ${g(an.tstop)}${an.uic ? ' uic' : ''}`);
  L.push(...M, '.end');
  return { text: L.join('\n') + '\n', warnings: warn };
}

function parseSrc(tok: string[]): Src {
  const s: Src = { dc: 0 };
  const txt = tok.join(' ').replace(/\(\s*/g, '(').replace(/\s*\)/g, ')');
  const dcm = /(?:^|\s)(?:dc\s+)?([+-]?[\d.][^\s(]*)(?=\s|$)/i.exec(txt.replace(/ac\s+\S+(\s+[+-]?[\d.]\S*)?/i, ''));
  if (dcm && !/^(sin|pulse)/i.test(dcm[1])) s.dc = parseSpiceNumber(dcm[1]);
  const ac = /\bac\s+([+-]?[\d.]\S*)(?:\s+([+-]?[\d.]\S*))?/i.exec(txt);
  if (ac) s.ac = { mag: parseSpiceNumber(ac[1]), phase: ac[2] ? parseSpiceNumber(ac[2]) : 0 };
  const sin = /\bsin\s*\(([^)]*)\)/i.exec(txt);
  if (sin) { const a = sin[1].trim().split(/[\s,]+/).map(parseSpiceNumber); s.wave = { kind: 'sine', vo: a[0] ?? 0, va: a[1] ?? 0, freq: a[2] ?? 0, td: a[3] ?? 0, theta: a[4] ?? 0, phase: a[5] ?? 0 }; if (!dcm) s.dc = a[0] ?? 0; }
  const pu = /\bpulse\s*\(([^)]*)\)/i.exec(txt);
  if (pu) { const a = pu[1].trim().split(/[\s,]+/).map(parseSpiceNumber); s.wave = { kind: 'pulse', v1: a[0] ?? 0, v2: a[1] ?? 0, td: a[2] ?? 0, tr: a[3] ?? 0, tf: a[4] ?? 0, pw: a[5] ?? Infinity, per: a[6] ?? 0 }; }
  return s;
}

export function fromSpice(text: string): { netlist: Netlist; analysis?: Analysis; warnings: string[]; errors: string[] } {
  const raw = text.replace(/\r/g, '').split('\n');
  const lines: string[] = [];
  raw.forEach((l, i) => {
    if (i === 0) return;
    const t = l.replace(/;.*$/, '').trimEnd();
    if (/^\s*\+/.test(t) && lines.length) lines[lines.length - 1] += ' ' + t.replace(/^\s*\+/, '');
    else lines.push(t);
  });
  const title = /^\s*\*/.test(raw[0] || '') ? raw[0].replace(/^\s*\*\s*/, '') : raw[0];
  const els: El[] = [], warnings: string[] = [], errors: string[] = [];
  const models = new Map<string, ModelCard>();
  let analysis: Analysis | undefined;
  for (const l of lines) if (/^\s*\.model/i.test(l)) {
    try { const m = parseModelCard(l); models.set(m.name.toLowerCase(), m); const ig = ignoredParams(l); if (ig.length) warnings.push(`${m.name}: Parameter ignoriert: ${ig.join(', ').toUpperCase()}`); }
    catch (e: any) { errors.push(String(e.message || e)); }
  }
  const inds = new Map<string, { n: [string, string]; l: number; used: boolean }>();
  const couplings: string[][] = [];
  const nodeName = (n: string) => (/^(0|gnd)$/i.test(n) ? '0' : n);
  for (const l of lines) {
    const t = l.trim();
    if (!t || t.startsWith('*')) continue;
    const tok = t.split(/\s+/), name = tok[0], c = name[0].toUpperCase();
    const val = (s: string | undefined, what: string) => { const v = parseSpiceNumber(s || ''); if (!Number.isFinite(v)) throw new Error(`${name}: ${what} unlesbar`); return v; };
    try {
      if (c === '.') {
        const d = tok[0].toLowerCase();
        if (d === '.tran') { const ts = val(tok[1], 'Schrittweite'), te = val(tok[2], 'Endzeit'); analysis = { kind: 'tran', tstep: ts, tstop: te, uic: /\buic\b/i.test(t) }; }
        else if (d === '.ac') { if (tok[1].toLowerCase() !== 'dec') warnings.push('.ac: nur „dec“ wird unterstützt, übernommen als dekadisch.'); analysis = { kind: 'ac', ppd: val(tok[2], 'Punkte'), fstart: val(tok[3], 'Startfrequenz'), fstop: val(tok[4], 'Endfrequenz') }; }
        else if (d === '.op') analysis = { kind: 'op' };
        else if (d === '.end' || d === '.model' || d === '.title') { /* */ }
        else warnings.push(`Anweisung ${tok[0]} wird nicht unterstützt und ignoriert.`);
        continue;
      }
      const n = (i: number) => nodeName(tok[i]);
      const icOf = () => { const m = /\bic\s*=\s*(\S+)/i.exec(t); return m ? parseSpiceNumber(m[1]) : undefined; };
      switch (c) {
        case 'R': els.push({ t: 'R', name, n: [n(1), n(2)], r: val(tok[3], 'Wert') }); break;
        case 'C': els.push({ t: 'C', name, n: [n(1), n(2)], c: val(tok[3], 'Wert'), ic: icOf() }); break;
        case 'L': inds.set(name.toLowerCase(), { n: [n(1), n(2)], l: val(tok[3], 'Wert'), used: false }); els.push({ t: 'L', name, n: [n(1), n(2)], l: val(tok[3], 'Wert'), ic: icOf() }); break;
        case 'V': els.push({ t: 'V', name, n: [n(1), n(2)], src: parseSrc(tok.slice(3)) }); break;
        case 'I': els.push({ t: 'I', name, n: [n(1), n(2)], src: parseSrc(tok.slice(3)) }); break;
        case 'E': els.push({ t: 'E', name, n: [n(1), n(2), n(3), n(4)], gain: val(tok[5], 'Verstärkung') }); break;
        case 'K': couplings.push(tok); break;
        case 'D': { const m = models.get((tok[3] || '').toLowerCase()); if (!m || m.type !== 'D') throw new Error(`${name}: Modell ${tok[3]} fehlt oder ist keine Diode`); els.push({ t: 'D', name, n: [n(1), n(2)], m: m.m }); break; }
        case 'Q': { const m = models.get((tok[4] || '').toLowerCase()); if (!m || (m.type !== 'NPN' && m.type !== 'PNP')) throw new Error(`${name}: Modell ${tok[4]} fehlt oder ist kein Bipolartransistor`); els.push({ t: 'Q', name, n: [n(1), n(2), n(3)], m: m.m }); break; }
        case 'M': {
          const m = models.get((tok[5] || '').toLowerCase());
          if (!m || (m.type !== 'NMOS' && m.type !== 'PMOS')) throw new Error(`${name}: Modell ${tok[5]} fehlt oder ist kein MOSFET`);
          if (n(4) !== n(3)) warnings.push(`${name}: Bulk-Anschluss wird mit Source gleichgesetzt.`);
          const W = /\bw\s*=\s*(\S+)/i.exec(t), Lw = /\bl\s*=\s*(\S+)/i.exec(t);
          const ratio = (W ? parseSpiceNumber(W[1]) : 1e-4) / (Lw ? parseSpiceNumber(Lw[1]) : 1e-4);
          els.push({ t: 'M', name, n: [n(1), n(2), n(3)], m: { ...m.m, kp: m.m.kp * ratio } });
          break;
        }
        default: throw new Error(`${name}: Elementtyp ${c} wird nicht unterstützt`);
      }
    } catch (e: any) { errors.push(String(e.message || e)); }
  }
  for (const k of couplings) {
    const a = inds.get(k[1]?.toLowerCase()), b = inds.get(k[2]?.toLowerCase());
    const kv = parseSpiceNumber(k[3] || '');
    if (!a || !b || !(kv > 0 && kv < 1)) { errors.push(`${k[0]}: Kopplung braucht zwei Spulen und 0 < k < 1`); continue; }
    const ia = els.findIndex((e) => e.name.toLowerCase() === k[1].toLowerCase()), ib = els.findIndex((e) => e.name.toLowerCase() === k[2].toLowerCase());
    const x: El = { t: 'K', name: k[0], n: [a.n[0], a.n[1], b.n[0], b.n[1]], l1: a.l, l2: b.l, k: kv, r1: 0, r2: 0 };
    els.splice(Math.max(ia, ib), 1); els.splice(Math.min(ia, ib), 1, x);
  }
  return { netlist: { title, els }, analysis, warnings, errors };
}
