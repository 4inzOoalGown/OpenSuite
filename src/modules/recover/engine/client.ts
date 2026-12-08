import type { DeepState, SourceDesc, State } from './scan.ts';
import type { Found, Part, Progress } from './types.ts';

export interface Summary { parts: Part[]; notes: string[]; deep: DeepState | null; quickDone: number[]; scheme: string; count: number }
export type ReadFn = (handle: string, off: number, len: number) => Promise<Uint8Array>;

export class AbortedError extends Error { constructor(m = 'Abgebrochen.') { super(m); this.name = 'Aborted'; } }

export class RecoverClient {
  private w: Worker;
  private n = 0;
  private wait = new Map<number, [(v: any) => void, (e: Error) => void]>();
  onProgress: (p: Progress) => void = () => {};
  onFound: (f: Found[]) => void = () => {};
  readRemote: ReadFn | null = null;

  constructor() {
    this.w = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
    this.w.onmessage = (e) => {
      const m = e.data;
      if (m.ev === 'progress') return this.onProgress(m.p);
      if (m.ev === 'found') return this.onFound(m.files);
      if (m.ev === 'read') {
        const fn = this.readRemote;
        if (!fn) return this.w.postMessage({ op: 'readReply', rid: m.rid, error: 'Kein Zugriff auf den Datenträger.' });
        fn(m.handle, m.off, m.len).then(
          (b) => this.w.postMessage({ op: 'readReply', rid: m.rid, data: b }, [b.buffer]),
          (err: Error) => this.w.postMessage({ op: 'readReply', rid: m.rid, error: err.message }),
        );
        return;
      }
      const p = this.wait.get(m.id);
      if (!p) return;
      this.wait.delete(m.id);
      m.ok ? p[0](m.result) : p[1](m.aborted ? new AbortedError() : new Error(m.error));
    };
  }

  private call<T>(op: string, args?: unknown): Promise<T> {
    const id = ++this.n;
    return new Promise<T>((res, rej) => { this.wait.set(id, [res, rej]); this.w.postMessage({ id, op, args }); });
  }

  open(a: { blob?: Blob; handle?: string; size: number; desc: SourceDesc; state?: State }) { return this.call<Summary & { files: Found[] }>('open', a); }
  findLost() { return this.call<Summary & { lost: Part[] }>('findLost'); }
  quick(part: number) { return this.call<Summary>('quick', { part }); }
  deep(a: { part: number | null; types: string[]; freeOnly: boolean; resume?: boolean }) { return this.call<Summary>('deep', a); }
  cancel() { this.w.postMessage({ op: 'cancel' }); }
  assess(id: number) { return this.call<Found>('assess', { id }); }
  meta(id: number) { return this.call<[string, string][]>('meta', { id }); }
  read(id: number, off: number, len: number) { return this.call<Uint8Array>('read', { id, off, len }); }
  extract(id: number) { return this.call<{ bytes: Uint8Array; sha256: string }>('extract', { id }); }
  state() { return this.call<State>('state'); }
  files() { return this.call<Found[]>('files'); }
  close() { this.w.terminate(); for (const [, [, rej]] of this.wait) rej(new AbortedError('Beendet.')); this.wait.clear(); }
}
