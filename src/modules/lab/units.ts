const PRE: [number, string][] = [[1e12, 'T'], [1e9, 'G'], [1e6, 'M'], [1e3, 'k'], [1, ''], [1e-3, 'm'], [1e-6, 'µ'], [1e-9, 'n'], [1e-12, 'p'], [1e-15, 'f']];
export const LOCALE = 'de-CH';

export function fmtSI(v: number, unit: string, digits = 4): string {
  if (!Number.isFinite(v)) return '–';
  if (v === 0) return `0 ${unit}`.trim();
  const a = Math.abs(v);
  const [m, s] = PRE.find(([m]) => a >= m * (1 - 5 * 10 ** -digits)) || PRE[PRE.length - 1];
  return `${(+(v / m).toPrecision(digits)).toLocaleString(LOCALE, { maximumSignificantDigits: digits })} ${s}${unit}`.trim();
}

export function fmtNum(v: number, digits = 4): string {
  if (!Number.isFinite(v)) return '–';
  return (+v.toPrecision(digits)).toLocaleString(LOCALE, { maximumSignificantDigits: digits });
}

export function parseSI(s: string): number {
  const t = String(s).trim().replace(/\s+/g, '').replace(',', '.').replace(/[’']/g, '');
  if (!t) return NaN;
  const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(meg|[TGMkmuµnpf]|R)?(\d*)/i.exec(t);
  if (!m) return NaN;
  let base = m[1];
  const pre = m[2];
  if (m[3] && pre && !/e/i.test(base) && !base.includes('.')) base = `${base}.${m[3]}`;
  if (!pre || pre === 'R' || pre === 'r') return parseFloat(base);
  const ex: Record<string, number> = { T: 12, G: 9, M: 6, k: 3, K: 3, m: -3, u: -6, µ: -6, n: -9, p: -12, f: -15 };
  const e = pre.toLowerCase() === 'meg' ? 6 : ex[pre];
  if (e === undefined) return NaN;
  const [mant, e0] = base.toLowerCase().split('e');
  return parseFloat(`${mant}e${(+(e0 || 0)) + e}`);
}

export function fmtInput(v: number): string {
  if (!Number.isFinite(v)) return String(v);
  if (v === 0) return '0';
  const a = Math.abs(v);
  const [m, s] = PRE.find(([m]) => a >= m * 0.99999) || PRE[PRE.length - 1];
  if (a >= 1e-3 && a < 1e4 && Number.isInteger(+v.toPrecision(6))) return String(+v.toPrecision(6));
  return `${+(v / m).toPrecision(6)}${s === 'µ' ? 'u' : s}`;
}

export const SEQ125 = (() => { const out: number[] = []; for (let e = -9; e <= 3; e++) for (const m of [1, 2, 5]) out.push(m * 10 ** e); return out; })();
export const nearest125 = (x: number) => SEQ125.find((v) => v >= x * 0.999) ?? SEQ125[SEQ125.length - 1];

export function fmtPct(frac: number): string {
  if (!Number.isFinite(frac)) return '–';
  const v = frac * 100;
  if (Math.abs(v) < 1e-4) return '< 0,0001 %';
  return `${(+v.toPrecision(3)).toLocaleString(LOCALE, { maximumFractionDigits: 4 })} %`;
}
