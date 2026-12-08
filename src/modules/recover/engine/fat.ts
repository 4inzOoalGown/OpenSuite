import { Bitset, ascii, dosTime, u16, u32 } from './bytes.ts';
import { Cached, sub } from './source.ts';
import { checkAbort, type Hooks, type Run, type Source } from './types.ts';
import type { Entry, Volume } from './volume.ts';

export const lfnSum = (b: Uint8Array, o: number, first?: number) => {
  let s = 0;
  for (let i = 0; i < 11; i++) s = (((s & 1) << 7) + (s >> 1) + (i === 0 && first !== undefined ? first : b[o + i])) & 0xff;
  return s;
};

const sfnName = (b: Uint8Array, o: number, first: number) => {
  const base = (String.fromCharCode(first) + ascii(b, o + 1, 7)).trimEnd(), ext = ascii(b, o + 8, 3).trimEnd();
  const lc = b[o + 12];
  const bb = lc & 0x08 ? base.toLowerCase() : base, ee = lc & 0x10 ? ext.toLowerCase() : ext;
  return ee ? `${bb}.${ee}` : bb;
};

// Kette gelöscht: zusammenhängend annehmen, aktuell belegte Cluster überspringen
export function guessClusters(first: number, count: number, max: number, alloc: Bitset | null): number[] {
  const out: number[] = [];
  for (let c = first; out.length < count && c < max; c++) {
    if (alloc && alloc.get(c) && c !== first) continue;
    out.push(c);
  }
  return out;
}

export class Fat implements Volume {
  fs: 'fat12' | 'fat16' | 'fat32';
  label: string;
  start: number;
  size: number;
  unit: number;
  unitBase: number;
  notes: string[] = [];
  private src: Source;
  private fat: Source;
  private bits: 12 | 16 | 32;
  private max: number;
  private dataStart: number;
  private rootClus: number;
  private rootOff: number;
  private rootLen: number;
  private alloc: Bitset | null = null;

  constructor(src: Source, start: number, b: Uint8Array) {
    this.src = src; this.start = start;
    const bps = u16(b, 11), spc = b[13], res = u16(b, 14), nf = b[16], rootEnt = u16(b, 17);
    const tot = u16(b, 19) || u32(b, 32), fsz = u16(b, 22) || u32(b, 36);
    const rootSec = Math.ceil((rootEnt * 32) / bps), dataSec = res + nf * fsz + rootSec;
    const clusters = Math.floor((tot - dataSec) / spc);
    this.bits = u16(b, 22) === 0 ? 32 : clusters < 4085 ? 12 : 16;
    this.fs = this.bits === 32 ? 'fat32' : this.bits === 16 ? 'fat16' : 'fat12';
    this.unit = bps * spc;
    this.size = tot * bps;
    this.dataStart = start + dataSec * bps;
    this.unitBase = this.dataStart - 2 * this.unit;
    this.max = clusters + 2;
    this.fat = new Cached(sub(src, start + res * bps, fsz * bps), 1 << 18, 16);
    this.rootClus = this.bits === 32 ? u32(b, 44) : 0;
    this.rootOff = start + (res + nf * fsz) * bps;
    this.rootLen = rootSec * bps;
    const l = ascii(b, this.bits === 32 ? 71 : 43, 11).trim();
    this.label = l === 'NO NAME' ? '' : l;
  }

  static async open(src: Source, start: number) {
    const b = await src.read(start, 512);
    if (b.length < 512 || b[510] !== 0x55 || b[511] !== 0xaa) throw new Error('Kein FAT-Bootsektor.');
    return new Fat(src, start, b);
  }

  private async entry(c: number) {
    if (this.bits === 32) return u32(await this.fat.read(c * 4, 4), 0) & 0x0fffffff;
    if (this.bits === 16) return u16(await this.fat.read(c * 2, 2), 0);
    const o = Math.floor(c * 1.5), v = u16(await this.fat.read(o, 2), 0);
    return c & 1 ? v >> 4 : v & 0xfff;
  }
  private eoc(v: number) { return this.bits === 32 ? v >= 0x0ffffff8 : this.bits === 16 ? v >= 0xfff8 : v >= 0xff8; }

  private async chain(c: number, limit: number) {
    const out: number[] = [], seen = new Set<number>();
    while (c >= 2 && c < this.max && out.length < limit && !seen.has(c)) {
      seen.add(c); out.push(c);
      const n = await this.entry(c);
      if (this.eoc(n) || n < 2) break;
      c = n;
    }
    return out;
  }
  private runs(cl: number[], size: number): Run[] {
    const out: Run[] = [];
    let left = size;
    for (const c of cl) {
      if (left <= 0) break;
      const off = this.dataStart + (c - 2) * this.unit, n = Math.min(this.unit, left);
      const l = out[out.length - 1];
      if (l && l[0] + l[1] === off && l[1] % this.unit === 0) l[1] += n; else out.push([off, n]);
      left -= n;
    }
    return out;
  }

  async allocation(h: Hooks = {}) {
    if (this.alloc) return this.alloc;
    const map = new Bitset(this.max), step = 1 << 20, width = this.bits === 12 ? 1.5 : this.bits / 8;
    const total = Math.ceil(this.max * width);
    for (let o = 0; o < total; o += step) {
      checkAbort(h.signal);
      const b = await this.fat.read(o, Math.min(step, total - o));
      if (this.bits === 32) for (let i = 0; i + 4 <= b.length; i += 4) { if (u32(b, i) & 0x0fffffff) map.set((o + i) / 4); }
      else if (this.bits === 16) for (let i = 0; i + 2 <= b.length; i += 2) { if (u16(b, i)) map.set((o + i) / 2); }
      else for (let c = 0; c < this.max; c++) { const p = Math.floor(c * 1.5); if (p + 1 >= b.length) break; const v = u16(b, p); if (c & 1 ? v >> 4 : v & 0xfff) map.set(c); }
    }
    map.set(0); map.set(1);
    return (this.alloc = map);
  }

  async scan(h: Hooks, emit: (e: Entry) => void) {
    const alloc = await this.allocation(h);
    const seen = new Set<number>();
    let dirs = 0, files = 0;
    const walk = async (buf: Uint8Array, path: string, delParent: boolean, depth: number) => {
      checkAbort(h.signal);
      let lfn: { sum: number; text: string; del: boolean }[] = [];
      for (let o = 0; o + 32 <= buf.length; o += 32) {
        const f = buf[o];
        if (f === 0) break;
        const attr = buf[o + 11];
        if (attr === 0x0f) {
          const t: number[] = [];
          for (const [p, n] of [[1, 5], [14, 6], [28, 2]]) for (let i = 0; i < n; i++) t.push(u16(buf, o + p + i * 2));
          const end = t.indexOf(0);
          lfn.unshift({ sum: buf[o + 13], text: String.fromCharCode(...(end >= 0 ? t.slice(0, end) : t).filter((c) => c !== 0xffff)), del: f === 0xe5 });
          continue;
        }
        const del = f === 0xe5;
        const group = lfn; lfn = [];
        if (attr & 0x08) continue;
        if (f === 0x2e) continue;
        let first = f === 0x05 ? 0xe5 : f, name = '', match = false;
        const sum = group.length && group.every((g) => g.sum === group[0].sum) ? group[0].sum : -1;
        if (del) {
          first = 0x5f;
          if (sum >= 0) for (let c = 0x20; c < 0x7f; c++) if (lfnSum(buf, o, c) === sum) { first = c; match = true; break; }
        } else match = sum >= 0 && lfnSum(buf, o) === sum;
        if (match) name = group.map((g) => g.text).join('');
        if (!name) name = sfnName(buf, o, first);
        if (!name.trim() || /[\x00-\x1f]/.test(name)) continue;
        const clus = (this.bits === 32 ? u16(buf, o + 20) * 0x10000 : 0) + u16(buf, o + 26);
        const size = u32(buf, o + 28);
        const deleted = del || delParent;
        if (attr & 0x10) {
          if (clus < 2 || clus >= this.max || seen.has(clus) || depth > 32) continue;
          seen.add(clus); dirs++;
          const cl = deleted ? guessClusters(clus, 16, this.max, alloc) : await this.chain(clus, 65536);
          const d = await this.readClusters(cl);
          if (deleted && !(d[0] === 0x2e && d[32] === 0x2e && d[33] === 0x2e)) continue;
          await walk(d, path ? `${path}/${name}` : name, deleted, depth + 1);
          continue;
        }
        files++;
        const need = Math.ceil(size / this.unit), notes: string[] = [];
        let cl: number[] = [], guessed = false;
        if (size && clus >= 2 && clus < this.max) {
          if (deleted) {
            cl = guessClusters(clus, need, this.max, alloc); guessed = need > 1;
            if (alloc.get(clus)) notes.push('Der erste Cluster gehört inzwischen einer anderen Datei.');
          } else {
            cl = await this.chain(clus, need + 1);
            if (cl.length < need) notes.push('Cluster-Kette kürzer als die Dateigrösse.');
          }
        } else if (size) notes.push('Startcluster ungültig.');
        if (guessed) notes.push('Cluster-Kette gelöscht: Lage geschätzt (freie Cluster ab Start).');
        emit({
          name, dir: path, size, runs: this.runs(cl, size), deleted, ref: `Cluster ${clus}`, notes, guessed,
          created: dosTime(u16(buf, o + 16), u16(buf, o + 14)), modified: dosTime(u16(buf, o + 24), u16(buf, o + 22)), accessed: dosTime(u16(buf, o + 18), 0),
          unrecoverable: size > 0 && !cl.length,
        });
      }
      h.progress?.({ phase: 'FAT: Ordner lesen', done: dirs, total: 0, found: files });
    };
    const root = this.bits === 32 ? await this.readClusters(await this.chain(this.rootClus, 65536)) : await this.src.read(this.rootOff, this.rootLen);
    seen.add(this.rootClus);
    await walk(root, '', false, 0);
  }

  private async readClusters(cl: number[]) {
    const out = new Uint8Array(cl.length * this.unit);
    let o = 0;
    for (const r of this.runs(cl, cl.length * this.unit)) { out.set(await this.src.read(r[0], r[1]), o); o += r[1]; }
    return out;
  }
}
