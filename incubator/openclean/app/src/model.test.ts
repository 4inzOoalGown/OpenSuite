import { describe, expect, it } from 'vitest';
import type { Analysis, Item } from './api';
import { formatSize, recommended, selectDuplicatesKeepingOldest, selectionInfo, sortItems } from './model';

const item = (id: number, category: Item['category'], extra: Partial<Item> = {}): Item => ({
  id, category, path: `/x/${id}`, folder: false, size: id * 10, files: 1, mtime: 100 - id, group: null, location: '/x', documents: 0, ...extra,
});

const a: Analysis = {
  id: 'a', created: 0, options: {} as Analysis['options'], unreadable: 0, protected_skipped: 0, duration_ms: 0, summary: [],
  items: [
    item(1, 'temp'), item(2, 'cache'), item(3, 'temp', { documents: 2 }), item(4, 'large'),
    item(5, 'duplicate', { group: 1, mtime: 50 }), item(6, 'duplicate', { group: 1, mtime: 10 }), item(7, 'duplicate', { group: 1, mtime: 30 }),
  ],
  groups: [{ id: 1, size: 50, sha256: 'x', items: [5, 6, 7] }],
};

describe('selection', () => {
  it('recommends only temporary and cache items without documents', () => {
    expect([...recommended(a)].sort()).toEqual([1, 2]);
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
    expect(sortItems(a.items, 'size', true).map((i) => i.id)).toEqual([7, 6, 5, 4, 3, 2, 1]);
  });
  it('formats sizes with Swiss grouping', () => {
    expect(formatSize(1536, 'de-CH')).toBe('1.5 KB');
    expect(formatSize(5 * 1024 ** 3, 'en-GB')).toBe('5.00 GB');
  });
});
