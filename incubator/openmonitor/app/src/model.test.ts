import { describe, expect, it } from 'vitest';
import type { Sample } from './api';
import { formatRate, niceMax, path, toCsv } from './model';

const s = (at: number, temps: number[] | null): Sample => ({
  at_ms: at, cpu: 12.345, cores: [10, 14.7], mem_used: 4 * 2 ** 30, mem_total: 16 * 2 ** 30, swap_used: 0, swap_total: 0,
  disk_read_bps: 1024.4, disk_write_bps: 0, net_rx_bps: 2048, net_tx_bps: 512.6,
  temps: temps ? { state: 'available', value: temps.map((c, i) => ({ label: `t${i}`, celsius: c })) } : { state: 'unavailable', reason: 'none' },
  gpu: { state: 'unavailable', reason: 'x' }, self_cpu: 0.25, self_rss: 1, sample_ms: 1,
});

describe('model', () => {
  it('writes the same CSV as the Rust core', () => {
    const lines = toCsv([s(1000, [41, 55.5]), s(2000, null)]).trim().split('\n');
    expect(lines[1]).toBe('1000,12.3,4294967296,17179869184,0,1024,0,2048,513,55.5,0.25');
    expect(lines[2]).toBe('2000,12.3,4294967296,17179869184,0,1024,0,2048,513,,0.25');
  });
  it('rounds axis maxima up', () => {
    expect(niceMax(0, 1e6)).toBe(1e6);
    expect(niceMax(3.2e6, 1e6)).toBe(5e6);
    expect(niceMax(100, 100)).toBe(100);
  });
  it('draws the newest value at the right edge', () => {
    expect(path([0, 50, 100], 100, 100, 10, 3)).toBe('M0.0,10.0 L50.0,5.0 L100.0,0.0');
    expect(path([20], 100, 100, 10, 3)).toBe('M100.0,8.0');
  });
  it('formats rates with Swiss separators', () => {
    expect(formatRate(1_234_567, 'de-CH')).toBe('1.2 MB/s');
    expect(formatRate(999, 'en-GB')).toBe('999 B/s');
  });
});
