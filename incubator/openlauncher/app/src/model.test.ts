import { describe, expect, it } from 'vitest';
import type { Game } from './api';
import { filterGames, fmtBytes, fmtDate, fmtDuration, linesToList, nextSort, parseTags, shownSize, sortGames } from './model';

const g = (p: Partial<Game>): Game => ({
  key: 'steam:1', store: 'steam', id: '1', name: 'A', install_dir: null, reported_size: null, launch: { kind: 'url', url: 'steam://rungameid/1' },
  source: null, runner: null, platform: null, version: null, issues: [], favourite: false, tags: [], size: null, last_played: null, play_ms: 0,
  sessions: 0, tracked_sessions: 0, partial_sessions: 0, entry: null, running: false, ...p,
});

describe('formats', () => {
  it('formats sizes in binary units with Swiss separators', () => {
    expect(fmtBytes(512, 'en-GB')).toBe('512 B');
    expect(fmtBytes(1536, 'en-GB')).toBe('1.5 KiB');
    expect(fmtBytes(12_884_901_888, 'de-CH')).toBe('12.0 GiB');
    expect(fmtBytes(1_234_567_890_123_456, 'de-CH')).toBe('1’122.8 TiB');
  });
  it('formats durations and dates', () => {
    expect(fmtDuration(0)).toBe('0 min');
    expect(fmtDuration(20_000)).toBe('< 1 min');
    expect(fmtDuration(45 * 60_000)).toBe('45 min');
    expect(fmtDuration(83 * 60_000)).toBe('1 h 23 min');
    const d = Date.UTC(2026, 11, 3, 12, 0);
    expect(fmtDate(d, 'de-CH')).toMatch(/^03\.12\.2026/);
    expect(fmtDate(d, 'en-GB')).toMatch(/^03\/12\/2026/);
  });
  it('parses tags and folder lists', () => {
    expect(parseTags(' Co-op, retro ,co-op,, RPG')).toEqual(['Co-op', 'retro', 'RPG']);
    expect(linesToList(' /a \r\n\n/b ')).toEqual(['/a', '/b']);
  });
});

describe('library list', () => {
  const list = [
    g({ key: 'steam:620', name: 'Portal 2', reported_size: 12e9, tags: ['Puzzle'], favourite: true }),
    g({ key: 'gog:1', store: 'gog', name: 'Sample Quest', size: { bytes: 2e9, files: 3, skipped: 0, at: 1, path: '/g' }, reported_size: 9e9, last_played: 50, play_ms: 1000 }),
    g({ key: 'manual:m1', store: 'manual', name: 'my tool', install_dir: '/opt/Tools', last_played: 99 }),
  ];
  it('filters by view, search, store and tag', () => {
    const f = (o: Partial<Parameters<typeof filterGames>[1]>) => filterGames(list, { q: '', view: 'all', store: '', tag: '', ...o }).map((x) => x.key);
    expect(f({})).toEqual(['steam:620', 'gog:1', 'manual:m1']);
    expect(f({ view: 'favourites' })).toEqual(['steam:620']);
    expect(f({ view: 'recent' })).toEqual(['gog:1', 'manual:m1']);
    expect(f({ view: 'manual' })).toEqual(['manual:m1']);
    expect(f({ view: 'store:gog' })).toEqual(['gog:1']);
    expect(f({ view: 'tag:puzzle' })).toEqual(['steam:620']);
    expect(f({ q: 'tools' })).toEqual(['manual:m1']);
    expect(f({ q: 'PUZZLE' })).toEqual(['steam:620']);
    expect(f({ store: 'steam', tag: 'Puzzle' })).toEqual(['steam:620']);
    expect(f({ store: 'gog', tag: 'Puzzle' })).toEqual([]);
  });
  it('prefers the computed size over the reported one and sorts', () => {
    expect(shownSize(list[1])).toEqual({ bytes: 2e9, source: 'computed' });
    expect(shownSize(list[0])).toEqual({ bytes: 12e9, source: 'reported' });
    expect(shownSize(list[2])).toBeNull();
    expect(sortGames(list, { key: 'size', dir: -1 }).map((x) => x.key)).toEqual(['steam:620', 'gog:1', 'manual:m1']);
    expect(sortGames(list, { key: 'name', dir: 1 }).map((x) => x.name)).toEqual(['my tool', 'Portal 2', 'Sample Quest']);
    expect(sortGames(list, { key: 'last_played', dir: -1 }).map((x) => x.key)).toEqual(['manual:m1', 'gog:1', 'steam:620']);
    expect(nextSort({ key: 'name', dir: 1 }, 'name')).toEqual({ key: 'name', dir: -1 });
    expect(nextSort({ key: 'name', dir: 1 }, 'play_ms')).toEqual({ key: 'play_ms', dir: -1 });
  });
});
