/// <reference lib="webworker" />
import { BlobSource } from './source.ts';
import { Session, type SourceDesc, type State } from './scan.ts';
import { readAll } from './source.ts';
import { sha256 } from './bytes.ts';
import type { Found, Source } from './types.ts';

declare const self: DedicatedWorkerGlobalScope;

let session: Session | null = null;
let ctl: AbortController | null = null;
let rid = 0;
const pending = new Map<number, [(b: Uint8Array) => void, (e: Error) => void]>();

// Lesezugriffe auf Datenträger laufen über das Hauptfenster (IPC)
class RemoteSource implements Source {
  size: number;
  handle: string;
  constructor(handle: string, size: number) { this.handle = handle; this.size = size; }
  read(off: number, len: number) {
    if (off >= this.size || len <= 0) return Promise.resolve(new Uint8Array(0));
    const id = ++rid;
    return new Promise<Uint8Array>((res, rej) => {
      pending.set(id, [res, rej]);
      self.postMessage({ ev: 'read', rid: id, handle: this.handle, off, len: Math.min(len, this.size - off) });
    });
  }
}

const file = (id: number): Found => {
  const f = session?.state.files.find((x) => x.id === id);
  if (!f) throw new Error('Datei nicht in der Sitzung.');
  return f;
};

const hooks = () => {
  ctl = new AbortController();
  let last = 0;
  return {
    signal: ctl.signal,
    progress: (p: unknown) => { const t = Date.now(); if (t - last > 150) { last = t; self.postMessage({ ev: 'progress', p }); } },
    found: (files: Found[]) => self.postMessage({ ev: 'found', files }),
  };
};

const summary = () => ({ parts: session!.state.parts, notes: session!.state.notes, deep: session!.state.deep, quickDone: session!.state.quickDone, scheme: session!.state.scheme, count: session!.state.files.length });

const ops: Record<string, (a: any) => Promise<unknown>> = {
  async open(a: { blob?: Blob; handle?: string; size: number; desc: SourceDesc; state?: State }) {
    const src: Source = a.blob ? new BlobSource(a.blob) : new RemoteSource(a.handle!, a.size);
    session = a.state ? await Session.restore(src, a.state) : await Session.create(src, a.desc);
    if (!a.state) await session.analyze();
    return { ...summary(), files: a.state ? session.state.files : [] };
  },
  async findLost() { const r = await session!.findLost(hooks()); return { lost: r, ...summary() }; },
  async quick(a: { part: number }) { await session!.quick(a.part, hooks()); return summary(); },
  async deep(a: { part: number | null; types: string[]; freeOnly: boolean; resume?: boolean }) { await session!.deep(a, hooks()); return summary(); },
  async assess(a: { id: number }) { return session!.assess(file(a.id)); },
  async meta(a: { id: number }) { return session!.meta(file(a.id)); },
  async read(a: { id: number; off: number; len: number }) { return session!.fileSource(file(a.id)).read(a.off, a.len); },
  async extract(a: { id: number }) {
    const f = file(a.id), b = await readAll(session!.fileSource(f));
    return { bytes: b, sha256: await sha256(b) };
  },
  async state() { session!.touch(); return session!.toJSON(); },
  async files() { return session!.state.files; },
};

self.onmessage = async (e: MessageEvent) => {
  const m = e.data;
  if (m.op === 'readReply') {
    const p = pending.get(m.rid);
    pending.delete(m.rid);
    if (p) m.error ? p[1](new Error(m.error)) : p[0](new Uint8Array(m.data));
    return;
  }
  if (m.op === 'cancel') { ctl?.abort(); return; }
  try {
    const r = await ops[m.op](m.args || {});
    self.postMessage({ id: m.id, ok: true, result: r });
  } catch (err) {
    const x = err as Error;
    self.postMessage({ id: m.id, ok: false, error: x.message, aborted: x.name === 'Aborted' });
  }
};
