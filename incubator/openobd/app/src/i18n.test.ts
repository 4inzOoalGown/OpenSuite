import { describe, expect, it } from 'vitest';
import { parseError } from './api';
import { dicts, translate, translateError, type Key } from './i18n';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n').replace(/\r\n/g, '\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/openobd-core/src/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(200);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
    for (const v of ['connection', 'vehicle', 'dtcs', 'live', 'graphs', 'logs', 'reports', 'profiles']) expect(`view.${v}` in dicts.en, v).toBe(true);
  });

  it('every error code, scenario, monitor, reason and consequence of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    for (const c of ['required', 'invalid', 'not_found', 'io']) codes.add(c);
    expect(codes.size).toBeGreaterThan(20);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
    const reasons = new Set([...core.matchAll(/none\("([a-z_]+)"\)|then_some\("([a-z_]+)"\)/g)].map((m) => m[1] ?? m[2]));
    expect(reasons.size).toBeGreaterThan(2);
    for (const r of reasons) expect(`reason.${r}` in dicts.en, r).toBe(true);
    const lists = [...core.matchAll(/const (?:SPARK|COMPRESSION)[^=]*= \[([^\]]*)\]/g)].map((m) => m[1]).join(',') + ',"misfire","fuel_system","components"';
    const monitors = new Set([...lists.matchAll(/"([a-z_0-9]+)"/g)].map((m) => m[1]));
    expect(monitors.size).toBeGreaterThan(12);
    for (const m of monitors) expect(`monitor.${m}` in dicts.en, m).toBe(true);
    for (const s of ['can11', 'can29', 'iso9141', 'no_vehicle']) expect(`scenario.${s}` in dicts.en, s).toBe(true);
    for (const c of ['dtcs_erased', 'freeze_frame_erased', 'readiness_reset', 'inspection', 'permanent_stay', 'mil_off']) expect(`cons.${c}` in dicts.en, c).toBe(true);
    for (const r of ['africa', 'asia', 'europe', 'north_america', 'oceania', 'south_america']) expect(`region.${r}` in dicts.en, r).toBe(true);
  });

  it('translates adapter errors with Swiss number formats', () => {
    expect(translateError('de', { code: 'timeout', message: '', params: { command: '010C', ms: 2000 } }, 'de-CH')).toBe('Der Adapter hat 010C nicht innert 2’000 ms beantwortet');
    expect(translateError('en', { code: 'engine_running', message: '', params: { rpm: 812 } }, 'en-GB')).toBe('The engine is running (812 rpm). Switch it off and leave the ignition on.');
    expect(translateError('de', { code: 'required', message: '', params: { field: 'port_' } }, 'de-CH')).toBe('Schnittstelle ist erforderlich');
    expect(translateError('en', parseError(new Error('{"code":"open_failed","message":"m","params":{"target":"/dev/ttyUSB9","detail":"No such file"}}')), 'en-GB')).toBe('Could not open /dev/ttyUSB9: No such file');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
    expect(translate('de', 'liveRunning', { n: 4, i: 500, c: 212 })).toBe('4 Werte · alle 500 ms · Zyklus 212 ms');
  });
});
