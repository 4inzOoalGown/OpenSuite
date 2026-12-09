import type { Sample } from './api';

export const CSV_HEADER = 'time_ms,cpu_percent,mem_used_bytes,mem_total_bytes,swap_used_bytes,disk_read_bytes_per_s,disk_write_bytes_per_s,net_rx_bytes_per_s,net_tx_bytes_per_s,temp_max_c,openmonitor_cpu_percent';

export function maxTemp(s: Sample): number | null {
  return s.temps.state === 'available' && s.temps.value.length ? Math.max(...s.temps.value.map((t) => t.celsius)) : null;
}

export function toCsv(samples: Sample[]): string {
  const rows = samples.map((s) => {
    const t = maxTemp(s);
    return [s.at_ms, s.cpu.toFixed(1), s.mem_used, s.mem_total, s.swap_used, s.disk_read_bps.toFixed(0), s.disk_write_bps.toFixed(0), s.net_rx_bps.toFixed(0), s.net_tx_bps.toFixed(0), t === null ? '' : String(t), s.self_cpu.toFixed(2)].join(',');
  });
  return [CSV_HEADER, ...rows].join('\n') + '\n';
}

export function niceMax(v: number, floor: number): number {
  const m = Math.max(v, floor);
  const p = 10 ** Math.floor(Math.log10(m));
  for (const f of [1, 2, 2.5, 5, 10]) if (f * p >= m) return f * p;
  return 10 * p;
}

export function path(values: number[], max: number, w: number, h: number, slots: number): string {
  if (!values.length) return '';
  const dx = w / Math.max(1, slots - 1);
  const x0 = w - (values.length - 1) * dx;
  return values.map((v, i) => `${i ? 'L' : 'M'}${(x0 + i * dx).toFixed(1)},${(h - (Math.min(v, max) / max) * h).toFixed(1)}`).join(' ');
}

export function formatRate(bps: number, locale: string): string {
  const nf = (v: number, d: number) => v.toLocaleString(locale, { minimumFractionDigits: d, maximumFractionDigits: d });
  if (bps < 1000) return `${nf(bps, 0)} B/s`;
  if (bps < 1e6) return `${nf(bps / 1e3, 1)} kB/s`;
  if (bps < 1e9) return `${nf(bps / 1e6, 1)} MB/s`;
  return `${nf(bps / 1e9, 2)} GB/s`;
}

export function formatBytes(b: number, locale: string): string {
  return `${(b / 1e9).toLocaleString(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} GB`;
}

export function formatPct(v: number, locale: string): string {
  return `${v.toLocaleString(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} %`;
}
