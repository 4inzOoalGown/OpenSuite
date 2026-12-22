import { beforeAll, describe, expect, it } from 'vitest';
import type { Change, Device, Module, SnapshotEntry } from './api';
import { changesName, classCounts, defaultSides, exportName, filterChanges, whatCounts, filterDevices, filterModules, fmtDate, fmtDateTime, fmtInt, fmtKib, joinPath, matches, sortBy, statusTone, viewCounts } from './model';

beforeAll(() => { (globalThis as unknown as { process: { env: Record<string, string> } }).process.env.TZ = 'UTC'; });

const dev = (o: Partial<Device>): Device => ({
  id: 'x', name: 'X', class: null, bus: null, manufacturer: null, driver: null, provider: null, version: null, date: null, inf: null, signer: null,
  signed: null, status: 'ok', status_text: null, problem: null, module: null, builtin: null, modalias: null, hardware_ids: [], path: null, taint: null,
  flags: [], ...o,
});

const fixture: Device[] = [
  dev({ id: 'PCI\\VEN_10EC&DEV_8168\\1', name: 'Example Realtek PCIe GbE', class: 'Net', status: 'problem', problem: { code: 10, meaning: 'This device cannot start.' },
    flags: ['problem'], driver: 'rt640x64', inf: 'oem12.inf', hardware_ids: ['PCI\\VEN_10EC&DEV_8168'] }),
  dev({ id: 'USB\\VID_1A86&PID_7523\\5', name: 'Example USB-SERIAL CH340 (COM5)', class: 'Ports', signed: false, flags: ['unsigned'], driver: 'CH341SER_A64' }),
  dev({ id: 'pci/0000:00:1f.4', name: 'Intel SMBus', class: 'SMBus', status: 'no_driver', flags: ['no_driver'], modalias: 'pci:v00008086d000051A3' }),
  dev({ id: 'pci/0000:01:00.0', name: 'NVIDIA', class: 'Display', module: 'nvidia', taint: 'POE', flags: ['unsigned', 'tainted'] }),
];
const mods: Module[] = [
  { name: 'nvidia', size: 56823808, refcount: 1, used_by: ['nvidia_modeset'], state: 'Live', version: '550.54.14', srcversion: null, taint: 'POE', taint_meaning: [], devices: 1 },
  { name: 'i915', size: 4136960, refcount: 3, used_by: [], state: 'Live', version: null, srcversion: null, taint: null, taint_meaning: [], devices: 1 },
];

describe('model (fixture data)', () => {
  it('filters by view, class, status and search words', () => {
    expect(filterDevices(fixture, 'all', null, 'all', '').length).toBe(4);
    expect(filterDevices(fixture, 'problem', null, 'all', '').map((d) => d.name)).toEqual(['Example Realtek PCIe GbE']);
    expect(filterDevices(fixture, 'unsigned', null, 'all', '').length).toBe(2);
    expect(filterDevices(fixture, 'all', 'Ports', 'all', '').length).toBe(1);
    expect(filterDevices(fixture, 'all', null, 'no_driver', '').map((d) => d.id)).toEqual(['pci/0000:00:1f.4']);
    expect(filterDevices(fixture, 'all', null, 'all', 'ven_10ec oem12').length).toBe(1);
    expect(filterDevices(fixture, 'all', null, 'all', 'cannot start').length).toBe(1);
    expect(filterDevices(fixture, 'all', null, 'all', '51a3').length).toBe(1);
    expect(filterModules(mods, 'modeset').map((m) => m.name)).toEqual(['nvidia']);
    expect(matches('  ', 'x')).toBe(true);
  });

  it('counts views and classes', () => {
    const c = viewCounts(fixture, mods);
    expect([c.all, c.problem, c.unsigned, c.no_driver, c.not_present, c.tainted, c.modules]).toEqual([4, 1, 2, 1, 0, 1, 2]);
    expect(classCounts(fixture)).toEqual([['Display', 1], ['Net', 1], ['Ports', 1], ['SMBus', 1]]);
  });

  it('groups classes that differ only in case and keeps the most common spelling', () => {
    const list = [
      dev({ id: 'a', class: 'Net' }), dev({ id: 'b', class: 'NET' }), dev({ id: 'c', class: 'Net' }), dev({ id: 'd', class: 'net ' }),
      dev({ id: 'e', class: 'USB' }), dev({ id: 'f', class: 'USB' }), dev({ id: 'g', class: 'Usb' }), dev({ id: 'h', class: 'MEDIA' }),
      dev({ id: 'i', class: 'DISPLAY' }), dev({ id: 'j', class: 'Display' }), dev({ id: 'k', class: null }),
    ];
    expect(classCounts(list)).toEqual([['', 1], ['DISPLAY', 2], ['MEDIA', 1], ['Net', 4], ['USB', 3]]);
    expect(filterDevices(list, 'all', 'Net', 'all', '').map((d) => d.id)).toEqual(['a', 'b', 'c', 'd']);
    expect(filterDevices(list, 'all', 'usb', 'all', '').length).toBe(3);
    expect(filterDevices(list, 'all', '', 'all', '').map((d) => d.id)).toEqual(['k']);
  });

  it('formats numbers, dates and paths for de-CH and en-GB', () => {
    expect(fmtInt(1234567, 'de')).toBe('1’234’567');
    expect(fmtInt(1234567, 'en')).toBe('1,234,567');
    expect(fmtKib(56823808, 'de')).toBe('55’492.0 KiB');
    expect(fmtKib(1280, 'en')).toBe('1.3 KiB');
    expect(fmtKib(null, 'en')).toBe('–');
    expect(fmtDate('2026-12-03', 'de')).toBe('03.12.2026');
    expect(fmtDate('2026-12-03', 'en')).toBe('03/12/2026');
    expect(fmtDate(null, 'en')).toBe('–');
    expect(fmtDateTime(1796026500, 'de')).toBe('30.11.2026 08:15');
    expect(exportName(1796026500, 'csv')).toBe('opendriver-20261130-081500.csv');
    expect(joinPath('C:\\Users\\x\\exports', 'a.csv')).toBe('C:\\Users\\x\\exports\\a.csv');
    expect(joinPath('/tmp/exports/', 'a.csv')).toBe('/tmp/exports/a.csv');
  });

  it('sorts and maps tones', () => {
    expect(sortBy([{ v: 2 }, { v: null }, { v: 1 }], (r) => r.v, 'asc').map((r) => r.v)).toEqual([1, 2, null]);
    expect(sortBy([{ v: 2 }, { v: null }, { v: 1 }], (r) => r.v, 'desc').map((r) => r.v)).toEqual([2, 1, null]);
    expect(statusTone('problem')).toBe('ou-error');
    expect(statusTone(null)).toBe('');
  });

  it('filters and counts changes and picks what to compare', () => {
    const ch = (o: Partial<Change>): Change => ({ key: 'k', id: 'x', previous_id: null, name: 'X', class: null, what: ['added'], fields: [], ...o });
    const list = [
      ch({ name: 'GPU', class: 'Display', what: ['status', 'driver'], fields: [{ what: 'driver', field: 'version', old: '1.0', new: '2.0' }] }),
      ch({ name: 'Webcam', id: 'usb/1-9', previous_id: 'usb/1-7', what: ['moved'] }),
      ch({ name: 'Stick' }),
    ];
    expect(filterChanges(list, 'driver', '').map((c) => c.name)).toEqual(['GPU']);
    expect(filterChanges(list, 'all', '1-7').map((c) => c.name)).toEqual(['Webcam']);
    expect(filterChanges(list, 'all', 'display 2.0').map((c) => c.name)).toEqual(['GPU']);
    expect(whatCounts(list)).toEqual({ added: 1, removed: 0, moved: 1, driver: 1, status: 1, signature: 0 });
    const snap = (id: string, bad = false): SnapshotEntry => ({ id, kind: 'auto', created_at: 0, devices: bad ? null : 1, errors: 0, unreadable: bad ? { reason: 'damaged', detail: '' } : null });
    expect(defaultSides([])).toBeNull();
    expect(defaultSides([snap('a', true)])).toBeNull();
    expect(defaultSides([snap('a', true), snap('b')])).toEqual(['b', 'now']);
    expect(defaultSides([snap('c'), snap('a', true), snap('b')])).toEqual(['b', 'now']);
    expect(changesName(1796026500)).toBe('opendriver-changes-20261130-081500.csv');
  });
});
