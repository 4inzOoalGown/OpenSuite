import { describe, expect, it } from 'vitest';
import type { CompareRow, Health, SnapshotRow } from './api';
import { filterRows, formatAgo, formatDays, groupByFolder, healthState, predecessor, validWarnDays } from './model';

const DAY = 86_400_000;
const NOW = 100 * DAY;
const health = (days: number | null, warn: number | null, verify: Health['verify'] = null): Health => ({
  id: 'a', name: 'Docs', warn_days: warn, backup: days === null ? null : { at: NOW - days * DAY, outcome: 'completed' }, verify,
});
const verify = (outcome: 'completed' | 'damaged' | 'failed') => ({ at: NOW, outcome, scope: 'full' as const, snapshots: 1 });

describe('backup health', () => {
  it('warns only when the last success is older than the limit', () => {
    expect(healthState(health(7, 7), NOW)).toEqual({ tone: 'ok', old: false });
    expect(healthState(health(7.01, 7), NOW)).toEqual({ tone: 'warn', old: true });
    expect(healthState(health(400, null), NOW)).toEqual({ tone: 'ok', old: false });
    expect(healthState(health(null, 7), NOW)).toEqual({ tone: 'warn', old: true });
    expect(healthState(health(null, null), NOW)).toEqual({ tone: 'none', old: false });
    expect(healthState(health(-1, 7), NOW).old).toBe(false);
  });

  it('shows a damaged or failed verification', () => {
    expect(healthState(health(1, 7, verify('completed')), NOW).tone).toBe('ok');
    expect(healthState(health(1, null, verify('damaged')), NOW).tone).toBe('error');
    expect(healthState(health(1, 7, verify('failed')), NOW).tone).toBe('warn');
  });

  it('formats ages and limits', () => {
    expect(formatAgo(59_000, 'de-CH')).toBeNull();
    expect(formatAgo(-5000, 'de-CH')).toBeNull();
    expect(formatAgo(60_000, 'de-CH')).toBe('vor 1 Minute');
    expect(formatAgo(2.5 * 3_600_000, 'en-GB')).toBe('2 hours ago');
    expect(formatAgo(3 * DAY + 1, 'de-CH')).toBe('vor 3 Tagen');
    expect(formatDays(7, 'de-CH')).toBe('7 Tage');
    expect(formatDays(1, 'en-GB')).toBe('1 day');
    expect([null, 1, 3650].every(validWarnDays)).toBe(true);
    expect([0, 1.5, 3651, NaN].some(validWarnDays)).toBe(false);
  });
});

describe('comparison', () => {
  const s = (id: string, time: number, profile: string | null, source = '/s', host = 'pc') => ({ id, time, profile, source, host, error: null }) as SnapshotRow;

  it('finds the previous snapshot of the same profile', () => {
    const xs = [s('a', 1, 'P'), s('q', 2, 'Q'), s('b', 3, 'P'), s('c', 4, null), s('d', 5, null, '/t'), s('e', 6, null), s('f', 7, 'P', '/s', 'other'), { ...s('x', 2.5, 'P'), error: 'damaged' }];
    expect(predecessor(xs, 'b')?.id).toBe('a');
    expect(predecessor(xs, 'e')?.id).toBe('c');
    for (const id of ['a', 'q', 'd', 'f', 'zzz']) expect(predecessor(xs, id)).toBeNull();
  });

  const row = (change: CompareRow['change'], path: string, from?: string): CompareRow => ({ change, path, from, old: null, new: null });
  const rows = [row('added', 'docs/Ünï.txt'), row('renamed', 'new/b', 'Old/b'), row('removed', 'c'), row('changed', 'docs/d')];

  it('filters by kind and text, including the previous path', () => {
    expect(filterRows(rows, 'all', '').length).toBe(4);
    expect(filterRows(rows, 'removed', '').map((r) => r.path)).toEqual(['c']);
    expect(filterRows(rows, 'all', ' ünÏ ').map((r) => r.path)).toEqual(['docs/Ünï.txt']);
    expect(filterRows(rows, 'all', 'old/').map((r) => r.path)).toEqual(['new/b']);
    expect(filterRows(rows, 'added', 'old/')).toEqual([]);
  });

  it('groups by folder', () => {
    expect(groupByFolder(rows).map((g) => [g.folder, g.rows.length])).toEqual([['', 1], ['docs', 2], ['new', 1]]);
  });
});
