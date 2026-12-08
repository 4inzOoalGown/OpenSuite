export const u16 = (b: Uint8Array, o: number) => b[o] | (b[o + 1] << 8);
export const u32 = (b: Uint8Array, o: number) => (b[o] | (b[o + 1] << 8) | (b[o + 2] << 16)) + b[o + 3] * 0x1000000;
export const u48 = (b: Uint8Array, o: number) => u32(b, o) + u16(b, o + 4) * 0x100000000;
export const u64 = (b: Uint8Array, o: number) => u32(b, o) + u32(b, o + 4) * 0x100000000;
export const be16 = (b: Uint8Array, o: number) => (b[o] << 8) | b[o + 1];
export const be32 = (b: Uint8Array, o: number) => b[o] * 0x1000000 + ((b[o + 1] << 16) | (b[o + 2] << 8) | b[o + 3]);
export const be64 = (b: Uint8Array, o: number) => be32(b, o) * 0x100000000 + be32(b, o + 4);

export const ascii = (b: Uint8Array, o: number, n: number) => {
  let s = '';
  for (let i = o; i < o + n && i < b.length; i++) s += String.fromCharCode(b[i]);
  return s;
};
export const utf16 = (b: Uint8Array, o: number, chars: number) => {
  let s = '';
  for (let i = 0; i < chars; i++) {
    const c = u16(b, o + i * 2);
    if (c === 0) break;
    s += String.fromCharCode(c);
  }
  return s;
};
export const latin1 = (b: Uint8Array) => {
  let s = '';
  for (let i = 0; i < b.length; i += 8192) s += String.fromCharCode(...b.subarray(i, i + 8192));
  return s;
};
export const eq = (b: Uint8Array, o: number, sig: ArrayLike<number>) => {
  for (let i = 0; i < sig.length; i++) if (b[o + i] !== sig[i]) return false;
  return true;
};
export const bytes = (s: string) => Uint8Array.from(s, (c) => c.charCodeAt(0));
export const allZero = (b: Uint8Array) => { for (let i = 0; i < b.length; i++) if (b[i]) return false; return true; };
export const concat = (parts: Uint8Array[]) => {
  const n = parts.reduce((a, p) => a + p.length, 0), out = new Uint8Array(n);
  let o = 0;
  for (const p of parts) { out.set(p, o); o += p.length; }
  return out;
};

const CRC = (() => {
  const t = new Int32Array(256);
  for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c; }
  return t;
})();
export function crc32(b: Uint8Array, prev = 0) {
  let c = ~prev;
  for (let i = 0; i < b.length; i++) c = CRC[(c ^ b[i]) & 0xff] ^ (c >>> 8);
  return ~c >>> 0;
}
const CRCB = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) { let c = n << 24; for (let k = 0; k < 8; k++) c = c & 0x80000000 ? (c << 1) ^ 0x04c11db7 : c << 1; t[n] = c >>> 0; }
  return t;
})();
export function crc32be(b: Uint8Array) {
  let c = 0;
  for (let i = 0; i < b.length; i++) c = ((c << 8) ^ CRCB[((c >>> 24) ^ b[i]) & 0xff]) >>> 0;
  return c;
}

// Shannon-Entropie in Bit pro Byte
export function entropy(b: Uint8Array) {
  if (!b.length) return 0;
  const h = new Uint32Array(256);
  for (let i = 0; i < b.length; i++) h[b[i]]++;
  let e = 0;
  for (let i = 0; i < 256; i++) if (h[i]) { const p = h[i] / b.length; e -= p * Math.log2(p); }
  return e;
}

export async function sha256(b: Uint8Array) {
  const d = new Uint8Array(await crypto.subtle.digest('SHA-256', b as BufferSource));
  return [...d].map((x) => x.toString(16).padStart(2, '0')).join('');
}

export async function inflateRaw(b: Uint8Array, limit: number): Promise<Uint8Array> {
  const ds = new DecompressionStream('deflate-raw');
  const w = ds.writable.getWriter();
  w.write(b as BufferSource).catch(() => {});
  w.close().catch(() => {});
  const r = ds.readable.getReader(), parts: Uint8Array[] = [];
  let n = 0;
  for (;;) {
    const { value, done } = await r.read();
    if (done) break;
    parts.push(value); n += value.length;
    if (n > limit) { r.cancel().catch(() => {}); throw new Error('zu gross'); }
  }
  return concat(parts);
}

export const fileTime = (lo: number, hi: number) => {
  const t = hi * 0x100000000 + lo;
  if (!t) return undefined;
  const ms = t / 10000 - 11644473600000;
  return ms > 0 && ms < 4102444800000 ? Math.round(ms) : undefined;
};
export const dosTime = (date: number, time: number) => {
  if (!date) return undefined;
  const d = new Date(Date.UTC(1980 + (date >> 9), ((date >> 5) & 15) - 1, date & 31, time >> 11, (time >> 5) & 63, (time & 31) * 2));
  return isNaN(+d) ? undefined : +d;
};
export const extOf = (name: string) => { const m = name.match(/\.([^./\\]{1,10})$/); return m ? m[1].toLowerCase() : ''; };

export class Bitset {
  bits: Uint8Array;
  n: number;
  constructor(n: number, bits?: Uint8Array) { this.n = n; this.bits = bits || new Uint8Array(Math.ceil(n / 8)); }
  get(i: number) { return i >= 0 && i < this.n ? (this.bits[i >> 3] >> (i & 7)) & 1 : 0; }
  set(i: number) { if (i >= 0 && i < this.n) this.bits[i >> 3] |= 1 << (i & 7); }
}
