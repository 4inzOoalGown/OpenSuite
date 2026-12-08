import type { Analysis, Netlist, Options, Result } from './types.ts';
import type { Res } from './worker.ts';

export class SimClient {
  private w: Worker | null = null;
  private seq = 0;
  private pending = new Map<number, { ok: (r: Res) => void; timer: ReturnType<typeof setTimeout> }>();

  private worker(): Worker {
    if (this.w) return this.w;
    const w = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
    w.onmessage = (ev: MessageEvent<Res>) => {
      const p = this.pending.get(ev.data.id);
      if (!p) return;
      clearTimeout(p.timer); this.pending.delete(ev.data.id); p.ok(ev.data);
    };
    w.onerror = (ev) => { this.failAll('Rechen-Worker abgestürzt: ' + (ev.message || 'unbekannter Fehler')); };
    this.w = w;
    return w;
  }

  private failAll(msg: string) {
    for (const [id, p] of this.pending) { clearTimeout(p.timer); p.ok({ id, ms: 0, res: { ok: false, kind: 'op', error: msg, code: 'worker', diags: [{ level: 'error', code: 'worker', text: msg }] } }); }
    this.pending.clear();
    this.w?.terminate(); this.w = null;
  }

  cancel() { this.failAll('Simulation abgebrochen.'); }

  run(nl: Netlist, an: Analysis, opt?: Partial<Options>, timeoutMs = 60000): Promise<Res> {
    const id = ++this.seq;
    return new Promise((ok) => {
      const timer = setTimeout(() => { this.failAll(`Simulation nach ${Math.round(timeoutMs / 1000)} s abgebrochen (Zeitlimit).`); }, timeoutMs);
      this.pending.set(id, { ok, timer });
      this.worker().postMessage({ id, nl, an, opt });
    });
  }

  dispose() { this.w?.terminate(); this.w = null; }
}

export type { Result };
