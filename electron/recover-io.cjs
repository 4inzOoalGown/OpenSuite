// OpenRecover: Lesezugriff auf Datenträger und Abbilder. Öffnet ausschliesslich mit O_RDONLY.
const fs = require('fs');

const DEVICE = {
  win32: /^\\\\\.\\(PhysicalDrive\d{1,3}|[A-Za-z]:)$/,
  linux: /^\/dev\/(sd[a-z]{1,3}\d{0,3}|nvme\d{1,3}n\d{1,3}(p\d{1,3})?|mmcblk\d{1,3}(p\d{1,3})?|vd[a-z]{1,3}\d{0,3}|xvd[a-z]{1,3}\d{0,3}|hd[a-z]\d{0,3})$/,
  darwin: /^\/dev\/r?disk\d{1,3}(s\d{1,3})?$/,
};
const isDevice = (p, platform = process.platform) => typeof p === 'string' && !!DEVICE[platform]?.test(p);
const MAX_READ = 16 << 20;

class Reader {
  constructor(fd, size, sector = 512, readSync = fs.readSync) {
    this.fd = fd;
    this.size = size;
    this.sector = sector;
    this.readSync = readSync;
    this.bad = [];
    this.badCount = 0;
  }
  markBad(off, len) {
    this.badCount += Math.ceil(len / this.sector);
    const l = this.bad[this.bad.length - 1];
    if (l && l[0] + l[1] === off) l[1] += len;
    else if (this.bad.length < 100000) this.bad.push([off, len]);
  }
  raw(buf, off, pos, len) {
    let got = 0;
    while (got < len) {
      const n = this.readSync(this.fd, buf, off + got, len - got, pos + got);
      if (!n) break;
      got += n;
    }
    return got;
  }
  read(off, len) {
    if (!(off >= 0) || !(len >= 0) || len > MAX_READ) throw new Error('Ungültiger Lesebereich.');
    if (off >= this.size) return Buffer.alloc(0);
    len = Math.min(len, this.size - off);
    const s = this.sector, a = Math.floor(off / s) * s, e = Math.min(this.size, Math.ceil((off + len) / s) * s);
    const buf = Buffer.alloc(e - a);
    try {
      this.raw(buf, 0, a, e - a);
    } catch {
      // Sektorweise lesen, unlesbare Sektoren bleiben Nullen
      for (let p = a; p < e; p += s) {
        const n = Math.min(s, e - p);
        try { this.raw(buf, p - a, p, n); } catch { buf.fill(0, p - a, p - a + n); this.markBad(p, n); }
      }
    }
    return buf.subarray(off - a, off - a + len);
  }
  close() { try { fs.closeSync(this.fd); } catch { /* schon zu */ } }
}

function openFd(p) {
  const { O_RDONLY, O_NOATIME } = fs.constants;
  if (O_NOATIME) {
    try { return fs.openSync(p, O_RDONLY | O_NOATIME); } catch (e) { if (e.code !== 'EPERM') throw e; }
  }
  return fs.openSync(p, O_RDONLY);
}

function openReadOnly(p, opts = {}) {
  const fd = openFd(p);
  try {
    let st = null;
    try { st = fs.fstatSync(fd); } catch (e) { if (!(opts.size > 0)) throw e; }
    const file = !!st && st.isFile();
    const size = file ? st.size : opts.size;
    if (!(size > 0)) throw new Error('Grösse des Datenträgers unbekannt.');
    return new Reader(fd, size, file ? 512 : opts.sector || 512);
  } catch (e) { fs.closeSync(fd); throw e; }
}

const errText = (e) => {
  const c = e && e.code;
  if (c === 'EACCES' || c === 'EPERM') return 'Kein Zugriff: für Datenträger sind Administratorrechte nötig.' + (process.platform === 'darwin' ? ' Hilft das nicht: Systemeinstellungen > Datenschutz & Sicherheit > Festplattenvollzugriff für OpenSuite erlauben.' : '');
  if (c === 'ENOENT') return 'Datenträger oder Datei nicht gefunden (abgezogen?).';
  if (c === 'EBUSY') return 'Datenträger ist von einem anderen Programm gesperrt.';
  if (c === 'EIO') return 'Ein-/Ausgabefehler: der Datenträger antwortet nicht zuverlässig.';
  return (e && e.message) || String(e);
};

module.exports = { isDevice, Reader, openReadOnly, errText, MAX_READ };
