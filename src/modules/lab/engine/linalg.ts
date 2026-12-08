export class Singular extends Error {
  index: number;
  constructor(index: number) { super('singular matrix'); this.index = index; }
}

export function solveReal(n: number, A: Float64Array, b: Float64Array): Float64Array {
  const a = A.slice(), x = b.slice();
  const col = new Float64Array(n);
  for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) col[j] = Math.max(col[j], Math.abs(a[i * n + j]));
  for (let k = 0; k < n; k++) {
    let p = k, m = Math.abs(a[k * n + k]);
    for (let i = k + 1; i < n; i++) { const v = Math.abs(a[i * n + k]); if (v > m) { m = v; p = i; } }
    if (!(m > col[k] * 1e-13)) throw new Singular(k);
    if (p !== k) {
      for (let j = 0; j < n; j++) { const t = a[k * n + j]; a[k * n + j] = a[p * n + j]; a[p * n + j] = t; }
      const t = x[k]; x[k] = x[p]; x[p] = t;
    }
    const piv = a[k * n + k];
    for (let i = k + 1; i < n; i++) {
      const f = a[i * n + k] / piv;
      if (f === 0) continue;
      a[i * n + k] = 0;
      for (let j = k + 1; j < n; j++) a[i * n + j] -= f * a[k * n + j];
      x[i] -= f * x[k];
    }
  }
  for (let i = n - 1; i >= 0; i--) {
    let s = x[i];
    for (let j = i + 1; j < n; j++) s -= a[i * n + j] * x[j];
    x[i] = s / a[i * n + i];
  }
  return x;
}

export function solveComplex(n: number, Ar: Float64Array, Ai: Float64Array, br: Float64Array, bi: Float64Array): [Float64Array, Float64Array] {
  const ar = Ar.slice(), ai = Ai.slice(), xr = br.slice(), xi = bi.slice();
  const col = new Float64Array(n);
  for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) col[j] = Math.max(col[j], Math.hypot(ar[i * n + j], ai[i * n + j]));
  for (let k = 0; k < n; k++) {
    let p = k, m = Math.hypot(ar[k * n + k], ai[k * n + k]);
    for (let i = k + 1; i < n; i++) { const v = Math.hypot(ar[i * n + k], ai[i * n + k]); if (v > m) { m = v; p = i; } }
    if (!(m > col[k] * 1e-13)) throw new Singular(k);
    if (p !== k) {
      for (let j = 0; j < n; j++) {
        let t = ar[k * n + j]; ar[k * n + j] = ar[p * n + j]; ar[p * n + j] = t;
        t = ai[k * n + j]; ai[k * n + j] = ai[p * n + j]; ai[p * n + j] = t;
      }
      let t = xr[k]; xr[k] = xr[p]; xr[p] = t;
      t = xi[k]; xi[k] = xi[p]; xi[p] = t;
    }
    const pr = ar[k * n + k], pi = ai[k * n + k], pd = pr * pr + pi * pi;
    for (let i = k + 1; i < n; i++) {
      const er = ar[i * n + k], ei = ai[i * n + k];
      if (er === 0 && ei === 0) continue;
      const fr = (er * pr + ei * pi) / pd, fi = (ei * pr - er * pi) / pd;
      ar[i * n + k] = 0; ai[i * n + k] = 0;
      for (let j = k + 1; j < n; j++) {
        const cr = ar[k * n + j], ci = ai[k * n + j];
        ar[i * n + j] -= fr * cr - fi * ci;
        ai[i * n + j] -= fr * ci + fi * cr;
      }
      const cr = xr[k], ci = xi[k];
      xr[i] -= fr * cr - fi * ci;
      xi[i] -= fr * ci + fi * cr;
    }
  }
  for (let i = n - 1; i >= 0; i--) {
    let sr = xr[i], si = xi[i];
    for (let j = i + 1; j < n; j++) {
      const cr = ar[i * n + j], ci = ai[i * n + j];
      sr -= cr * xr[j] - ci * xi[j];
      si -= cr * xi[j] + ci * xr[j];
    }
    const pr = ar[i * n + i], pi = ai[i * n + i], pd = pr * pr + pi * pi;
    xr[i] = (sr * pr + si * pi) / pd;
    xi[i] = (si * pr - sr * pi) / pd;
  }
  return [xr, xi];
}
