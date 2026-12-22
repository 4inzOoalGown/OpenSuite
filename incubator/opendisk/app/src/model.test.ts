import { describe, expect, it } from 'vitest';
import type { Avail, Device, Health, Partition, SmartAttribute, Snapshot } from './api';
import { attention, criticalWarnings, deviceKey, matches, sensorRows, formatBytes, formatTime, linePath, mediaKind, range, reportName, segments, series, smartState, unallocated, val } from './model';

const na = <T,>(reason = 'x', code?: string): Avail<T> => ({ state: 'unavailable', reason, code });
const ok = <T,>(value: T): Avail<T> => ({ state: 'available', value });
const MB = 1024 * 1024;

const part = (n: number, start: number, size: number): Partition => ({
  name: `p${n}`, number: ok(n), start, size, type_id: na(), kind: na(), label: na(), file_system: na(), mount: na('not mounted', 'not_mounted'), used: na(), free: na(),
});

const health = (extra: Partial<Health> = {}): Health => ({
  temperature_c: na(), warning_temperature_c: na(), critical_temperature_c: na(), max_temperature_c: na(), sensors: [], power_on_hours: na(), power_cycles: na(), smart: na(),
  wear_percent: na(), reported_status: na(), origins: {},
  errors: { read_total: na(), read_corrected: na(), read_uncorrected: na(), write_total: na(), write_corrected: na(), write_uncorrected: na(), logged_errors: na(), kernel_io_errors: na() },
  nvme: { critical_warning: na(), warning_temp_minutes: na(), critical_temp_minutes: na(), available_spare: na(), available_spare_threshold: na(), percentage_used: na(), media_errors: na(), data_read_bytes: na(), data_written_bytes: na(), unsafe_shutdowns: na(), error_log_entries: na() },
  ...extra,
});

const dev = (extra: Partial<Device> = {}): Device => ({
  name: 'nvme0n1', size: 1000 * MB, model: ok('Example'), vendor: na(), serial: ok('S1'), firmware: na(), transport: ok('nvme'), rotational: ok(false),
  removable: false, read_only: false, sector_size: ok(512), partition_style: ok('gpt'), partitions: [], mounts: [], state: na(), sources: [],
  health: health(),
  ...extra,
});

describe('partition map', () => {
  it('adds unallocated gaps and the free tail, ignoring alignment gaps', () => {
    const d = dev({ partitions: [part(2, 300 * MB, 400 * MB), part(1, 1 * MB, 100 * MB)] });
    const s = segments(d);
    expect(s.map((x) => x.type)).toEqual(['partition', 'free', 'partition', 'free']);
    expect(s[0].partition!.name).toBe('p1');
    expect(s[1]).toMatchObject({ start: 101 * MB, size: 199 * MB });
    expect(s[3]).toMatchObject({ start: 700 * MB, size: 300 * MB });
    expect(unallocated(d)).toBe(499 * MB);
  });
  it('shows a whole-disk file system or a free disk when there are no partitions', () => {
    expect(segments(dev({ mounts: ['/'] }))).toEqual([{ type: 'whole', start: 0, size: 1000 * MB }]);
    expect(segments(dev())[0].type).toBe('free');
    expect(segments(dev({ size: 0 }))).toEqual([]);
  });
});

describe('health helpers', () => {
  it('decodes NVMe critical warning bits', () => {
    expect(criticalWarnings(0)).toEqual([]);
    expect(criticalWarnings(0b1001)).toEqual(['spare', 'readOnly']);
  });
  it('compares SMART values with thresholds without inventing a score', () => {
    const a = (current: number, worst: number, threshold: Avail<number>): SmartAttribute => ({ id: 5, name: 'x', flags: 0, prefailure: true, current, worst, threshold, raw: 0 });
    expect(smartState(a(100, 100, ok(36)))).toBe('ok');
    expect(smartState(a(30, 30, ok(36)))).toBe('failing');
    expect(smartState(a(90, 20, ok(36)))).toBe('failedBefore');
    expect(smartState(a(90, 90, ok(0)))).toBe('ok');
    expect(smartState(a(90, 90, na()))).toBe('unknown');
  });
  it('reads values and media kind', () => {
    expect(val(ok(3))).toBe(3);
    expect(val(na())).toBeNull();
    expect(mediaKind(dev())).toBe('ssd');
    expect(mediaKind(dev({ rotational: ok(true) }))).toBe('hdd');
    expect(mediaKind(dev({ rotational: na() }))).toBeNull();
    expect(deviceKey(dev())).toBe('nvme0n1#S1');
    expect(deviceKey(dev({ serial: na() }))).toBe('nvme0n1');
  });
});

describe('history series', () => {
  const h: Snapshot[] = [10, 20, 30].map((at, i) => ({
    at, source: 's', devices: [{ key: 'k', name: 'n', temperature_c: i === 1 ? null : 30 + i, power_on_hours: 100 + i, power_cycles: null, percentage_used: null, available_spare: null, media_errors: null, data_written_bytes: null, data_read_bytes: null }],
  }));
  it('keeps gaps where a value was unavailable', () => {
    const t = series(h, 'k', (d) => d.temperature_c);
    expect(t.map((p) => p.value)).toEqual([30, null, 32]);
    expect(linePath(t, 100, 10, 30, 32)).toBe('M0.0,10.0 M100.0,0.0');
    expect(series(h, 'other', (d) => d.power_on_hours).every((p) => p.value === null)).toBe(true);
    expect(range(t)).toEqual([30, 32]);
    expect(range([{ at: 0, value: 5 }])).toEqual([4, 6]);
    expect(range([])).toBeNull();
  });
});

describe('formatting', () => {
  it('uses decimal units and Swiss grouping', () => {
    expect(formatBytes(512, 'en-GB')).toBe('512 B');
    expect(formatBytes(1_000_204_886_016, 'en-GB')).toBe('1.00 TB');
    expect(formatBytes(512_110_190_592, 'de-CH')).toBe('512.1 GB');
    expect(formatBytes(1_234_567_000_000_000, 'de-CH')).toMatch(/^1['’]234\.57 TB$/);
    expect(formatBytes(null, 'en-GB')).toBe('–');
  });
  it('formats dates as in Switzerland', () => {
    const s = Date.UTC(2026, 11, 3, 9, 5) / 1000;
    expect(formatTime(s, 'de-CH')).toMatch(/^03\.12\.2026/);
  });
  it('names report files by format', () => {
    const at = new Date(Date.UTC(2026, 11, 9, 12, 0, 0));
    expect(reportName('text', at)).toBe('opendisk-report-2026-12-09-12-00-00.txt');
    expect(reportName('html', at)).toBe('opendisk-report-2026-12-09-12-00-00.html');
  });
});

describe('health overview helpers', () => {
  it('flags only what the device or OS reported', () => {
    expect(attention(health())).toBe('unknown');
    expect(attention(health({ reported_status: ok({ status: 'passed', origin: 'smartctl' }) }))).toBe('ok');
    expect(attention(health({ reported_status: ok({ status: 'warning', origin: 'wmi_physical_disk' }) }))).toBe('warn');
    expect(attention(health({ reported_status: ok({ status: 'failed', origin: 'smartctl' }) }))).toBe('bad');
    const h = health();
    h.nvme.critical_warning = ok(4);
    expect(attention(h)).toBe('bad');
    const e = health({ reported_status: ok({ status: 'healthy', origin: 'wmi_physical_disk' }) });
    e.errors.read_uncorrected = ok(2);
    expect(attention(e)).toBe('warn');
    const s = health({ smart: ok([{ id: 5, name: 'x', flags: 0, prefailure: true, current: 9, worst: 9, threshold: ok(10), raw: 0 }]) });
    expect(attention(s)).toBe('bad');
  });

  it('lists every sensor with its drive and marks the primary one', () => {
    const a = dev({ health: health({ sensors: [{ label: 'nvme Composite', current_c: 40, origin: 'hwmon', location: '/x' }, { label: 'nvme Sensor 1', current_c: 45, origin: 'hwmon', location: '/y' }] }) });
    const b = dev({ name: 'sda' });
    const rows = sensorRows([a, b]);
    expect(rows.map((r) => [r.device.name, r.label, r.primary])).toEqual([['nvme0n1', 'nvme Composite', true], ['nvme0n1', 'nvme Sensor 1', false]]);
  });

  it('filters case-insensitively over several fields', () => {
    expect(matches('', 'a')).toBe(true);
    expect(matches('SDA', 'sda1', null)).toBe(true);
    expect(matches('ntfs', 'sda1', undefined, 'ext4')).toBe(false);
    expect(reportName('csv', new Date(Date.UTC(2026, 11, 9, 12, 0, 0)))).toBe('opendisk-report-2026-12-09-12-00-00.csv');
  });
});
