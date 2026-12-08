import { simulate } from './solver.ts';
import type { Analysis, Netlist, Options, Result } from './types.ts';

export type Req = { id: number; nl: Netlist; an: Analysis; opt?: Partial<Options> };
export type Res = { id: number; res: Result; ms: number };

self.onmessage = (ev: MessageEvent<Req>) => {
  const { id, nl, an, opt } = ev.data;
  const t0 = performance.now();
  const res = simulate(nl, an, opt);
  const transfer: ArrayBuffer[] = [];
  if (res.ok && res.kind === 'tran') {
    transfer.push(res.t.buffer as ArrayBuffer);
    for (const v of Object.values(res.nodes)) transfer.push(v.buffer as ArrayBuffer);
    for (const e of Object.values(res.els)) { transfer.push(e.p.buffer as ArrayBuffer); for (const a of e.i) transfer.push(a.buffer as ArrayBuffer); }
  }
  (self as any).postMessage({ id, res, ms: performance.now() - t0 } satisfies Res, transfer);
};
