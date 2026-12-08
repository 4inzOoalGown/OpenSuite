import type { Run, Source } from './types.ts';

export class BufSource implements Source {
  size: number;
  private b: Uint8Array;
  constructor(b: Uint8Array) { this.b = b; this.size = b.length; }
  async read(off: number, len: number) {
    if (off >= this.size || len <= 0) return new Uint8Array(0);
    return this.b.slice(off, Math.min(this.size, off + len));
  }
}

export class BlobSource implements Source {
  size: number;
  private blob: Blob;
  constructor(blob: Blob) { this.blob = blob; this.size = blob.size; }
  async read(off: number, len: number) {
    if (off >= this.size || len <= 0) return new Uint8Array(0);
    return new Uint8Array(await this.blob.slice(off, Math.min(this.size, off + len)).arrayBuffer());
  }
}

export function sub(src: Source, start: number, size: number): Source {
  const n = Math.max(0, Math.min(size, src.size - start));
  return {
    size: n,
    read: (off, len) => (off >= n || len <= 0 ? Promise.resolve(new Uint8Array(0)) : src.read(start + off, Math.min(len, n - off))),
  };
}

// Liest die Quelle, ersetzt aber einen Bereich im Speicher (z. B. Bootsektor aus der Sicherungskopie)
export function patched(src: Source, at: number, data: Uint8Array): Source {
  return {
    size: src.size,
    async read(off, len) {
      const b = await src.read(off, len);
      if (off + b.length <= at || off >= at + data.length) return b;
      const out = b.slice(), from = Math.max(off, at), to = Math.min(off + b.length, at + data.length);
      out.set(data.subarray(from - at, to - at), from - off);
      return out;
    },
  };
}

// Blockpuffer mit LRU
export class Cached implements Source {
  size: number;
  private map = new Map<number, Promise<Uint8Array>>();
  private src: Source;
  private block: number;
  private max: number;
  constructor(src: Source, block = 1 << 20, max = 48) { this.src = src; this.block = block; this.max = max; this.size = src.size; }
  private get(i: number) {
    let p = this.map.get(i);
    if (p) { this.map.delete(i); this.map.set(i, p); return p; }
    p = this.src.read(i * this.block, this.block);
    p.catch(() => this.map.delete(i));
    this.map.set(i, p);
    if (this.map.size > this.max) this.map.delete(this.map.keys().next().value!);
    return p;
  }
  async read(off: number, len: number) {
    if (off >= this.size || len <= 0) return new Uint8Array(0);
    len = Math.min(len, this.size - off);
    if (len > this.block * 4) return this.src.read(off, len);
    const out = new Uint8Array(len);
    let o = 0;
    while (o < len) {
      const i = Math.floor((off + o) / this.block), b = await this.get(i), s = off + o - i * this.block;
      const n = Math.min(len - o, b.length - s);
      if (n <= 0) break;
      out.set(b.subarray(s, s + n), o);
      o += n;
    }
    return o < len ? out.subarray(0, o) : out;
  }
  clear() { this.map.clear(); }
}

// Datei aus Läufen als eigene Quelle
export function runsSource(src: Source, runs: Run[], size: number, inline?: Uint8Array): Source {
  if (inline) return new BufSource(inline.subarray(0, size));
  const starts: number[] = [];
  let a = 0;
  for (const r of runs) { starts.push(a); a += r[1]; }
  return {
    size,
    async read(off, len) {
      if (off >= size || len <= 0) return new Uint8Array(0);
      len = Math.min(len, size - off);
      const out = new Uint8Array(len);
      let lo = 0, hi = runs.length - 1;
      while (lo < hi) { const m = (lo + hi + 1) >> 1; if (starts[m] <= off) lo = m; else hi = m - 1; }
      let o = 0;
      for (let i = lo; i < runs.length && o < len; i++) {
        const s = off + o - starts[i], n = Math.min(len - o, runs[i][1] - s);
        if (n <= 0) continue;
        if (runs[i][0] >= 0) {
          const b = await src.read(runs[i][0] + s, n);
          out.set(b, o);
          if (b.length < n) return out.subarray(0, o + b.length);
        }
        o += n;
      }
      return out.subarray(0, o);
    },
  };
}

export async function readAll(src: Source, max = src.size) {
  return src.read(0, Math.min(max, src.size));
}

// Läufe zusammenfassen
export function mergeRuns(runs: Run[]): Run[] {
  const out: Run[] = [];
  for (const r of runs) {
    const l = out[out.length - 1];
    if (l && l[0] >= 0 && r[0] >= 0 && l[0] + l[1] === r[0]) l[1] += r[1];
    else if (l && l[0] < 0 && r[0] < 0) l[1] += r[1];
    else out.push([r[0], r[1]]);
  }
  return out;
}
export function trimRuns(runs: Run[], size: number): Run[] {
  const out: Run[] = [];
  let left = size;
  for (const r of runs) { if (left <= 0) break; const n = Math.min(r[1], left); out.push([r[0], n]); left -= n; }
  return out;
}
