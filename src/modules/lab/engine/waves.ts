import type { Src, Wave } from './types.ts';

export function waveAt(w: Wave, t: number): number {
  if (w.kind === 'sine') {
    if (t < w.td) return w.vo + w.va * Math.sin(w.phase * Math.PI / 180);
    const tt = t - w.td;
    return w.vo + w.va * Math.exp(-tt * w.theta) * Math.sin(2 * Math.PI * w.freq * tt + w.phase * Math.PI / 180);
  }
  if (t < w.td) return w.v1;
  let tt = t - w.td;
  if (w.per > 0) tt = tt % w.per;
  if (tt < w.tr) return w.v1 + (w.v2 - w.v1) * (w.tr > 0 ? tt / w.tr : 1);
  if (tt < w.tr + w.pw) return w.v2;
  if (tt < w.tr + w.pw + w.tf) return w.v2 + (w.v1 - w.v2) * (w.tf > 0 ? (tt - w.tr - w.pw) / w.tf : 1);
  return w.v1;
}

export function srcAt(s: Src, t: number | null): number {
  if (t === null) return srcDc(s);
  return s.wave ? waveAt(s.wave, t) : s.dc;
}

export function srcDc(s: Src): number {
  if (!s.wave) return s.dc;
  return s.wave.kind === 'sine' ? s.wave.vo : s.wave.v1;
}

export function srcAc(s: Src): { mag: number; phase: number } {
  if (s.ac) return s.ac;
  if (s.wave?.kind === 'sine') return { mag: s.wave.va, phase: s.wave.phase };
  return { mag: 0, phase: 0 };
}

export function breakpoints(w: Wave | undefined, tstop: number): number[] {
  if (!w) return [];
  if (w.kind === 'sine') return w.td > 0 ? [w.td] : [];
  const out: number[] = [];
  const edges = [0, w.tr, w.tr + w.pw, w.tr + w.pw + w.tf];
  if (w.per > 0) {
    const n = Math.min(Math.ceil(tstop / w.per) + 1, 20000);
    for (let k = 0; k < n; k++) for (const e of edges) { const t = w.td + k * w.per + e; if (t <= tstop) out.push(t); }
  } else for (const e of edges) { const t = w.td + e; if (t <= tstop) out.push(t); }
  return out;
}
