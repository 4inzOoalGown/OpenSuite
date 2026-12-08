import { BJTS, DIODES, LEDS, MOSFETS, OPAMPS, REGULATORS, ZENERS, parseModelCard } from './engine/models.ts';
import type { El, Src } from './engine/types.ts';
import { fmtSI } from './units.ts';

export type Cat = 'Quellen' | 'Passiv' | 'Halbleiter' | 'Schalten' | 'Verstärker & Regler' | 'Sensoren & Aktoren' | 'Messen' | 'Verbinden';
export const CATS: Cat[] = ['Verbinden', 'Quellen', 'Passiv', 'Halbleiter', 'Schalten', 'Verstärker & Regler', 'Sensoren & Aktoren', 'Messen'];

export type PVal = number | string | boolean;
export interface ParamDef { k: string; label: string; unit?: string; kind: 'num' | 'select' | 'bool' | 'text'; def: PVal; opts?: [string, string][]; min?: number; max?: number; live?: boolean; hint?: string; when?: (p: Record<string, PVal>) => boolean }
export interface Pin { id: string; x: number; y: number }
export interface PartDef {
  type: string; name: string; cat: Cat; prefix: string; pins: Pin[]; params: ParamDef[];
  doc: string; value?: (p: Record<string, PVal>) => string; control?: 'toggle' | 'push';
  build?: (p: Record<string, PVal>, name: string, x: BuildCtx) => El[];
}
export interface BuildCtx { live: Record<string, PVal> }

const num = (v: PVal) => Number(v);
const P0 = 'p0', P1 = 'p1', P2 = 'p2', P3 = 'p3', P4 = 'p4';
const si = (v: number, u: string) => fmtSI(v, u, 3);

const modelOpts = (o: Record<string, { label: string }>): [string, string][] => [...Object.entries(o).map(([k, v]) => [k, v.label] as [string, string]), ['custom', 'Eigenes SPICE-Modell (.model)']];
function custom<T>(p: Record<string, PVal>, types: string[]): T {
  const c = parseModelCard(String(p.spice || ''));
  if (!types.includes(c.type)) throw new Error(`Modelltyp ${c.type} passt nicht (erwartet ${types.join('/')})`);
  return c.m as T;
}
const spiceParam = (hint: string): ParamDef => ({ k: 'spice', label: 'SPICE-Modell', kind: 'text', def: '', hint, when: (p) => p.model === 'custom' });

function waveOf(p: Record<string, PVal>): Src {
  const f = num(p.f), a = num(p.amp), o = num(p.off), per = 1 / f;
  switch (p.form) {
    case 'rechteck': { const e = Math.min(per / 1000, 1e-6); return { dc: o - a, wave: { kind: 'pulse', v1: o - a, v2: o + a, td: 0, tr: e, tf: e, pw: per * num(p.duty) / 100 - e, per } }; }
    case 'dreieck': return { dc: o - a, wave: { kind: 'pulse', v1: o - a, v2: o + a, td: 0, tr: per / 2, tf: per / 2, pw: 0, per } };
    case 'puls': { const e = Math.min(per / 1000, 1e-6); return { dc: o, wave: { kind: 'pulse', v1: o, v2: o + a, td: 0, tr: e, tf: e, pw: per * num(p.duty) / 100 - e, per } }; }
    default: return { dc: o, wave: { kind: 'sine', vo: o, va: a, freq: f, phase: num(p.ph ?? 0), td: 0, theta: 0 } };
  }
}

export const PARTS: PartDef[] = [
  { type: 'gnd', name: 'Masse', cat: 'Verbinden', prefix: 'GND', pins: [{ id: 'p', x: 0, y: 0 }], params: [], doc: 'Bezugspotential 0 V. Jede Schaltung braucht mindestens eine Masse.' },
  { type: 'label', name: 'Netzlabel', cat: 'Verbinden', prefix: 'NL', pins: [{ id: 'p', x: 0, y: 0 }], params: [{ k: 'net', label: 'Netzname', kind: 'text', def: 'VCC' }], doc: 'Verbindet alle Anschlüsse mit gleichem Namen ohne Leitung. „0“ oder „GND“ ist Masse.', value: (p) => String(p.net) },

  { type: 'vdc', name: 'Gleichspannung', cat: 'Quellen', prefix: 'V', pins: [{ id: '+', x: 0, y: -30 }, { id: '−', x: 0, y: 30 }], params: [{ k: 'v', label: 'Spannung', unit: 'V', kind: 'num', def: 12, live: true }],
    doc: 'Ideale Gleichspannungsquelle ohne Innenwiderstand.', value: (p) => si(num(p.v), 'V'), build: (p, n) => [{ t: 'V', name: n, n: [P0, P1], src: { dc: num(p.v) } }] },
  { type: 'battery', name: 'Batterie', cat: 'Quellen', prefix: 'B', pins: [{ id: '+', x: 0, y: -30 }, { id: '−', x: 0, y: 30 }],
    params: [{ k: 'v', label: 'Leerlaufspannung', unit: 'V', kind: 'num', def: 9 }, { k: 'ri', label: 'Innenwiderstand', unit: 'Ω', kind: 'num', def: 0.5, min: 1e-6 }],
    doc: 'Ideale Spannungsquelle mit konstantem Innenwiderstand. Entladung und Temperatur werden nicht nachgebildet.', value: (p) => si(num(p.v), 'V'),
    build: (p, n) => [{ t: 'V', name: n, n: ['i:e', P1], src: { dc: num(p.v) } }, { t: 'R', name: n + '.Ri', n: ['i:e', P0], r: num(p.ri) }] },
  { type: 'vac', name: 'Wechselspannung', cat: 'Quellen', prefix: 'V', pins: [{ id: '~', x: 0, y: -30 }, { id: '⏚', x: 0, y: 30 }],
    params: [{ k: 'amp', label: 'Amplitude Û (Scheitelwert)', unit: 'V', kind: 'num', def: 325.27, hint: '230 V Effektivwert = 325,27 V Scheitelwert' }, { k: 'f', label: 'Frequenz', unit: 'Hz', kind: 'num', def: 50, min: 1e-6 }, { k: 'ph', label: 'Phasenwinkel', unit: '°', kind: 'num', def: 0 }, { k: 'off', label: 'Gleichanteil', unit: 'V', kind: 'num', def: 0 }],
    doc: 'Sinusquelle u(t) = U₀ + Û·sin(2πft + φ). In der AC-Analyse wirkt sie mit Û∠φ (Scheitelwert-Zeiger).', value: (p) => `${si(num(p.amp) / Math.SQRT2, 'V')}eff ${si(num(p.f), 'Hz')}`,
    build: (p, n) => [{ t: 'V', name: n, n: [P0, P1], src: { dc: num(p.off), wave: { kind: 'sine', vo: num(p.off), va: num(p.amp), freq: num(p.f), phase: num(p.ph), td: 0, theta: 0 } } }] },
  { type: 'fgen', name: 'Funktionsgenerator', cat: 'Quellen', prefix: 'G', pins: [{ id: 'Out', x: 0, y: -30 }, { id: 'COM', x: 0, y: 30 }],
    params: [{ k: 'form', label: 'Kurvenform', kind: 'select', def: 'sinus', opts: [['sinus', 'Sinus'], ['rechteck', 'Rechteck'], ['dreieck', 'Dreieck'], ['puls', 'Puls (0…Û)']] },
      { k: 'f', label: 'Frequenz', unit: 'Hz', kind: 'num', def: 1000, min: 1e-6 }, { k: 'amp', label: 'Amplitude', unit: 'V', kind: 'num', def: 1 }, { k: 'off', label: 'Offset', unit: 'V', kind: 'num', def: 0 },
      { k: 'duty', label: 'Tastgrad', unit: '%', kind: 'num', def: 50, min: 1, max: 99, when: (p) => p.form === 'rechteck' || p.form === 'puls' }, { k: 'rout', label: 'Ausgangswiderstand', unit: 'Ω', kind: 'num', def: 50, min: 0 }],
    doc: 'Signalgenerator mit Ausgangswiderstand (typisch 50 Ω). Rechteck, Dreieck und Puls als PULSE-Quelle mit endlichen Flanken.', value: (p) => `${p.form} ${si(num(p.f), 'Hz')}`,
    build: (p, n) => num(p.rout) > 0 ? [{ t: 'V', name: n, n: ['i:o', P1], src: waveOf(p) }, { t: 'R', name: n + '.Ro', n: ['i:o', P0], r: num(p.rout) }] : [{ t: 'V', name: n, n: [P0, P1], src: waveOf(p) }] },
  { type: 'psu', name: 'Labornetzgerät', cat: 'Quellen', prefix: 'PS', pins: [{ id: '+', x: 0, y: -30 }, { id: '−', x: 0, y: 30 }],
    params: [{ k: 'v', label: 'Spannung', unit: 'V', kind: 'num', def: 12, min: 0, live: true }, { k: 'ilim', label: 'Strombegrenzung', unit: 'A', kind: 'num', def: 1, min: 1e-6, live: true }],
    doc: 'Konstantspannung (CV) mit Strombegrenzung (CC). Umschaltung, sobald der Laststrom die Grenze übersteigt. Nur Quellbetrieb.', value: (p) => `${si(num(p.v), 'V')} / ${si(num(p.ilim), 'A')}`,
    build: (p, n) => [{ t: 'PSU', name: n, n: [P0, P1], v: num(p.v), ilim: num(p.ilim) }] },
  { type: 'vpulse', name: 'Pulsquelle', cat: 'Quellen', prefix: 'V', pins: [{ id: '+', x: 0, y: -30 }, { id: '−', x: 0, y: 30 }],
    params: [{ k: 'v1', label: 'Grundwert', unit: 'V', kind: 'num', def: 0 }, { k: 'v2', label: 'Pulswert', unit: 'V', kind: 'num', def: 5 }, { k: 'td', label: 'Verzögerung', unit: 's', kind: 'num', def: 0, min: 0 },
      { k: 'tr', label: 'Anstiegszeit', unit: 's', kind: 'num', def: 1e-6, min: 0 }, { k: 'tf', label: 'Abfallzeit', unit: 's', kind: 'num', def: 1e-6, min: 0 }, { k: 'pw', label: 'Pulsbreite', unit: 's', kind: 'num', def: 0.5e-3, min: 0 }, { k: 'per', label: 'Periode', unit: 's', kind: 'num', def: 1e-3, min: 0 }],
    doc: 'Ideale Pulsquelle wie SPICE PULSE(V1 V2 TD TR TF PW PER). Im Arbeitspunkt gilt der Grundwert.', value: (p) => `${si(num(p.v1), 'V')}…${si(num(p.v2), 'V')}`,
    build: (p, n) => [{ t: 'V', name: n, n: [P0, P1], src: { dc: num(p.v1), wave: { kind: 'pulse', v1: num(p.v1), v2: num(p.v2), td: num(p.td), tr: num(p.tr), tf: num(p.tf), pw: num(p.pw), per: num(p.per) } } }] },
  { type: 'vcvs', name: 'Gesteuerte Spannungsquelle', cat: 'Quellen', prefix: 'E', pins: [{ id: '+', x: 30, y: -30 }, { id: '−', x: 30, y: 30 }, { id: 'S+', x: -30, y: -10 }, { id: 'S−', x: -30, y: 10 }],
    params: [{ k: 'gain', label: 'Verstärkung', kind: 'num', def: 10 }],
    doc: 'Spannungsgesteuerte Spannungsquelle (SPICE E): U(+,−) = Verstärkung · U(S+,S−). Ideal, ohne Begrenzung.', value: (p) => `×${num(p.gain)}`,
    build: (p, n) => [{ t: 'E', name: n, n: [P0, P1, P2, P3], gain: num(p.gain) }] },
  { type: 'idc', name: 'Gleichstromquelle', cat: 'Quellen', prefix: 'I', pins: [{ id: '→', x: 0, y: -30 }, { id: '←', x: 0, y: 30 }], params: [{ k: 'i', label: 'Strom', unit: 'A', kind: 'num', def: 0.01 }],
    doc: 'Ideale Stromquelle; der Strom fliesst oben heraus.', value: (p) => si(num(p.i), 'A'), build: (p, n) => [{ t: 'I', name: n, n: [P1, P0], src: { dc: num(p.i) } }] },

  { type: 'R', name: 'Widerstand', cat: 'Passiv', prefix: 'R', pins: [{ id: '1', x: -30, y: 0 }, { id: '2', x: 30, y: 0 }], params: [{ k: 'r', label: 'Widerstand', unit: 'Ω', kind: 'num', def: 1000, min: 1e-9 }],
    doc: 'Linearer, temperaturunabhängiger Widerstand.', value: (p) => si(num(p.r), 'Ω'), build: (p, n) => [{ t: 'R', name: n, n: [P0, P1], r: num(p.r) }] },
  { type: 'pot', name: 'Potentiometer', cat: 'Passiv', prefix: 'RV', pins: [{ id: '1', x: -30, y: 0 }, { id: '2', x: 30, y: 0 }, { id: 'S', x: 0, y: -20 }],
    params: [{ k: 'r', label: 'Gesamtwiderstand', unit: 'Ω', kind: 'num', def: 10000, min: 1e-6 }, { k: 'pos', label: 'Schleiferstellung', unit: '%', kind: 'num', def: 50, min: 0, max: 100, live: true }],
    doc: 'Linearer Drehwiderstand. Stellung 0 % = Schleifer an Anschluss 1.', value: (p) => `${si(num(p.r), 'Ω')} ${num(p.pos)} %`,
    build: (p, n) => { const r = num(p.r), x = Math.min(Math.max(num(p.pos) / 100, 0), 1), m = r * 1e-6; return [{ t: 'R', name: n + '.a', n: [P0, P2], r: Math.max(r * x, m) }, { t: 'R', name: n + '.b', n: [P2, P1], r: Math.max(r * (1 - x), m) }]; } },
  { type: 'C', name: 'Kondensator', cat: 'Passiv', prefix: 'C', pins: [{ id: '1', x: -30, y: 0 }, { id: '2', x: 30, y: 0 }],
    params: [{ k: 'c', label: 'Kapazität', unit: 'F', kind: 'num', def: 1e-6, min: 1e-18 }, { k: 'ic', label: 'Anfangsspannung (bei UIC)', unit: 'V', kind: 'num', def: 0 }],
    doc: 'Idealer Kondensator ohne Leckstrom und ESR.', value: (p) => si(num(p.c), 'F'), build: (p, n) => [{ t: 'C', name: n, n: [P0, P1], c: num(p.c), ic: num(p.ic) }] },
  { type: 'L', name: 'Spule', cat: 'Passiv', prefix: 'L', pins: [{ id: '1', x: -30, y: 0 }, { id: '2', x: 30, y: 0 }],
    params: [{ k: 'l', label: 'Induktivität', unit: 'H', kind: 'num', def: 10e-3, min: 1e-15 }, { k: 'rs', label: 'Wicklungswiderstand', unit: 'Ω', kind: 'num', def: 0, min: 0 }, { k: 'ic', label: 'Anfangsstrom (bei UIC)', unit: 'A', kind: 'num', def: 0 }],
    doc: 'Lineare Spule ohne Sättigung, optional mit Wicklungswiderstand in Reihe.', value: (p) => si(num(p.l), 'H'),
    build: (p, n) => num(p.rs) > 0 ? [{ t: 'L', name: n, n: [P0, 'i:m'], l: num(p.l), ic: num(p.ic) }, { t: 'R', name: n + '.Rs', n: ['i:m', P1], r: num(p.rs) }] : [{ t: 'L', name: n, n: [P0, P1], l: num(p.l), ic: num(p.ic) }] },
  { type: 'xfmr', name: 'Transformator', cat: 'Passiv', prefix: 'T', pins: [{ id: 'P1', x: -30, y: -20 }, { id: 'P2', x: -30, y: 20 }, { id: 'S1', x: 30, y: -20 }, { id: 'S2', x: 30, y: 20 }],
    params: [{ k: 'ratio', label: 'Übersetzung N₁/N₂', kind: 'num', def: 10, min: 1e-3 }, { k: 'l1', label: 'Hauptinduktivität primär', unit: 'H', kind: 'num', def: 10, min: 1e-9 }, { k: 'k', label: 'Kopplung k', kind: 'num', def: 0.999, min: 0.5, max: 0.99999 },
      { k: 'r1', label: 'Wicklungswiderstand primär', unit: 'Ω', kind: 'num', def: 5, min: 0 }, { k: 'r2', label: 'Wicklungswiderstand sekundär', unit: 'Ω', kind: 'num', def: 0.1, min: 0 }],
    doc: 'Zwei gekoppelte Spulen, L₂ = L₁ / Ü², Gegeninduktivität M = k·√(L₁L₂). Linear, ohne Sättigung und Eisenverluste. Punkte markieren die Wicklungsanfänge (P1, S1).',
    value: (p) => `${num(p.ratio)} : 1`, build: (p, n) => [{ t: 'K', name: n, n: [P0, P1, P2, P3], l1: num(p.l1), l2: num(p.l1) / num(p.ratio) ** 2, k: num(p.k), r1: num(p.r1), r2: num(p.r2) }] },

  { type: 'D', name: 'Diode', cat: 'Halbleiter', prefix: 'D', pins: [{ id: 'A', x: -30, y: 0 }, { id: 'K', x: 30, y: 0 }],
    params: [{ k: 'model', label: 'Typ', kind: 'select', def: '1N4148', opts: modelOpts(DIODES) }, spiceParam('.model X D(IS=2.52n N=1.752 BV=100 IBV=100u)')],
    doc: 'Shockley-Diode mit Durchbruch (IS, N, BV, IBV). Ohne Bahnwiderstand und Sperrschichtkapazität: keine Sperrverzögerung.', value: (p) => String(p.model === 'custom' ? 'Modell' : p.model),
    build: (p, n) => [{ t: 'D', name: n, n: [P0, P1], m: p.model === 'custom' ? custom(p, ['D']) : DIODES[String(p.model)].m }] },
  { type: 'Z', name: 'Z-Diode', cat: 'Halbleiter', prefix: 'D', pins: [{ id: 'A', x: -30, y: 0 }, { id: 'K', x: 30, y: 0 }],
    params: [{ k: 'model', label: 'Typ', kind: 'select', def: 'Z5V1', opts: modelOpts(ZENERS) }, spiceParam('.model X D(IS=1e-14 BV=5.1 IBV=5m)')],
    doc: 'Diode mit Durchbruchspannung BV bei IBV. Betrieb in Sperrrichtung (Kathode an Plus).', value: (p) => String(p.model === 'custom' ? 'Modell' : ZENERS[String(p.model)]?.label.replace('Z-Diode ', '')),
    build: (p, n) => [{ t: 'D', name: n, n: [P0, P1], m: p.model === 'custom' ? custom(p, ['D']) : ZENERS[String(p.model)].m }] },
  { type: 'LED', name: 'Leuchtdiode', cat: 'Halbleiter', prefix: 'LED', pins: [{ id: 'A', x: -30, y: 0 }, { id: 'K', x: 30, y: 0 }],
    params: [{ k: 'model', label: 'Farbe', kind: 'select', def: 'rot', opts: Object.entries(LEDS).map(([k, v]) => [k, v.label]) }, { k: 'imax', label: 'Höchststrom', unit: 'A', kind: 'num', def: 0.02, min: 1e-6 }],
    doc: 'Diodenmodell, so eingestellt, dass bei 20 mA die angegebene Flussspannung entsteht. Helligkeit im Bild ∝ Strom / Höchststrom.', value: (p) => String(p.model),
    build: (p, n) => [{ t: 'D', name: n, n: [P0, P1], m: LEDS[String(p.model)].m }] },
  { type: 'npn', name: 'NPN-Transistor', cat: 'Halbleiter', prefix: 'Q', pins: [{ id: 'B', x: -30, y: 0 }, { id: 'C', x: 10, y: -30 }, { id: 'E', x: 10, y: 30 }],
    params: [{ k: 'model', label: 'Typ', kind: 'select', def: '2N3904', opts: modelOpts(Object.fromEntries(Object.entries(BJTS).filter(([, v]) => v.m.pol > 0))) }, spiceParam('.model X NPN(IS=6.7f BF=416 VAF=74)')],
    doc: 'Ebers-Moll-Transportmodell (IS, BF, BR, NF, NR) mit Early-Effekt (VAF). Ohne Kapazitäten und Bahnwiderstände.', value: (p) => String(p.model === 'custom' ? 'Modell' : p.model),
    build: (p, n) => [{ t: 'Q', name: n, n: [P1, P0, P2], m: p.model === 'custom' ? custom(p, ['NPN']) : BJTS[String(p.model)].m }] },
  { type: 'pnp', name: 'PNP-Transistor', cat: 'Halbleiter', prefix: 'Q', pins: [{ id: 'B', x: -30, y: 0 }, { id: 'E', x: 10, y: -30 }, { id: 'C', x: 10, y: 30 }],
    params: [{ k: 'model', label: 'Typ', kind: 'select', def: '2N3906', opts: modelOpts(Object.fromEntries(Object.entries(BJTS).filter(([, v]) => v.m.pol < 0))) }, spiceParam('.model X PNP(IS=1.4f BF=180 VAF=18.7)')],
    doc: 'Wie NPN, mit umgekehrter Polarität.', value: (p) => String(p.model === 'custom' ? 'Modell' : p.model),
    build: (p, n) => [{ t: 'Q', name: n, n: [P2, P0, P1], m: p.model === 'custom' ? custom(p, ['PNP']) : BJTS[String(p.model)].m }] },
  { type: 'nmos', name: 'N-MOSFET', cat: 'Halbleiter', prefix: 'M', pins: [{ id: 'G', x: -30, y: 0 }, { id: 'D', x: 10, y: -30 }, { id: 'S', x: 10, y: 30 }],
    params: [{ k: 'model', label: 'Typ', kind: 'select', def: '2N7000', opts: modelOpts(Object.fromEntries(Object.entries(MOSFETS).filter(([, v]) => v.m.pol > 0))) }, spiceParam('.model X NMOS(LEVEL=1 VTO=2 KP=0.1)')],
    doc: 'Shichman-Hodges (SPICE Level 1): VTO, KP (= K′·W/L), LAMBDA. Bulk an Source, ohne Body-Diode und Kapazitäten.', value: (p) => String(p.model === 'custom' ? 'Modell' : p.model),
    build: (p, n) => [{ t: 'M', name: n, n: [P1, P0, P2], m: p.model === 'custom' ? custom(p, ['NMOS']) : MOSFETS[String(p.model)].m }] },
  { type: 'pmos', name: 'P-MOSFET', cat: 'Halbleiter', prefix: 'M', pins: [{ id: 'G', x: -30, y: 0 }, { id: 'S', x: 10, y: -30 }, { id: 'D', x: 10, y: 30 }],
    params: [{ k: 'model', label: 'Typ', kind: 'select', def: 'BS250', opts: modelOpts(Object.fromEntries(Object.entries(MOSFETS).filter(([, v]) => v.m.pol < 0))) }, spiceParam('.model X PMOS(LEVEL=1 VTO=-2 KP=0.05)')],
    doc: 'Wie N-MOSFET, mit umgekehrter Polarität.', value: (p) => String(p.model === 'custom' ? 'Modell' : p.model),
    build: (p, n) => [{ t: 'M', name: n, n: [P2, P0, P1], m: p.model === 'custom' ? custom(p, ['PMOS']) : MOSFETS[String(p.model)].m }] },

  { type: 'switch', name: 'Schalter', cat: 'Schalten', prefix: 'S', control: 'toggle', pins: [{ id: '1', x: -30, y: 0 }, { id: '2', x: 30, y: 0 }],
    params: [{ k: 'on', label: 'Geschlossen', kind: 'bool', def: false, live: true }, { k: 'ron', label: 'Kontaktwiderstand', unit: 'Ω', kind: 'num', def: 0.01, min: 1e-9 }],
    doc: 'Rastender Schalter. Offen: 1 GΩ. In der Simulation per Klick umschalten.', value: (p) => (p.on ? 'ein' : 'aus'),
    build: (p, n) => [{ t: 'SW', name: n, n: [P0, P1], on: !!p.on, ron: num(p.ron), roff: 1e9 }] },
  { type: 'button', name: 'Taster', cat: 'Schalten', prefix: 'S', control: 'push', pins: [{ id: '1', x: -30, y: 0 }, { id: '2', x: 30, y: 0 }],
    params: [{ k: 'nc', label: 'Kontakt', kind: 'select', def: 'no', opts: [['no', 'Schliesser'], ['nc', 'Öffner']] }, { k: 'pressed', label: 'Gedrückt', kind: 'bool', def: false, live: true }, { k: 'ron', label: 'Kontaktwiderstand', unit: 'Ω', kind: 'num', def: 0.01, min: 1e-9 }],
    doc: 'Tastender Kontakt, gedrückt solange die Maustaste unten ist.', value: (p) => (p.nc === 'nc' ? 'Öffner' : 'Schliesser'),
    build: (p, n) => [{ t: 'SW', name: n, n: [P0, P1], on: !!p.pressed !== (p.nc === 'nc'), ron: num(p.ron), roff: 1e9 }] },
  { type: 'relay', name: 'Relais', cat: 'Schalten', prefix: 'K', pins: [{ id: 'A1', x: -30, y: -20 }, { id: 'A2', x: -30, y: 20 }, { id: 'COM', x: 30, y: 30 }, { id: 'NO', x: 20, y: -30 }, { id: 'NC', x: 40, y: -30 }],
    params: [{ k: 'rc', label: 'Spulenwiderstand', unit: 'Ω', kind: 'num', def: 400, min: 1e-3 }, { k: 'lc', label: 'Spuleninduktivität', unit: 'H', kind: 'num', def: 0.5, min: 1e-9 },
      { k: 'ipull', label: 'Anzugsstrom', unit: 'A', kind: 'num', def: 0.02, min: 1e-9 }, { k: 'idrop', label: 'Abfallstrom', unit: 'A', kind: 'num', def: 0.008, min: 0 }, { k: 'ron', label: 'Kontaktwiderstand', unit: 'Ω', kind: 'num', def: 0.05, min: 1e-9 }],
    doc: 'Spule als R-L-Reihenschaltung. Kontakt schaltet, wenn der Spulenstrom den Anzugsstrom erreicht, und fällt unter dem Abfallstrom ab (Hysterese). Prellen und Schaltzeit der Mechanik werden nicht nachgebildet.',
    value: (p) => `${si(num(p.rc), 'Ω')}`, build: (p, n) => [{ t: 'RELAY', name: n, n: [P0, P1, P2, P3, P4], rc: num(p.rc), lc: num(p.lc), ipull: num(p.ipull), idrop: num(p.idrop), ron: num(p.ron), roff: 1e9 }] },
  { type: 'fuse', name: 'Sicherung', cat: 'Schalten', prefix: 'F', pins: [{ id: '1', x: -30, y: 0 }, { id: '2', x: 30, y: 0 }],
    params: [{ k: 'inom', label: 'Nennstrom', unit: 'A', kind: 'num', def: 1, min: 1e-6 }, { k: 'i2t', label: 'Schmelzintegral I²t', unit: 'A²s', kind: 'num', def: 1, min: 1e-12 }, { k: 'r', label: 'Kaltwiderstand', unit: 'Ω', kind: 'num', def: 0.1, min: 1e-9 }],
    doc: 'Vereinfachtes Schmelzmodell: unterbricht in der Transientenanalyse, sobald ∫i²dt das Schmelzintegral erreicht. Ohne Wärmeabfuhr, Lichtbogen und Kennlinientoleranzen. Kein Nachweis einer normgerechten Abschaltung.',
    value: (p) => si(num(p.inom), 'A'), build: (p, n) => [{ t: 'FUSE', name: n, n: [P0, P1], r: num(p.r), inom: num(p.inom), i2t: num(p.i2t) }] },

  { type: 'opamp', name: 'Operationsverstärker', cat: 'Verstärker & Regler', prefix: 'U', pins: [{ id: '−', x: -30, y: -10 }, { id: '+', x: -30, y: 10 }, { id: 'Out', x: 30, y: 0 }],
    params: [{ k: 'preset', label: 'Vorlage', kind: 'select', def: 'ideal', opts: Object.entries(OPAMPS).map(([k, v]) => [k, v.label]) }, { k: 'a', label: 'Leerlaufverstärkung', kind: 'num', def: 1e5, min: 1 },
      { k: 'vhi', label: 'Obere Aussteuergrenze', unit: 'V', kind: 'num', def: 15 }, { k: 'vlo', label: 'Untere Aussteuergrenze', unit: 'V', kind: 'num', def: -15 }, { k: 'rout', label: 'Ausgangswiderstand', unit: 'Ω', kind: 'num', def: 0, min: 0 }],
    doc: 'Verhaltensmodell: U_aus = U_m + U_h·tanh(A·U_d / U_h), weich begrenzt zwischen den Aussteuergrenzen. Unendlicher Eingangswiderstand, frequenzunabhängig (kein GBW, keine Slew-Rate), Versorgung nicht angeschlossen.',
    value: (p) => `A=${num(p.a).toExponential(0)}`, build: (p, n) => [{ t: 'OA', name: n, n: [P1, P0, P2], m: { a: num(p.a), vhi: num(p.vhi), vlo: num(p.vlo), rout: num(p.rout) } }] },
  { type: 'reg', name: 'Spannungsregler', cat: 'Verstärker & Regler', prefix: 'U', pins: [{ id: 'IN', x: -30, y: 0 }, { id: 'GND', x: 0, y: 30 }, { id: 'OUT', x: 30, y: 0 }],
    params: [{ k: 'model', label: 'Typ', kind: 'select', def: '7805', opts: Object.entries(REGULATORS).map(([k, v]) => [k, v.label]) }],
    doc: 'Linearregler als Verhaltensmodell: U_aus = min(U_soll, U_ein − U_dropout), Ruhestrom konstant. Ohne Strombegrenzung, Übertemperatur und Regeldynamik.', value: (p) => String(p.model),
    build: (p, n) => [{ t: 'REG', name: n, n: [P0, P1, P2], m: REGULATORS[String(p.model)].m }] },

  { type: 'lamp', name: 'Glühlampe', cat: 'Sensoren & Aktoren', prefix: 'H', pins: [{ id: '1', x: -30, y: 0 }, { id: '2', x: 30, y: 0 }],
    params: [{ k: 'un', label: 'Nennspannung', unit: 'V', kind: 'num', def: 12, min: 1e-3 }, { k: 'pn', label: 'Nennleistung', unit: 'W', kind: 'num', def: 5, min: 1e-6 }],
    doc: 'Konstanter Warmwiderstand R = U_N² / P_N. Der Kaltwiderstand (Einschaltstrom) wird nicht nachgebildet. Helligkeit im Bild ∝ P / P_N.', value: (p) => `${si(num(p.un), 'V')} ${si(num(p.pn), 'W')}`,
    build: (p, n) => [{ t: 'R', name: n, n: [P0, P1], r: num(p.un) ** 2 / num(p.pn) }] },
  { type: 'motor', name: 'Gleichstrommotor', cat: 'Sensoren & Aktoren', prefix: 'M', pins: [{ id: '+', x: -30, y: 0 }, { id: '−', x: 30, y: 0 }],
    params: [{ k: 'ra', label: 'Ankerwiderstand', unit: 'Ω', kind: 'num', def: 2, min: 1e-6 }, { k: 'la', label: 'Ankerinduktivität', unit: 'H', kind: 'num', def: 1e-3, min: 1e-9 }, { k: 'ke', label: 'Motorkonstante k', unit: 'V·s/rad', kind: 'num', def: 0.02, min: 1e-9 },
      { k: 'j', label: 'Trägheitsmoment', unit: 'kg·m²', kind: 'num', def: 1e-5, min: 1e-12 }, { k: 'b', label: 'Reibung (viskos)', unit: 'N·m·s', kind: 'num', def: 5e-6, min: 1e-12 }, { k: 'tl', label: 'Lastmoment', unit: 'N·m', kind: 'num', def: 0, live: true }],
    doc: 'Permanenterregter Gleichstrommotor: u = R·i + L·di/dt + k·ω, J·dω/dt = k·i − B·ω − M_L. Ohne Bürsten, Sättigung und Haftreibung.', value: () => 'DC',
    build: (p, n) => [{ t: 'DCM', name: n, n: [P0, P1], ra: num(p.ra), la: num(p.la), ke: num(p.ke), j: num(p.j), b: num(p.b), tl: num(p.tl) }] },
  { type: 'ntc', name: 'NTC-Thermistor', cat: 'Sensoren & Aktoren', prefix: 'RT', pins: [{ id: '1', x: -30, y: 0 }, { id: '2', x: 30, y: 0 }],
    params: [{ k: 'r25', label: 'R bei 25 °C', unit: 'Ω', kind: 'num', def: 10000, min: 1e-3 }, { k: 'beta', label: 'B-Wert', unit: 'K', kind: 'num', def: 3950, min: 1 }, { k: 'temp', label: 'Temperatur', unit: '°C', kind: 'num', def: 25, min: -55, max: 150, live: true }],
    doc: 'B-Parameter-Gleichung R(T) = R₂₅·exp(B·(1/T − 1/298,15 K)). Eigenerwärmung wird nicht berücksichtigt.', value: (p) => `${si(num(p.r25), 'Ω')} ${num(p.temp)} °C`,
    build: (p, n) => [{ t: 'R', name: n, n: [P0, P1], r: num(p.r25) * Math.exp(num(p.beta) * (1 / (num(p.temp) + 273.15) - 1 / 298.15)) }] },
  { type: 'ldr', name: 'Fotowiderstand (LDR)', cat: 'Sensoren & Aktoren', prefix: 'R', pins: [{ id: '1', x: -30, y: 0 }, { id: '2', x: 30, y: 0 }],
    params: [{ k: 'r10', label: 'R bei 10 lx', unit: 'Ω', kind: 'num', def: 10000, min: 1e-3 }, { k: 'gamma', label: 'Gamma', kind: 'num', def: 0.7, min: 0.1, max: 1.5 }, { k: 'rdark', label: 'Dunkelwiderstand', unit: 'Ω', kind: 'num', def: 1e6, min: 1 }, { k: 'lux', label: 'Beleuchtungsstärke', unit: 'lx', kind: 'num', def: 100, min: 0, live: true }],
    doc: 'R = R₁₀·(E / 10 lx)^−γ, begrenzt auf den Dunkelwiderstand. Statisch, ohne Trägheit.', value: (p) => `${num(p.lux)} lx`,
    build: (p, n) => [{ t: 'R', name: n, n: [P0, P1], r: Math.min(num(p.rdark), num(p.lux) > 0 ? num(p.r10) * Math.pow(num(p.lux) / 10, -num(p.gamma)) : Infinity) }] },

  { type: 'ammeter', name: 'Amperemeter', cat: 'Messen', prefix: 'A', pins: [{ id: '+', x: -30, y: 0 }, { id: '−', x: 30, y: 0 }], params: [],
    doc: 'Ideales Strommessgerät (0 V-Quelle) für den Einbau in Reihe. Anzeige: Strom von + nach −.', build: (_, n) => [{ t: 'V', name: n, n: [P0, P1], src: { dc: 0 } }] },
  { type: 'voltmeter', name: 'Voltmeter', cat: 'Messen', prefix: 'VM', pins: [{ id: '+', x: -30, y: 0 }, { id: '−', x: 30, y: 0 }], params: [{ k: 'ri', label: 'Innenwiderstand', unit: 'Ω', kind: 'num', def: 10e6, min: 1 }],
    doc: 'Spannungsmesser mit Innenwiderstand (typisch 10 MΩ), belastet die Schaltung wie ein echtes Messgerät.', build: (p, n) => [{ t: 'R', name: n, n: [P0, P1], r: num(p.ri) }] },
];

export const PART: Record<string, PartDef> = Object.fromEntries(PARTS.map((d) => [d.type, d]));
export const defaults = (d: PartDef): Record<string, PVal> => Object.fromEntries(d.params.map((p) => [p.k, p.def]));
