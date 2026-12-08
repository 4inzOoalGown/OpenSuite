// OpenFile: Prüfung von Pfaden und Namen
const path = require('path');

const WIN = process.platform === 'win32';
const BAD_CHARS = WIN ? /[<>:"/\\|?*\u0000-\u001f]/ : /[/\u0000]/;
const RESERVED = /^(con|prn|aux|nul|com[0-9¹²³]|lpt[0-9¹²³])(\..*)?$/i;

class FmError extends Error {
  constructor(msg, code) { super(msg); this.code = code || 'FM'; }
}

function str(v, what = 'Wert', max = 32767) {
  if (typeof v !== 'string') throw new FmError(`${what} fehlt`, 'EARG');
  if (v.length > max) throw new FmError(`${what} ist zu lang`, 'EARG');
  if (v.includes('\0')) throw new FmError(`${what} enthält ungültige Zeichen`, 'EARG');
  return v;
}

function absPath(p, what = 'Pfad') {
  str(p, what);
  if (!path.isAbsolute(p)) throw new FmError(`${what} muss vollständig sein: ${p}`, 'EARG');
  let n = path.normalize(p);
  if (n.length > 1 && /[\\/]$/.test(n) && !/^[A-Za-z]:[\\/]$/.test(n) && !/^[\\/]{2}[^\\/]+[\\/][^\\/]+[\\/]?$/.test(n)) n = n.replace(/[\\/]+$/, '');
  return n;
}

function nameError(n) {
  if (typeof n !== 'string' || !n.trim()) return 'Name fehlt';
  if (n.length > 255) return 'Name ist länger als 255 Zeichen';
  if (n === '.' || n === '..') return 'Ungültiger Name';
  if (BAD_CHARS.test(n)) return WIN ? 'Diese Zeichen sind nicht erlaubt: < > : " / \\ | ? *' : 'Schrägstrich ist nicht erlaubt';
  if (WIN && /[. ]$/.test(n)) return 'Name darf nicht mit Punkt oder Leerzeichen enden';
  if (WIN && RESERVED.test(n)) return `„${n}“ ist ein reservierter Windows-Name`;
  return '';
}

function safeName(n) {
  const e = nameError(n);
  if (e) throw new FmError(e, 'ENAME');
  return n;
}

function childOf(dir, name) {
  const d = absPath(dir, 'Ordner');
  const t = path.join(d, safeName(name));
  if (path.dirname(t) !== d) throw new FmError('Ungültiger Pfad', 'ETRAVERSAL');
  return t;
}

const cmp = (a) => (WIN ? a.toLowerCase() : a);
function isInside(parent, child) {
  const rel = path.relative(cmp(parent), cmp(child));
  return rel === '' || (!!rel && !rel.startsWith('..') && !path.isAbsolute(rel));
}

function safeRelJoin(root, rel) {
  const parts = String(rel).replace(/\\/g, '/').split('/').filter((x) => x && x !== '.');
  if (parts.some((x) => x === '..')) throw new FmError(`Unsicherer Pfad im Archiv: ${rel}`, 'ETRAVERSAL');
  const clean = parts.map((x) => (nameError(x) ? x.replace(new RegExp(BAD_CHARS.source, 'g'), '_').replace(/[. ]+$/, '_') : x));
  const t = path.join(root, ...clean);
  if (!isInside(root, t)) throw new FmError(`Unsicherer Pfad im Archiv: ${rel}`, 'ETRAVERSAL');
  return t;
}

function errText(e, p) {
  const c = e && e.code;
  const where = p ? `: ${p}` : '';
  switch (c) {
    case 'ENOENT': return `Nicht gefunden${where}`;
    case 'EACCES': case 'EPERM': return `Keine Berechtigung${where}`;
    case 'EBUSY': return `Gesperrt, ein anderes Programm hat die Datei geöffnet${where}`;
    case 'EEXIST': return `Existiert bereits${where}`;
    case 'ENOTEMPTY': return `Ordner ist nicht leer${where}`;
    case 'ENOSPC': return `Kein Speicherplatz mehr auf dem Ziel${where}`;
    case 'ENAMETOOLONG': return `Pfad ist zu lang${where}`;
    case 'EXDEV': return `Verschieben über Laufwerke nicht direkt möglich${where}`;
    case 'EISDIR': return `Ist ein Ordner${where}`;
    case 'ENOTDIR': return `Ist kein Ordner${where}`;
    case 'EROFS': return `Datenträger ist schreibgeschützt${where}`;
    case 'ETIMEDOUT': case 'ECONNRESET': case 'ENETUNREACH': case 'EHOSTUNREACH': return `Netzwerk unterbrochen${where}`;
    case 'EIO': return `Lese-/Schreibfehler am Datenträger${where}`;
    case 'ELOOP': return `Zu viele Verknüpfungen (Schleife)${where}`;
    default: return (e && e.message) || String(e);
  }
}

function uniqueName(name, exists) {
  if (!exists(name)) return name;
  const ext = path.extname(name), stem = ext && ext !== name ? name.slice(0, -ext.length) : name, x = ext && ext !== name ? ext : '';
  for (let i = 2; i < 100000; i++) { const n = `${stem} (${i})${x}`; if (!exists(n)) return n; }
  throw new FmError('Kein freier Name gefunden');
}

module.exports = { WIN, FmError, str, absPath, nameError, safeName, childOf, isInside, safeRelJoin, errText, uniqueName };
