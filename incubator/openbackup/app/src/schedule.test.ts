import { describe, expect, it } from 'vitest';
import type { ScheduleRow } from './api';
import { translate } from './i18n';
import { defaultDestination, defaultSchedule, intervalMs, minutesParts, nextScheduled, savableSchedule, scheduleIssues, scheduleState } from './model';
import { intervalText, runOutcome } from './schedule';

const row = (x: Partial<ScheduleRow> = {}): ScheduleRow => ({
  id: 'p', name: 'Docs', repo: '/r', schedule: { ...defaultSchedule(), enabled: true }, destination: defaultDestination(),
  next_backup: null, next_verify: null, last_backup: null, last_verify: null, missed: null, status: null, encrypted: false, unlocked: true, ...x,
});
const run = (at: number, outcome: string) => ({ at, finished: at + 1, reason: 'scheduled' as const, outcome, message: null, report: null, snapshot: null });

describe('schedule', () => {
  it('computes intervals like the core', () => {
    expect(intervalMs('hourly', 5)).toBe(3_600_000);
    expect(intervalMs('daily', 5)).toBe(86_400_000);
    expect(intervalMs('weekly', 5)).toBe(604_800_000);
    expect(intervalMs('custom', 15)).toBe(900_000);
    expect(intervalMs('custom', 0)).toBe(60_000);
    expect(intervalMs('custom', 1e9)).toBe(40_320 * 60_000);
    expect(minutesParts(90)).toEqual({ n: 90, unit: 'min' });
    expect(minutesParts(120)).toEqual({ n: 2, unit: 'h' });
    expect(minutesParts(2880)).toEqual({ n: 2, unit: 'd' });
  });

  it('validates custom minutes and the sample size', () => {
    const s = defaultSchedule();
    expect(scheduleIssues(s)).toEqual([]);
    expect(scheduleIssues({ ...s, every: 'custom', minutes: 0 })).toEqual(['minutes']);
    expect(scheduleIssues({ ...s, every: 'custom', minutes: 40_321 })).toEqual(['minutes']);
    expect(scheduleIssues({ ...s, every: 'custom', minutes: 1.5 })).toEqual(['minutes']);
    expect(scheduleIssues({ ...s, verify: 'off', verify_every: 'custom', verify_minutes: 0 })).toEqual([]);
    expect(scheduleIssues({ ...s, verify: 'full', verify_every: 'custom', verify_minutes: 0 })).toEqual(['verifyMinutes']);
    expect(scheduleIssues({ ...s, verify: 'sampled', sample_percent: 0 })).toEqual(['sample']);
    expect(scheduleIssues({ ...s, verify: 'sampled', sample_percent: 101 })).toEqual(['sample']);
    const off = savableSchedule({ ...s, enabled: false, every: 'custom', minutes: NaN, verify_minutes: 0, sample_percent: 400 });
    expect([off.minutes, off.verify_minutes, off.sample_percent, off.every]).toEqual([60, 1440, 10, 'custom']);
    expect(savableSchedule({ ...s, enabled: true, minutes: 7 }).minutes).toBe(7);
  });

  it('derives the state shown in the schedule table', () => {
    expect(scheduleState(row({ schedule: defaultSchedule() }))).toBe('off');
    expect(scheduleState(row({ schedule: { ...defaultSchedule(), verify: 'full' } }))).toBe('off');
    expect(scheduleState(row())).toBe('waiting');
    expect(scheduleState(row({ last_backup: run(10, 'completed') }))).toBe('ok');
    expect(scheduleState(row({ last_backup: run(10, 'warnings') }))).toBe('warnings');
    expect(scheduleState(row({ last_backup: run(10, 'locked') }))).toBe('failed');
    expect(scheduleState(row({ last_backup: run(10, 'completed'), missed: 20 }))).toBe('missed');
    expect(scheduleState(row({ last_backup: run(30, 'completed'), missed: 20 }))).toBe('ok');
    expect(scheduleState(row({ encrypted: true, unlocked: false }))).toBe('needs_unlock');
    const down = { available: false, code: 'not_mounted', message: 'destination unavailable', checked: 1, mount_point: null, fs_type: null, free: null };
    expect(scheduleState(row({ status: down, encrypted: true, unlocked: false }))).toBe('unavailable');
  });

  it('finds the next run over all profiles', () => {
    expect(nextScheduled([])).toBeNull();
    const a = row({ id: 'a', next_backup: 500, next_verify: 300 });
    const b = row({ id: 'b', next_backup: 400 });
    expect(nextScheduled([a, b])).toEqual({ row: a, at: 300 });
  });

  it('labels intervals and run outcomes in both languages', () => {
    const en = (k: Parameters<typeof translate>[1], v?: Record<string, string | number>) => translate('en', k, v);
    const de = (k: Parameters<typeof translate>[1], v?: Record<string, string | number>) => translate('de', k, v);
    expect(intervalText(en, 'daily', 1)).toBe('Every day');
    expect(intervalText(en, 'custom', 120)).toBe('Every 2 h');
    expect(intervalText(de, 'custom', 45)).toBe('Alle 45 Min.');
    expect(runOutcome(en, 'locked')).toBe('Repository in use');
    expect(runOutcome(de, 'destination_unavailable')).toBe('Ziel nicht verfügbar');
    expect(runOutcome(en, 'completed')).toBe('Completed');
  });
});
