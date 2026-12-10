import { describe, expect, it } from 'vitest';
import type { AppView, FileCheck, Freshness, Overview, Queue, QueueItem, ReleaseView, TufState } from './api';
import { dicts, translate } from './i18n';
import {
  appState, canCancel, canRetry, categoryOrder, counts, daysUntil, ERROR_CODES, errorExplanation, errorInfo, errorReport, filesText, filesTone, filterApps, formatAge,
  formatDate, formatSize, formatVersions, freshnessShort, freshnessText, freshnessTone, inspectRoot, matches, publisherText, queueCounts, redact, releaseInfo,
  signatureText, sourceProblems, stageIndex, stagePercent, stateVersions, trustItems, updateLabel,
} from './model';

const rel = (version: string, available = true, channel: 'stable' | 'experimental' = 'stable'): ReleaseView => ({
  version, channel, published: '2026-12-01T00:00:00Z', notes: '', size: 1, kind: 'zip', sha256: 'a'.repeat(64), publisher: null, available,
});

const app = (over: Partial<AppView>): AppView => ({
  id: 'opensearch', name: 'OpenSearch', category: 'system', summary: 'Local file search', homepage: '', license: 'Apache-2.0',
  latest: rel('0.3.0'), installed: null, update: false, can_rollback: false, can_launch: false, releases: [rel('0.3.0')],
  in_catalog: true, files: null, publisher_keys: { state: 'unrestricted' }, ...over,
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

describe('trust texts', () => {
  const en = (k: Parameters<typeof translate>[1], v?: Record<string, string | number>) => translate('en', k, v);
  const de = (k: Parameters<typeof translate>[1], v?: Record<string, string | number>) => translate('de', k, v);
  const role = (version: number) => ({ version, expires: '2026-12-10T00:00:00Z', keys: ['a', 'b'], threshold: 1 });

  it('lists TUF metadata versions', () => {
    const st = { root: role(2), timestamp: role(7), snapshot: role(5), targets: role(3) } as unknown as TufState;
    expect(formatVersions(stateVersions(st))).toBe('root 2 · timestamp 7 · snapshot 5 · targets 3');
  });

  it('keeps executable signature and publisher apart', () => {
    expect(signatureText(en, null)).toBe('not checked (no .exe file)');
    expect(signatureText(en, { state: 'valid', signer: 'Example AG' })).toBe('valid, signed by Example AG');
    expect(signatureText(de, { state: 'unsigned' })).toBe('keine Signatur');
    expect(signatureText(en, { state: 'unavailable', reason: 'not Windows' })).toBe('not checked: not Windows');
    expect(publisherText(en, { state: 'trusted', name: 'Example AG' })).toBe('trusted: Example AG');
    expect(publisherText(de, { state: 'mismatch', expected: 'Example AG', reason: 'signed by Other' })).toBe('abgelehnt: Example AG erwartet, signed by Other');
    expect(publisherText(en, { state: 'unconfigured' })).toBe('none named in the catalogue');
  });

  it('reads version, expiry and SHA-256 of a root file', async () => {
    const text = JSON.stringify({ signed: { _type: 'root', version: 3, expires: '2027-12-01T00:00:00Z' }, signatures: [] });
    const r = await inspectRoot(text);
    expect(r.version).toBe(3);
    expect(r.expires).toBe('2027-12-01T00:00:00Z');
    expect(r.sha256).toMatch(/^[0-9a-f]{64}$/);
    expect((await inspectRoot(text)).sha256).toBe(r.sha256);
    await expect(inspectRoot('{"signed": {"_type": "targets"}}')).rejects.toThrow();
    await expect(inspectRoot('not json')).rejects.toThrow();
  });
});

const en = (k: Parameters<typeof translate>[1], v?: Record<string, string | number>) => translate('en', k, v);
const de = (k: Parameters<typeof translate>[1], v?: Record<string, string | number>) => translate('de', k, v);

describe('error reporting', () => {
  it('explains every core error code in both languages', () => {
    for (const c of ERROR_CODES) {
      expect(dicts.en[`err.${c}` as keyof typeof dicts.en], c).toBeTruthy();
      expect(dicts.de[`err.${c}` as keyof typeof dicts.de], c).toBeTruthy();
      expect(errorExplanation(en, { code: c, message: '', retryable: false })).not.toBe(en('err.unknown'));
    }
    expect(errorExplanation(en, { code: 'OH-SOMETHING', message: '', retryable: false })).toBe(en('err.unknown'));
    expect(new Set(ERROR_CODES).size).toBe(ERROR_CODES.length);
  });

  it('removes credentials from messages', () => {
    expect(redact('GET https://user:pa55@proxy.example:3128/x failed')).toBe('GET https://***@proxy.example:3128/x failed');
    expect(redact('https://mirror.example/catalog.json?token=abc123&x=1')).toBe('https://mirror.example/catalog.json?token=***&x=1');
    expect(redact('password=hunter2 secret=s key=k')).toBe('password=*** secret=*** key=***');
    expect(redact('plain https://mirror.example/a')).toBe('plain https://mirror.example/a');
  });

  it('normalises service errors, plain errors and strings', () => {
    expect(errorInfo({ code: 'OH-NETWORK', message: 'https://u:p@h/ unreachable', retryable: true })).toEqual({ code: 'OH-NETWORK', message: 'https://***@h/ unreachable', retryable: true });
    expect(errorInfo(new Error('boom'))).toEqual({ code: '', message: 'boom', retryable: false });
    expect(errorInfo('text')).toEqual({ code: '', message: 'text', retryable: false });
  });

  it('builds a copyable report without secrets', () => {
    const r = errorReport(en, { code: 'OH-INTEGRITY', message: 'sha256 mismatch for https://a:b@host/x.zip', retryable: false }, 'Install X', new Date('2026-12-10T08:00:00Z'), '0.3.0');
    expect(r).toContain('OpenHub 0.3.0');
    expect(r).toContain('Code: OH-INTEGRITY');
    expect(r).toContain('https://***@host/x.zip');
    expect(r).not.toContain('a:b@');
    expect(r).toContain('2026-12-10T08:00:00.000Z');
  });
});

const fresh = (over: Partial<Freshness>): Freshness => ({
  state: 'current', verified_at: '2026-12-10T06:00:00Z', age_seconds: 7200, expires: '2026-12-17T00:00:00Z', last_refresh: null, error: null, can_install: true, ...over,
});

describe('freshness', () => {
  it('formats the age of the last verification', () => {
    expect(formatAge(5, en)).toBe('just now');
    expect(formatAge(600, en)).toBe('10 min ago');
    expect(formatAge(7200, de)).toBe('vor 2 Std.');
    expect(formatAge(3 * 86_400, en)).toBe('3 days ago');
    expect(formatAge(null, en)).toBe('–');
  });

  it('labels offline, failed, expired and current states', () => {
    expect(freshnessTone(fresh({}))).toBe('ok');
    expect(freshnessShort(en, fresh({}))).toBe('verified 2 h ago');
    const off = fresh({ state: 'offline', error: { code: 'OH-NETWORK', message: 'x', retryable: true } });
    expect(freshnessTone(off)).toBe('warn');
    expect(freshnessText(en, off, 'en-GB')).toMatch(/^Offline: .* last verified 2 h ago, valid until /);
    expect(freshnessText(en, fresh({ state: 'refresh_failed', error: { code: 'OH-SIGNATURE', message: 'x', retryable: false } }), 'en-GB')).toMatch(/^Refresh failed \[OH-SIGNATURE\]/);
    const exp = fresh({ state: 'expired', can_install: false });
    expect(freshnessTone(exp)).toBe('error');
    expect(freshnessText(de, exp, 'de-CH')).toContain('17.12.2026');
    expect(freshnessShort(en, exp)).toBe('metadata expired');
  });
});

const ov = (over: Partial<Overview> = {}): Overview => ({
  format: 'signed', tuf: null, source_status: [], platform: 'linux-x86_64', channel: 'stable', sources: [], key_ids: ['k1'], sequence: 4, issued: null,
  expires: '2026-12-17T00:00:00Z', error: null, signed_by: ['0123456789abcdef'], threshold: 1, keep_installers: 3, proxy: 'system', proxy_in_use: 'none',
  roots: 'mozilla', ca_file: null, start_menu: false, start_menu_supported: false, apps: [], orphans: [], source_configs: [], freshness: fresh({}),
  publisher_keys: {}, known_keys: ['0123456789abcdef'], external: { supported: false, reason: 'only on Windows', apps: [] }, ...over,
});

describe('updates and release information', () => {
  it('shows installed and available version of an update', () => {
    expect(updateLabel(app({ installed: installed('0.2.0'), update: true }))).toBe('0.2.0 → 0.3.0');
    expect(updateLabel(app({ installed: installed('0.3.0') }))).toBeNull();
    expect(updateLabel(app({}))).toBeNull();
  });

  it('collects version, date, size, checksum, signer and notes', () => {
    const r = releaseInfo({ ...rel('1.1.0'), notes: 'Fixes', size: 2048 }, ov());
    expect(r).toMatchObject({ version: '1.1.0', size: 2048, sha256: 'a'.repeat(64), signers: ['0123456789abcdef'], notes: 'Fixes' });
  });
});

describe('installation progress and queue', () => {
  it('orders the four stages', () => {
    expect(['download', 'verify', 'extract', 'commit'].map((s) => stageIndex(s as 'download'))).toEqual([0, 1, 2, 3]);
    expect(stageIndex(null)).toBe(-1);
    expect(stagePercent('download', 50, 200)).toBe(25);
    expect(stagePercent('extract', 5, 0)).toBeNull();
  });

  const item = (n: number, state: QueueItem['state'], cancel = false): QueueItem => ({
    item: n, app: 'sample-notes', name: 'Sample Notes', version: '1.1.0', size: 10, kind: 'zip', state, stage: null, done: 0, total: 0, error: null,
    result: null, added: '2026-12-10T00:00:00Z', finished: null, metadata: 'x', cancel, pid: null,
  });

  it('counts queue states and allows cancel or retry only where it makes sense', () => {
    const q: Queue = { items: [item(1, 'queued'), item(2, 'running'), item(3, 'failed'), item(4, 'done'), item(5, 'interrupted'), item(6, 'cancelled')], next: 7, paused: false };
    expect(queueCounts(q)).toEqual({ waiting: 1, running: 1, failed: 2, finished: 4 });
    expect(queueCounts(null)).toEqual({ waiting: 0, running: 0, failed: 0, finished: 0 });
    expect(q.items.map(canCancel)).toEqual([true, true, false, false, false, false]);
    expect(canCancel(item(7, 'running', true))).toBe(false);
    expect(q.items.map(canRetry)).toEqual([false, false, true, false, true, true]);
  });
});

describe('installed files', () => {
  const check = (over: Partial<FileCheck>): FileCheck => ({ id: 'x', version: '1.0.0', state: 'intact', full: true, files: 3, missing: [], modified: [], added: [], detail: '', at: '2026-12-10T08:00:00Z', ...over });
  it('describes every state', () => {
    expect(filesText(en, check({}), 'en-GB')).toMatch(/^3 files match their SHA-256 records/);
    expect(filesText(en, check({ full: false }), 'en-GB')).toMatch(/^3 files present with their recorded sizes/);
    expect(filesText(en, check({ state: 'changed', missing: ['a'], modified: ['b', 'c'] }), 'en-GB')).toMatch(/^differs from the record: 1 missing, 2 changed, 0 added/);
    expect(filesTone(check({ state: 'changed' }))).toBe('warn');
    expect(filesTone(check({ state: 'tampered' }))).toBe('error');
    expect(filesTone(check({ state: 'unrecorded' }))).toBe('info');
    expect(filesText(en, null, 'en-GB')).toBe('not checked');
  });
});

describe('catalogue sources', () => {
  const src = (name: string, url: string, enabled = true) => ({ name, url, enabled });
  it('accepts named https and local sources', () => {
    expect(sourceProblems([src('main', 'https://a.example/repo'), src('usb', '/media/usb/repo', false)])).toEqual([]);
  });
  it('reports empty names, schemes, duplicates and no enabled source', () => {
    const keys = (l: ReturnType<typeof src>[]) => sourceProblems(l).map((p) => p.key);
    expect(keys([])).toEqual(['src.none']);
    expect(keys([src('', 'https://a')])).toEqual(['src.noName']);
    expect(keys([src('a', 'http://a')])).toEqual(['src.scheme']);
    expect(keys([src('a', 'file:///x')])).toEqual(['src.scheme']);
    expect(keys([src('a', 'https://a'), src('A', 'https://b')])).toEqual(['src.dupName']);
    expect(keys([src('a', 'https://a/'), src('b', 'https://a')])).toEqual(['src.dupUrl']);
    expect(keys([src('a', 'https://a', false)])).toEqual(['src.noneEnabled']);
    expect(keys([src('x'.repeat(65), 'https://a')])).toEqual(['src.longName']);
    expect(translate('de', 'src.dupName', { name: 'a' })).toBe('Zwei Quellen heissen «a».');
  });
});

describe('three separate trust items', () => {
  it('keeps package verification, catalogue trust and executable publisher trust apart', () => {
    const a = app({ installed: { ...installed('0.3.0'), artifacts: { '0.3.0': { kind: 'zip', platform: 'linux-x86_64', url: 'u', size: 1, sha256: 'b'.repeat(64), sequence: 4, key_ids: ['k1'], verified_at: '2026-12-10T08:00:00Z' } } } });
    const items = trustItems(en, a, ov(), 'en-GB');
    expect(items.map((i) => i.kind)).toEqual(['package', 'catalogue', 'executable']);
    expect(items[0].tone).toBe('ok');
    expect(items[0].status).toMatch(/^Size and SHA-256 matched the signed metadata/);
    expect(items[1].status).toMatch(/^Signed catalogue verified \(sequence 4\)/);
    expect(items[2].status).toBe('Not checked: Authenticode exists only on Windows.');
    expect(new Set(items.flatMap((i) => [i.proves, i.notProves])).size).toBe(6);
  });

  it('shows a refused signer, offline metadata and changed files', () => {
    const a = app({ publisher_keys: { state: 'refused', signers: ['aaaa'], allowed: ['bbbb'], rule: 'opensearch' } });
    expect(trustItems(en, a, ov(), 'en-GB')[1]).toMatchObject({ tone: 'error' });
    expect(trustItems(en, app({}), ov({ freshness: fresh({ state: 'offline' }) }), 'en-GB')[1].tone).toBe('warn');
    expect(trustItems(en, app({}), ov({ freshness: fresh({ state: 'expired', can_install: false }) }), 'en-GB')[1].tone).toBe('error');
    const inst = app({ installed: { ...installed('0.3.0'), artifacts: { '0.3.0': { kind: 'zip', platform: 'p', url: 'u', size: 1, sha256: 'b', sequence: 1, key_ids: [], verified_at: '2026-12-10T08:00:00Z' } } },
      files: { id: 'x', version: '0.3.0', state: 'changed', full: true, files: 3, missing: [], modified: ['bin/run.sh'], added: [], detail: '', at: '2026-12-10T08:00:00Z' } });
    expect(trustItems(en, inst, ov(), 'en-GB')[0].tone).toBe('warn');
    expect(trustItems(en, app({}), ov({ platform: 'windows-x86_64' }), 'en-GB')[2].status).toBe('Checked on Windows after the download (Authenticode).');
  });
});
