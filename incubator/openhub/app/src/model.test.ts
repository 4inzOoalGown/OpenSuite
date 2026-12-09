import { describe, expect, it } from 'vitest';
import type { AppView, ReleaseView } from './api';
import { appState, categoryOrder, counts, daysUntil, filterApps, formatDate, formatSize, matches } from './model';

const rel = (version: string, available = true, channel: 'stable' | 'experimental' = 'stable'): ReleaseView => ({
  version, channel, published: '2026-12-01T00:00:00Z', notes: '', size: 1, kind: 'zip', sha256: 'a'.repeat(64), available,
});

const app = (over: Partial<AppView>): AppView => ({
  id: 'opensearch', name: 'OpenSearch', category: 'system', summary: 'Local file search', homepage: '', license: 'Apache-2.0',
  latest: rel('0.3.0'), installed: null, update: false, can_rollback: false, can_launch: false, releases: [rel('0.3.0')], ...over,
});

const installed = (version: string) => ({ version, channel: 'stable' as const, installed_at: '2026-12-01T00:00:00Z', entry: null, previous: [], artifacts: {} });

describe('appState', () => {
  it('distinguishes all states', () => {
    expect(appState(app({}))).toBe('available');
    expect(appState(app({ installed: installed('0.3.0') }))).toBe('installed');
    expect(appState(app({ installed: installed('0.2.0'), update: true }))).toBe('update');
    expect(appState(app({ latest: null, releases: [rel('0.1.0', true, 'experimental')] }))).toBe('otherChannel');
    expect(appState(app({ latest: null, releases: [rel('0.1.0', false)] }))).toBe('unavailable');
    expect(appState(app({ latest: null, releases: [] }))).toBe('unavailable');
  });
});

describe('filtering', () => {
  const apps = [
    app({}),
    app({ id: 'opencalc', name: 'OpenCalc', category: 'engineering', summary: 'Electrical calculations', installed: installed('0.1.0'), update: true }),
    app({ id: 'openvault', name: 'OpenVault', category: 'security', summary: 'Password manager', installed: installed('1.0.0') }),
  ];

  it('matches name, id, summary and category case-insensitively', () => {
    expect(matches(apps[0], '  SEARCH ')).toBe(true);
    expect(matches(apps[1], 'electrical')).toBe(true);
    expect(matches(apps[2], 'secur')).toBe(true);
    expect(matches(apps[0], 'vault')).toBe(false);
    expect(matches(apps[0], '')).toBe(true);
  });

  it('applies view and query together', () => {
    expect(filterApps(apps, { kind: 'all' }, '').map((a) => a.id)).toEqual(['opensearch', 'opencalc', 'openvault']);
    expect(filterApps(apps, { kind: 'installed' }, '').map((a) => a.id)).toEqual(['opencalc', 'openvault']);
    expect(filterApps(apps, { kind: 'updates' }, '').map((a) => a.id)).toEqual(['opencalc']);
    expect(filterApps(apps, { kind: 'category', category: 'security' }, '').map((a) => a.id)).toEqual(['openvault']);
    expect(filterApps(apps, { kind: 'installed' }, 'calc').map((a) => a.id)).toEqual(['opencalc']);
  });

  it('counts per view and category', () => {
    expect(counts(apps)).toEqual({ all: 3, installed: 2, updates: 1, byCategory: { system: 1, engineering: 1, security: 1 } });
  });
});

describe('categoryOrder', () => {
  it('follows the registry order and puts unknown categories last', () => {
    expect(categoryOrder(['zeta', 'network', 'system', 'alpha', 'security'])).toEqual(['system', 'security', 'network', 'alpha', 'zeta']);
  });
});

describe('formatting', () => {
  it('formats sizes with Swiss separators', () => {
    expect(formatSize(null, 'de-CH')).toBe('–');
    expect(formatSize(999, 'de-CH')).toBe('999 B');
    expect(formatSize(12_400, 'de-CH')).toBe('12 kB');
    expect(formatSize(1_250_000, 'de-CH')).toBe('1.3 MB');
    expect(formatSize(2_500_000_000, 'en-GB')).toBe('2.50 GB');
  });

  it('formats dates in Swiss and British style', () => {
    expect(formatDate('2026-12-09T10:00:00Z', 'de-CH')).toBe('09.12.2026');
    expect(formatDate('2026-12-09T10:00:00Z', 'en-GB')).toBe('9 Dec 2026');
    expect(formatDate('not a date', 'de-CH')).toBe('–');
    expect(formatDate(null, 'de-CH')).toBe('–');
  });

  it('computes whole days until expiry', () => {
    const now = new Date('2026-12-09T00:00:00Z');
    expect(daysUntil('2026-12-19T12:00:00Z', now)).toBe(10);
    expect(daysUntil('2026-12-08T12:00:00Z', now)).toBe(-1);
    expect(daysUntil(null, now)).toBeNull();
  });
});
