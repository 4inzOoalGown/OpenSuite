// OpenFile: Logik ohne Oberfläche (Pfade, Sortieren, Umbenennen, Treemap, Vergleich)

export interface Entry {
  name: string;
  path: string;
  dir: boolean;
  size: number;
  mtime: number;
  ctime?: number;
  link?: boolean;
  hidden?: boolean;
  broken?: boolean;
  err?: string;
  where?: string;
}

export type SortKey = 'name' | 'size' | 'mtime' | 'type';

export function sepOf(p: string): '/' | '\\' { return /^[A-Za-z]:|^\\\\/.test(p) || (p.includes('\\') && !p.includes('/')) ? '\\' : '/'; }

export function joinPath(dir: string, name: string): string {
  const s = sepOf(dir);
  return dir.endsWith(s) ? dir + name : dir + s + name;
}

export function parentPath(p: string): string | null {
  const s = sepOf(p);
  if (s === '\\') {
    if (/^[A-Za-z]:\\?$/.test(p)) return null;
    const unc = p.match(/^(\\\\[^\\]+\\[^\\]+)\\?$/);
    if (unc) return null;
    const t = p.replace(/\\+$/, '');
    const i = t.lastIndexOf('\\');
    if (i < 0) return null;
    const up = t.slice(0, i);
    return /^[A-Za-z]:$/.test(up) ? up + '\\' : up;
  }
  if (p === '/' || !p) return null;
  const t = p.replace(/\/+$/, '');
  const i = t.lastIndexOf('/');
  return i <= 0 ? '/' : t.slice(0, i);
}

export function baseName(p: string): string {
  const t = p.replace(/[\\/]+$/, '');
  const i = Math.max(t.lastIndexOf('/'), t.lastIndexOf('\\'));
  return i < 0 ? t : t.slice(i + 1) || t;
}

export function crumbs(p: string): { label: string; path: string }[] {
  const out: { label: string; path: string }[] = [];
  let cur: string | null = p;
  while (cur) { out.unshift({ label: baseName(cur) || cur, path: cur }); cur = parentPath(cur); }
  return out;
}

export const extOf = (name: string) => { const i = name.lastIndexOf('.'); return i > 0 ? name.slice(i + 1).toLowerCase() : ''; };
export const stemOf = (name: string) => { const i = name.lastIndexOf('.'); return i > 0 ? name.slice(0, i) : name; };

const collator = new Intl.Collator('de', { numeric: true, sensitivity: 'base' });
export function sortEntries(list: Entry[], key: SortKey, desc: boolean, foldersFirst = true): Entry[] {
  const dirOrder = (a: Entry, b: Entry) => (foldersFirst ? Number(b.dir) - Number(a.dir) : 0);
  const k = desc ? -1 : 1;
  const by: Record<SortKey, (a: Entry, b: Entry) => number> = {
    name: (a, b) => collator.compare(a.name, b.name),
    size: (a, b) => a.size - b.size || collator.compare(a.name, b.name),
    mtime: (a, b) => a.mtime - b.mtime || collator.compare(a.name, b.name),
    type: (a, b) => collator.compare(extOf(a.name), extOf(b.name)) || collator.compare(a.name, b.name),
  };
  return [...list].sort((a, b) => dirOrder(a, b) || k * by[key](a, b));
}

export function filterEntries(list: Entry[], q: string, showHidden: boolean): Entry[] {
  const t = q.trim().toLowerCase();
  let re: RegExp | null = null;
  if (/[*?]/.test(t)) re = new RegExp('^' + t.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.') + '$', 'i');
  return list.filter((e) => (showHidden || !e.hidden) && (!t || (re ? re.test(e.name) : e.name.toLowerCase().includes(t))));
}

export function formatSize(b: number): string {
  if (!isFinite(b) || b < 0) return '';
  if (b < 1024) return `${b} B`;
  const u = ['KB', 'MB', 'GB', 'TB', 'PB'];
  let v = b / 1024, i = 0;
  while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${u[i]}`.replace('.', ',');
}

export const formatDate = (ms: number) => (ms ? new Date(ms).toLocaleString('de-CH', { day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit' }) : '');

export type Kind = 'ordner' | 'bild' | 'pdf' | 'text' | 'code' | 'markdown' | 'audio' | 'video' | '3d' | 'archiv' | 'office' | 'cad' | 'datei';
const KINDS: [Kind, string[]][] = [
  ['bild', ['png', 'jpg', 'jpeg', 'jfif', 'gif', 'webp', 'bmp', 'ico', 'avif', 'svg', 'heic', 'heif', 'tif', 'tiff']],
  ['pdf', ['pdf']],
  ['markdown', ['md', 'markdown']],
  ['code', ['js', 'mjs', 'cjs', 'ts', 'tsx', 'jsx', 'json', 'css', 'scss', 'html', 'htm', 'xml', 'py', 'c', 'h', 'cpp', 'hpp', 'cs', 'java', 'go', 'rs', 'rb', 'php', 'sh', 'ps1', 'bat', 'cmd', 'sql', 'yaml', 'yml', 'toml', 'ini', 'cfg', 'conf', 'lua', 'kt', 'swift', 'vue', 'svelte', 'mc']],
  ['text', ['txt', 'log', 'csv', 'tsv', 'nfo', 'srt', 'vtt', 'gitignore', 'env', 'sha256', 'md5', 'sha1', 'sha512']],
  ['audio', ['mp3', 'wav', 'ogg', 'oga', 'flac', 'm4a', 'aac', 'opus', 'weba']],
  ['video', ['mp4', 'webm', 'mkv', 'mov', 'm4v', 'ogv']],
  ['3d', ['stl', 'obj', 'ply', 'glb', 'gltf', 'xyz', 'pts', 'las']],
  ['archiv', ['zip', '7z', 'tar', 'gz', 'tgz', 'bz2', 'xz', 'rar', 'jar']],
  ['office', ['docx', 'doc', 'xlsx', 'xls', 'pptx', 'odt', 'ods']],
  ['cad', ['dxf', 'dwg', 'ifc']],
];
const KIND_MAP = new Map<string, Kind>(KINDS.flatMap(([k, xs]) => xs.map((x) => [x, k] as [string, Kind])));
export function kindOf(e: { name: string; dir: boolean }): Kind { return e.dir ? 'ordner' : KIND_MAP.get(extOf(e.name) || (e.name.startsWith('.') ? e.name.slice(1).toLowerCase() : '')) || (/^(readme|license|makefile|dockerfile)$/i.test(e.name) ? 'text' : 'datei'); }

export const KIND_LABEL: Record<Kind, string> = { ordner: 'Ordner', bild: 'Bild', pdf: 'PDF-Dokument', text: 'Text', code: 'Quelltext', markdown: 'Markdown', audio: 'Audio', video: 'Video', '3d': '3D-Modell', archiv: 'Archiv', office: 'Office-Dokument', cad: 'CAD/BIM', datei: 'Datei' };

export const SUITE_TOOLS: { id: string; title: string; exts: string[] }[] = [
  { id: 'pdf', title: 'Dokumente', exts: ['pdf'] },
  { id: 'convert', title: 'Dateikonverter', exts: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tif', 'tiff', 'heic', 'heif', 'svg', 'mp4', 'mkv', 'webm', 'mov', 'avi', 'mp3', 'wav', 'flac', 'ogg', 'm4a', 'docx', 'md', 'html', 'csv', 'json', 'xlsx', 'yaml', 'xml', 'toml', 'dxf', 'dwg', 'stl', 'obj', 'ply', 'glb', 'pdf'] },
  { id: 'scan', title: '3D-Scanning', exts: ['ply', 'xyz', 'pts', 'las', 'obj', 'stl', 'glb', 'gltf'] },
  { id: 'bim', title: 'IFC-Modelle', exts: ['ifc'] },
  { id: 'cad', title: 'Zeichnen', exts: ['dxf', 'dwg'] },
  { id: 'print', title: '3D-Druck', exts: ['stl', '3mf'] },
  { id: 'speech', title: 'Sprache zu Text', exts: ['mp3', 'wav', 'm4a', 'ogg', 'flac', 'mp4', 'mkv', 'mov', 'webm'] },
  { id: 'knx', title: 'KNX-Studio', exts: ['knxproj'] },
];
export const toolsFor = (name: string) => SUITE_TOOLS.filter((t) => t.exts.includes(extOf(name)));

export interface RenameOpts {
  pattern: string;
  find: string;
  replace: string;
  regex: boolean;
  caseMode: 'keep' | 'lower' | 'upper' | 'title';
  start: number;
  step: number;
  pad: number;
  keepExt: boolean;
}
export const RENAME_DEFAULTS: RenameOpts = { pattern: '[N]', find: '', replace: '', regex: false, caseMode: 'keep', start: 1, step: 1, pad: 0, keepExt: true };

export interface RenameRow { from: string; path: string; to: string; error: string; changed: boolean }

const BAD = /[<>:"/\\|?*\u0000-\u001f]/;
export function nameProblem(n: string): string {
  if (!n.trim()) return 'leer';
  if (n.length > 255) return 'zu lang';
  if (n === '.' || n === '..') return 'ungültig';
  if (BAD.test(n)) return 'ungültige Zeichen';
  if (/[. ]$/.test(n)) return 'endet mit Punkt/Leerzeichen';
  if (/^(con|prn|aux|nul|com\d|lpt\d)(\..*)?$/i.test(n)) return 'reservierter Name';
  return '';
}

const pad2 = (n: number) => String(n).padStart(2, '0');
export function applyPattern(e: { name: string; mtime: number; path: string; dir?: boolean }, i: number, o: RenameOpts): string {
  const isDir = !!e.dir;
  const stem = isDir ? e.name : stemOf(e.name), ext = isDir || stem === e.name ? '' : e.name.slice(stem.length + 1);
  const d = new Date(e.mtime || Date.now());
  const counter = (padTo: number) => String(o.start + i * o.step).padStart(padTo, '0');
  let out = o.pattern.replace(/\[(N|E|C|D|T|P|Y)(?::?(\d+)(?:-(\d+))?)?\]/g, (_m, t: string, a?: string, b?: string) => {
    switch (t) {
      case 'N': return a ? stem.slice(+a - 1, b ? +b : +a) : stem;
      case 'E': return ext;
      case 'C': return counter(a ? +a : o.pad);
      case 'D': return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
      case 'T': return `${pad2(d.getHours())}-${pad2(d.getMinutes())}-${pad2(d.getSeconds())}`;
      case 'Y': return String(d.getFullYear());
      case 'P': return baseName(parentPath(e.path) || '');
      default: return '';
    }
  });
  if (o.find) {
    if (o.regex) out = out.replace(new RegExp(o.find, 'g'), o.replace);
    else out = out.split(o.find).join(o.replace);
  }
  if (o.caseMode === 'lower') out = out.toLowerCase();
  else if (o.caseMode === 'upper') out = out.toUpperCase();
  else if (o.caseMode === 'title') out = out.toLowerCase().replace(/(^|[\s_\-.(])(\p{L})/gu, (_m, s: string, c: string) => s + c.toUpperCase());
  out = out.trim();
  if (o.keepExt && ext && !/\[E\]/.test(o.pattern)) out = `${out}.${ext}`;
  return out;
}

export function planRename(items: { name: string; path: string; mtime: number; dir?: boolean }[], o: RenameOpts, others: string[] = []): RenameRow[] {
  const rows = items.map((e, i) => ({ from: e.name, path: e.path, to: applyPattern(e, i, o), error: '', changed: false }));
  const fold = (s: string) => s.toLowerCase();
  const count = new Map<string, number>();
  for (const r of rows) count.set(fold(r.to), (count.get(fold(r.to)) || 0) + 1);
  const moving = new Set(items.map((e) => fold(e.name)));
  const stay = new Set(others.map(fold).filter((n) => !moving.has(n)));
  for (const r of rows) {
    r.changed = r.to !== r.from;
    r.error = !r.changed ? '' : (/^\./.test(r.to) && !r.from.startsWith('.') ? 'Name fehlt' : nameProblem(r.to)) || ((count.get(fold(r.to)) || 0) > 1 ? 'doppelt' : '') || (r.changed && stay.has(fold(r.to)) ? 'gibt es schon' : '');
  }
  return rows;
}

export interface Rect { x: number; y: number; w: number; h: number }
export function squarify<T extends { size: number }>(items: T[], box: Rect): (Rect & { item: T })[] {
  const list = items.filter((i) => i.size > 0).sort((a, b) => b.size - a.size);
  const total = list.reduce((a, i) => a + i.size, 0);
  const out: (Rect & { item: T })[] = [];
  if (!total || box.w <= 0 || box.h <= 0) return out;
  const scale = (box.w * box.h) / total;
  let rect = { ...box };
  let row: T[] = [];
  const worst = (r: T[], side: number) => {
    const areas = r.map((i) => i.size * scale), s = areas.reduce((a, b) => a + b, 0);
    if (!s) return Infinity;
    return Math.max(...areas.map((a) => Math.max((side * side * a) / (s * s), (s * s) / (side * side * a))));
  };
  const layout = (r: T[]) => {
    const s = r.reduce((a, i) => a + i.size * scale, 0);
    if (rect.w >= rect.h) {
      const w = s / rect.h; let y = rect.y;
      for (const i of r) { const h = (i.size * scale) / w; out.push({ x: rect.x, y, w, h, item: i }); y += h; }
      rect = { x: rect.x + w, y: rect.y, w: rect.w - w, h: rect.h };
    } else {
      const h = s / rect.w; let x = rect.x;
      for (const i of r) { const w = (i.size * scale) / h; out.push({ x, y: rect.y, w, h, item: i }); x += w; }
      rect = { x: rect.x, y: rect.y + h, w: rect.w, h: rect.h - h };
    }
  };
  for (const it of list) {
    const side = Math.min(rect.w, rect.h);
    if (!row.length || worst([...row, it], side) <= worst(row, side)) row.push(it);
    else { layout(row); row = [it]; }
  }
  if (row.length) layout(row);
  return out;
}

export type DiffOp = { t: '=' | '-' | '+'; a?: number; b?: number; text: string };
export function diffLines(a: string[], b: string[], maxD = 3000): DiffOp[] | null {
  let pre = 0, suf = 0;
  while (pre < a.length && pre < b.length && a[pre] === b[pre]) pre++;
  while (suf < a.length - pre && suf < b.length - pre && a[a.length - 1 - suf] === b[b.length - 1 - suf]) suf++;
  const A = a.slice(pre, a.length - suf), B = b.slice(pre, b.length - suf);
  const mid = myers(A, B, maxD);
  if (!mid) return null;
  const ops: DiffOp[] = [];
  for (let i = 0; i < pre; i++) ops.push({ t: '=', a: i, b: i, text: a[i] });
  for (const o of mid) ops.push({ ...o, a: o.a === undefined ? undefined : o.a + pre, b: o.b === undefined ? undefined : o.b + pre });
  for (let i = suf; i > 0; i--) ops.push({ t: '=', a: a.length - i, b: b.length - i, text: a[a.length - i] });
  return ops;
}

function myers(a: string[], b: string[], maxD: number): DiffOp[] | null {
  const n = a.length, m = b.length, max = Math.min(n + m, maxD), off = max + 1;
  const v = new Int32Array(2 * max + 3).fill(-1);
  v[off + 1] = 0;
  const trace: Int32Array[] = [];
  for (let d = 0; d <= max; d++) {
    trace.push(v.slice(off - d - 1, off + d + 2));
    for (let k = -d; k <= d; k += 2) {
      let x = k === -d || (k !== d && v[off + k - 1] < v[off + k + 1]) ? v[off + k + 1] : v[off + k - 1] + 1;
      let y = x - k;
      while (x < n && y < m && a[x] === b[y]) { x++; y++; }
      v[off + k] = x;
      if (x >= n && y >= m) {
        const ops: DiffOp[] = [];
        let cx = n, cy = m;
        for (let dd = d; dd > 0; dd--) {
          const pv = trace[dd], at = (k: number) => pv[k + dd + 1];
          const kk = cx - cy;
          const prevK = kk === -dd || (kk !== dd && at(kk - 1) < at(kk + 1)) ? kk + 1 : kk - 1;
          const px = at(prevK), py = px - prevK;
          while (cx > px && cy > py) { cx--; cy--; ops.push({ t: '=', a: cx, b: cy, text: a[cx] }); }
          if (cx === px) { cy--; ops.push({ t: '+', b: cy, text: b[cy] }); } else { cx--; ops.push({ t: '-', a: cx, text: a[cx] }); }
        }
        while (cx > 0 && cy > 0) { cx--; cy--; ops.push({ t: '=', a: cx, b: cy, text: a[cx] }); }
        return ops.reverse();
      }
    }
  }
  return null;
}

export function looksBinary(u: Uint8Array): boolean {
  if ((u[0] === 0xff && u[1] === 0xfe) || (u[0] === 0xfe && u[1] === 0xff)) return false;
  const n = Math.min(u.length, 8000);
  let odd = 0;
  for (let i = 0; i < n; i++) { const c = u[i]; if (c === 0) return true; if (c < 7 || (c > 14 && c < 32 && c !== 27)) odd++; }
  return n > 0 && odd / n > 0.1;
}

export function decodeText(u: Uint8Array): string {
  if (u[0] === 0xff && u[1] === 0xfe) return new TextDecoder('utf-16le').decode(u.subarray(2));
  if (u[0] === 0xfe && u[1] === 0xff) return new TextDecoder('utf-16be').decode(u.subarray(2));
  const utf8 = new TextDecoder('utf-8', { fatal: true });
  for (let cut = 0; cut < 4 && cut < u.length; cut++) { try { return utf8.decode(cut ? u.subarray(0, u.length - cut) : u); } catch { /* weiter */ } }
  return new TextDecoder('windows-1252').decode(u);
}

export function parseChecksumFile(text: string): { hash: string; name: string; algo: string }[] {
  const out: { hash: string; name: string; algo: string }[] = [];
  const algoOf = (h: string) => ({ 8: 'crc32', 32: 'md5', 40: 'sha1', 64: 'sha256', 128: 'sha512' } as Record<number, string>)[h.length] || '';
  for (const l of text.split(/\r?\n/)) {
    let m = l.match(/^([0-9a-fA-F]{8,128})\s+\*?(.+)$/);
    if (m && algoOf(m[1])) { out.push({ hash: m[1].toLowerCase(), name: m[2].trim(), algo: algoOf(m[1]) }); continue; }
    m = l.match(/^(MD5|SHA1|SHA256|SHA512)\s*\((.+)\)\s*=\s*([0-9a-fA-F]+)$/i);
    if (m) { out.push({ hash: m[3].toLowerCase(), name: m[2], algo: m[1].toLowerCase() }); continue; }
    m = l.match(/^([^;].*?)\s+([0-9a-fA-F]{8})$/);
    if (m) out.push({ hash: m[2].toLowerCase(), name: m[1].trim(), algo: 'crc32' });
  }
  return out;
}

export function fuzzyScore(q: string, text: string): number {
  const a = q.toLowerCase(), t = text.toLowerCase();
  if (!a) return 1;
  if (t.includes(a)) return 100 - t.indexOf(a);
  let i = 0, score = 0, last = -2;
  for (let j = 0; j < t.length && i < a.length; j++) if (t[j] === a[i]) { score += j === last + 1 ? 3 : 1; last = j; i++; }
  return i === a.length ? score : 0;
}
