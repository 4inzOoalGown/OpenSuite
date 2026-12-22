import { beforeAll, describe, expect, it } from 'vitest';
import type { Comparison, Inventory, Item, JournalEntry, Plan, Recorded } from './api';
import { byAppKey, canApply, canRestore, changeAction, changeSummary, countBy, defaultSides, exportName, filterEntries, filterItems, fmtDateTime, fmtInt, fmtSeconds, isReversed, joinPath, journalTone, matches, primarySource, restoreStep, sortBy, stateTone } from './model';

beforeAll(() => { (globalThis as unknown as { process: { env: Record<string, string> } }).process.env.TZ = 'UTC'; });

const item = (o: Partial<Item>): Item => ({
  id: 'x', category: 'diagnostics', platform: 'windows', title: 'T', state: 'on', value: 'v', meaning: '', change: '', note: null, sources: [], entries: [], setting: null, ...o,
});

const fixture: Item[] = [
  item({ id: 'telemetry', title: 'Diagnostic data level', state: 'limited', value: 'Required (1), set by policy',
    sources: [{ location: 'HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection', name: 'AllowTelemetry', status: 'read', raw: '1 (REG_DWORD 0x00000001)', detail: null }] }),
  item({ id: 'startup', category: 'startup', title: 'Startup apps', state: 'info', value: '2 entries, 1 switched off',
    sources: [{ location: 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run', name: '*', status: 'read', raw: '2 values', detail: null }],
    entries: [
      { name: 'ExampleSync', value: 'sync.exe --background', state: 'enabled', location: 'HKCU\\…\\Run', detail: null, last_used: null },
      { name: 'ExampleChat', value: 'chat.exe', state: 'disabled', location: 'HKCU\\…\\Run', detail: 'StartupApproved: 03', last_used: null },
    ] }),
  item({ id: 'tasks', category: 'tasks', title: 'Scheduled tasks', state: 'unavailable', value: 'Could not be read',
    sources: [{ location: 'schtasks.exe', name: 'query', status: 'error', raw: null, detail: 'Access is denied.' }] }),
];

describe('model (fixture data)', () => {
  it('filters by category, state and search words', () => {
    expect(filterItems(fixture, 'all', 'all', '').length).toBe(3);
    expect(filterItems(fixture, 'startup', 'all', '').map((i) => i.id)).toEqual(['startup']);
    expect(filterItems(fixture, 'all', 'limited', '').map((i) => i.id)).toEqual(['telemetry']);
    expect(filterItems(fixture, 'all', 'all', 'allowtelemetry reg_dword').map((i) => i.id)).toEqual(['telemetry']);
    expect(filterItems(fixture, 'all', 'all', 'chat.exe').map((i) => i.id)).toEqual(['startup']);
    expect(filterEntries(fixture[1].entries, 'startupapproved').map((e) => e.name)).toEqual(['ExampleChat']);
    expect(matches('  ', 'x')).toBe(true);
  });

  it('counts per category', () => {
    const c = countBy(fixture);
    expect(c.all).toBe(3);
    expect(c.startup).toBe(1);
    expect(c.advertising).toBe(0);
  });

  it('shows the first source that was read', () => {
    expect(primarySource(fixture[0])).toBe('HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection\\AllowTelemetry');
    expect(primarySource(fixture[1])).toBe('HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run');
    expect(primarySource(fixture[2])).toBe('schtasks.exe');
    expect(primarySource(item({ sources: [] }))).toBe('–');
  });

  it('formats numbers, dates and paths for de-CH and en-GB', () => {
    expect(fmtInt(1234567, 'de')).toBe('1’234’567');
    expect(fmtInt(1234567, 'en')).toBe('1,234,567');
    expect(fmtDateTime(1796026500, 'de')).toBe('30.11.2026 08:15');
    expect(fmtDateTime(1796026500, 'en')).toBe('30/11/2026 08:15');
    expect(fmtDateTime(null, 'en')).toBe('–');
    expect(exportName(1796026500, 'html')).toBe('openprivacy-20261130-081500.html');
    expect(joinPath('C:\\Users\\x\\exports', 'a.json')).toBe('C:\\Users\\x\\exports\\a.json');
    expect(joinPath('/tmp/exports/', 'a.json')).toBe('/tmp/exports/a.json');
  });

  it('sorts and maps tones', () => {
    expect(sortBy([{ v: 2 }, { v: null }, { v: 1 }], (r) => r.v, 'asc').map((r) => r.v)).toEqual([1, 2, null]);
    expect(stateTone('unavailable')).toBe('ou-error');
    expect(stateTone('off')).toBe('ou-ok');
  });
});

const inv = (available: boolean, reason: string | null = null): Inventory => ({
  app: 'OpenPrivacy', version: '0.1.0', lang: 'en', host_os: 'linux', platform: 'windows', origin: available ? 'simulated' : 'fixture', fixture: null,
  collected_at: 0, read_only: '', notice: null, changes: { available, simulated: available, reason }, items: [],
});
const rec = (existed: boolean, display: string, data: string | null = null): Recorded => ({ existed, type: existed ? 4 : null, type_name: existed ? 'REG_DWORD' : null, data, display });
const entry = (o: Partial<JournalEntry>): JournalEntry => ({
  id: '1-app_launches', setting: 'app_launches', key: 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced', name: 'Start_TrackProgs',
  plan_id: 'app_launches-0123456789ab', recorded_at: 1796026500, original: rec(true, '1 (REG_DWORD 0x00000001)', '01000000'),
  written: rec(true, '0 (REG_DWORD 0x00000000)', '00000000'), state: 'applied', verified: true, readback: null, error: null, restore: null, ...o,
});

describe('change model', () => {
  it('offers Change only for supported items and explains when it is unavailable', () => {
    const pref = item({ id: 'app_launches', category: 'general', setting: 'app_launches' });
    expect(changeAction(fixture[0], inv(true))).toBeNull();
    expect(changeAction(pref, null)).toBeNull();
    expect(changeAction(pref, inv(true))).toEqual({ enabled: true, reason: null });
    expect(changeAction(pref, inv(false, 'Changes are not available on this system'))).toEqual({ enabled: false, reason: 'Changes are not available on this system' });
    expect(countBy([pref]).general).toBe(1);
  });

  it('needs an applicable plan and explicit approval', () => {
    const plan = { can_apply: true } as Plan;
    expect(canApply(plan, false, false)).toBe(false);
    expect(canApply(plan, true, false)).toBe(true);
    expect(canApply(plan, true, true)).toBe(false);
    expect(canApply({ can_apply: false } as Plan, true, false)).toBe(false);
    expect(canApply(null, true, false)).toBe(false);
  });

  it('previews the exact restore step from the journal', () => {
    expect(restoreStep(entry({}))).toEqual({ kind: 'set', target: 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\\Start_TrackProgs', value: '1 (REG_DWORD 0x00000001)' });
    expect(restoreStep(entry({ original: rec(false, 'not present') })).kind).toBe('delete');
    expect(changeSummary(entry({}))).toBe('1 (REG_DWORD 0x00000001) → 0 (REG_DWORD 0x00000000)');
  });

  it('allows restore only when something was written and not yet restored', () => {
    expect(canRestore(entry({}))).toBe(true);
    expect(canRestore(entry({ state: 'verify_failed' }))).toBe(true);
    expect(canRestore(entry({ state: 'pending' }))).toBe(true);
    expect(canRestore(entry({ state: 'restored' }))).toBe(false);
    expect(canRestore(entry({ state: 'write_failed' }))).toBe(false);
    expect(canRestore(null)).toBe(false);
    expect(journalTone('verify_failed')).toBe('ou-error');
  });
});

describe('snapshots', () => {
  const s = (id: string, bad = false) => ({ id, created_at: 0, unreadable: bad ? { reason: 'damaged' as const, detail: '' } : null });

  it('compares the previous readable snapshot with now', () => {
    expect(defaultSides([])).toBeNull();
    expect(defaultSides([s('a', true)])).toBeNull();
    expect(defaultSides([s('a')])).toEqual(['a', 'now']);
    expect(defaultSides([s('c'), s('b', true), s('a')])).toEqual(['a', 'now']);
  });

  it('labels direction, origin and time', () => {
    const c = (a: number, b: number): Comparison => ({ from: { id: 'a', at: a }, to: { id: 'b', at: b }, changes: [], skipped: 0, journal_error: null });
    expect([isReversed(c(2, 1)), isReversed(c(1, 1)), isReversed(c(1, 2))]).toEqual([true, false, false]);
    const same = c(1, 1);
    expect([isReversed({ ...same, from: { id: 'now', at: 1 } }), isReversed({ ...same, to: { id: 'now', at: 1 } })]).toEqual([true, false]);
    expect([byAppKey(true), byAppKey(false), byAppKey(null)]).toEqual(['yes', 'no', 'unknown']);
    expect(fmtSeconds(0, 'de')).toBe('01.01.1970 00:00:00');
    expect(fmtSeconds(7, 'en')).toBe('01/01/1970 00:00:07');
  });
});
