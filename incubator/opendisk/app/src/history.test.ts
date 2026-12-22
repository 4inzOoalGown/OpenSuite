import { describe, expect, it } from 'vitest';
import type { DeviceSnapshot, Snapshot } from './api';
import { DAY, domain, gapLimit, nearest, points, runs, writtenPerDay, yRange } from './history';

const drive = (key: string, extra: Partial<DeviceSnapshot> = {}): DeviceSnapshot => ({
  key, name: 'n', temperature_c: null, power_on_hours: null, power_cycles: null, percentage_used: null, available_spare: null, media_errors: null, data_written_bytes: null, data_read_bytes: null, ...extra,
});
const snap = (at: number, ...devices: DeviceSnapshot[]): Snapshot => ({ at, source: 's', devices });

describe('periods', () => {
  it('cuts the range and keeps at least a day for all', () => {
    const now = 1000 * DAY;
    expect(domain('7d', 0, now)).toEqual([993 * DAY, now]);
    expect(domain('30d', 0, now)).toEqual([970 * DAY, now]);
    expect(domain('1y', 0, now)).toEqual([635 * DAY, now]);
    expect(domain('all', 5 * DAY, now)).toEqual([5 * DAY, now]);
    expect(domain('all', now, now)).toEqual([999 * DAY, now]);
  });
  it('keeps the borders, sorts by time and treats a replaced drive as a new one', () => {
    const h = [snap(30, drive('a', { temperature_c: 3 })), snap(10, drive('a', { temperature_c: 1 })), snap(20, drive('b', { temperature_c: 9 })), snap(9, drive('a', { temperature_c: 0 })), snap(31, drive('a'))];
    expect(points(h, 'a', (d) => d.temperature_c, 10, 30)).toEqual([{ at: 10, value: 1 }, { at: 20, value: null }, { at: 30, value: 3 }]);
  });
  it('reads lines without the newer fields as no value', () => {
    expect(points([snap(1, drive('a'))], 'a', (d) => d.reallocated_sectors, 0, 2)).toEqual([{ at: 1, value: null }]);
  });
});

describe('gaps', () => {
  it('breaks the line at missing values and long pauses', () => {
    const p = [0, 1, 2, 3, 6, 7].map((d) => ({ at: d * DAY, value: d === 2 ? null : d }));
    const r = runs(p, 2 * DAY);
    expect(r.runs.map((x) => x.map((y) => y.value))).toEqual([[0, 1], [3], [6, 7]]);
    expect(r.gaps).toEqual([[DAY, 3 * DAY], [3 * DAY, 6 * DAY]]);
    expect(runs([{ at: 0, value: 1 }, { at: 2 * DAY, value: 1 }], 2 * DAY).gaps).toEqual([]);
    expect(runs([{ at: 0, value: 1 }, { at: 2 * DAY + 1, value: 1 }], 2 * DAY).gaps).toHaveLength(1);
    expect(runs([], DAY)).toEqual({ runs: [], gaps: [] });
  });
  it('allows longer pauses in longer periods', () => {
    expect(gapLimit(7 * DAY)).toBe(2 * DAY);
    expect(gapLimit(365 * DAY)).toBeCloseTo(14.6 * DAY);
  });
});

describe('data written per day', () => {
  const p = (d: number, value: number | null) => ({ at: d * DAY, value });
  it('gives a daily value and an average over the measured time', () => {
    const r = writtenPerDay([p(0, 100), p(0.5, 120), p(1, 200), p(2, 250), p(3, null)], 2 * DAY);
    expect(r.bars.map((b) => b.value)).toEqual([100, 50]);
    expect(r.average).toBe(75);
    expect(r.days).toBe(2);
  });
  it('shows a pause as a gap but counts it in the average', () => {
    const r = writtenPerDay([p(0, 0), p(1, 10), p(11, 120)], 2 * DAY);
    expect(r.bars).toHaveLength(1);
    expect(r.gaps).toEqual([[DAY, 11 * DAY]]);
    expect(r.average).toBeCloseTo(120 / 11);
  });
  it('leaves out a counter that was reset and too short a time', () => {
    const r = writtenPerDay([p(0, 1000), p(1, 1100), p(2, 5), p(3, 25)], 2 * DAY);
    expect(r.bars.map((b) => b.value)).toEqual([100, 20]);
    expect(r.average).toBe(60);
    expect(writtenPerDay([p(0, 0), p(0.1, 500)], 2 * DAY)).toMatchObject({ bars: [], average: null });
    expect(writtenPerDay([], DAY).average).toBeNull();
  });
});

describe('axis', () => {
  it('starts counters and percentages at zero', () => {
    expect(yRange([3, 4], 'percent')).toEqual([0, 100]);
    expect(yRange([120], 'percent')).toEqual([0, 120]);
    expect(yRange([0], 'count')).toEqual([0, 1]);
    expect(yRange([30, 40], 'fit')).toEqual([30, 40]);
    expect(yRange([30], 'fit')).toEqual([29, 31]);
  });
  it('finds the closest reading', () => {
    expect(nearest([{ at: 1 }, { at: 5 }], 4)).toEqual({ at: 5 });
    expect(nearest([], 4)).toBeNull();
  });
});
