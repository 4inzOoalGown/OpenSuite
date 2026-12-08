import { Bitset, be32, u16, u32 } from './bytes.ts';
import { mergeRuns } from './source.ts';
import { checkAbort, type Hooks, type Run, type Source } from './types.ts';
import type { Entry, Volume } from './volume.ts';

interface Ino {
  mode: number;
  links: number;
  dtime: number;
  size: number;
  flags: number;
  block: Uint8Array;
  atime: number;
  ctime: number;
  mtime: number;
  crtime: number;
}

const utf8 = new TextDecoder('utf-8', { fatal: false });
const okName = (s: string) => s.length > 0 && s !== '.' && s !== '..' && !/[\x00-\x1f/�]/.test(s);

export class Ext implements Volume {
  fs = 'ext' as const;
  label = '';
  start: number;
  size: number;
  unit: number;
  unitBase: number;
  notes: string[] = [];
  private src: Source;
  private sb!: Uint8Array;
  private inodes = 0;
  private ipg = 0;
  private bpg = 0;
  private isz = 128;
  private groups: { bbm: number; ibm: number; it: number; flags: number; unused: number }[] = [];
  private blocks = 0;
  private csum = false;

  constructor(src: Source, start: number) { this.src = src; this.start = start; this.unit = 1024; this.unitBase = start; this.size = 0; }

  static async open(src: Source, start: number) {
    const v = new Ext(src, start);
    await v.init();
    return v;
  }

  private async init() {
    const s = await this.src.read(this.start + 1024, 1024);
    if (u16(s, 56) !== 0xef53) throw new Error('Kein ext-Superblock.');
    this.sb = s;
    this.unit = 1024 << u32(s, 24);
    const inc = u32(s, 96), ro = u32(s, 100), is64 = !!(inc & 0x80);
    this.blocks = u32(s, 4) + (is64 ? u32(s, 0x150) * 0x100000000 : 0);
    this.size = this.blocks * this.unit;
    this.inodes = u32(s, 0); this.bpg = u32(s, 32); this.ipg = u32(s, 40);
    this.isz = u32(s, 76) >= 1 ? u16(s, 88) : 128;
    this.csum = !!(ro & 0x10) || !!(ro & 0x400);
    for (let i = 0; i < 16 && s[120 + i]; i++) this.label += String.fromCharCode(s[120 + i]);
    if (inc & 0x10) this.notes.push('meta_bg wird nur eingeschränkt unterstützt.');
    if (inc & 0x200) this.notes.push('Verschlüsselte ext4-Ordner können nicht gelesen werden.');
    const first = u32(s, 20), n = Math.ceil((this.blocks - first) / this.bpg);
    const ds = is64 ? Math.max(32, u16(s, 254)) : 32;
    const gd = await this.src.read(this.start + (first + 1) * this.unit, n * ds);
    for (let g = 0; g < n; g++) {
      const o = g * ds;
      if (o + 32 > gd.length) break;
      const hi = (off: number) => (ds >= 64 ? u32(gd, o + off) * 0x100000000 : 0);
      this.groups.push({ bbm: u32(gd, o) + hi(0x20), ibm: u32(gd, o + 4) + hi(0x24), it: u32(gd, o + 8) + hi(0x28), flags: u16(gd, o + 0x12), unused: u16(gd, o + 0x1c) + (ds >= 64 ? u16(gd, o + 0x32) * 0x10000 : 0) });
    }
  }

  private parseIno(b: Uint8Array, o: number): Ino {
    const extra = this.isz > 128 ? u16(b, o + 128) : 0;
    return {
      mode: u16(b, o), links: u16(b, o + 26), dtime: u32(b, o + 20), size: u32(b, o + 4) + u32(b, o + 108) * 0x100000000, flags: u32(b, o + 32),
      block: b.slice(o + 40, o + 100), atime: u32(b, o + 8), ctime: u32(b, o + 12), mtime: u32(b, o + 16), crtime: extra >= 24 ? u32(b, o + 144) : 0,
    };
  }

  private blk(n: number) { return this.start + n * this.unit; }

  // Läufe in Bytes, sortiert nach logischer Position; null = nicht auswertbar
  async blockRuns(ino: Ino): Promise<{ runs: Run[]; uninit: boolean } | null> {
    const list: [number, number, number][] = [];
    let uninit = false;
    if (ino.flags & 0x80000) {
      const walk = async (b: Uint8Array, o: number, depth: number): Promise<boolean> => {
        if (u16(b, o) !== 0xf30a || depth > 6) return false;
        const n = u16(b, o + 2), d = u16(b, o + 6);
        for (let i = 0; i < n; i++) {
          const e = o + 12 + i * 12;
          if (e + 12 > b.length) return false;
          if (d === 0) {
            let len = u16(b, e + 4);
            if (len > 32768) { len -= 32768; uninit = true; }
            const p = u16(b, e + 6) * 0x100000000 + u32(b, e + 8);
            if (p + len > this.blocks) return false;
            list.push([u32(b, e), len, p]);
          } else {
            const leaf = u32(b, e + 4) + u16(b, e + 8) * 0x100000000;
            if (leaf >= this.blocks) return false;
            const nb = await this.src.read(this.blk(leaf), this.unit);
            if (!(await walk(nb, 0, depth + 1))) return false;
          }
        }
        return true;
      };
      if (!(await walk(ino.block, 0, 0))) return null;
    } else {
      const per = this.unit / 4;
      const ind = async (blk: number, level: number, lb: number): Promise<number> => {
        if (!blk || blk >= this.blocks) return lb + per ** level;
        const b = await this.src.read(this.blk(blk), this.unit);
        for (let i = 0; i < per; i++) {
          const p = u32(b, i * 4);
          if (level === 1) { if (p) list.push([lb, 1, p]); lb++; } else lb = await ind(p, level - 1, lb);
        }
        return lb;
      };
      for (let i = 0; i < 12; i++) { const p = u32(ino.block, i * 4); if (p) list.push([i, 1, p]); }
      const need = Math.ceil(ino.size / this.unit);
      let lb = 12;
      for (const lvl of [1, 2, 3]) { if (lb >= need) break; lb = await ind(u32(ino.block, (11 + lvl) * 4), lvl, lb); }
    }
    list.sort((a, b) => a[0] - b[0]);
    const runs: Run[] = [];
    let at = 0;
    for (const [l, n, p] of list) {
      if (l > at) runs.push([-1, (l - at) * this.unit]);
      runs.push([this.blk(p), n * this.unit]);
      at = l + n;
    }
    return { runs: mergeRuns(runs), uninit };
  }

  async allocation(h: Hooks = {}) {
    const m = new Bitset(this.blocks);
    const first = u32(this.sb, 20);
    for (let g = 0; g < this.groups.length; g++) {
      checkAbort(h.signal);
      const gr = this.groups[g];
      if (gr.flags & 2) continue;
      const b = await this.src.read(this.blk(gr.bbm), this.unit);
      const base = first + g * this.bpg;
      for (let i = 0; i < this.bpg && base + i < this.blocks; i++) if ((b[i >> 3] >> (i & 7)) & 1) m.set(base + i);
    }
    return m;
  }

  // Alte Kopien von Metadatenblöcken aus dem Journal (JBD2): Block → Kopien, neueste zuletzt
  async journal(h: Hooks = {}): Promise<Map<number, { seq: number; data: Uint8Array }[]>> {
    const out = new Map<number, { seq: number; data: Uint8Array }[]>();
    const jn = u32(this.sb, 0xe0);
    if (!(u32(this.sb, 92) & 4) || !jn) return out;
    const g = Math.floor((jn - 1) / this.ipg), idx = (jn - 1) % this.ipg, gr = this.groups[g];
    if (!gr) return out;
    const raw = await this.src.read(this.blk(gr.it) + idx * this.isz, this.isz);
    const r = await this.blockRuns(this.parseIno(raw, 0));
    if (!r) return out;
    const jbs: number[] = [];
    for (const [o, l] of r.runs) if (o >= 0) for (let k = 0; k < l / this.unit; k++) jbs.push(o + k * this.unit);
    const limit = Math.min(jbs.length, (256 << 20) / this.unit);
    const jb = async (i: number) => this.src.read(jbs[i], this.unit);
    const sb = await jb(0);
    if (be32(sb, 0) !== 0xc03b3998) return out;
    const first = be32(sb, 20), max = Math.min(be32(sb, 16), limit), inc = be32(sb, 40);
    const is64 = !!(inc & 2), v3 = !!(inc & 0x10), v2 = !!(inc & 8);
    const tagSize = v3 ? 16 : 8 + (is64 ? 4 : 0);
    const found: { seq: number; fsb: number; at: number; esc: boolean }[] = [];
    for (let i = first; i < max; i++) {
      if (i % 256 === 0) { checkAbort(h.signal); h.progress?.({ phase: 'ext: Journal lesen', done: i, total: max, found: found.length }); }
      const b = await jb(i);
      if (be32(b, 0) !== 0xc03b3998 || be32(b, 4) !== 1) continue;
      const seq = be32(b, 8);
      let o = 12, at = i;
      const end = this.unit - (v2 || v3 ? 4 : 0);
      while (o + tagSize <= end) {
        const lo = be32(b, o), flags = v3 ? be32(b, o + 4) : (b[o + 6] << 8) | b[o + 7];
        const hi = v3 ? be32(b, o + 8) : is64 ? be32(b, o + 8) : 0;
        at = at + 1 >= max ? first : at + 1;
        found.push({ seq, fsb: hi * 0x100000000 + lo, at, esc: !!(flags & 1) });
        o += tagSize + (flags & 2 ? 0 : 16);
        if (flags & 8) break;
      }
    }
    found.sort((a, b) => a.seq - b.seq);
    for (const f of found) {
      if (f.fsb >= this.blocks) continue;
      const d = (await jb(f.at)).slice();
      if (f.esc) { d[0] = 0xc0; d[1] = 0x3b; d[2] = 0x39; d[3] = 0x98; }
      const l = out.get(f.fsb) || [];
      l.push({ seq: f.seq, data: d }); out.set(f.fsb, l);
    }
    return out;
  }

  async scan(h: Hooks, emit: (e: Entry) => void) {
    const all = new Map<number, Ino>();
    for (let g = 0; g < this.groups.length; g++) {
      checkAbort(h.signal);
      const gr = this.groups[g];
      if (gr.flags & 1) continue;
      const used = this.csum ? Math.max(0, this.ipg - gr.unused) : this.ipg;
      const step = Math.max(1, Math.floor((1 << 20) / this.isz));
      for (let i = 0; i < used; i += step) {
        const n = Math.min(step, used - i), b = await this.src.read(this.blk(gr.it) + i * this.isz, n * this.isz);
        for (let k = 0; k < n; k++) {
          if ((k + 1) * this.isz > b.length) break;
          const ino = this.parseIno(b, k * this.isz);
          if (ino.mode) all.set(g * this.ipg + i + k + 1, ino);
        }
      }
      h.progress?.({ phase: 'ext: Inodes lesen', done: g + 1, total: this.groups.length, found: all.size });
    }
    const live = (i: Ino) => i.links > 0 && !i.dtime;
    const named = new Set<number>();
    const dirBlocks = new Map<number, { path: string; deleted: boolean }>();
    const seenName = new Set<string>();
    const visited = new Set<number>();
    let files = 0;
    const emitFile = async (no: number, ino: Ino, name: string, dir: string, deleted: boolean, note?: string) => {
      const notes: string[] = note ? [note] : [];
      let runs: Run[] = [], inline: Uint8Array | undefined, unrecoverable = false;
      if (ino.flags & 0x10000000) inline = ino.block.slice(0, Math.min(60, ino.size));
      else {
        const r = await this.blockRuns(ino);
        if (!r) { unrecoverable = true; notes.push('Blockliste beschädigt.'); }
        else {
          runs = r.runs;
          if (r.uninit) notes.push('Enthält nicht initialisierte Bereiche.');
          if (deleted && !runs.some((x) => x[0] >= 0) && ino.size > 0) { unrecoverable = true; notes.push('ext4 hat die Blockliste beim Löschen geleert. Inhalt nur über die Tiefensuche auffindbar.'); }
          if (deleted && !runs.length) { unrecoverable = true; if (!notes.length) notes.push('ext4 hat Blockliste und Grösse beim Löschen geleert. Inhalt nur über die Tiefensuche auffindbar.'); }
        }
      }
      files++;
      emit({
        name, dir, size: ino.size, runs, inline, deleted, ref: `Inode ${no}`, notes, unrecoverable,
        created: ino.crtime ? ino.crtime * 1000 : undefined, modified: ino.mtime * 1000, accessed: ino.atime * 1000,
      });
    };
    const walk = async (no: number, path: string, deleted: boolean, depth: number) => {
      if (visited.has(no) || depth > 64) return;
      visited.add(no);
      checkAbort(h.signal);
      const d = all.get(no);
      if (!d) return;
      const r = await this.blockRuns(d);
      if (!r) return;
      for (const [off, len] of r.runs) {
        if (off < 0) continue;
        const buf = await this.src.read(off, len);
        for (let bo = 0; bo + this.unit <= buf.length; bo += this.unit) {
          dirBlocks.set((off + bo - this.start) / this.unit, { path, deleted });
          const ents = this.dirBlock(buf.subarray(bo, bo + this.unit));
          for (const e of ents) {
            seenName.add(`${path}/${e.name}/${e.ino}`);
            const ino = all.get(e.ino);
            if (!ino) {
              if (e.del && e.type === 1) { files++; emit({ name: e.name, dir: path, size: 0, runs: [], deleted: true, ref: `Inode ${e.ino}`, notes: ['Inode nicht mehr vorhanden. Inhalt nur über die Tiefensuche auffindbar.'], unrecoverable: true }); }
              continue;
            }
            if (e.del && live(ino)) continue;
            const del = deleted || e.del || !live(ino);
            const t = ino.mode & 0xf000;
            if (t === 0x4000) await walk(e.ino, path ? `${path}/${e.name}` : e.name, del, depth + 1);
            else if (t === 0x8000 || (!ino.mode && e.type === 1)) { named.add(e.ino); await emitFile(e.ino, ino, e.name, path, del); }
          }
        }
      }
      h.progress?.({ phase: 'ext: Ordner lesen', done: visited.size, total: 0, found: files });
    };
    await walk(2, '', false, 0);
    let jr = new Map<number, { seq: number; data: Uint8Array }[]>();
    try { jr = await this.journal(h); } catch (e) { if ((e as Error).name === 'Aborted') throw e; this.notes.push('Journal nicht lesbar.'); }
    if (jr.size) {
      const old = new Map<number, { seq: number; ino: Ino }[]>();
      const per = this.unit / this.isz;
      const usable = (ino: Ino) => (ino.mode & 0xf000) === 0x8000 && live(ino) && ((ino.flags & 0x80000) ? u16(ino.block, 0) === 0xf30a && u16(ino.block, 2) > 0 : !!u32(ino.block, 0));
      for (let g = 0; g < this.groups.length; g++) {
        const it = this.groups[g].it, n = Math.ceil((this.ipg * this.isz) / this.unit);
        for (let k = 0; k < n; k++) {
          for (const c of jr.get(it + k) || []) for (let i = 0; i < per; i++) {
            const no = g * this.ipg + k * per + i + 1, ino = this.parseIno(c.data, i * this.isz);
            if (!usable(ino)) continue;
            const l = old.get(no) || [];
            l.push({ seq: c.seq, ino }); old.set(no, l);
          }
        }
      }
      let fromJ = 0;
      const used = new Set<string>();
      const useOld = async (no: number, seq: number, name: string, dir: string) => {
        const now = all.get(no), l = old.get(no);
        if (!l || (now && live(now))) return;
        const pick = [...l].reverse().find((x) => x.seq <= seq) || l[0];
        const key = `${no}/${pick.seq}/${pick.ino.mtime}/${pick.ino.size}`;
        if (used.has(key)) return;
        used.add(key); named.add(no); fromJ++;
        await emitFile(no, pick.ino, name, dir, true, 'Aus einer alten Kopie im ext4-Journal rekonstruiert.');
      };
      const cands: { seq: number; no: number; name: string; dir: string }[] = [];
      for (const [blk, info] of dirBlocks) {
        for (const c of jr.get(blk) || []) for (const e of this.dirBlock(c.data)) {
          if (e.del || seenName.has(`${info.path}/${e.name}/${e.ino}`)) continue;
          seenName.add(`${info.path}/${e.name}/${e.ino}`);
          cands.push({ seq: c.seq, no: e.ino, name: e.name, dir: info.path });
        }
      }
      for (const c of cands.sort((a, b) => b.seq - a.seq)) await useOld(c.no, c.seq, c.name, c.dir);
      for (const [no, l] of old) if (!named.has(no)) await useOld(no, l[l.length - 1].seq, `Inode ${no}`, '$Verwaist');
      if (fromJ) this.notes.push(`${fromJ} gelöschte Dateien aus alten Kopien im ext4-Journal rekonstruiert.`);
    }
    for (const [no, ino] of all) {
      if (named.has(no) || live(ino) || (ino.mode & 0xf000) !== 0x8000 || !ino.size) continue;
      const r = await this.blockRuns(ino);
      if (!r || !r.runs.some((x) => x[0] >= 0)) continue;
      await emitFile(no, ino, `Inode ${no}`, '$Verwaist', true);
    }
  }

  private dirBlock(b: Uint8Array) {
    const out: { ino: number; name: string; type: number; del: boolean }[] = [];
    const ok = (p: number, end: number) => {
      const ino = u32(b, p), nl = b[p + 6];
      if (!ino || ino > this.inodes || !nl || p + 8 + nl > end) return null;
      const name = utf8.decode(b.subarray(p + 8, p + 8 + nl));
      return okName(name) ? { ino, name, type: b[p + 7] } : null;
    };
    let o = 0;
    while (o + 8 <= b.length) {
      const rec = u16(b, o + 4);
      if (rec < 8 || o + rec > b.length || rec % 4) break;
      const live = ok(o, o + rec);
      if (live) out.push({ ...live, del: false });
      const real = u32(b, o) && b[o + 6] ? (8 + b[o + 6] + 3) & ~3 : 8;
      for (let p = o + real; p + 12 <= o + rec;) {
        const e = ok(p, o + rec);
        if (e && u16(b, p + 4) >= 8 + b[p + 6]) { out.push({ ...e, del: true }); p += (8 + b[p + 6] + 3) & ~3; } else p += 4;
      }
      o += rec;
    }
    return out;
  }
}
