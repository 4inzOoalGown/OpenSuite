export function interp(t: ArrayLike<number>, y: ArrayLike<number>, at: number): number {
  const n = t.length;
  if (!n) return NaN;
  if (at <= t[0]) return y[0];
  if (at >= t[n - 1]) return y[n - 1];
  let lo = 0, hi = n - 1;
  while (hi - lo > 1) { const m = (lo + hi) >> 1; if (t[m] <= at) lo = m; else hi = m; }
  const f = (at - t[lo]) / (t[hi] - t[lo] || 1);
  return y[lo] + f * (y[hi] - y[lo]);
}

export function window(t: ArrayLike<number>, t0: number, t1: number): [number, number] {
  let a = 0; while (a < t.length - 1 && t[a] < t0) a++;
  let b = t.length - 1; while (b > a && t[b] > t1) b--;
  return [a, b];
}

export function mean(t: ArrayLike<number>, y: ArrayLike<number>, t0 = t[0], t1 = t[t.length - 1]): number {
  const [a, b] = window(t, t0, t1);
  if (b <= a) return y[a];
  let s = 0;
  for (let i = a; i < b; i++) s += (y[i] + y[i + 1]) / 2 * (t[i + 1] - t[i]);
  return s / (t[b] - t[a]);
}

export function rms(t: ArrayLike<number>, y: ArrayLike<number>, t0 = t[0], t1 = t[t.length - 1], acCoupled = false): number {
  const [a, b] = window(t, t0, t1);
  if (b <= a) return Math.abs(y[a]);
  const m = acCoupled ? mean(t, y, t0, t1) : 0;
  let s = 0;
  for (let i = a; i < b; i++) { const u = y[i] - m, v = y[i + 1] - m; s += (u * u + u * v + v * v) / 3 * (t[i + 1] - t[i]); }
  return Math.sqrt(Math.max(0, s / (t[b] - t[a])));
}

export function meanProduct(t: ArrayLike<number>, u: ArrayLike<number>, i: ArrayLike<number>, t0 = t[0], t1 = t[t.length - 1]): number {
  const [a, b] = window(t, t0, t1);
  if (b <= a) return u[a] * i[a];
  let s = 0;
  for (let k = a; k < b; k++) s += (u[k] * i[k] + u[k + 1] * i[k + 1]) / 2 * (t[k + 1] - t[k]);
  return s / (t[b] - t[a]);
}

export function minMax(y: ArrayLike<number>, a = 0, b = y.length - 1): [number, number] {
  let lo = Infinity, hi = -Infinity;
  for (let i = a; i <= b; i++) { if (y[i] < lo) lo = y[i]; if (y[i] > hi) hi = y[i]; }
  return [lo, hi];
}

export function crossings(t: ArrayLike<number>, y: ArrayLike<number>, level: number, rising = true, t0 = t[0], t1 = t[t.length - 1], hyst = 0): number[] {
  const [a, b] = window(t, t0, t1);
  const out: number[] = [];
  let armed = rising ? y[a] < level - hyst : y[a] > level + hyst;
  for (let i = a; i < b; i++) {
    const y0 = y[i], y1 = y[i + 1];
    if (!armed) { if (rising ? y1 < level - hyst : y1 > level + hyst) armed = true; continue; }
    if (rising ? (y0 < level && y1 >= level) : (y0 > level && y1 <= level)) {
      out.push(t[i] + (level - y0) / (y1 - y0) * (t[i + 1] - t[i]));
      armed = hyst === 0;
    }
  }
  return out;
}

export function frequency(t: ArrayLike<number>, y: ArrayLike<number>, t0 = t[0], t1 = t[t.length - 1]): number | null {
  const [lo, hi] = (() => { const [a, b] = window(t, t0, t1); return minMax(y, a, b); })();
  if (!(hi - lo > 1e-9 * Math.max(1, Math.abs(hi)))) return null;
  const c = crossings(t, y, (lo + hi) / 2, true, t0, t1, (hi - lo) * 0.1);
  if (c.length < 2) return null;
  return (c.length - 1) / (c[c.length - 1] - c[0]);
}

export function resample(t: ArrayLike<number>, y: ArrayLike<number>, n: number, t0 = t[0], t1 = t[t.length - 1]): Float64Array {
  const out = new Float64Array(n);
  for (let i = 0; i < n; i++) out[i] = interp(t, y, t0 + (t1 - t0) * i / n);
  return out;
}

export function fft(re: Float64Array, im: Float64Array) {
  const n = re.length;
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    for (; j & bit; bit >>= 1) j ^= bit;
    j ^= bit;
    if (i < j) { [re[i], re[j]] = [re[j], re[i]]; [im[i], im[j]] = [im[j], im[i]]; }
  }
  for (let len = 2; len <= n; len <<= 1) {
    const ang = -2 * Math.PI / len, wr = Math.cos(ang), wi = Math.sin(ang);
    for (let i = 0; i < n; i += len) {
      let cr = 1, ci = 0;
      for (let k = 0; k < len / 2; k++) {
        const ar = re[i + k], ai = im[i + k], br = re[i + k + len / 2] * cr - im[i + k + len / 2] * ci, bi = re[i + k + len / 2] * ci + im[i + k + len / 2] * cr;
        re[i + k] = ar + br; im[i + k] = ai + bi; re[i + k + len / 2] = ar - br; im[i + k + len / 2] = ai - bi;
        const t = cr * wr - ci * wi; ci = cr * wi + ci * wr; cr = t;
      }
    }
  }
}

export function spectrum(t: ArrayLike<number>, y: ArrayLike<number>, t0: number, t1: number, n = 4096): { f: Float64Array; amp: Float64Array } {
  const re = resample(t, y, n, t0, t1), im = new Float64Array(n);
  let wsum = 0;
  for (let i = 0; i < n; i++) { const w = 0.5 - 0.5 * Math.cos(2 * Math.PI * i / n); re[i] *= w; wsum += w; }
  fft(re, im);
  const half = n / 2, f = new Float64Array(half), amp = new Float64Array(half), df = 1 / (t1 - t0);
  for (let k = 0; k < half; k++) { f[k] = k * df; amp[k] = Math.hypot(re[k], im[k]) / wsum * (k === 0 ? 1 : 2); }
  return { f, amp };
}
