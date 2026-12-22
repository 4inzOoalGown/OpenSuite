import { describe, expect, it } from 'vitest';
import type { Meta } from './api';
import { filterItems, fmtCountdown, fmtDate, fmtDay, fmtNumber, groupCode, hostOf, linesToList, mib, nextSort, parseTags, scoreClass, sortItems } from './model';

const m = (p: Partial<Meta>): Meta => ({
  id: 'a', kind: 'login', title: 'A', username: '', url: '', folder: '', tags: [], favourite: false, created: 1, updated: 1, password_changed: 1,
  has_password: true, has_totp: false, has_notes: false, score: null, ...p,
});

describe('formats', () => {
  it('formats numbers with Swiss separators', () => {
    expect(fmtNumber(1234.5, 'de-CH', 2, 2)).toBe('1’234.50');
    expect(fmtNumber(1234.5, 'en-GB', 2, 2)).toBe('1,234.50');
    expect(fmtNumber(10000, 'de-CH')).toBe('10’000');
  });
  it('formats dates', () => {
    const d = new Date(2026, 11, 3, 12, 0).getTime();
    expect(fmtDay(d, 'de-CH')).toBe('03.12.2026');
    expect(fmtDay(d, 'en-GB')).toBe('03/12/2026');
    expect(fmtDate(d, 'de-CH')).toMatch(/^03\.12\.2026,? 12:00$/);
  });
  it('formats countdowns, codes and sizes', () => {
    expect(fmtCountdown(0)).toBe('0:00');
    expect(fmtCountdown(299_001)).toBe('5:00');
    expect(fmtCountdown(61_000)).toBe('1:01');
    expect(groupCode('123456')).toBe('123 456');
    expect(groupCode('12345678')).toBe('1234 5678');
    expect(groupCode('1234567')).toBe('1234567');
    expect(mib(65536)).toBe(64);
  });
  it('parses tags, lines and hosts', () => {
    expect(parseTags(' Work, bank ,work,, Mail')).toEqual(['Work', 'bank', 'Mail']);
    expect(linesToList(' https://a.example \r\n\nhttps://b.example ')).toEqual(['https://a.example', 'https://b.example']);
    expect(hostOf('https://login.example.org:8443/path?q=1')).toBe('login.example.org:8443');
    expect(hostOf('example.net/x')).toBe('example.net');
  });
  it('maps scores to classes', () => {
    expect(scoreClass(null)).toBe('ov-s-none');
    expect([0, 1, 2, 3, 4].map(scoreClass)).toEqual(['ov-s-bad', 'ov-s-bad', 'ov-s-weak', 'ov-s-ok', 'ov-s-good']);
  });
});

describe('item list', () => {
  const list = [
    m({ id: '1', title: 'Bank', username: 'anna', url: 'https://bank.example', folder: 'Finance', tags: ['Money'], favourite: true, score: 4, updated: 30 }),
    m({ id: '2', title: 'mail', username: 'anna@example.org', url: 'https://mail.example', has_totp: true, score: 1, updated: 50 }),
    m({ id: '3', kind: 'note', title: 'Alarm code', has_password: false, folder: 'Home', updated: 10 }),
    m({ id: '4', title: 'Forum 10', username: 'zed', tags: ['money'], score: 2, updated: 20 }),
    m({ id: '5', title: 'Forum 9', username: 'zed', score: 2, updated: 20 }),
  ];
  const ids = (v: Parameters<typeof filterItems>[1], q = '') => filterItems(list, v, q).map((x) => x.id);
  it('filters by view and search', () => {
    expect(ids('all')).toEqual(['1', '2', '3', '4', '5']);
    expect(ids('favourites')).toEqual(['1']);
    expect(ids('logins')).toEqual(['1', '2', '4', '5']);
    expect(ids('notes')).toEqual(['3']);
    expect(ids('totp')).toEqual(['2']);
    expect(ids('nofolder')).toEqual(['2', '4', '5']);
    expect(ids('folder:Finance')).toEqual(['1']);
    expect(ids('tag:MONEY')).toEqual(['1', '4']);
    expect(ids('all', 'ANNA')).toEqual(['1', '2']);
    expect(ids('all', 'mail.example')).toEqual(['2']);
    expect(ids('all', 'home')).toEqual(['3']);
    expect(ids('logins', 'zzz')).toEqual([]);
  });
  it('sorts naturally and toggles direction', () => {
    expect(sortItems(list, { key: 'title', dir: 1 }).map((x) => x.id)).toEqual(['3', '1', '5', '4', '2']);
    expect(sortItems(list, { key: 'score', dir: -1 }).map((x) => x.id)).toEqual(['1', '4', '5', '2', '3']);
    expect(sortItems(list, { key: 'updated', dir: -1 }).map((x) => x.id)).toEqual(['2', '1', '4', '5', '3']);
    expect(nextSort({ key: 'title', dir: 1 }, 'title')).toEqual({ key: 'title', dir: -1 });
    expect(nextSort({ key: 'title', dir: 1 }, 'updated')).toEqual({ key: 'updated', dir: -1 });
    expect(nextSort({ key: 'score', dir: -1 }, 'username')).toEqual({ key: 'username', dir: 1 });
  });
});
