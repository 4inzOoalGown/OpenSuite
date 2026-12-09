import { beforeAll, describe, expect, it } from 'vitest';
import type { Item } from './api';
import { countBy, exportName, filterEntries, filterItems, fmtDateTime, fmtInt, joinPath, matches, primarySource, sortBy, stateTone } from './model';

beforeAll(() => { (globalThis as unknown as { process: { env: Record<string, string> } }).process.env.TZ = 'UTC'; });

const item = (o: Partial<Item>): Item => ({
  id: 'x', category: 'diagnostics', platform: 'windows', title: 'T', state: 'on', value: 'v', meaning: '', change: '', note: null, sources: [], entries: [], ...o,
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
