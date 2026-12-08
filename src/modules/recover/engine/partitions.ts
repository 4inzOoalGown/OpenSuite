import { ascii, crc32, eq, u16, u32, u64, utf16 } from './bytes.ts';
import { patched } from './source.ts';
import { checkAbort, type FsType, type Hooks, type Part, type Source } from './types.ts';

export interface FsInfo { fs: FsType; label: string; size: number }

const pow2 = (n: number) => n > 0 && (n & (n - 1)) === 0;

// b: mindestens 2048 Bytes ab Partitionsbeginn
export function detectFs(b: Uint8Array): FsInfo | null {
  if (b.length < 512) return null;
  const oem = ascii(b, 3, 8);
  if (oem === '-FVE-FS-') return { fs: 'bitlocker', label: '', size: 0 };
  if (eq(b, 0, [0x4c, 0x55, 0x4b, 0x53, 0xba, 0xbe])) return { fs: 'luks', label: '', size: 0 };
  if (ascii(b, 3, 4) === 'ReFS') return { fs: 'refs', label: '', size: 0 };
  if (ascii(b, 32, 4) === 'NXSB') return { fs: 'apfs', label: '', size: 0 };
  const sig = b[510] === 0x55 && b[511] === 0xaa;
  if (oem === 'NTFS    ' && sig) {
    const bps = u16(b, 11), spc = b[13];
    if (!pow2(bps) || bps < 256 || !spc) return null;
    return { fs: 'ntfs', label: '', size: (u64(b, 40) + 1) * bps };
  }
  if (oem === 'EXFAT   ') {
    const bps = 1 << b[108];
    if (b[108] < 9 || b[108] > 12) return null;
    return { fs: 'exfat', label: '', size: u64(b, 72) * bps };
  }
  if (sig && (b[0] === 0xeb || b[0] === 0xe9)) {
    const bps = u16(b, 11), spc = b[13], res = u16(b, 14), nf = b[16];
    if ([512, 1024, 2048, 4096].includes(bps) && pow2(spc) && res > 0 && nf >= 1 && nf <= 2) {
      const tot = u16(b, 19) || u32(b, 32), fsz = u16(b, 22) || u32(b, 36);
      if (tot && fsz) {
        const rootSec = Math.ceil((u16(b, 17) * 32) / bps), data = tot - (res + nf * fsz + rootSec), clusters = Math.floor(data / spc);
        if (clusters > 0) {
          const fs: FsType = u16(b, 22) === 0 ? 'fat32' : clusters < 4085 ? 'fat12' : 'fat16';
          const label = ascii(b, fs === 'fat32' ? 71 : 43, 11).trim();
          return { fs, label: label === 'NO NAME' ? '' : label, size: tot * bps };
        }
      }
    }
  }
  if (b.length >= 2048 && u16(b, 1024 + 56) === 0xef53) {
    const s = 1024, lbs = u32(b, s + 24);
    if (lbs <= 6 && u32(b, s + 32) && u32(b, s + 40)) {
      const bs = 1024 << lbs, hi = u32(b, s + 96) & 0x80 ? u32(b, s + 0x150) : 0;
      let label = '';
      for (let i = 0; i < 16 && b[s + 120 + i]; i++) label += String.fromCharCode(b[s + 120 + i]);
      return { fs: 'ext', label, size: (u32(b, s + 4) + hi * 0x100000000) * bs };
    }
  }
  if (b.length >= 1026 && ascii(b, 1024, 2) === 'H+') return { fs: 'hfs', label: '', size: 0 };
  return null;
}

const GPT_TYPES: Record<string, string> = {
  'ebd0a0a2-b9e5-4433-87c0-68b6b72699c7': 'Basisdaten',
  'c12a7328-f81f-11d2-ba4b-00a0c93ec93b': 'EFI-System',
  'e3c9e316-0b5c-4db8-817d-f92df00215ae': 'Microsoft reserviert',
  'de94bba4-06d1-4d40-a16a-bfd50179d6ac': 'Windows-Wiederherstellung',
  '0fc63daf-8483-4772-8e79-3d69d8477de4': 'Linux-Daten',
  '0657fd6d-a4ab-43c4-84e5-0933c84b4f4f': 'Linux-Swap',
  'e6d6d379-f507-44c2-a23c-238f2a3df928': 'Linux LVM',
  '48465300-0000-11aa-aa11-00306543ecac': 'Apple HFS+',
  '7c3457ef-0000-11aa-aa11-00306543ecac': 'Apple APFS',
  '5808c8aa-7e8f-42e0-85d2-e1e90434cfb3': 'LDM-Metadaten',
  'af9b60a0-1431-4f62-bc68-3311714a69ad': 'LDM-Daten',
};
const MBR_TYPES: Record<number, string> = {
  0x01: 'FAT12', 0x04: 'FAT16', 0x06: 'FAT16', 0x07: 'NTFS/exFAT', 0x0b: 'FAT32', 0x0c: 'FAT32 (LBA)', 0x0e: 'FAT16 (LBA)',
  0x27: 'Windows-Wiederherstellung', 0x42: 'Dynamischer Datenträger', 0x82: 'Linux-Swap', 0x83: 'Linux', 0x8e: 'Linux LVM', 0xa5: 'FreeBSD', 0xaf: 'Apple HFS', 0xee: 'GPT-Schutz', 0xef: 'EFI-System',
};
const guid = (b: Uint8Array, o: number) => {
  const h = (i: number, n: number, le: boolean) => { const x = [...b.subarray(o + i, o + i + n)]; return (le ? x.reverse() : x).map((v) => v.toString(16).padStart(2, '0')).join(''); };
  return `${h(0, 4, true)}-${h(4, 2, true)}-${h(6, 2, true)}-${h(8, 2, false)}-${h(10, 6, false)}`;
};

async function readGpt(src: Source, ss: number, at: number): Promise<Part[] | null> {
  const h = await src.read(at, ss);
  if (h.length < 92 || ascii(h, 0, 8) !== 'EFI PART') return null;
  const hs = u32(h, 12);
  if (hs < 92 || hs > ss) return null;
  const c = h.slice(0, hs); c.fill(0, 16, 20);
  if (crc32(c) !== u32(h, 16)) return null;
  const lba = u64(h, 72), n = Math.min(u32(h, 80), 1024), es = u32(h, 84);
  if (es < 128 || es > 4096) return null;
  const t = await src.read(lba * ss, n * es);
  if (crc32(t) !== u32(h, 88)) return null;
  const out: Part[] = [];
  for (let i = 0; i < n; i++) {
    const o = i * es, type = guid(t, o);
    if (type === '00000000-0000-0000-0000-000000000000') continue;
    const first = u64(t, o + 32), last = u64(t, o + 40);
    if (last < first) continue;
    out.push({ index: 0, start: first * ss, size: (last - first + 1) * ss, scheme: 'gpt', type: GPT_TYPES[type] || type, name: utf16(t, o + 56, 36), fs: null, label: '' });
  }
  return out;
}

async function readMbr(src: Source, b: Uint8Array, ss: number): Promise<Part[]> {
  const out: Part[] = [];
  const entry = (s: Uint8Array, i: number) => { const o = 446 + i * 16; return { type: s[o + 4], start: u32(s, o + 8), count: u32(s, o + 12) }; };
  for (let i = 0; i < 4; i++) {
    const e = entry(b, i);
    if (!e.type || !e.count) continue;
    if (e.type === 0x05 || e.type === 0x0f || e.type === 0x85) {
      let next = e.start, guard = 0;
      while (next && guard++ < 128) {
        const s = await src.read(next * ss, 512);
        if (s.length < 512 || s[510] !== 0x55 || s[511] !== 0xaa) break;
        const l = entry(s, 0), n = entry(s, 1);
        if (l.type && l.count) out.push({ index: 0, start: (next + l.start) * ss, size: l.count * ss, scheme: 'mbr', type: `logisch, ${MBR_TYPES[l.type] || '0x' + l.type.toString(16)}`, name: '', fs: null, label: '' });
        next = n.type && n.start ? e.start + n.start : 0;
      }
      continue;
    }
    out.push({ index: 0, start: e.start * ss, size: e.count * ss, scheme: 'mbr', type: MBR_TYPES[e.type] || '0x' + e.type.toString(16), name: '', fs: null, label: '' });
  }
  return out;
}

export async function fsAt(src: Source, start: number) {
  return detectFs(await src.read(start, 4096));
}

export async function readPartitions(src: Source): Promise<{ scheme: 'gpt' | 'mbr' | 'none'; sector: number; parts: Part[] }> {
  const b0 = await src.read(0, 4096);
  let scheme: 'gpt' | 'mbr' | 'none' = 'none', parts: Part[] = [], sector = 512;
  for (const ss of [512, 4096]) {
    const g = (await readGpt(src, ss, ss)) || (src.size > ss * 2 ? await readGpt(src, ss, src.size - ss) : null);
    if (g) { scheme = 'gpt'; parts = g; sector = ss; break; }
  }
  if (scheme === 'none' && b0.length >= 512 && b0[510] === 0x55 && b0[511] === 0xaa && !detectFs(b0)) {
    const m = await readMbr(src, b0, 512);
    if (m.length && m.every((p) => p.start + p.size <= src.size + 512 * 2048)) { scheme = 'mbr'; parts = m.filter((p) => p.type !== 'GPT-Schutz'); }
  }
  if (scheme === 'none') {
    const f = detectFs(b0);
    if (f) parts = [{ index: 0, start: 0, size: f.size ? Math.min(f.size, src.size) : src.size, scheme: 'none', type: 'ganzer Datenträger', name: '', fs: f.fs, label: f.label }];
  }
  for (const p of parts) {
    if (!p.fs) { const f = await fsAt(src, p.start); p.fs = f?.fs || null; p.label = f?.label || ''; }
    if (p.start + p.size > src.size) p.note = 'reicht über das Ende des Datenträgers hinaus';
  }
  parts.sort((a, b) => a.start - b.start).forEach((p, i) => (p.index = i));
  return { scheme, sector, parts };
}

const ENC = new Set(['bitlocker', 'luks', 'refs', 'apfs', 'hfs']);

// Kandidaten prüfen, damit zufällige Daten nicht als Partition gelten
export async function validateFs(src: Source, start: number): Promise<{ fs: FsType; label: string; size: number } | null> {
  const b = await src.read(start, 4096), f = detectFs(b);
  if (!f) return null;
  if (ENC.has(f.fs)) return f;
  try {
    if (f.fs === 'ntfs') {
      const bps = u16(b, 11), spc = b[13] > 0x80 ? 1 << (256 - b[13]) : b[13], mft = u64(b, 48) * bps * spc;
      const r = await src.read(start + mft, 4);
      return ascii(r, 0, 4) === 'FILE' ? f : null;
    }
    if (f.fs === 'exfat') {
      const bps = 1 << b[108], s = await src.read(start, bps * 12);
      if (s.length < bps * 12) return null;
      let sum = 0;
      for (let i = 0; i < bps * 11; i++) { if (i === 106 || i === 107 || i === 112) continue; sum = (((sum & 1) ? 0x80000000 : 0) + (sum >>> 1) + s[i]) >>> 0; }
      return u32(s, bps * 11) === sum ? f : null;
    }
    if (f.fs.startsWith('fat')) {
      const bps = u16(b, 11), fat = await src.read(start + u16(b, 14) * bps, 4);
      return fat[0] === b[21] && fat[1] === 0xff ? f : null;
    }
    if (f.fs === 'ext') return u32(b, 1024 + 40) > 0 && u32(b, 1024) > 0 ? f : null;
  } catch { return null; }
  return f;
}

// Startpunkt einer Partition aus einem gefundenen Bootsektor oder Superblock
export function bootCandidate(b: Uint8Array, o: number, abs: number): number | null {
  if (o + 512 > b.length) return null;
  if (b[o + 510] === 0x55 && b[o + 511] === 0xaa) {
    const oem = ascii(b, o + 3, 8);
    if (oem === 'NTFS    ' || oem === 'EXFAT   ' || oem === '-FVE-FS-') return abs;
    if ((b[o] === 0xeb || b[o] === 0xe9) && u16(b, o + 22) === 0 && ascii(b, o + 82, 5) === 'FAT32') return abs;
    if ((b[o] === 0xeb || b[o] === 0xe9) && (ascii(b, o + 54, 5) === 'FAT16' || ascii(b, o + 54, 5) === 'FAT12')) return abs;
  }
  return null;
}

// NTFS legt am Ende eine Kopie des Bootsektors ab
export function ntfsBackupStart(b: Uint8Array, o: number, abs: number): number | null {
  if (o + 512 > b.length || ascii(b, o + 3, 8) !== 'NTFS    ' || b[o + 510] !== 0x55) return null;
  const s = abs - u64(b, o + 40) * u16(b, o + 11);
  return s >= 0 && s !== abs ? s : null;
}

export function extCandidate(b: Uint8Array, o: number, abs: number): number | null {
  if (o + 1024 > b.length || u16(b, o + 56) !== 0xef53) return null;
  const lbs = u32(b, o + 24);
  if (lbs > 6) return null;
  const bs = 1024 << lbs, grp = u16(b, o + 0x5a), bpg = u32(b, o + 32), first = u32(b, o + 20);
  if (!bpg) return null;
  const s = abs - (grp ? (grp * bpg + first) * bs : 1024);
  return s >= 0 ? s : null;
}

export async function findLost(src: Source, known: Part[], h: Hooks = {}, step = 1 << 20): Promise<Part[]> {
  const cands = new Set<number>(), backups = new Map<number, number>();
  const total = Math.ceil(src.size / step);
  const chunk = 64;
  const c63 = await src.read(63 * 512, 512);
  if (bootCandidate(c63, 0, 63 * 512) !== null) cands.add(63 * 512);
  for (let i = 0; i < total; i += chunk) {
    checkAbort(h.signal);
    for (let k = i; k < Math.min(total, i + chunk); k++) {
      const at = k * step;
      const b = await src.read(at, 4096);
      if (bootCandidate(b, 0, at) !== null) cands.add(at);
      if (b.length >= 2048 && extCandidate(b, 1024, at + 1024) !== null) cands.add(at);
      const end = Math.min(src.size, at + step) - 512, e = await src.read(end, 512);
      const nb = ntfsBackupStart(e, 0, end);
      if (nb !== null) { cands.add(nb); backups.set(nb, end); }
    }
    h.progress?.({ phase: 'Verlorene Partitionen suchen', done: Math.min(total, i + chunk) * step, total: src.size, found: cands.size });
  }
  return confirmLost(src, known, [...cands], backups);
}

export async function confirmLost(src: Source, known: Part[], cands: number[], backups = new Map<number, number>()): Promise<Part[]> {
  const out: Part[] = [];
  for (const at of [...new Set(cands)].sort((a, b) => a - b)) {
    if (known.some((p) => p.start === at)) continue;
    if (known.some((p) => p.fs && !ENC.has(p.fs) && at > p.start && at < p.start + p.size)) continue;
    if (out.some((p) => at >= p.start && at < p.start + p.size)) continue;
    let f = await validateFs(src, at), boot: number | undefined;
    const bk = backups.get(at);
    if (!f && bk !== undefined) { f = await validateFs(patched(src, at, await src.read(bk, 512)), at); if (f) boot = bk; }
    if (!f) continue;
    out.push({ boot, index: 0, start: at, size: f.size ? Math.min(f.size, src.size - at) : src.size - at, scheme: 'lost', type: 'verlorene Partition', name: '', fs: f.fs, label: f.label, note: boot !== undefined ? 'Bootsektor zerstört: die Sicherungskopie am Ende wird verwendet (nur beim Lesen, die Quelle bleibt unverändert).' : f.size && at + f.size > src.size ? 'Ende fehlt (Datenträger oder Abbild zu kurz)' : undefined });
  }
  return out;
}

export const encrypted = (fs: FsType | null) => !!fs && ENC.has(fs) && fs !== 'hfs' && fs !== 'apfs' && fs !== 'refs';
export const unsupported = (fs: FsType | null) => fs === 'refs' || fs === 'apfs' || fs === 'hfs';
export const FS_NAME: Record<string, string> = { ntfs: 'NTFS', fat12: 'FAT12', fat16: 'FAT16', fat32: 'FAT32', exfat: 'exFAT', ext: 'ext2/3/4', bitlocker: 'BitLocker (verschlüsselt)', luks: 'LUKS (verschlüsselt)', refs: 'ReFS', apfs: 'APFS', hfs: 'HFS+', unknown: 'unbekannt' };
