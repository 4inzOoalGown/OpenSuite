import { Bitset, u16, u32, u64 } from './bytes.ts';
import { Cached, sub } from './source.ts';
import { checkAbort, type Hooks, type Run, type Source } from './types.ts';
import type { Entry, Volume } from './volume.ts';
import { guessClusters } from './fat.ts';

const exTime = (v: number, ms10: number, tz: number) => {
  if (!v) return undefined;
  const d = Date.UTC(1980 + (v >>> 25), ((v >>> 21) & 15) - 1, (v >>> 16) & 31, (v >>> 11) & 31, (v >>> 5) & 63, (v & 31) * 2);
  const off = tz & 0x80 ? ((tz & 0x7f) > 63 ? (tz & 0x7f) - 128 : tz & 0x7f) * 15 * 60000 : 0;
  return isNaN(d) ? undefined : d + ms10 * 10 - off;
};

export function setChecksum(b: Uint8Array, o: number, n: number) {
  let s = 0;
  for (let i = 0; i < n * 32; i++) {
    if (i === 2 || i === 3) continue;
    let v = b[o + i];
    if (i % 32 === 0) v |= 0x80;
    s = ((s & 1 ? 0x8000 : 0) + (s >>> 1) + v) & 0xffff;
  }
  return s;
}

export class Exfat implements Volume {
  fs = 'exfat' as const;
  label = '';
  start: number;
  size: number;
  unit: number;
  unitBase: number;
  notes: string[] = [];
  private src: Source;
  private fat: Source;
  private heap: number;
  private max: number;
  private root: number;
  private bitmapClus = 0;
  private bitmapLen = 0;
  private alloc: Bitset | null = null;

  constructor(src: Source, start: number, b: Uint8Array) {
    this.src = src; this.start = start;
    const bps = 1 << b[108];
    this.unit = bps << b[109];
    this.size = u64(b, 72) * bps;
    this.fat = new Cached(sub(src, start + u32(b, 80) * bps, u32(b, 84) * bps), 1 << 18, 16);
    this.heap = start + u32(b, 88) * bps;
    this.unitBase = this.heap - 2 * this.unit;
    this.max = u32(b, 92) + 2;
    this.root = u32(b, 96);
  }

  static async open(src: Source, start: number) {
    const b = await src.read(start, 512);
    const v = new Exfat(src, start, b);
    await v.init();
    return v;
  }

  private async init() {
    const d = await this.readClusters(await this.chain(this.root, 256));
    for (let o = 0; o + 32 <= d.length && d[o]; o += 32) {
      if (d[o] === 0x81 && !this.bitmapClus) { this.bitmapClus = u32(d, o + 20); this.bitmapLen = u64(d, o + 24); }
      if (d[o] === 0x83) { let s = ''; for (let i = 0; i < d[o + 1] && i < 11; i++) s += String.fromCharCode(u16(d, o + 2 + i * 2)); this.label = s; }
    }
  }

  private async next(c: number) { return u32(await this.fat.read(c * 4, 4), 0); }
  private async chain(c: number, limit: number) {
    const out: number[] = [], seen = new Set<number>();
    while (c >= 2 && c < this.max && out.length < limit && !seen.has(c)) {
      seen.add(c); out.push(c);
      const n = await this.next(c);
      if (n >= 0xfffffff7 || n < 2) break;
      c = n;
    }
    return out;
  }
  private runs(cl: number[], size: number): Run[] {
    const out: Run[] = [];
    let left = size;
    for (const c of cl) {
      if (left <= 0) break;
      const off = this.heap + (c - 2) * this.unit, n = Math.min(this.unit, left), l = out[out.length - 1];
      if (l && l[0] + l[1] === off && l[1] % this.unit === 0) l[1] += n; else out.push([off, n]);
      left -= n;
    }
    return out;
  }
  private async readClusters(cl: number[]) {
    const out = new Uint8Array(cl.length * this.unit);
    let o = 0;
    for (const r of this.runs(cl, cl.length * this.unit)) { out.set(await this.src.read(r[0], r[1]), o); o += r[1]; }
    return out;
  }

  async allocation() {
    if (this.alloc) return this.alloc;
    if (!this.bitmapClus) return null;
    const need = Math.ceil(this.bitmapLen / this.unit);
    const raw = (await this.readClusters(await this.chain(this.bitmapClus, need))).subarray(0, this.bitmapLen);
    const m = new Bitset(this.max);
    for (let c = 2; c < this.max; c++) if ((raw[(c - 2) >> 3] >> ((c - 2) & 7)) & 1) m.set(c);
    m.set(0); m.set(1);
    return (this.alloc = m);
  }

  async scan(h: Hooks, emit: (e: Entry) => void) {
    const alloc = await this.allocation();
    const seen = new Set<number>([this.root]);
    let dirs = 0, files = 0;
    const walk = async (d: Uint8Array, path: string, delParent: boolean, depth: number) => {
      checkAbort(h.signal);
      for (let o = 0; o + 32 <= d.length; o += 32) {
        const t = d[o], fo = o;
        if (t === 0) break;
        if ((t & 0x7f) !== 0x05) continue;
        const del = !(t & 0x80), n = d[o + 1];
        if (n < 2 || n > 18 || o + (n + 1) * 32 > d.length) continue;
        const st = o + 32;
        if ((d[st] & 0x7f) !== 0x40) continue;
        if (!del && ((d[st] & 0x80) === 0)) continue;
        const ok = setChecksum(d, o, n + 1) === u16(d, o + 2);
        const nameLen = d[st + 3];
        let name = '';
        for (let k = 2; k <= n && name.length < nameLen; k++) {
          const e = st + (k - 1) * 32;
          if ((d[e] & 0x7f) !== 0x41) break;
          for (let i = 0; i < 15 && name.length < nameLen; i++) name += String.fromCharCode(u16(d, e + 2 + i * 2));
        }
        if (!name || /[\x00-\x1f]/.test(name)) continue;
        const attrs = u16(d, o + 4), flags = d[st + 1], first = u32(d, st + 20), size = u64(d, st + 24);
        const noChain = !!(flags & 2), deleted = del || delParent;
        const notes: string[] = [];
        if (!ok) notes.push('Prüfsumme des Verzeichniseintrags stimmt nicht.');
        const need = Math.ceil(size / this.unit);
        let cl: number[] = [], guessed = false;
        if (size && first >= 2 && first < this.max) {
          if (noChain) cl = Array.from({ length: Math.min(need, this.max - first) }, (_, i) => first + i);
          else {
            cl = await this.chain(first, need + 1);
            if (deleted && (cl.length < need || cl.some((c) => alloc?.get(c)))) { cl = guessClusters(first, need, this.max, alloc); guessed = need > 1; }
          }
        }
        if (deleted && alloc?.get(first) && size) notes.push('Der erste Cluster gehört inzwischen einer anderen Datei.');
        if (guessed) notes.push('Cluster-Kette nicht mehr vorhanden: Lage geschätzt.');
        o += n * 32;
        if (attrs & 0x10) {
          if (seen.has(first) || depth > 32 || first < 2 || first >= this.max) continue;
          seen.add(first); dirs++;
          const dd = await this.readClusters(cl.length ? cl : [first]);
          await walk(dd, path ? `${path}/${name}` : name, deleted, depth + 1);
          continue;
        }
        files++;
        emit({
          name, dir: path, size, runs: this.runs(cl, size), deleted, ref: `Cluster ${first}`, notes, guessed,
          created: exTime(u32(d, fo + 8), d[fo + 20], d[fo + 22]), modified: exTime(u32(d, fo + 12), d[fo + 21], d[fo + 23]), accessed: exTime(u32(d, fo + 16), 0, d[fo + 24]),
          unrecoverable: size > 0 && !cl.length,
        });
      }
      h.progress?.({ phase: 'exFAT: Ordner lesen', done: dirs, total: 0, found: files });
    };
    await walk(await this.readClusters(await this.chain(this.root, 65536)), '', false, 0);
  }
}
