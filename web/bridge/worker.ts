// führt App-Befehle in WebAssembly aus, Dateien im Speicher + IndexedDB
import { ConsoleStdout, Directory, File, Inode, OpenFile, PreopenDirectory, WASI, WASIProcExit, wasi } from '@bjorn3/browser_wasi_shim';
import { DATA, IN, OUT, type FileMsg, type Reply, type Request } from './shared';

type Node = File & { dirty?: boolean };

class Handle extends OpenFile {
  private grow(need: number) {
    const f = this.file as Node;
    f.dirty = true;
    const d = f.data;
    if (need <= d.byteLength) return;
    if (d.byteOffset === 0 && d.buffer.byteLength >= need) { f.data = new Uint8Array(d.buffer, 0, need); return; }
    const buf = new Uint8Array(Math.max(need, Math.ceil(d.byteLength * 1.5)));
    buf.set(d);
    f.data = new Uint8Array(buf.buffer, 0, need);
  }
  fd_allocate(offset: bigint, len: bigint) { this.grow(Number(offset + len)); return wasi.ERRNO_SUCCESS; }
  fd_filestat_set_size(size: bigint) {
    const n = Number(size);
    if (n < this.file.data.byteLength) { this.file.data = this.file.data.slice(0, n); (this.file as Node).dirty = true; } else this.grow(n);
    return wasi.ERRNO_SUCCESS;
  }
  fd_pwrite(data: Uint8Array, offset: bigint) {
    const at = Number(offset);
    this.grow(at + data.byteLength);
    this.file.data.set(data, at);
    return { ret: 0, nwritten: data.byteLength };
  }
  fd_write(data: Uint8Array) {
    const r = this.fd_pwrite(data, this.file_pos);
    this.file_pos += BigInt(data.byteLength);
    return r;
  }
}
File.prototype.path_open = function (this: Node, oflags: number, _rights: bigint, flags: number) {
  if (oflags & wasi.OFLAGS_TRUNC) { this.data = new Uint8Array(0); this.dirty = true; }
  const h = new Handle(this);
  if (flags & wasi.FDFLAGS_APPEND) h.fd_seek(0n, wasi.WHENCE_END);
  return { ret: wasi.ERRNO_SUCCESS, fd_obj: h };
};

const app = self.name;
const wasm = WebAssembly.compileStreaming
  ? WebAssembly.compileStreaming(fetch(new URL('./core.wasm', self.location.href))).catch(async () => WebAssembly.compile(await (await fetch(new URL('./core.wasm', self.location.href))).arrayBuffer()))
  : fetch(new URL('./core.wasm', self.location.href)).then((r) => r.arrayBuffer()).then((b) => WebAssembly.compile(b));

const wait = <T>(r: IDBRequest<T>) => new Promise<T>((ok, no) => { r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); });
const idb = new Promise<IDBDatabase>((ok, no) => {
  const r = indexedDB.open(`opensuite-${app}`, 1);
  r.onupgradeneeded = () => { r.result.createObjectStore('files'); r.result.createObjectStore('meta'); };
  r.onsuccess = () => ok(r.result);
  r.onerror = () => no(r.error);
});

const name = (p: string) => p.slice(1);
let data = new Directory(new Map());
const inbox = new Directory(new Map());
let saved = new Map<string, Inode>();
let rev = -1;

function put(root: Directory, path: string, bytes: Uint8Array) {
  const parts = path.split('/');
  let d = root;
  for (const p of parts.slice(0, -1)) {
    let n = d.contents.get(p);
    if (!n) d.contents.set(p, (n = new Directory(new Map())));
    d = n as Directory;
  }
  const f = new File(new Uint8Array(0));
  f.data = bytes;
  d.contents.set(parts[parts.length - 1], f);
  return f;
}
function walk(d: Directory, at = '', out = new Map<string, Node>()) {
  for (const [n, e] of d.contents) {
    if (e instanceof Directory) walk(e, `${at}${n}/`, out);
    else if (e instanceof File) out.set(at + n, e);
  }
  return out;
}

async function load() {
  const db = await idb;
  const tx = db.transaction(['files', 'meta']);
  const [r, keys, vals] = await Promise.all([wait(tx.objectStore('meta').get('rev')), wait(tx.objectStore('files').getAllKeys()), wait(tx.objectStore('files').getAll())]);
  if ((r ?? 0) === rev) return;
  data = new Directory(new Map());
  saved = new Map(keys.map((k, i) => [String(k), put(data, String(k), vals[i])]));
  rev = r ?? 0;
}

async function store() {
  const now = walk(data);
  const changed = [...now].filter(([p, f]) => f.dirty || saved.get(p) !== f);
  const gone = [...saved.keys()].filter((p) => !now.has(p));
  if (!changed.length && !gone.length) return;
  const db = await idb;
  const tx = db.transaction(['files', 'meta'], 'readwrite');
  const done = new Promise<void>((ok, no) => { tx.oncomplete = () => ok(); tx.onabort = tx.onerror = () => no(tx.error); });
  for (const [p, f] of changed) tx.objectStore('files').put(f.data.slice(), p);
  for (const p of gone) tx.objectStore('files').delete(p);
  tx.objectStore('meta').put(rev + 1, 'rev');
  await done;
  rev++;
  for (const [, f] of changed) f.dirty = false;
  saved = now;
}

async function run(cmd: string, args: unknown): Promise<Reply> {
  const outbox = new Directory(new Map());
  const out: Uint8Array[] = [];
  const log: Uint8Array[] = [];
  const root = new PreopenDirectory('/', new Map<string, Inode>([[name(DATA), data], [name(IN), inbox], [name(OUT), outbox], ['tmp', new Directory(new Map())]]));
  const w = new WASI([app], ['TMPDIR=/tmp'], [
    new Handle(new File(new TextEncoder().encode(JSON.stringify({ cmd, args })))),
    new ConsoleStdout((b) => { out.push(b.slice()); }),
    new ConsoleStdout((b) => { log.push(b.slice()); }),
    root,
  ], { debug: false });
  const inst = await WebAssembly.instantiate(await wasm, { wasi_snapshot_preview1: w.wasiImport });
  const text = async (b: Uint8Array[]) => new Blob(b as BlobPart[]).text();
  try {
    const code = w.start(inst as never);
    if (code) throw new Error(`exit ${code}`);
  } catch (e) {
    if (!(e instanceof WASIProcExit && e.code === 0)) throw new Error(`${(e as Error).message} ${await text(log)}`.trim());
  }
  const r = JSON.parse(await text(out));
  if ('err' in r) return { err: r.err };
  const files: FileMsg[] = [...walk(outbox)].map(([p, f]) => ({ name: p, data: f.data.slice() }));
  return { ok: r.ok, files };
}

const fail = (e: unknown) => JSON.stringify({ code: 'storage', msg: String((e as Error)?.message ?? e), message: String((e as Error)?.message ?? e), params: {} });

async function handle(m: Request): Promise<Reply> {
  if (m.kind === 'add') { inbox.contents.clear(); put(inbox, m.file.name, m.file.data); return { ok: `${IN}/${m.file.name}` }; }
  return navigator.locks.request(`opensuite-${app}`, async () => {
    await load();
    if (m.kind === 'read') {
      const f = walk(data).get(m.path.replace(`${DATA}/`, ''));
      return f ? { ok: null, files: [{ name: m.path.split('/').pop()!, data: f.data.slice() }] } : { err: fail(m.path) };
    }
    try {
      const r = await run(m.cmd, m.args);
      await store();
      return r;
    } catch (e) {
      rev = -1;
      throw e;
    }
  });
}

let queue: Promise<unknown> = Promise.resolve();
self.onmessage = (e: MessageEvent<{ id: number; req: Request }>) => {
  const { id, req } = e.data;
  queue = queue.then(async () => {
    const r = await handle(req).catch((x): Reply => ({ err: fail(x) }));
    self.postMessage({ id, r }, { transfer: r.files?.map((f) => f.data.buffer as ArrayBuffer) ?? [] });
  });
};
