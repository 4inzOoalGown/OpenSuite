import { describe, expect, it } from 'vitest';
import type { Finding } from './api';
import { categoryCounts, expectedText, filterFindings, filterSoftware, fmtCount, fmtDate, fmtMs, fmtScore, formatExpected, parseExpected, sortFindings, txt, valueText } from './model';

const f = (rule: string, o: Partial<Finding>): Finding => ({
  rule, check: `linux.${rule}`, status: 'pass', severity: 'medium', exposure: 'local', category: 'system', title: { en: `Title ${rule}`, de: `Titel ${rule}` }, op: 'eq',
  expected: 'no', value: 'no', raw: '', source: 'file /etc/x', unexpected: [], rationale: { en: 'why' }, remediation: { text: { en: 'do' }, risk: { en: 'r' } }, references: [], ...o,
});

const list = [
  f('A', { status: 'fail', severity: 'low', risk: { score: 2, weight: 2, factor: 1, basis: 'local', band: 'low' } }),
  f('B', { status: 'fail', severity: 'high', exposure: 'network', category: 'remote', value: 'yes', risk: { score: 10.5, weight: 7, factor: 1.5, basis: 'network_listening', detail: '0.0.0.0:22', band: 'urgent' } }),
  f('C', { status: 'needs_admin', reason: 'Access denied', reason_code: 'needs_admin' }),
  f('D', { status: 'pass', severity: 'critical' }),
  f('E', { status: 'unknown', severity: 'high', category: 'firewall' }),
];

describe('formats', () => {
  it('uses Swiss and British number and date formats', () => {
    expect(fmtCount(1234567, 'de-CH')).toBe('1’234’567');
    expect(fmtCount(1234567, 'en-GB')).toBe('1,234,567');
    expect(fmtScore(10.5, 'de-CH')).toBe('10.5');
    expect(fmtMs(1234.5, 'de-CH')).toBe('1.2 s');
    expect(fmtMs(80, 'en-GB')).toBe('80 ms');
    const d = new Date(2026, 11, 3, 14, 5).getTime();
    expect(fmtDate(d, 'de-CH')).toBe('03.12.2026, 14:05');
    expect(fmtDate(d, 'en-GB')).toBe('03/12/2026, 14:05');
  });

  it('shows values as read', () => {
    expect(valueText(null)).toBe('–');
    expect(valueText('')).toBe('""');
    expect(valueText(false)).toBe('false');
    expect(valueText(['root', 'toor'])).toBe('root, toor');
    expect(valueText([{ address: '0.0.0.0', port: 22 }, { address: '::', port: 80, process: 'nginx' }])).toBe('0.0.0.0:22, :::80 (nginx)');
    expect(valueText({ id: 'debian', name: 'Debian 12' })).toBe('Debian 12');
    expect(valueText({ a: 1 })).toBe('{"a":1}');
    expect(valueText(new Date(2026, 0, 2).getTime(), 'max_age_days', 'de-CH')).toMatch(/^02\.01\.2026/);
    expect(expectedText('range', [1, 90], 'en-GB')).toBe('1 … 90');
    expect(expectedText('info', null, 'en-GB')).toBe('');
    expect(txt({ en: 'x', de: 'y' }, 'de')).toBe('y');
    expect(txt({ en: 'x' }, 'de')).toBe('x');
  });
});

describe('findings', () => {
  it('sorts by priority, then status and severity', () => {
    expect(sortFindings(list, { key: 'priority', dir: 1 }, 'en').map((x) => x.rule)).toEqual(['B', 'A', 'C', 'E', 'D']);
    expect(sortFindings(list, { key: 'severity', dir: 1 }, 'en').map((x) => x.rule)).toEqual(['D', 'B', 'E', 'C', 'A']);
    expect(sortFindings(list, { key: 'rule', dir: -1 }, 'en').map((x) => x.rule)).toEqual(['E', 'D', 'C', 'B', 'A']);
  });

  it('filters by status, severity, area and words', () => {
    const base = { q: '', status: '' as const, severity: '' as const, category: '' as const, lang: 'en' };
    expect(filterFindings(list, { ...base, status: 'open' }).map((x) => x.rule)).toEqual(['A', 'B', 'C', 'E']);
    expect(filterFindings(list, { ...base, status: 'needs_admin' }).map((x) => x.rule)).toEqual(['C']);
    expect(filterFindings(list, { ...base, severity: 'high' }).map((x) => x.rule)).toEqual(['B', 'E']);
    expect(filterFindings(list, { ...base, category: 'remote' }).map((x) => x.rule)).toEqual(['B']);
    expect(filterFindings(list, { ...base, q: 'titel b', lang: 'de' }).map((x) => x.rule)).toEqual(['B']);
    expect(filterFindings(list, { ...base, q: 'access denied' }).map((x) => x.rule)).toEqual(['C']);
  });

  it('counts areas', () => {
    const m = categoryCounts(list);
    expect(m.get('system')).toEqual({ fail: 1, pass: 1, open: 1, other: 0 });
    expect(m.get('firewall')).toEqual({ fail: 0, pass: 0, open: 1, other: 0 });
  });
});

describe('baseline editor values', () => {
  it('round-trips expected values', () => {
    expect(parseExpected('no')).toBe('no');
    expect(parseExpected('["no", "x"]')).toEqual(['no', 'x']);
    expect(parseExpected('3')).toBe(3);
    expect(parseExpected('')).toBe(null);
    expect(parseExpected('"0644"')).toBe('0644');
    for (const v of ['no', '0644', 'true', ['a'], 5, [1, 90], null]) expect(parseExpected(formatExpected(v))).toEqual(v);
  });

  it('filters and sorts software naturally', () => {
    const sw = [{ name: 'b', version: '1.10', publisher: '', arch: '', source: 'dpkg' }, { name: 'a', version: '1.9', publisher: 'X', arch: '', source: 'dpkg' }];
    expect(filterSoftware(sw, '', { key: 'version', dir: 1 }).map((x) => x.name)).toEqual(['a', 'b']);
    expect(filterSoftware(sw, 'x', { key: 'name', dir: 1 }).map((x) => x.name)).toEqual(['a']);
  });
});
