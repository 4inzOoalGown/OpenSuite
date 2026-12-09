import { describe, expect, it } from 'vitest';
import type { Child, SnapshotRow } from './api';
import { crumbs, dedupRatio, formatBytes, formatCount, formatDuration, formatTime, isCovered, joinPath, num, parentOf, parseRules, partly, percent, selectionTotals, sortChildren, speed, toggleSelection } from './model';

describe('formats', () => {
  it('uses Swiss German and British English conventions', () => {
    expect(formatCount(1234567, 'de-CH')).toBe('1’234’567');
    expect(formatCount(1234567, 'en-GB')).toBe('1,234,567');
    expect(num(1234.5, 'de-CH', 2, 2)).toBe('1’234.50');
    expect(num(1234.5, 'en-GB', 2, 2)).toBe('1,234.50');
    expect(formatBytes(1234.5 * 1024 * 1024, 'de-CH')).toBe('1.21 GiB');
    expect(formatBytes(512 * 1024 * 1024, 'de-CH')).toBe('512 MiB');
    expect(formatBytes(1.5 * 1024 ** 3, 'en-GB')).toBe('1.50 GiB');
    expect(formatBytes(0, 'en-GB')).toBe('0 B');
    expect(formatDuration(850, 'en-GB')).toBe('850 ms');
    expect(formatDuration(12_340, 'de-CH')).toBe('12.3 s');
    const t = new Date(2026, 11, 3, 14, 5, 9).getTime();
    expect(formatTime(t, 'de-CH')).toBe('03.12.2026 14:05:09');
    expect(formatTime(t, 'en-GB')).toBe('03/12/2026 14:05:09');
  });

  it('computes percent and speed without dividing by zero', () => {
    expect(percent(5, 0)).toBe(0);
    expect(percent(50, 200)).toBe(25);
    expect(percent(300, 200)).toBe(100);
    expect(speed({ bytes_done: 1000, elapsed_ms: 0 })).toBe(0);
    expect(speed({ bytes_done: 2000, elapsed_ms: 1000 })).toBe(2000);
  });
});

describe('rules and paths', () => {
  it('parses exclusion rules, ignoring blanks and comments', () => {
    expect(parseRules('*.tmp\n\n  # comment\n node_modules/ \n')).toEqual(['*.tmp', 'node_modules/']);
  });

  it('joins and splits snapshot paths', () => {
    expect(joinPath('', 'docs')).toBe('docs');
    expect(joinPath('docs', 'a.txt')).toBe('docs/a.txt');
    expect(parentOf('docs/notes/a.md')).toBe('docs/notes');
    expect(parentOf('docs')).toBe('');
    expect(crumbs('docs/notes').map((c) => c.path)).toEqual(['docs', 'docs/notes']);
  });
});

describe('selection', () => {
  it('covers children of a selected folder and drops redundant entries', () => {
    let s = toggleSelection([], 'docs/a.txt');
    s = toggleSelection(s, 'docs/b.txt');
    s = toggleSelection(s, 'docs');
    expect(s).toEqual(['docs']);
    expect(isCovered('docs/notes/x.md', s)).toBe(true);
    expect(isCovered('docsx/y', s)).toBe(false);
    expect(partly('docs', ['docs/a.txt'])).toBe(true);
    expect(partly('photos', ['docs/a.txt'])).toBe(false);
    expect(toggleSelection(s, 'docs')).toEqual([]);
  });

  it('sums files and bytes of the selection', () => {
    const known = new Map<string, Child>([
      ['docs', { name: 'docs', path: 'docs', type: 'dir', size: 300, files: 3, mtime_ns: 0, changed: false } as Child],
      ['a.bin', { name: 'a.bin', path: 'a.bin', type: 'file', size: 50, files: 1, mtime_ns: 0, changed: false } as Child],
    ]);
    expect(selectionTotals(['docs', 'a.bin'], known)).toEqual({ files: 4, bytes: 350, unknown: 0 });
    expect(selectionTotals(['zzz'], known).unknown).toBe(1);
  });

  it('sorts folders first, then by the chosen key', () => {
    const xs = [
      { name: 'b.txt', type: 'file', size: 1, mtime_ns: 2 },
      { name: 'z', type: 'dir', size: 9, mtime_ns: 1 },
      { name: 'a.txt', type: 'file', size: 5, mtime_ns: 3 },
    ] as Child[];
    expect(sortChildren(xs, 'name', 1).map((c) => c.name)).toEqual(['z', 'a.txt', 'b.txt']);
    expect(sortChildren(xs, 'size', -1).map((c) => c.name)).toEqual(['z', 'a.txt', 'b.txt']);
  });
});

describe('deduplication', () => {
  it('relates the size of all snapshots to the stored size, or is unavailable', () => {
    const snaps = [{ summary: { bytes: 600 } }, { summary: { bytes: 600 } }] as unknown as SnapshotRow[];
    expect(dedupRatio(snaps, 400)).toBe(3);
    expect(dedupRatio([], 400)).toBeNull();
    expect(dedupRatio(snaps, 0)).toBeNull();
  });
});
