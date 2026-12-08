// Shared by the sandboxed browser worker and the desktop reader.
export const CHUNK = 1024 * 1024;
const MAX_FILE = 64 * CHUNK;
const ascii = (b, i, s) => i >= 0 && i + s.length <= b.length && [...s].every((c, j) => b[i + j] === c.charCodeAt(0));
const view = (b) => new DataView(b.buffer, b.byteOffset, b.byteLength);
const png = '\x89PNG\r\n\x1a\n';
const crcTable = Array.from({ length: 256 }, (_, i) => {
  for (let bit = 0; bit < 8; bit++) i = i & 1 ? (i >>> 1) ^ 0xedb88320 : i >>> 1;
  return i >>> 0;
});
function crc32(bytes) {
  let crc = 0xffffffff;
  for (const byte of bytes) crc = (crc >>> 8) ^ crcTable[(crc ^ byte) & 255];
  return (crc ^ 0xffffffff) >>> 0;
}

function filesystem(b) {
  const d = view(b);
  if (b.length >= 512 && d.getUint16(510) === 0x55aa && (b[0] === 0xeb || b[0] === 0xe9)) {
    const sector = d.getUint16(11, true);
    if ([512, 1024, 2048, 4096].includes(sector) && b[13]) {
      if (ascii(b, 3, 'NTFS    ') && d.getBigUint64(40, true) > 0n) return 'NTFS';
      if (ascii(b, 82, 'FAT32   ') && d.getUint32(32, true) && d.getUint32(36, true)) return 'FAT32';
    }
    if (ascii(b, 3, 'EXFAT   ') && b[108] >= 9 && b[108] <= 12 &&
      d.getBigUint64(72, true) > 0n && d.getUint32(92, true)) return 'exFAT';
  }
  if (b.length >= 2048 && d.getUint16(1080, true) === 0xef53 && d.getUint32(1028, true) > 0 &&
    d.getUint32(1048, true) <= 6 && d.getUint32(1064, true) > 0) return 'ext (2/3/4)';
  return '';
}

export async function partitions(source) {
  const result = [];
  const head = await source.read(0, Math.min(8192, source.size));
  const wholeFs = filesystem(head);
  if (wholeFs) return [{ offset: 0, size: source.size, type: 'Volume', filesystem: wholeFs }];
  const add = async (first, sectors, sector, type) => {
    const offset = first * sector, size = sectors * sector;
    if (!Number.isSafeInteger(offset + size) || offset < sector || size < sector || offset + size > source.size) return;
    const bytes = await source.read(offset, Math.min(size, 2048));
    result.push({ offset, size, type, filesystem: filesystem(bytes) });
  };
  for (const sector of source.sectorSize ? [source.sectorSize] : [512, 4096]) {
    const gpt = async (lba) => {
      if (lba < 1 || lba >= Math.floor(source.size / sector)) return false;
      const b = await source.read(lba * sector, sector);
      if (!ascii(b, 0, 'EFI PART')) return false;
      const d = view(b), length = d.getUint32(12, true), expected = d.getUint32(16, true);
      if (length < 92 || length > sector || Number(d.getBigUint64(24, true)) !== lba) return false;
      const header = Uint8Array.from(b.subarray(0, length));
      view(header).setUint32(16, 0, true);
      if (crc32(header) !== expected) return false;
      const start = Number(d.getBigUint64(72, true)) * sector;
      const count = d.getUint32(80, true), stride = d.getUint32(84, true);
      if (!Number.isSafeInteger(start) || start < 2 * sector || count < 1 || count > 4096 ||
        stride < 128 || stride > 1024 || start + count * stride > source.size) return false;
      const table = await source.read(start, count * stride);
      if (crc32(table) !== d.getUint32(88, true)) return false;
      const t = view(table);
      for (let i = 0; i < table.length; i += stride) {
        if (!table.subarray(i, i + 16).some(Boolean)) continue;
        const first = Number(t.getBigUint64(i + 32, true)), last = Number(t.getBigUint64(i + 40, true));
        await add(first, last - first + 1, sector, lba === 1 ? 'GPT' : 'GPT (Sicherungskopie)');
      }
      return true;
    };
    if (await gpt(1) || await gpt(Math.floor(source.size / sector) - 1)) return result;
  }
  if (head.length >= 512 && view(head).getUint16(510) === 0x55aa) {
    const d = view(head);
    const sector = source.sectorSize || 512;
    const extended = (type) => [5, 15, 133].includes(type);
    for (let i = 446; i < 510; i += 16) {
      const type = head[i + 4], first = d.getUint32(i + 8, true), count = d.getUint32(i + 12, true);
      if ((head[i] !== 0 && head[i] !== 128) || !type || type === 238) continue;
      if (!extended(type)) {
        await add(first, count, sector, 'MBR');
        continue;
      }
      const seen = new Set();
      let current = first;
      while (first > 0 && current >= first && current < first + count &&
          (current + 1) * sector <= source.size && !seen.has(current) && seen.size < 256) {
        seen.add(current);
        const ebr = await source.read(current * sector, sector);
        const entry = view(ebr);
        if (entry.getUint16(510) !== 0x55aa) break;
        const relative = entry.getUint32(454, true), sectors = entry.getUint32(458, true);
        if (ebr[450] && !extended(ebr[450]) && relative > 0 && current + relative + sectors <= first + count) {
          await add(current + relative, sectors, sector, 'MBR (logisch)');
        }
        if (!extended(ebr[466])) break;
        current = first + entry.getUint32(470, true);
      }
    }
  }
  return result;
}

function identify(b, i) {
  switch (b[i]) {
    case 0xff: if (ascii(b, i, '\xff\xd8\xff')) return 'jpg'; break;
    case 0x89: if (ascii(b, i, png)) return 'png'; break;
    case 0x25: if (ascii(b, i, '%PDF-')) return 'pdf'; break;
    case 0x50: if (ascii(b, i, 'PK\x03\x04')) return 'zip'; break;
    case 0x52: if (ascii(b, i, 'RIFF') && ascii(b, i + 8, 'WAVE')) return 'wav'; break;
    default: break;
  }
  if (b[i + 4] === 0x66 && ascii(b, i + 4, 'ftyp')) return 'mp4';
  return '';
}

function zipEnd(b, d, end) {
  const size = end + 22 + d.getUint16(end + 20, true);
  const start = d.getUint32(end + 16, true), count = d.getUint16(end + 10, true);
  if (size > b.length || !count || d.getUint32(end + 4, true) || count !== d.getUint16(end + 8, true) ||
    start + d.getUint32(end + 12, true) !== end) return null;
  const decoder = new TextDecoder();
  let extension = 'zip', cursor = start;
  for (let k = 0; k < count; k++) {
    if (cursor + 46 > end || !ascii(b, cursor, 'PK\x01\x02')) return null;
    const local = d.getUint32(cursor + 42, true);
    const length = d.getUint16(cursor + 28, true), nameStart = cursor + 46;
    cursor = nameStart + length + d.getUint16(cursor + 30, true) + d.getUint16(cursor + 32, true);
    if (cursor > end || local + 30 > start || !ascii(b, local, 'PK\x03\x04')) return null;
    const payload = local + 30 + d.getUint16(local + 26, true) + d.getUint16(local + 28, true);
    if (payload + d.getUint32(nameStart - 26, true) > start) return null;
    const name = decoder.decode(b.subarray(nameStart, nameStart + length));
    if (name === 'word/document.xml') extension = 'docx';
    if (name === 'xl/workbook.xml') extension = 'xlsx';
  }
  return cursor === end ? { size, extension, integrity: 'bounded' } : null;
}

function measure(b, extension) {
  const d = view(b);
  const found = (size, integrity = 'bounded', dimensions) => ({ size, integrity, dimensions, extension });
  if (extension === 'png') {
    let dims;
    let damaged = false;
    let hasData = false;
    for (let i = 8; i + 12 <= b.length;) {
      const length = d.getUint32(i), end = i + 12 + length;
      if (end > b.length) break;
      if (i === 8) {
        if (length !== 13 || !ascii(b, i + 4, 'IHDR')) return found(0, 'corrupt');
        dims = [d.getUint32(i + 8), d.getUint32(i + 12)];
        damaged = !dims.every(Boolean);
      }
      damaged ||= crc32(b.subarray(i + 4, end - 4)) !== d.getUint32(end - 4);
      hasData ||= ascii(b, i + 4, 'IDAT');
      if (!length && ascii(b, i + 4, 'IEND')) return found(end, damaged || !hasData ? 'corrupt' : 'verified', dims);
      i = end;
    }
    return found(0, damaged ? 'corrupt' : 'partial', dims);
  }
  if (extension === 'wav') {
    const size = b.length >= 12 ? d.getUint32(4, true) + 8 : 0;
    return size >= 44 && size <= b.length ? found(size) : found(0, size < 44 ? 'corrupt' : 'partial');
  }
  if (extension === 'mp4') {
    let hasMedia = false, hasIndex = false, i = 0;
    while (i + 8 <= b.length && ['ftyp', 'moov', 'mdat', 'free', 'wide', 'skip', 'uuid', 'sidx', 'moof', 'mfra', 'meta', 'pdin', 'styp'].some((box) => ascii(b, i + 4, box))) {
      let bytes = d.getUint32(i);
      if (bytes === 1 && i + 16 <= b.length) bytes = Number(d.getBigUint64(i + 8));
      if (bytes < 8 || bytes > b.length - i) return found(0, 'partial');
      hasMedia ||= ascii(b, i + 4, 'mdat');
      hasIndex ||= ascii(b, i + 4, 'moov') || ascii(b, i + 4, 'moof');
      i += bytes;
    }
    return hasMedia && hasIndex ? found(i) : found(0, 'partial');
  }
  if (extension === 'jpg') {
    // Follow segment lengths before the entropy stream so embedded thumbnails are skipped.
    let i = 2, entropy = false, hasScan = false;
    while (i + 1 < b.length) {
      if (entropy && b[i] !== 255) { i++; continue; }
      if (b[i] !== 255) return found(0, 'corrupt');
      const marker = b[i + 1];
      if (marker === 255) { i++; continue; }
      i += 2;
      if (entropy && (marker === 0 || (marker >= 208 && marker <= 215))) continue;
      if (marker === 217) return found(i, hasScan ? 'bounded' : 'corrupt');
      entropy = marker === 218;
      hasScan ||= entropy;
      if (i + 2 > b.length) break;
      const length = d.getUint16(i);
      if (length < 2 || marker === 0 || marker === 216) return found(0, 'corrupt');
      i += length;
    }
    return found(0, 'partial');
  }
  for (let i = 1; i < b.length; i++) {
    if (extension === 'zip' && i + 22 <= b.length && b[i] === 80 && ascii(b, i, 'PK\x05\x06')) {
      const zip = zipEnd(b, d, i);
      if (zip) return zip;
    }
    if (extension === 'pdf' && b[i] === 37 && ascii(b, i, '%%EOF')) {
      let end = i + 5;
      if (b[end] === 13) end++;
      if (b[end] === 10) end++;
      return found(end);
    }
  }
  return found(0, 'partial');
}

export async function scan(source, { cancelled, update, scope, start = scope?.offset ?? 0, deep = true }) {
  const end = scope ? scope.offset + scope.size : source.size;
  const known = scope ? [scope] : await partitions(source);
  const volumes = [];
  let skip = start, hits = 0;
  for (let offset = start; offset < end;) {
    if (cancelled()) return { offset: Math.max(offset, skip), complete: false };
    const length = Math.min(CHUNK, end - offset);
    const bytes = await source.read(offset, Math.min(length + 2048, end - offset));
    for (let i = 0; i < length; i++) {
      const at = offset + i;
      if (at % 512 === 0 && !known.some((p) => at >= p.offset && at < p.offset + p.size) && volumes.length < 512) {
        const fs = filesystem(bytes.subarray(i, i + 2048));
        if (fs) {
          const volume = { offset: at, size: 0, type: 'Volume-Kandidat', filesystem: fs };
          volumes.push(volume);
          update({ volume });
        }
      }
      if (!deep || at < skip) continue;
      const kind = identify(bytes, i);
      if (!kind) continue;
      if (cancelled()) return { offset: at, complete: false };
      let limit = Math.min(128 * 1024, end - at);
      let result;
      for (;;) {
        result = measure(await source.read(at, limit), kind);
        if (result.size || result.integrity === 'corrupt' || limit >= Math.min(MAX_FILE, end - at) || cancelled()) break;
        limit = Math.min(limit * 2, MAX_FILE, end - at);
      }
      if (cancelled()) return { offset: at, complete: false };
      const { size, extension, integrity, dimensions } = result;
      if (!size && !['jpg', 'png', 'pdf'].includes(extension)) continue;
      update({ hit: { offset: at, size, extension, integrity, dimensions, name: `fund-${at.toString(16)}.${extension}` } });
      if (size) skip = at + size;
      if (++hits >= 10000) return { offset: Math.max(at + 1, skip), complete: false };
    }
    offset += length;
    update({ offset });
  }
  return { offset: end, complete: true };
}
