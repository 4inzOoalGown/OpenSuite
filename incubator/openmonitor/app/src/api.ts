export type Avail<T> = { state: 'available'; value: T } | { state: 'unavailable'; reason: string };

export interface Sample {
  at_ms: number;
  cpu: number;
  cores: number[];
  mem_used: number;
  mem_total: number;
  swap_used: number;
  swap_total: number;
  disk_read_bps: number;
  disk_write_bps: number;
  net_rx_bps: number;
  net_tx_bps: number;
  temps: Avail<{ label: string; celsius: number }[]>;
  gpu: Avail<number>;
  self_cpu: number;
  self_rss: number;
  sample_ms: number;
}

export const isDesktop = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isDesktop()) {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<T>(cmd, args);
  }
  const r = await fetch(`/__bridge/${cmd}`, { method: 'POST', body: JSON.stringify(args) });
  if (!r.ok) throw new Error(`OpenMonitor service not reachable (${r.status})`);
  const j = await r.json();
  if ('err' in j) throw new Error(j.err);
  return j.ok as T;
}

export const api = {
  start: (interval_ms: number) => call<{ interval_ms: number }>('start', { interval_ms }),
  stop: () => call<void>('stop'),
  samples: (since: number) => call<Sample[]>('samples', { since }),
  saveCsv: (content: string) => call<string | null>('save_csv', { content }),
};
