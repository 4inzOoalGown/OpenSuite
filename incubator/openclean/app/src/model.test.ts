import { describe, expect, it } from 'vitest';
import type { Analysis, Item } from './api';
import { capacity, formatShare, formatSize, MiB, parentPath, parseAmount, recommended, remoteSelection, selectDuplicatesKeepingOldest, selectionInfo, share, sortItems } from './model';

const item = (id: number, category: Item['category'], extra: Partial<Item> = {}): Item => ({
  id, category, path: `/x/${id}`, folder: false, size: id * 10, files: 1, mtime: 100 - id, group: null, location: '/x', documents: 0, ...extra,
});

const a: Analysis = {
  id: 'a', created: 0, options: {} as Analysis['options'], unreadable: 0, protected_skipped: 0, duration_ms: 0, summary: [],
  items: [
    item(1, 'temp', { recommended: true, kind: 'os-temp' }), item(2, 'cache', { recommended: true, kind: 'known-cache' }), item(3, 'temp', { documents: 2 }), item(4, 'large'),
    item(8, 'cache', { kind: 'app-data', recommended: false }),
    item(5, 'duplicate', { group: 1, mtime: 50 }), item(6, 'duplicate', { group: 1, mtime: 10 }), item(7, 'duplicate', { group: 1, mtime: 30 }),
  ],
  groups: [{ id: 1, size: 50, sha256: 'x', items: [5, 6, 7] }],
};

describe('file systems', () => {
  const vol = (c: 'local' | 'network' | 'userspace', fs: string) => ({ fs_type: fs, class: c, read_only: false });
  const b: Analysis = {
    ...a,
    roots: [{ path: '/x', real: '/x', volume: vol('local', 'ext') }, { path: '/net', real: '/net', volume: vol('network', 'nfs') }, { path: '/fuse', real: '/fuse', volume: vol('userspace', 'fuse') }],
    items: [item(1, 'temp'), item(2, 'temp', { location: '/net' }), item(3, 'temp', { location: '/fuse' }), item(4, 'temp', { location: '/gone' })],
  };
  it('asks for a confirmation for every selected item that is not on a local volume', () => {
    expect(remoteSelection(b, new Set([1]))).toEqual({ count: 0, kinds: [] });
    expect(remoteSelection(b, new Set([1, 2, 3, 4]))).toEqual({ count: 3, kinds: ['network (nfs)', 'userspace (fuse)', 'unknown'] });
    expect(remoteSelection(a, new Set([1, 2]))).toEqual({ count: 0, kinds: [] });
  });
});

describe('selection', () => {
  it('selects only what the core marks as recommended', () => {
    expect([...recommended(a)].sort()).toEqual([1, 2]);
  });
  it('never preselects application data or personal files, even if marked', () => {
    const bad: Analysis = { ...a, items: [item(1, 'cache', { kind: 'app-data', recommended: true }), item(2, 'large', { kind: 'user-files', recommended: true }), item(3, 'duplicate', { kind: 'known-cache', recommended: true }), item(4, 'cache', { recommended: true })] };
    expect([...recommended(bad)]).toEqual([]);
  });
  it('keeps the oldest copy of each duplicate group', () => {
    expect([...selectDuplicatesKeepingOldest(a, new Set([6]))].sort()).toEqual([5, 7]);
  });
  it('summarises the selection and reports whole groups', () => {
    const s = selectionInfo(a, new Set([3, 5, 6, 7]));
    expect(s.count).toBe(4);
    expect(s.bytes).toBe(30 + 50 + 60 + 70);
    expect(s.documents).toBe(2);
    expect(s.wholeGroups).toEqual([1]);
    expect(selectionInfo(a, new Set([5, 7])).wholeGroups).toEqual([]);
  });
  it('sorts by size descending', () => {
    expect(sortItems(a.items, 'size', true).map((i) => i.id)).toEqual([8, 7, 6, 5, 4, 3, 2, 1]);
  });
  it('checks the quarantine limit before a move', () => {
    const u = { path: '/q', batches: 1, items: 2, bytes: 600, attention: 0, free: 10_000, limit: 1000, margin: 0 };
    expect(capacity(u, 400)).toEqual({ held: 600, after: 1000, limit: 1000, overLimit: false });
    expect(capacity(u, 401)?.overLimit).toBe(true);
    expect(capacity({ ...u, limit: null }, 1e12)?.overLimit).toBe(false);
    expect(capacity(undefined, 1)).toBeNull();
  });
  it('reads limits typed with a point or a comma', () => {
    expect(parseAmount('', MiB)).toBeNull();
    expect(parseAmount('1,5', MiB)).toBe(1.5 * MiB);
    expect(parseAmount('2', MiB)).toBe(2 * MiB);
    expect(parseAmount('-1', MiB)).toBeUndefined();
    expect(parseAmount('x', MiB)).toBeUndefined();
  });
  it('formats sizes with Swiss grouping', () => {
    expect(formatSize(1536, 'de-CH')).toBe('1.5 KB');
    expect(formatSize(5 * 1024 ** 3, 'en-GB')).toBe('5.00 GB');
  });
});

describe('disk usage', () => {
  it('computes the share of a level', () => {
    expect(share(25, 100)).toBe(0.25);
    expect(share(5, 0)).toBe(0);
    expect(share(300, 100)).toBe(1);
    expect(formatShare(0.256, 'en-GB')).toBe('25.6%');
    expect(formatShare(0.00001, 'en-GB')).toBe('< 0.1%');
    expect(formatShare(0, 'en-GB')).toBe('0.0%');
  });
  it('finds the folder of a path', () => {
    expect(parentPath('/home/a/b.txt')).toBe('/home/a');
    expect(parentPath('/b.txt')).toBe('/');
    expect(parentPath('C:\\Users\\b.txt')).toBe('C:\\Users');
    expect(parentPath('C:\\b.txt')).toBe('C:\\');
  });
});
