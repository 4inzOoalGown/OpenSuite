import { describe, expect, it } from 'vitest';
import type { TopoEdge, TopoNode } from './api';
import { cmp, dayTicks, fmtBps, fmtBytes, fmtDate, fmtDay, fmtDuration, fmtMs, fmtNumber, fmtPct, ipKey, layout, nextSort, niceMax, parsePorts } from './model';

describe('formats', () => {
  it('uses Swiss separators in German', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2, 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2, 2)).toBe('1,234.50');
    expect(fmtMs(0.4321, 'de-CH')).toBe('0.43 ms');
    expect(fmtMs(12.345, 'en-GB')).toBe('12.3 ms');
    expect(fmtMs(1234.4, 'de-CH')).toBe('1’234 ms');
    expect(fmtMs(null, 'en-GB')).toBe('–');
    expect(fmtPct(99.95, 'de-CH')).toBe('100.0 %');
    expect(fmtBytes(1536, 'en-GB')).toBe('1.5 KiB');
    expect(fmtBps(940_000_000, 'de-CH')).toBe('940 Mbit/s');
  });
  it('formats dates as 03.12.2026 in de-CH', () => {
    const d = Date.UTC(2026, 11, 3, 12, 0);
    expect(fmtDate(d, 'de-CH')).toMatch(/^03\.12\.2026/);
    expect(fmtDate(d, 'en-GB')).toMatch(/^03\/12\/2026/);
  });
});

describe('internet log', () => {
  it('formats days and durations', () => {
    expect(fmtDay('2026-12-03', 'de-CH')).toBe('03.12.2026');
    expect(fmtDay('2026-12-03', 'en-GB')).toBe('03/12/2026');
    expect([0, 59_999, 60_000, 90_000, 3_600_000, 90_000_000, 200_000_000].map(fmtDuration)).toEqual(['0 s', '59 s', '1 min', '1 min 30 s', '1 h 0 min', '25 h 0 min', '2 d 7 h']);
  });
  it('places the hour marks inside the day', () => {
    const from = new Date(2026, 11, 3).getTime();
    const v = dayTicks(from, from + 86_400_000);
    expect(v.length).toBe(8);
    expect(v[0]).toBe(from);
    expect(new Date(v[7]).getHours()).toBe(21);
  });
});

describe('inputs and sorting', () => {
  it('parses port lists strictly', () => {
    expect(parsePorts('')).toEqual([]);
    expect(parsePorts(' 22, 443;443 8080')).toEqual([22, 443, 8080]);
    expect(parsePorts('0')).toBeNull();
    expect(parsePorts('65536')).toBeNull();
    expect(parsePorts('22-80')).toBeNull();
  });
  it('sorts IP addresses numerically', () => {
    const ips = ['10.0.0.10', '10.0.0.9', '192.168.1.1', 'fe80::1', '10.0.0.100'];
    expect([...ips].sort((a, b) => cmp(ipKey(a), ipKey(b)))).toEqual(['10.0.0.9', '10.0.0.10', '10.0.0.100', '192.168.1.1', 'fe80::1']);
    expect(cmp(null, 1)).toBe(1);
    expect(nextSort({ key: 'a', dir: 1 }, 'a')).toEqual({ key: 'a', dir: -1 });
    expect(niceMax(7.3)).toBe(10);
    expect(niceMax(0)).toBe(1);
  });
});

describe('topology layout', () => {
  it('places layers left to right without overlap', () => {
    const n = (id: string, layer: number): TopoNode => ({ id, kind: 'hop', roles: ['hop'], label: id, ip: id, up: null, layer });
    const nodes = [n('host', 0), n('if', 1), n('gw', 2), n('a', 3), n('b', 3), n('c', 3)];
    const edges: TopoEdge[] = [{ from: 'host', to: 'if', kind: 'local' }, { from: 'if', to: 'gw', kind: 'route' }, { from: 'gw', to: 'a', kind: 'trace' }, { from: 'gw', to: 'b', kind: 'trace' }, { from: 'gw', to: 'c', kind: 'trace' }];
    const l = layout(nodes, edges);
    const p = new Map(l.nodes.map((x) => [x.id, x]));
    expect(p.get('host')!.x).toBeLessThan(p.get('if')!.x);
    expect(p.get('gw')!.x).toBeLessThan(p.get('a')!.x);
    const ys = ['a', 'b', 'c'].map((k) => p.get(k)!.y).sort((x, y) => x - y);
    expect(ys[1] - ys[0]).toBeGreaterThanOrEqual(40);
    expect(l.width).toBeGreaterThan(p.get('a')!.x);
  });
});
