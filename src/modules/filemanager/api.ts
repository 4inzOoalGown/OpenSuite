// OpenFile: Zugriff auf Dateien (Desktop über IPC, Browser über File System Access API, NAS)
import { desktop, type DavConn } from '../../suite/platform';
import { baseName, joinPath, parentPath, type Entry } from './logic';

export interface OpSnap {
  id: string; kind: string; title: string; status: string; bytes: number; bytesDone: number; files: number; filesDone: number; current: string;
  errors: { path: string; msg: string; src?: string }[]; errorCount: number; conflict: Conflict | null; result: any; started: number; ended: number; dest: string | null; canRetry: boolean; speed?: number;
}
export interface Conflict { src: string; dst: string; srcSize?: number; srcTime?: number; dstSize?: number; dstTime?: number; srcDir?: boolean; dstDir?: boolean; remote?: boolean }
export interface HistItem { n: number; date: string; kind: string; title: string; undo: any; undone: boolean; note?: string; count?: number }
export interface Drive { path: string; name: string; letter: string; kind: string; size: number; free: number; remote: string }
export interface InitInfo { special: { name: string; path: string; icon: string }[]; drives: Drive[]; sep: string; platform: string; home: string; temp: string; archive: { zip: { read: boolean; write: boolean }; '7z': { read: boolean; write: boolean }; tar: { read: boolean; write: boolean }; tool: string }; sftp: boolean; ops: OpSnap[]; dataDir: string }
export interface Props { path: string; name: string; dir: boolean; link: boolean; size: number; mtime: number; ctime: number; atime: number; birth: number; mode: number; target: string | null; targetDir: boolean; broken: boolean; readonly: boolean; hidden: boolean; free?: number; total?: number; nlink: number }
export interface SftpConn { id: string; name: string; host: string; port: number; user: string; key: string }

type Raw = { n: string; d: number; s: number; m: number; c: number; l: number; h: number; x: number; err?: string };
const win = typeof window !== 'undefined' ? (window as any) : {};
export const hasFm = !!win.opensuite?.fm;
const call = <T = any>(method: string, ...args: any[]): Promise<T> => win.opensuite.fm(method, ...args).catch((e: any) => { throw new Error(cleanErr(e)); });
export const cleanErr = (e: any) => String(e?.message || e).replace(/^Error invoking remote method '[^']+': (Error: )?/, '').replace(/^Error: /, '');

type Listener = (m: any) => void;
const listeners = new Set<Listener>();
let wired = false;
export function onEvent(f: Listener) {
  if (!wired && hasFm) { wired = true; win.opensuite.onFm((m: any) => listeners.forEach((l) => l(m))); }
  listeners.add(f);
  return () => { listeners.delete(f); };
}

export const fm = {
  init: () => call<InitInfo>('init'),
  drives: () => call<Drive[]>('drives'),
  props: (p: string) => call<Props>('props', p),
  mkdir: (dir: string, name: string) => call<string>('mkdir', dir, name),
  newFile: (dir: string, name: string) => call<string>('newFile', dir, name),
  rename: (p: string, name: string) => call<string>('rename', p, name),
  renameMany: (pairs: { from: string; to: string }[]) => call<number>('renameMany', pairs),
  read: (p: string, o: { max?: number; offset?: number } = {}) => call<{ data: Uint8Array; size: number; truncated: boolean }>('read', p, o),
  writeText: (p: string, t: string) => call<string>('writeText', p, t),
  thumb: (p: string, size = 160) => call<string | null>('thumb', p, size),
  copy: (src: string[], dest: string, o: { policy?: string; verify?: boolean } = {}) => call<string>('copy', src, dest, o),
  move: (src: string[], dest: string, o: { policy?: string; verify?: boolean } = {}) => call<string>('move', src, dest, o),
  trash: (paths: string[]) => call<string>('trash', paths),
  remove: (paths: string[]) => call<string>('remove', paths, true),
  extract: (file: string, dest: string, o: { entries?: string[]; policy?: string; stripPrefix?: string } = {}) => call<string>('extract', file, dest, o),
  compress: (src: string[], out: string, o: { format?: string; level?: number } = {}) => call<string>('compress', src, out, o),
  opCancel: (id: string) => call('opCancel', id),
  opDecide: (id: string, action: string, all: boolean) => call('opDecide', id, action, all),
  opRetry: (id: string) => call<string>('opRetry', id),
  opClear: () => call('opClear'),
  ops: () => call<OpSnap[]>('ops'),
  history: () => call<HistItem[]>('history'),
  historyClear: () => call('historyClear'),
  undo: (n?: number) => call<{ done: number; errors: string[]; title: string }>('undo', n),
  archiveList: (f: string) => call<{ kind: string; comment: string; entries: { name: string; dir: boolean; link: boolean; size: number; csize: number; mtime: number; encrypted: boolean; methodName: string }[] }>('archiveList', f),
  mediaUrl: (p: string) => call<string>('mediaUrl', p),
  mediaDrop: (u: string) => call<boolean>('mediaDrop', u),
  archiveRead: (f: string, name: string, max?: number) => call<{ data: Uint8Array; truncated: boolean; size: number }>('archiveRead', f, name, max),
  indexList: () => call<{ root: string; built: number; size: number }[]>('indexList'),
  indexRemove: (root: string) => call('indexRemove', root),
  openDefault: (p: string) => call('openDefault', p),
  showInSystem: (p: string) => call('showInSystem', p),
  openWith: (p: string) => call('openWith', p),
  terminalHere: (d: string) => call('terminalHere', d),
  winProperties: (p: string) => call('winProperties', p),
  chooseFolder: (title?: string) => call<string | null>('chooseFolder', title),
  chooseFile: (title?: string) => call<string | null>('chooseFile', title),
  davDownload: (c: DavConn, items: { path: string; name: string; size: number }[], dir: string, o: { policy?: string } = {}) => call<string>('davDownload', c, items, dir, o),
  davUpload: (c: DavConn, dirRel: string, paths: string[], o: { policy?: string } = {}) => call<string>('davUpload', c, dirRel, paths, o),
  sftpList: (c: SftpConn, dir: string) => call<Raw[]>('sftpList', c, dir),
  sftpMkdir: (c: SftpConn, p: string) => call('sftpMkdir', c, p),
  sftpRemove: (c: SftpConn, p: string, dir: boolean) => call('sftpRemove', c, p, dir),
  sftpRename: (c: SftpConn, a: string, b: string) => call('sftpRename', c, a, b),
  sftpDownload: (c: SftpConn, items: { path: string; name: string; size: number }[], dir: string, o: { policy?: string } = {}) => call<string>('sftpDownload', c, items, dir, o),
  sftpUpload: (c: SftpConn, dirRel: string, paths: string[], o: { policy?: string } = {}) => call<string>('sftpUpload', c, dirRel, paths, o),
  diagnose: (c: any) => call<{ step: string; ok: boolean; ms: number; info: string }[]>('diagnose', c),
};

export function runJob<T = any>(job: string, args: any, h: { onProgress?: (p: any) => void; onPartial?: (items: any[]) => void } = {}): { cancel: () => void; done: Promise<T & { ms: number }> } {
  let id = '', cancelled = false, off = () => {}, rejectFn: (e: Error) => void = () => {};
  const done = new Promise<any>((resolve, reject) => {
    rejectFn = reject;
    const early: any[] = [];
    const dispatch = (m: any) => {
      if (m.kind === 'done') { off(); resolve({ ...m.result, ms: m.ms }); }
      else if (m.kind === 'error') { off(); reject(new Error(m.message)); }
      else if (m.kind === 'cancelled') { off(); reject(new Error('Abgebrochen')); }
      else if (m.kind === 'partial') h.onPartial?.(m.items);
      else if (m.kind === 'progress') h.onProgress?.(m);
    };
    off = onEvent((m) => { if (m.type !== 'job') return; if (!id) early.push(m); else if (m.id === id) dispatch(m); });
    call<string>('jobStart', job, args).then((jid) => {
      id = jid;
      if (cancelled) { call('jobCancel', id); off(); reject(new Error('Abgebrochen')); return; }
      for (const m of early.splice(0)) if (m.id === id) dispatch(m);
    }, (e) => { off(); reject(e); });
  });
  return { cancel: () => { if (cancelled) return; cancelled = true; if (id) call('jobCancel', id); off(); rejectFn(new Error('Abgebrochen')); }, done };
}

const toEntry = (dir: string, r: Raw, join = joinPath): Entry => ({ name: r.n, path: join(dir, r.n), dir: !!r.d, size: r.s, mtime: r.m, ctime: r.c, link: !!r.l, hidden: !!r.h, broken: !!r.x, err: r.err });

export interface Lister { cancel: () => void; done: Promise<{ total: number; ms: number }> }
export function listLocal(dir: string, onChunk: (e: Entry[]) => void): Lister {
  let id = '', cancelled = false;
  const t0 = performance.now();
  let off = () => {};
  const done = new Promise<{ total: number; ms: number }>((resolve, reject) => {
    const early: any[] = [];
    const handle = (m: any) => {
      if (m.items) onChunk(m.items.map((r: Raw) => toEntry(dir, r)));
      if (m.done) { off(); if (m.error) reject(new Error(m.error)); else resolve({ total: m.total, ms: performance.now() - t0 }); }
    };
    off = onEvent((m) => { if (m.type !== 'list') return; if (!id) early.push(m); else if (m.id === id) handle(m); });
    call<string>('listStart', dir, { chunk: 2000 }).then((x) => { id = x; if (cancelled) { call('listCancel', id); off(); return; } early.splice(0).filter((m) => m.id === id).forEach(handle); }, (e) => { off(); reject(e); });
  });
  return { cancel: () => { cancelled = true; if (id) call('listCancel', id); off(); }, done };
}

export function parseDavEntries(xml: string, baseUrl: string, dirRel: string): Entry[] {
  const doc = new DOMParser().parseFromString(xml, 'application/xml');
  const basePath = decodeURIComponent(new URL(baseUrl.endsWith('/') ? baseUrl : baseUrl + '/').pathname);
  const out: Entry[] = [];
  const self = dirRel.replace(/^\/+|\/+$/g, '');
  for (const r of Array.from(doc.getElementsByTagNameNS('DAV:', 'response'))) {
    const raw = (r.getElementsByTagNameNS('DAV:', 'href')[0]?.textContent || '').trim();
    const p = /^https?:/i.test(raw) ? new URL(raw).pathname : raw;
    let dec = p;
    try { dec = decodeURIComponent(p); } catch { /* roh */ }
    const rel = (dec.startsWith(basePath) ? dec.slice(basePath.length) : dec).replace(/^\/+|\/+$/g, '');
    if (rel === self) continue;
    const t = (n: string) => r.getElementsByTagNameNS('DAV:', n)[0]?.textContent || '';
    const name = rel.split('/').pop() || t('displayname');
    out.push({ name, path: '/' + rel, dir: r.getElementsByTagNameNS('DAV:', 'collection').length > 0, size: +t('getcontentlength') || 0, mtime: Date.parse(t('getlastmodified')) || 0, hidden: name.startsWith('.') });
  }
  return out;
}

export const remoteJoin = (dir: string, name: string) => (dir.endsWith('/') ? dir : dir + '/') + name;
export const remoteParent = (p: string) => { if (!p || p === '/') return null; const t = p.replace(/\/+$/, ''); const i = t.lastIndexOf('/'); return i <= 0 ? '/' : t.slice(0, i); };

export async function listDav(c: DavConn, dir: string): Promise<Entry[]> {
  const xml = await desktop!.davList(c, dir.replace(/^\/+/, ''));
  return parseDavEntries(xml, c.url, dir);
}
export async function listSftp(c: SftpConn, dir: string): Promise<Entry[]> {
  return (await fm.sftpList(c, dir)).map((r) => toEntry(dir, r, remoteJoin));
}

// Browser: Ordner, die die Seite öffnen darf
export const hasFsAccess = typeof window !== 'undefined' && 'showDirectoryPicker' in window;
const roots = new Map<string, FileSystemDirectoryHandle>();
export const browserRoots = () => [...roots.keys()];

const IDB = 'openfile-ordner';
function idb(): Promise<IDBDatabase> { return new Promise((res, rej) => { const r = indexedDB.open(IDB, 1); r.onupgradeneeded = () => r.result.createObjectStore('h'); r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error); }); }
async function idbAll(): Promise<[string, FileSystemDirectoryHandle][]> {
  const db = await idb();
  return new Promise((res) => { const out: [string, FileSystemDirectoryHandle][] = []; const c = db.transaction('h').objectStore('h').openCursor(); c.onsuccess = () => { const cur = c.result; if (cur) { out.push([String(cur.key), cur.value]); cur.continue(); } else res(out); }; c.onerror = () => res(out); });
}
async function idbPut(k: string, v: FileSystemDirectoryHandle | null) { const db = await idb(); const st = db.transaction('h', 'readwrite').objectStore('h'); if (v) st.put(v, k); else st.delete(k); }

export async function restoreBrowserRoots(): Promise<string[]> {
  try { for (const [k, h] of await idbAll()) roots.set(k, h); } catch { /* ohne Speicher */ }
  return browserRoots();
}
export async function pickBrowserRoot(): Promise<string | null> {
  try {
    const h: FileSystemDirectoryHandle = await (window as any).showDirectoryPicker({ mode: 'readwrite' });
    let k = h.name, i = 2;
    while (roots.has(k) && !(await roots.get(k)!.isSameEntry(h))) k = `${h.name} (${i++})`;
    roots.set(k, h); idbPut(k, h).catch(() => {});
    return '/' + k;
  } catch { return null; }
}
export function forgetBrowserRoot(k: string) { roots.delete(k); idbPut(k, null).catch(() => {}); }

async function ensurePerm(h: FileSystemHandle) {
  const anyH = h as any;
  if ((await anyH.queryPermission?.({ mode: 'readwrite' })) === 'granted') return;
  if ((await anyH.requestPermission?.({ mode: 'readwrite' })) !== 'granted') throw new Error('Zugriff auf den Ordner wurde nicht erlaubt');
}
export async function browserDir(p: string): Promise<FileSystemDirectoryHandle> {
  const parts = p.split('/').filter(Boolean);
  const root = roots.get(parts[0] || '');
  if (!root) throw new Error('Ordner ist nicht mehr freigegeben. Links „Ordner öffnen“ wählen.');
  await ensurePerm(root);
  let h = root;
  for (const n of parts.slice(1)) h = await h.getDirectoryHandle(n);
  return h;
}
export async function browserFile(p: string): Promise<File> {
  const dir = await browserDir(parentPath(p) || '/');
  return (await dir.getFileHandle(baseName(p))).getFile();
}
export async function listBrowser(dir: string, onChunk: (e: Entry[]) => void): Promise<number> {
  const h = await browserDir(dir);
  let batch: Entry[] = [], n = 0;
  for await (const [name, child] of (h as any).entries() as AsyncIterable<[string, FileSystemHandle]>) {
    const p = remoteJoin(dir, name);
    if (child.kind === 'directory') batch.push({ name, path: p, dir: true, size: 0, mtime: 0, hidden: name.startsWith('.') });
    else { try { const f = await (child as FileSystemFileHandle).getFile(); batch.push({ name, path: p, dir: false, size: f.size, mtime: f.lastModified, hidden: name.startsWith('.') }); } catch (e) { batch.push({ name, path: p, dir: false, size: 0, mtime: 0, broken: true, err: cleanErr(e) }); } }
    n++;
    if (batch.length >= 500) { onChunk(batch); batch = []; }
  }
  onChunk(batch);
  return n;
}
export async function* walkBrowser(dir: string, signal?: { aborted: boolean }, skipped?: string[]): AsyncGenerator<Entry & { file?: File }> {
  const stack = [dir];
  while (stack.length) {
    if (signal?.aborted) return;
    const d = stack.pop()!;
    let h: FileSystemDirectoryHandle;
    try { h = await browserDir(d); } catch { skipped?.push(d); continue; }
    for await (const [name, child] of (h as any).entries() as AsyncIterable<[string, FileSystemHandle]>) {
      const p = remoteJoin(d, name);
      if (child.kind === 'directory') { stack.push(p); yield { name, path: p, dir: true, size: 0, mtime: 0 }; }
      else { try { const f = await (child as FileSystemFileHandle).getFile(); yield { name, path: p, dir: false, size: f.size, mtime: f.lastModified, file: f }; } catch { skipped?.push(p); } }
    }
  }
}
export async function browserMkdir(dir: string, name: string) {
  const h = await browserDir(dir);
  try { await h.getDirectoryHandle(name); throw new Error(`„${name}“ gibt es schon`); } catch (e: any) { if (e?.name !== 'NotFoundError' && e?.name !== 'TypeMismatchError') throw e; if (e?.name === 'TypeMismatchError') throw new Error(`„${name}“ gibt es schon`); }
  await h.getDirectoryHandle(name, { create: true });
}
async function browserExists(h: FileSystemDirectoryHandle, name: string) {
  try { await h.getFileHandle(name); return true; } catch { try { await h.getDirectoryHandle(name); return true; } catch { return false; } }
}
export async function browserNewFile(dir: string, name: string) {
  const h = await browserDir(dir);
  if (await browserExists(h, name)) throw new Error(`„${name}“ gibt es schon`);
  await h.getFileHandle(name, { create: true });
}
export async function browserWrite(dir: string, name: string, data: Blob, overwrite = false) {
  const h = await browserDir(dir);
  if (!overwrite && (await browserExists(h, name))) throw new Error(`„${name}“ gibt es schon`);
  const fh = await h.getFileHandle(name, { create: true });
  const w = await (fh as any).createWritable();
  await data.stream().pipeTo(w);
}
export async function browserRename(p: string, name: string) {
  const dir = await browserDir(parentPath(p) || '/');
  if (await browserExists(dir, name)) throw new Error(`„${name}“ gibt es schon`);
  let h: FileSystemHandle;
  try { h = await dir.getFileHandle(baseName(p)); } catch { h = await dir.getDirectoryHandle(baseName(p)); }
  if ('move' in h) { await (h as any).move(name); return; }
  if (h.kind === 'directory') throw new Error('Ordner umbenennen kann dieser Browser nicht. In der Desktop-App geht es.');
  await browserWrite(parentPath(p) || '/', name, await (h as FileSystemFileHandle).getFile());
  await dir.removeEntry(baseName(p));
}
export async function browserRemove(p: string) {
  const dir = await browserDir(parentPath(p) || '/');
  await dir.removeEntry(baseName(p), { recursive: true });
}
export async function browserCopy(src: string, destDir: string, onBytes?: (n: number) => void, signal?: { aborted: boolean }): Promise<number> {
  let isDir = false;
  try { await browserDir(src); isDir = true; } catch { /* Datei */ }
  if (!isDir) { const f = await browserFile(src); await browserWrite(destDir, baseName(src), f); onBytes?.(f.size); return 1; }
  if (destDir === src || destDir.startsWith(src.replace(/\/$/, '') + '/')) throw new Error('Ein Ordner kann nicht in sich selbst kopiert werden');
  const d = await browserDir(destDir);
  if (await browserExists(d, baseName(src))) throw new Error(`„${baseName(src)}“ gibt es im Ziel schon`);
  await d.getDirectoryHandle(baseName(src), { create: true });
  let n = 0;
  const target = remoteJoin(destDir, baseName(src));
  const skipped: string[] = [];
  for await (const e of walkBrowser(src, signal, skipped)) {
    const rel = e.path.slice(src.length + 1);
    const to = remoteJoin(target, rel);
    if (e.dir) await browserMkdir(parentPath(to)!, baseName(to)).catch(() => {});
    else if (e.file) { await browserWrite(parentPath(to)!, baseName(to), e.file); onBytes?.(e.size); n++; }
  }
  if (signal?.aborted) throw new Error('Abgebrochen');
  if (skipped.length) throw new Error(`${skipped.length} nicht lesbar, z. B. ${baseName(skipped[0])}`);
  return n;
}
