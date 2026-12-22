import { describe, expect, it } from 'vitest';
import { KINDS } from './api';
import type { FsEntry, HistoryEntry, Recovered } from './api';
import { basename, capsToBytes, clampMiB, counts, filterFiles, formatBytes, formatDuration, formatOffset, hexRows, joinPath, newestFirst, percent, shortHash, speed, entryCounts, filterEntries, folderOf, formatStamp, imagingSummary, countIntegrity, dayOf, extCounts, extOf, formatClock, migrateKinds, sizeBand, toggleAll } from './model';

const f = (offset: number, type: Recovered['type'], status: Recovered['status']): Recovered => ({
  offset, length: 10, type, ext: type, status, end: 'footer', sha256: 'ab'.repeat(32), file: `${offset}.${type}`,
});

describe('formatting', () => {
  it('formats binary sizes', () => {
    expect(formatBytes(0, 'en-GB')).toBe('0 B');
    expect(formatBytes(1536, 'en-GB')).toBe('1.5 KiB');
    expect(formatBytes(2 * 1024 ** 3, 'en-GB')).toBe('2.0 GiB');
    expect(formatBytes(150 * 1024 ** 2, 'en-GB')).toBe('150 MiB');
    expect(formatBytes(1536, 'de-CH')).toBe('1.5 KiB');
    expect(formatBytes(null, 'en-GB')).toBe('–');
  });
  it('formats offsets like the recovered file names', () => {
    expect(formatOffset(0x11170)).toBe('0x000000011170');
    expect(formatOffset(4 * 1024 ** 3 + 1)).toBe('0x000100000001');
  });
  it('formats durations', () => {
    expect(formatDuration(3200, 'en-GB')).toBe('3.2 s');
    expect(formatDuration(125_000, 'en-GB')).toBe('2 min 5 s');
    expect(formatDuration(3_720_000, 'en-GB')).toBe('1 h 2 min');
  });
  it('computes speed and percent', () => {
    expect(speed({ scanned: 1000, elapsed_ms: 500 })).toBe(2000);
    expect(speed({ scanned: 1000, elapsed_ms: 0 })).toBe(0);
    expect(percent(5, 10)).toBe(50);
    expect(percent(20, 10)).toBe(100);
    expect(percent(1, 0)).toBe(0);
  });
  it('shortens hashes and paths', () => {
    expect(shortHash('0123456789abcdef')).toBe('0123456789ab');
    expect(basename('/tmp/x/disk.img')).toBe('disk.img');
    expect(basename('C:\\images\\card.dd')).toBe('card.dd');
    expect(joinPath('/out/run', 'a.jpg')).toBe('/out/run/a.jpg');
    expect(joinPath('C:\\out\\run', 'a.jpg')).toBe('C:\\out\\run\\a.jpg');
  });
});

describe('hex preview', () => {
  it('splits bytes into rows with absolute addresses and ascii', () => {
    const rows = hexRows('89504e470d0a1a0a0000000d49484452', 0x1000, 8);
    expect(rows).toHaveLength(2);
    expect(rows[0]).toEqual({ addr: '00001000', hex: '89 50 4e 47 0d 0a 1a 0a', ascii: '.PNG....' });
    expect(rows[1].addr).toBe('00001008');
    expect(hexRows('00', 2 ** 36, 8)[0].addr).toBe('1000000000');
    expect(rows[1].ascii).toBe('....IHDR');
  });
  it('pads a short last row', () => {
    const rows = hexRows('4142', 0, 4);
    expect(rows[0].hex).toBe('41 42      ');
    expect(rows[0].ascii).toBe('AB');
  });
});

describe('results', () => {
  const files = [f(1, 'jpeg', 'complete'), f(2, 'png', 'truncated'), f(3, 'jpeg', 'truncated')];
  it('filters by type and status', () => {
    expect(filterFiles(files, 'all', 'all')).toHaveLength(3);
    expect(filterFiles(files, 'jpeg', 'all').map((x) => x.offset)).toEqual([1, 3]);
    expect(filterFiles(files, 'all', 'truncated').map((x) => x.offset)).toEqual([2, 3]);
    expect(filterFiles(files, 'png', 'complete')).toEqual([]);
  });
  it('counts by type and status', () => {
    expect(counts(files)).toEqual({ total: 3, complete: 1, truncated: 2, byType: { jpeg: 2, png: 1 } });
  });
  it('converts max sizes from MiB and drops invalid ones', () => {
    expect(capsToBytes({ jpeg: 2, png: 0, gif: Number.NaN })).toEqual({ jpeg: 2 * 1024 * 1024 });
    expect(clampMiB(0)).toBe(1);
    expect(clampMiB(3.6)).toBe(4);
  });
  it('lists history newest first in the order runs were recorded', () => {
    const h = (id: string, at: number) => ({ id, at }) as HistoryEntry;
    expect(newestFirst([h('a', 1), h('b', 3), h('c', 3)]).map((x) => x.id)).toEqual(['c', 'b', 'a']);
  });
});

describe('imaging summary', () => {
  it('is only ok for a verified image without read errors', () => {
    expect(imagingSummary({ outcome: 'completed', verified: true, bad: [] })).toBe('ok');
    expect(imagingSummary({ outcome: 'completed', verified: true, bad: [{}] })).toBe('warn');
    expect(imagingSummary({ outcome: 'completed', verified: false, bad: [] })).toBe('error');
    expect(imagingSummary({ outcome: 'cancelled', verified: null, bad: [] })).toBe('warn');
    expect(imagingSummary({ outcome: 'failed', verified: null, bad: [] })).toBe('error');
  });
});

describe('file system entries', () => {
  const base = { partition: 1, dir: false, size: 10, created: null, modified: null, accessed: null, local_time: false, layout: 'runs' as const, runs: [], run_offset: 0, cluster_size: 4096, clusters: 1, allocated: 0, overwritten: 'none' as const, confidence: 'high' as const, recoverable: true, notes: [] };
  const list = [
    { ...base, id: 1, name: 'a.txt', path: '/Docs/a.txt' },
    { ...base, id: 2, name: 'Old', path: '/Old', dir: true, confidence: 'low' as const },
    { ...base, id: 3, name: 'b.jpg', path: null, overwritten: 'full' as const, confidence: 'low' as const },
    { ...base, id: 4, name: 'c.txt', path: '/c.txt', confidence: 'medium' as const },
    { ...base, id: 5, name: 'live.txt', path: '/live.txt', live: true },
  ];
  const all = { query: '', confidence: 'all' as const, overwrite: 'all' as const, folders: false };
  it('filters by text, confidence, overwrite state and folders', () => {
    expect(filterEntries(list, all).map((e) => e.id)).toEqual([1, 3, 4]);
    expect(filterEntries(list, { ...all, folders: true }).map((e) => e.id)).toEqual([1, 2, 3, 4]);
    expect(filterEntries(list, { ...all, query: 'DOCS' }).map((e) => e.id)).toEqual([1]);
    expect(filterEntries(list, { ...all, query: 'b.j' }).map((e) => e.id)).toEqual([3]);
    expect(filterEntries(list, { ...all, confidence: 'low' }).map((e) => e.id)).toEqual([3]);
    expect(filterEntries(list, { ...all, overwrite: 'none' }).map((e) => e.id)).toEqual([1, 4]);
    expect(filterEntries(list, { ...all, live: true }).map((e) => e.id)).toEqual([1, 3, 4, 5]);
  });
  it('counts, folders and time stamps', () => {
    expect(entryCounts(list)).toEqual({ files: 3, high: 1, medium: 1, low: 1, overwritten: 1, live: 1 });
    expect(folderOf(list[0])).toBe('/Docs');
    expect(folderOf(list[3])).toBe('/');
    expect(folderOf(list[2])).toBe('?');
    expect(formatStamp(1796826645, true, 'de-CH')).toBe('09.12.2026, 14:30:45');
    expect(formatStamp(1796826645, true, 'en-GB')).toBe('09/12/2026, 14:30:45');
    expect(formatStamp(1796826645, false, 'de-CH', false)).toMatch(/^09\.12\.2026, \d\d:30$/);
    expect(formatStamp(null, false, 'de-CH')).toBe('–');
  });
});

describe('choosing what to recover', () => {
  const list = [
    { ...f(1, 'jpeg', 'complete'), length: 50_000, integrity: 'structure_valid' as const },
    { ...f(2, 'png', 'complete'), length: 500_000, integrity: 'verified' as const },
    { ...f(3, 'mp4', 'truncated'), length: 90 * 1024 ** 2, integrity: 'partial' as const },
  ];
  it('filters by size and integrity', () => {
    expect(list.map((x) => sizeBand(x.length))).toEqual(['tiny', 'small', 'large']);
    expect(sizeBand(1024 * 1024)).toBe('medium');
    expect(filterFiles(list, 'all', 'all', 'large').map((x) => x.offset)).toEqual([3]);
    expect(filterFiles(list, 'all', 'all', 'all', 'verified').map((x) => x.offset)).toEqual([2]);
    expect(filterFiles(list, 'jpeg', 'all', 'small')).toEqual([]);
    expect(countIntegrity(list)).toEqual({ structure_valid: 1, verified: 1, partial: 1 });
  });
  it('keeps earlier ticks when a filtered list is ticked', () => {
    const a = toggleAll(new Set([1]), [2, 3], true);
    expect([...a]).toEqual([1, 2, 3]);
    expect([...toggleAll(a, [2], false)]).toEqual([1, 3]);
  });
  it('filters entries by extension, size, integrity and day', () => {
    const e = (id: number, name: string, modified: number | null, dir = false) => ({
      id, name, path: `/${name}`, dir, size: id * 60_000, modified, local_time: true, confidence: 'high', overwritten: 'none', integrity: id === 2 ? 'partial' : 'unverified',
    }) as FsEntry;
    const all = [e(1, 'a.TXT', 1796826645), e(2, 'b.jpg', 1796740245), e(3, 'c', null), e(4, 'd.txt', 1796740245, true)];
    const base = { query: '', confidence: 'all' as const, overwrite: 'all' as const, folders: true };
    const ids = (x: object) => filterEntries(all, { ...base, ...x }).map((y) => y.id);
    expect(ids({ type: 'txt' })).toEqual([1]);
    expect(ids({ type: '' })).toEqual([3]);
    expect(ids({ type: 'all' })).toEqual([1, 2, 3, 4]);
    expect(ids({ size: 'small' })).toEqual([2, 3]);
    expect(ids({ integrity: 'partial' })).toEqual([2]);
    expect(dayOf(1796826645, true)).toBe('2026-12-09');
    expect(ids({ from: '2026-12-09' })).toEqual([1]);
    expect(ids({ from: '2026-12-08', to: '2026-12-08' })).toEqual([2, 4]);
    expect(extCounts(all)).toEqual([['', 1], ['jpg', 1], ['txt', 1]]);
    expect([extOf('x.tar.GZ'), extOf('.bashrc'), extOf('a.b c')]).toEqual(['gz', '', '']);
  });
  it('keeps a saved choice of file types from an earlier version', () => {
    const first = KINDS.slice(0, 7);
    expect(migrateKinds(null, null)).toEqual(KINDS);
    expect(migrateKinds(first, null)).toEqual(KINDS);
    expect(migrateKinds(['jpeg'], null)).toEqual(['jpeg']);
    expect(migrateKinds(['zip'], null)).toEqual(['zip', 'docx', 'xlsx', 'pptx', 'odt', 'epub']);
    expect(migrateKinds(['zip'], KINDS)).toEqual(['zip']);
  });
  it('formats a playing time', () => {
    expect([formatClock(12_500), formatClock(65_000), formatClock(3_725_000)]).toEqual(['0:13', '1:05', '1:02:05']);
  });
});
