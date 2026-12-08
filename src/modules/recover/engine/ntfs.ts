import { Bitset, ascii, fileTime, u16, u32, u48, u64, utf16 } from './bytes.ts';
import { checkAbort, type Hooks, type Run, type Source } from './types.ts';
import type { Entry, Volume } from './volume.ts';

interface Rec {
  no: number;
  seq: number;
  inUse: boolean;
  dir: boolean;
  base: number;
  names: { parent: number; pseq: number; ns: number; name: string; ftime?: [number?, number?, number?] }[];
  si?: [number?, number?, number?];
  data?: { start: number; runs: Run[]; size: number; inline?: Uint8Array; flags: number }[];
  bad?: boolean;
}

export function decodeRuns(b: Uint8Array, o: number, end: number, base: number, cluster: number): Run[] | null {
  const runs: Run[] = [];
  let lcn = 0;
  while (o < end && b[o]) {
    const h = b[o], ln = h & 15, on = h >> 4;
    if (!ln || ln > 8 || on > 8 || o + 1 + ln + on > end) return null;
    let len = 0;
    for (let i = ln - 1; i >= 0; i--) len = len * 256 + b[o + 1 + i];
    if (on) {
      let d = 0;
      for (let i = on - 1; i >= 0; i--) d = d * 256 + b[o + 1 + ln + i];
      if (b[o + ln + on] & 0x80) d -= 2 ** (8 * on);
      lcn += d;
      if (lcn < 0) return null;
      runs.push([base + lcn * cluster, len * cluster]);
    } else runs.push([-1, len * cluster]);
    o += 1 + ln + on;
  }
  return runs;
}

function fixup(r: Uint8Array, sector: number): boolean {
  const uo = u16(r, 4), un = u16(r, 6);
  if (uo + un * 2 > r.length || un < 1) return false;
  for (let i = 1; i < un; i++) {
    const p = i * sector - 2;
    if (p + 2 > r.length) break;
    if (r[p] !== r[uo] || r[p + 1] !== r[uo + 1]) return false;
    r[p] = r[uo + i * 2]; r[p + 1] = r[uo + i * 2 + 1];
  }
  return true;
}

export class Ntfs implements Volume {
  fs = 'ntfs' as const;
  label = '';
  unit: number;
  unitBase: number;
  size: number;
  start: number;
  notes: string[] = [];
  private src: Source;
  private bps: number;
  private rs: number;
  private mftRuns: Run[] = [];
  private mftSize = 0;
  private bitmapRuns: Run[] = [];
  private bitmapSize = 0;

  constructor(src: Source, start: number, boot: Uint8Array) {
    this.src = src; this.start = start;
    this.bps = u16(boot, 11);
    const spc = boot[13] > 0x80 ? 1 << (256 - boot[13]) : boot[13];
    this.unit = this.bps * spc;
    this.unitBase = start;
    this.size = (u64(boot, 40) + 1) * this.bps;
    const c = boot[64] > 0x80 ? boot[64] - 256 : boot[64];
    this.rs = c < 0 ? 2 ** -c : c * this.unit;
    if (this.rs < 256 || this.rs > 65536) this.rs = 1024;
    this.mft0 = u64(boot, 48) * this.unit;
    this.mirr = u64(boot, 56) * this.unit;
  }
  private mft0: number;
  private mirr: number;

  static async open(src: Source, start: number) {
    const boot = await src.read(start, 512);
    if (ascii(boot, 3, 8) !== 'NTFS    ') throw new Error('Kein NTFS-Bootsektor.');
    const v = new Ntfs(src, start, boot);
    await v.init();
    return v;
  }

  parse(raw: Uint8Array, no: number): Rec | null {
    const sig = ascii(raw, 0, 4);
    if (sig !== 'FILE') return sig === 'BAAD' ? { no, seq: 0, inUse: false, dir: false, base: 0, names: [], bad: true } : null;
    const r = raw.slice();
    if (!fixup(r, this.bps)) return { no, seq: u16(r, 16), inUse: false, dir: false, base: 0, names: [], bad: true };
    const flags = u16(r, 22);
    const rec: Rec = { no, seq: u16(r, 16), inUse: !!(flags & 1), dir: !!(flags & 2), base: u48(r, 32), names: [] };
    let o = u16(r, 20);
    const end = Math.min(r.length, u32(r, 24) || r.length);
    while (o + 16 <= end) {
      const type = u32(r, o), len = u32(r, o + 4);
      if (type === 0xffffffff || len < 16 || o + len > end) break;
      const nonres = r[o + 8], nlen = r[o + 9], aflags = u16(r, o + 12);
      if (!nonres) {
        const vl = u32(r, o + 16), vo = o + u16(r, o + 20);
        if (vo + vl <= o + len) {
          const v = r.subarray(vo, vo + vl);
          if (type === 0x10 && vl >= 32) rec.si = [fileTime(u32(v, 0), u32(v, 4)), fileTime(u32(v, 8), u32(v, 12)), fileTime(u32(v, 24), u32(v, 28))];
          else if (type === 0x30 && vl >= 66) rec.names.push({ parent: u48(v, 0), pseq: u16(v, 6), ns: v[65], name: utf16(v, 66, v[64]), ftime: [fileTime(u32(v, 8), u32(v, 12)), fileTime(u32(v, 16), u32(v, 20)), fileTime(u32(v, 32), u32(v, 36))] });
          else if (type === 0x80 && nlen === 0) (rec.data ||= []).push({ start: 0, runs: [], size: vl, inline: v.slice(), flags: aflags });
          else if (type === 0x60 && no === 3) this.label = utf16(v, 0, vl / 2);
        }
      } else if (type === 0x80 && nlen === 0) {
        const runs = decodeRuns(r, o + u16(r, o + 32), o + len, this.start, this.unit);
        if (runs) (rec.data ||= []).push({ start: u64(r, o + 16), runs, size: u64(r, o + 16) === 0 ? u64(r, o + 48) : -1, flags: aflags });
      }
      o += len;
    }
    return rec;
  }

  private async init() {
    for (const at of [this.mft0, this.mirr]) {
      const raw = await this.src.read(this.start + at, this.rs);
      const r = raw.length === this.rs ? this.parse(raw, 0) : null;
      const d = r?.data?.find((x) => x.start === 0 && !x.inline);
      if (d && d.size > 0) {
        this.mftRuns = r!.data!.filter((x) => !x.inline).sort((a, b) => a.start - b.start).flatMap((x) => x.runs);
        this.mftSize = d.size;
        if (at !== this.mft0) this.notes.push('Die MFT war beschädigt, es wurde die Kopie ($MFTMirr) verwendet.');
        break;
      }
    }
    if (!this.mftRuns.length) {
      this.notes.push('Die MFT-Beschreibung ist beschädigt. Die MFT wird als zusammenhängend angenommen, Ergebnisse können unvollständig sein.');
      this.mftRuns = [[this.start + this.mft0, Math.min(64 << 20, this.size - this.mft0)]];
      this.mftSize = this.mftRuns[0][1];
    }
    const b6 = await this.readRec(6);
    const bd = b6?.data?.find((x) => x.start === 0);
    if (bd && !bd.inline) { this.bitmapRuns = bd.runs; this.bitmapSize = bd.size; }
    await this.readRec(3);
  }

  private async readRec(no: number) {
    const off = no * this.rs;
    let a = 0;
    for (const [o, l] of this.mftRuns) {
      if (off < a + l) return o < 0 ? null : this.parse(await this.src.read(o + off - a, this.rs), no);
      a += l;
    }
    return null;
  }

  async allocation(h: Hooks = {}) {
    if (!this.bitmapSize) return null;
    const n = Math.floor(this.size / this.unit), out = new Bitset(n);
    let a = 0;
    for (const [o, l] of this.bitmapRuns) {
      checkAbort(h.signal);
      const want = Math.min(l, this.bitmapSize - a);
      if (want <= 0) break;
      if (o >= 0) { const b = await this.src.read(o, want); out.bits.set(b.subarray(0, Math.min(b.length, out.bits.length - a)), a); }
      a += l;
    }
    return out;
  }

  async scan(h: Hooks, emit: (e: Entry) => void) {
    const total = Math.floor(this.mftSize / this.rs), recs = new Map<number, Rec>(), ext: Rec[] = [];
    const per = Math.max(1, Math.floor((1 << 20) / this.rs));
    let no = 0, bad = 0;
    for (const [o, l] of this.mftRuns) {
      for (let p = 0; p < l && no < total; p += per * this.rs) {
        checkAbort(h.signal);
        const n = Math.min(per, Math.floor((l - p) / this.rs), total - no);
        const buf = o < 0 ? new Uint8Array(0) : await this.src.read(o + p, n * this.rs);
        for (let i = 0; i < n; i++, no++) {
          if ((i + 1) * this.rs > buf.length) continue;
          const r = this.parse(buf.subarray(i * this.rs, (i + 1) * this.rs), no);
          if (!r) continue;
          if (r.bad) { bad++; continue; }
          if (r.base) ext.push(r); else recs.set(no, r);
        }
        h.progress?.({ phase: 'NTFS: MFT lesen', done: no, total, found: recs.size });
      }
    }
    if (bad) this.notes.push(`${bad} MFT-Einträge sind beschädigt und wurden übersprungen.`);
    for (const e of ext) {
      const b = recs.get(e.base);
      if (b && e.data) (b.data ||= []).push(...e.data);
      if (b && e.names.length && !b.names.length) b.names.push(...e.names);
    }
    const nameOf = (r: Rec) => (r.names.find((x) => x.ns === 1 || x.ns === 3) || r.names.find((x) => x.ns === 0) || r.names[0]);
    const pathCache = new Map<number, string>();
    const pathOf = (no: number, seq: number, depth = 0): string | null => {
      if (no === 5) return '';
      const r = recs.get(no);
      if (!r || !r.dir || r.seq !== seq && r.seq !== seq + 1 || depth > 64) return null;
      const k = no;
      if (pathCache.has(k)) return pathCache.get(k)!;
      const n = nameOf(r);
      if (!n) return null;
      const p = pathOf(n.parent, n.pseq, depth + 1);
      const res = p === null ? null : (p ? p + '/' : '') + n.name;
      pathCache.set(k, res as string);
      return res;
    };
    let i = 0;
    for (const r of recs.values()) {
      if (++i % 5000 === 0) checkAbort(h.signal);
      if (r.dir || r.no < 24) continue;
      const n = nameOf(r);
      if (!n || (n.name.startsWith('$') && (n.parent === 5 || n.parent === 11))) continue;
      const parent = pathOf(n.parent, n.pseq);
      const parentRec = recs.get(n.parent);
      const notes: string[] = [];
      const dataAll = (r.data || []).sort((a, b) => a.start - b.start);
      const first = dataAll[0];
      let runs: Run[] = [], size = 0, inline: Uint8Array | undefined, unrecoverable = false;
      if (!first) { size = 0; }
      else if (first.inline) { inline = first.inline; size = first.inline.length; }
      else {
        size = first.size >= 0 ? first.size : 0;
        runs = dataAll.flatMap((d) => d.runs);
        if (first.flags & 0x0001) { notes.push('NTFS-komprimiert: wird nicht entpackt.'); unrecoverable = true; }
        if (first.flags & 0x4000) { notes.push('Mit EFS verschlüsselt: ohne Schlüssel nicht lesbar.'); unrecoverable = true; }
      }
      if (parent === null) notes.push(parentRec && !parentRec.inUse ? 'Ordner ebenfalls gelöscht' : 'Ursprünglicher Ordner unbekannt');
      const t = r.si || n.ftime || [];
      emit({
        name: n.name, dir: parent === null ? '$Verwaist' : parent, size, runs, inline, deleted: !r.inUse, ref: `MFT ${r.no}`,
        created: t[0], modified: t[1], accessed: t[2], notes, unrecoverable,
      });
    }
  }
}
