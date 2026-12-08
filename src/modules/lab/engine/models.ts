import type { BjtModel, DiodeModel, MosModel, OpampModel, RegModel } from './types.ts';

export const VT27 = 1.380649e-23 * 300.15 / 1.602176634e-19;

export function parseSpiceNumber(s: string): number {
  const m = /^\s*([+-]?(?:\d+\.?\d*|\.\d+))(?:e([+-]?\d+))?(meg|mil|[tgkmunpf])?/i.exec(s);
  if (!m) return NaN;
  if (m[3]?.toLowerCase() === 'mil') return parseFloat(m[1] + 'e' + (m[2] || 0)) * 25.4e-6;
  const ex: Record<string, number> = { t: 12, g: 9, meg: 6, k: 3, m: -3, u: -6, n: -9, p: -12, f: -15 };
  return parseFloat(`${m[1]}e${(+(m[2] || 0)) + (m[3] ? ex[m[3].toLowerCase()] : 0)}`);
}

const ledModel = (vf: number, n: number): DiodeModel => ({ is: 0.02 / Math.exp(vf / (n * VT27)), n, bv: 5, ibv: 1e-5 });

export const DIODES: Record<string, { label: string; m: DiodeModel }> = {
  '1N4148': { label: '1N4148 Kleinsignaldiode', m: { is: 2.52e-9, n: 1.752, bv: 100, ibv: 1e-4 } },
  '1N4007': { label: '1N4007 Gleichrichterdiode', m: { is: 7.02767e-9, n: 1.80803, bv: 1000, ibv: 1e-5 } },
  '1N5819': { label: '1N5819 Schottky', m: { is: 3.1e-5, n: 1.4, bv: 40, ibv: 1e-3 } },
  ideal: { label: 'Ideal (IS 1e-14, N 1)', m: { is: 1e-14, n: 1, bv: Infinity, ibv: 1e-3 } },
};
export const ZENERS: Record<string, { label: string; m: DiodeModel }> = {
  'Z3V3': { label: 'Z-Diode 3,3 V', m: { is: 1e-14, n: 1, bv: 3.3, ibv: 5e-3 } },
  'Z5V1': { label: 'Z-Diode 5,1 V', m: { is: 1e-14, n: 1, bv: 5.1, ibv: 5e-3 } },
  'Z9V1': { label: 'Z-Diode 9,1 V', m: { is: 1e-14, n: 1, bv: 9.1, ibv: 5e-3 } },
  'Z12': { label: 'Z-Diode 12 V', m: { is: 1e-14, n: 1, bv: 12, ibv: 5e-3 } },
};
export const LEDS: Record<string, { label: string; color: string; m: DiodeModel }> = {
  rot: { label: 'LED rot (Uf ≈ 1,9 V bei 20 mA)', color: '#ff3b30', m: ledModel(1.9, 1.8) },
  gelb: { label: 'LED gelb (Uf ≈ 2,0 V bei 20 mA)', color: '#ffcc00', m: ledModel(2.0, 1.9) },
  gruen: { label: 'LED grün (Uf ≈ 2,2 V bei 20 mA)', color: '#34c759', m: ledModel(2.2, 2.0) },
  blau: { label: 'LED blau (Uf ≈ 3,0 V bei 20 mA)', color: '#2f7bff', m: ledModel(3.0, 2.5) },
  weiss: { label: 'LED weiss (Uf ≈ 3,1 V bei 20 mA)', color: '#f4f4f4', m: ledModel(3.1, 2.6) },
};
export const BJTS: Record<string, { label: string; m: BjtModel }> = {
  '2N3904': { label: '2N3904 NPN', m: { pol: 1, is: 6.734e-15, bf: 416.4, br: 0.7371, nf: 1, nr: 1, vaf: 74.03 } },
  '2N2222': { label: '2N2222 NPN', m: { pol: 1, is: 14.34e-15, bf: 255.9, br: 6.092, nf: 1, nr: 1, vaf: 74.03 } },
  'BC547B': { label: 'BC547B NPN (Näherung)', m: { pol: 1, is: 7.05e-15, bf: 290, br: 7.6, nf: 1, nr: 1, vaf: 62.8 } },
  '2N3906': { label: '2N3906 PNP', m: { pol: -1, is: 1.41e-15, bf: 180.7, br: 4.977, nf: 1, nr: 1, vaf: 18.7 } },
  'BC557B': { label: 'BC557B PNP (Näherung)', m: { pol: -1, is: 1.0e-14, bf: 250, br: 6, nf: 1, nr: 1, vaf: 25 } },
};
export const MOSFETS: Record<string, { label: string; m: MosModel }> = {
  '2N7000': { label: '2N7000 N-Kanal (Level-1-Näherung)', m: { pol: 1, vto: 2.1, kp: 0.06, lambda: 0.01 } },
  'IRLZ44N': { label: 'IRLZ44N N-Kanal Logikpegel (Level-1-Näherung)', m: { pol: 1, vto: 1.5, kp: 20, lambda: 0.005 } },
  'BS250': { label: 'BS250 P-Kanal (Level-1-Näherung)', m: { pol: -1, vto: -2.0, kp: 0.05, lambda: 0.01 } },
  'nmos-ideal': { label: 'N-Kanal generisch (VTO 2 V, KP 0,1 A/V²)', m: { pol: 1, vto: 2, kp: 0.1, lambda: 0 } },
};
export const OPAMPS: Record<string, { label: string; m: OpampModel }> = {
  ideal: { label: 'Ideal (A = 10⁵, Grenzen ±15 V)', m: { a: 1e5, vhi: 15, vlo: -15, rout: 0 } },
  'rail-5V': { label: 'Rail-to-Rail 0…5 V (A = 10⁵)', m: { a: 1e5, vhi: 5, vlo: 0, rout: 0 } },
  'LM358-12V': { label: 'LM358-ähnlich an 12 V (0…10,5 V)', m: { a: 1e5, vhi: 10.5, vlo: 0, rout: 0 } },
};
export const REGULATORS: Record<string, { label: string; m: RegModel }> = {
  '7805': { label: '7805 (5 V, Dropout 2 V)', m: { vset: 5, vdrop: 2, iq: 5e-3 } },
  '7812': { label: '7812 (12 V, Dropout 2 V)', m: { vset: 12, vdrop: 2, iq: 5e-3 } },
  'LM1117-3.3': { label: 'LM1117-3.3 (3,3 V, Dropout 1,1 V)', m: { vset: 3.3, vdrop: 1.1, iq: 5e-3 } },
};

export type ModelCard =
  | { name: string; type: 'D'; m: DiodeModel }
  | { name: string; type: 'NPN' | 'PNP'; m: BjtModel }
  | { name: string; type: 'NMOS' | 'PMOS'; m: MosModel };

export function parseModelCard(line: string): ModelCard {
  const m = /^\s*\.model\s+(\S+)\s+(\w+)\s*\(?([^)]*)\)?/i.exec(line.replace(/\s*=\s*/g, '='));
  if (!m) throw new Error('Keine .model-Zeile: ' + line.trim().slice(0, 60));
  const name = m[1], type = m[2].toUpperCase();
  const p: Record<string, number> = {};
  for (const kv of m[3].split(/[\s,]+/).filter(Boolean)) {
    const [k, v] = kv.split('=');
    if (v === undefined) continue;
    const x = parseSpiceNumber(v);
    if (!Number.isFinite(x)) throw new Error(`Parameter ${k} unlesbar: ${v}`);
    p[k.toLowerCase()] = x;
  }
  if (type === 'D') {
    return { name, type, m: { is: p.is ?? 1e-14, n: p.n ?? 1, bv: p.bv ?? Infinity, ibv: p.ibv ?? 1e-3 } };
  }
  if (type === 'NPN' || type === 'PNP') {
    return { name, type, m: { pol: type === 'NPN' ? 1 : -1, is: p.is ?? 1e-16, bf: p.bf ?? 100, br: p.br ?? 1, nf: p.nf ?? 1, nr: p.nr ?? 1, vaf: p.vaf ?? Infinity } };
  }
  if (type === 'NMOS' || type === 'PMOS') {
    if (p.level !== undefined && p.level !== 1) throw new Error(`${name}: nur MOSFET Level 1 wird unterstützt (Level ${p.level}).`);
    const pol = type === 'NMOS' ? 1 : -1;
    return { name, type, m: { pol, vto: p.vto ?? (pol > 0 ? 0 : 0), kp: p.kp ?? 2e-5, lambda: p.lambda ?? 0 } };
  }
  throw new Error(`Modelltyp ${type} wird nicht unterstützt (D, NPN, PNP, NMOS, PMOS).`);
}

export const SUPPORTED_MODEL_PARAMS = { D: ['IS', 'N', 'BV', 'IBV'], NPN: ['IS', 'BF', 'BR', 'NF', 'NR', 'VAF'], PNP: ['IS', 'BF', 'BR', 'NF', 'NR', 'VAF'], NMOS: ['LEVEL=1', 'VTO', 'KP', 'LAMBDA'], PMOS: ['LEVEL=1', 'VTO', 'KP', 'LAMBDA'] };

export function ignoredParams(line: string): string[] {
  const m = /\(([^)]*)\)/.exec(line);
  if (!m) return [];
  const t = (/\.model\s+\S+\s+(\w+)/i.exec(line)?.[1] || '').toUpperCase() as keyof typeof SUPPORTED_MODEL_PARAMS;
  const ok = (SUPPORTED_MODEL_PARAMS[t] || []).map((x) => x.split('=')[0].toLowerCase());
  return m[1].replace(/\s*=\s*/g, '=').split(/[\s,]+/).map((kv) => kv.split('=')[0].toLowerCase()).filter((k) => k && !ok.includes(k));
}
