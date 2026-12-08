import { Bitset, allZero, extOf, sha256 } from './bytes.ts';
import { EXT_SIG, GROUP_OF, SIGS, detect, match, sigById, type Sig } from './carve.ts';
import { Exfat } from './exfat.ts';
import { Ext } from './ext.ts';
import { Fat } from './fat.ts';
import { extractMeta } from './meta.ts';
import { Ntfs } from './ntfs.ts';
import { bootCandidate, confirmLost, extCandidate, findLost, ntfsBackupStart, readPartitions } from './partitions.ts';
import { Cached, patched, runsSource, sub } from './source.ts';
import { Aborted, checkAbort, type Found, type Hooks, type Origin, type Part, type Source } from './types.ts';
import { overlap, type Volume } from './volume.ts';

export interface SourceDesc { kind: 'disk' | 'image'; id: string; name: string; size: number; ssd?: boolean; removable?: boolean }
export interface DeepState { part: number | null; start: number; end: number; pos: number; types: string[]; freeOnly: boolean; done: boolean; errors: number; lostCands: number[]; backups?: [number, number][] }
export interface State {
  v: 1;
  created: string;
  updated: string;
  source: SourceDesc;
  fingerprint: string;
  scheme: string;
  parts: Part[];
  files: Found[];
  quickDone: number[];
  deep: DeepState | null;
  notes: string[];
}

const CHUNK = 4 << 20;
const AUTO_CHECK = 3000;

export async function fingerprint(src: Source) {
  return `${src.size}:${(await sha256(await src.read(0, 65536))).slice(0, 32)}`;
}

export class Session {
  src: Cached;
  state: State;
  private vols = new Map<number, Volume | null>();
  private nextId = 1;

  constructor(src: Source, state: State) {
    this.src = src instanceof Cached ? src : new Cached(src, 1 << 20, 64);
    this.state = state;
    this.nextId = state.files.reduce((a, f) => Math.max(a, f.id), 0) + 1;
  }

  static async create(src: Source, source: SourceDesc) {
    const now = new Date().toISOString();
    const s = new Session(src, { v: 1, created: now, updated: now, source, fingerprint: await fingerprint(src), scheme: 'none', parts: [], files: [], quickDone: [], deep: null, notes: [] });
    return s;
  }

  static async restore(src: Source, state: State) {
    if (state.v !== 1) throw new Error('Unbekanntes Sitzungsformat.');
    if ((await fingerprint(src)) !== state.fingerprint) throw new Error('Diese Sitzung gehört zu einer anderen Quelle (Grösse oder Anfang stimmen nicht überein).');
    return new Session(src, state);
  }

  async analyze() {
    const r = await readPartitions(this.src);
    this.state.scheme = r.scheme;
    const lost = this.state.parts.filter((p) => p.scheme === 'lost');
    this.state.parts = [...r.parts, ...lost].map((p, i) => ({ ...p, index: i }));
    this.vols.clear();
    await this.labels();
    this.touch();
    return this.state.parts;
  }

  async findLost(h: Hooks = {}) {
    const known = this.state.parts.filter((p) => p.scheme !== 'lost');
    const lost = await findLost(this.src, known, h);
    await this.addLost(lost);
    return lost.map((p) => this.state.parts.find((x) => x.start === p.start)!);
  }

  private async labels() {
    for (const p of this.state.parts) if (p.fs === 'ntfs' && !p.label) { const v = await this.volume(p.index); if (v?.label) p.label = v.label; }
  }

  private async addLost(lost: Part[]) {
    for (const p of lost) if (!this.state.parts.some((x) => x.start === p.start)) this.state.parts.push({ ...p, index: this.state.parts.length });
    await this.labels();
    this.touch();
  }

  async volume(i: number): Promise<Volume | null> {
    if (this.vols.has(i)) return this.vols.get(i)!;
    const p = this.state.parts[i];
    let v: Volume | null = null;
    try {
      const src = p?.boot !== undefined ? patched(this.src, p.start, await this.src.read(p.boot, 512)) : this.src;
      if (p?.fs === 'ntfs') v = await Ntfs.open(src, p.start);
      else if (p?.fs === 'fat12' || p?.fs === 'fat16' || p?.fs === 'fat32') v = await Fat.open(src, p.start);
      else if (p?.fs === 'exfat') v = await Exfat.open(src, p.start);
      else if (p?.fs === 'ext') v = await Ext.open(src, p.start);
    } catch (e) {
      this.note(i, `Dateisystem nicht lesbar: ${(e as Error).message}`);
      v = null;
    }
    this.vols.set(i, v);
    return v;
  }

  private note(i: number, t: string) {
    const s = `Partition ${i + 1}: ${t}`;
    if (!this.state.notes.includes(s)) this.state.notes.push(s);
  }

  private add(f: Omit<Found, 'id' | 'ext' | 'group'> & { ext?: string }) {
    const ext = f.ext ?? extOf(f.name);
    const found: Found = { ...f, id: this.nextId++, ext, group: GROUP_OF[ext] || 'Sonstige' };
    this.state.files.push(found);
    return found;
  }

  async quick(i: number, h: Hooks = {}) {
    const v = await this.volume(i);
    if (!v) throw new Error('Für diese Partition gibt es keinen lesbaren Dateisystem-Leser. Die Tiefensuche funktioniert trotzdem.');
    const origin: Origin = v.fs === 'ntfs' ? 'ntfs' : v.fs === 'exfat' ? 'exfat' : v.fs === 'ext' ? 'ext' : 'fat';
    this.state.files = this.state.files.filter((f) => !(f.part === i && f.origin !== 'carve'));
    let alloc: Bitset | null = null;
    try { alloc = await v.allocation(h); } catch (e) { if (e instanceof Aborted) throw e; }
    const batch: Found[] = [];
    await v.scan(h, (e) => {
      const ov = e.deleted ? overlap(v, alloc, e.runs) : 0;
      const notes = [...e.notes];
      if (ov > 0 && !e.guessed) notes.push(`${Math.round(ov * 100)} % der Daten liegen in Bereichen, die inzwischen anders belegt sind (überschrieben).`);
      const f = this.add({
        name: e.name, dir: e.dir, size: e.size, runs: e.runs, inline: e.inline ? Array.from(e.inline) : undefined, origin, deleted: e.deleted, part: i, ref: e.ref,
        created: e.created, modified: e.modified, accessed: e.accessed, status: e.unrecoverable ? 'corrupt' : 'unchecked', notes, guessed: e.guessed, overwritten: ov || undefined,
      });
      batch.push(f);
      if (batch.length >= 500) h.found?.(batch.splice(0));
    });
    if (batch.length) h.found?.(batch.splice(0));
    for (const n of v.notes) this.note(i, n);
    if (!this.state.quickDone.includes(i)) this.state.quickDone.push(i);
    const del = this.state.files.filter((f) => f.part === i && f.deleted && f.status === 'unchecked').slice(0, AUTO_CHECK);
    for (let k = 0; k < del.length; k++) {
      if (k % 20 === 0) { checkAbort(h.signal); h.progress?.({ phase: 'Gelöschte Dateien prüfen', done: k, total: del.length, found: del.length }); }
      await this.assess(del[k]);
    }
    if (del.length) h.found?.(del);
    this.touch();
  }

  fileSource(f: Found): Source {
    return runsSource(this.src, f.runs, f.size, f.inline ? Uint8Array.from(f.inline) : undefined);
  }

  async assess(f: Found) {
    const notes = f.notes.filter((n) => !n.startsWith('Prüfung:'));
    const set = (status: Found['status'], ...n: string[]) => { f.status = status; f.notes = [...notes, ...n.map((x) => 'Prüfung: ' + x)]; return f; };
    if (f.size === 0) return set('intact', 'Leere Datei.');
    if (!f.runs.length && !f.inline) return set('corrupt', 'Keine Lage der Daten bekannt.');
    const src = this.fileSource(f);
    try {
      const head = await src.read(0, Math.min(f.size, 65536));
      if (head.length < Math.min(f.size, 65536)) return set('partial', 'Datei reicht über das Ende der Quelle hinaus.');
      if (allZero(head)) return set('corrupt', 'Inhalt besteht nur aus Nullen. Bei SSDs ist das nach dem Löschen typisch (TRIM), sonst wurde der Bereich überschrieben.');
      const sig = sigById(EXT_SIG[f.ext] || '') || SIGS.find((s) => match(head, 0, [s]));
      if (!sig) {
        if (f.overwritten) return set('partial', `${Math.round(f.overwritten * 100)} % der Daten vermutlich überschrieben.`);
        return set('unchecked', 'Für diesen Dateityp gibt es keine Strukturprüfung.');
      }
      const c = await sig.check(src);
      if (!c) {
        const other = await detect(src);
        return set('corrupt', other ? `Dateianfang passt nicht zu .${f.ext}, sondern zu .${other.ext}.` : `Dateianfang passt nicht zum Typ .${f.ext || sig.ext}: überschrieben oder falsch zugeordnet.`);
      }
      const n = [...c.notes];
      let st = c.status;
      if (c.size > f.size + 1) { st = st === 'corrupt' ? 'corrupt' : 'partial'; n.push('Inhalt ist länger als die Datei: abgeschnitten.'); }
      if (st === 'intact' && f.guessed) n.push('Lage geschätzt, Struktur passt.');
      if (st === 'intact') n.unshift('Struktur vollständig.');
      return set(st, ...n);
    } catch (e) {
      return set('corrupt', `Lesefehler: ${(e as Error).message}`);
    }
  }

  async meta(f: Found) { return extractMeta(this.fileSource(f), f.ext); }

  async deep(opts: { part: number | null; types: string[]; freeOnly: boolean; resume?: boolean; chunk?: number }, h: Hooks = {}) {
    const p = opts.part === null ? null : this.state.parts[opts.part];
    const start = p ? p.start : 0, end = p ? Math.min(this.src.size, p.start + p.size) : this.src.size;
    let st = this.state.deep;
    if (!opts.resume || !st || st.done || st.part !== opts.part) {
      this.state.files = this.state.files.filter((f) => !(f.origin === 'carve' && (opts.part === null || f.part === opts.part)));
      st = this.state.deep = { part: opts.part, start, end, pos: start, types: opts.types, freeOnly: opts.freeOnly, done: false, errors: 0, lostCands: [], backups: [] };
    }
    const sigs: Sig[] = SIGS.filter((s) => st!.types.includes(s.id));
    let vol: Volume | null = null, alloc: Bitset | null = null;
    if (st.freeOnly && opts.part !== null) { vol = await this.volume(opts.part); if (vol) alloc = await vol.allocation(h); }
    const known = new Set(this.state.files.filter((f) => f.origin !== 'carve' && f.runs[0]?.[0] >= 0).map((f) => f.runs[0][0]));
    const free = (abs: number) => !alloc || !vol || !alloc.get(Math.floor((abs - vol.unitBase) / vol.unit));
    const t0 = Date.now();
    while (st.pos < st.end) {
      checkAbort(h.signal);
      const pos = st.pos, len = Math.min(opts.chunk || CHUNK, st.end - pos);
      let buf: Uint8Array;
      try { buf = await this.src.read(pos, len + 1024); }
      catch { st.errors++; st.pos = pos + len; continue; }
      const got: Found[] = [], cands: number[] = [], bks: [number, number][] = [];
      let next = pos + len;
      for (let o = 0; o < len && o < buf.length; o += 512) {
        const abs = pos + o;
        if (!free(abs)) continue;
        const bc = bootCandidate(buf, o, abs);
        if (bc !== null && abs !== start) cands.push(bc);
        const nb = ntfsBackupStart(buf, o, abs);
        if (nb !== null) { cands.push(nb); bks.push([nb, abs]); }
        if (o + 2048 <= buf.length) { const ec = extCandidate(buf, o + 1024, abs + 1024); if (ec !== null && ec !== start) cands.push(ec); }
        const s = match(buf, o, sigs);
        if (!s || known.has(abs)) continue;
        let c = null;
        try { c = await s.check(sub(this.src, abs, Math.min(s.max, this.src.size - abs))); } catch { c = null; }
        if (h.signal?.aborted) throw new Aborted();
        if (!c || c.size < 32) continue;
        const ext = c.ext || s.ext, sector = Math.floor(abs / 512);
        const f: Found = {
          id: 0, name: `Fund_${String(sector).padStart(9, '0')}.${ext}`, dir: `Signatursuche/${GROUP_OF[ext] || 'Sonstige'}`, ext, group: GROUP_OF[ext] || 'Sonstige', size: c.size, runs: [[abs, c.size]],
          origin: 'carve', deleted: true, part: opts.part ?? -1, ref: `Sektor ${sector}`, status: c.status, notes: [...c.notes, 'Ohne Dateinamen und Ordner (Signatursuche).'],
        };
        if (c.status === 'intact' && c.notes.length === 0) f.notes.unshift('Struktur vollständig.');
        got.push(f);
        if (c.status !== 'corrupt' && c.size >= 512) {
          const skip = Math.ceil((abs + c.size) / 512) * 512;
          if (skip >= pos + len) { next = Math.min(st.end, skip); break; }
          o = skip - pos - 512;
        }
      }
      for (const f of got) { f.id = this.nextId++; this.state.files.push(f); }
      st.lostCands.push(...cands);
      (st.backups ??= []).push(...bks);
      st.pos = next;
      if (got.length) h.found?.(got);
      const el = (Date.now() - t0) / 1000;
      h.progress?.({ phase: 'Tiefensuche', done: st.pos - st.start, total: st.end - st.start, found: this.state.files.filter((f) => f.origin === 'carve').length, errors: st.errors });
      if (el > 0) this.touch();
    }
    st.done = true;
    if (opts.part === null && st.lostCands.length) {
      await this.addLost(await confirmLost(this.src, this.state.parts.filter((x) => x.scheme !== 'lost'), st.lostCands, new Map(st.backups)));
    }
    this.touch();
  }

  touch() { this.state.updated = new Date().toISOString(); }
  toJSON() { return this.state; }
}

export const ORIGIN_NAME: Record<Origin, string> = { ntfs: 'NTFS-MFT', fat: 'FAT-Verzeichnis', exfat: 'exFAT-Verzeichnis', ext: 'ext-Inode', carve: 'Signatursuche' };
export { sub };
