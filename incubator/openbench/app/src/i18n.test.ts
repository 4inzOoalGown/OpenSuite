import { describe, expect, it } from 'vitest';
import { dicts, translate } from './i18n';
import { areaText, blockedText, factValue, trError, workText } from './labels';
import { ALL_TESTS, parts } from './model';

const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

describe('i18n', () => {
  it('has the same keys and placeholders in every language', () => {
    const keys = Object.keys(dicts.en);
    expect(Object.keys(dicts.de).sort()).toEqual([...keys].sort());
    for (const k of keys) {
      expect(dicts.de[k as keyof typeof dicts.de].trim(), k).not.toBe('');
      expect(vars(dicts.de[k as keyof typeof dicts.de]), k).toEqual(vars(dicts.en[k as keyof typeof dicts.en]));
    }
  });

  it('labels every test, status, outcome, phase, verdict and warning the core emits', () => {
    const keys = Object.keys(dicts.en);
    for (const id of ALL_TESTS) {
      expect(keys).toContain(`test.${parts(id).kind}`);
      expect(keys).toContain(`work.${parts(id).kind}`);
    }
    for (const s of ['completed', 'cancelled', 'stopped', 'failed', 'not_run']) expect(keys).toContain(`status.${s}`);
    for (const o of ['completed', 'cancelled', 'thermal_stop', 'failed']) expect(keys).toContain(`outcome.${o}`);
    for (const p of ['prepare', 'warmup', 'measure', 'cleanup', 'done']) expect(keys).toContain(`phase.${p}`);
    for (const v of ['better', 'worse', 'noise', 'insufficient', 'missing']) expect(keys).toContain(`verdict.${v}`);
    for (const w of ['methodology', 'cpu', 'threads', 'build', 'os', 'work', 'memory', 'io_mode', 'storage', 'outcome']) expect(keys).toContain(`warn.${w}`);
    for (const k of ['ssd', 'hdd', 'unknown']) expect(keys).toContain(`kind.${k}`);
  });

  it('labels every change, status, fact and blocking code of then and now', () => {
    const keys = Object.keys(dicts.en);
    for (const c of ['same', 'faster', 'slower', 'partly_faster', 'partly_slower', 'mixed', 'insufficient', 'missing', 'not_comparable']) expect(keys).toContain(`change.${c}`);
    for (const s of ['no_reference', 'is_reference', 'older', 'not_completed', 'not_comparable']) expect(keys).toContain(`now.${s}`);
    for (const f of ['power_source', 'power_plan', 'cpu_load', 'temperature', 'app_version', 'os', 'kernel', 'ram_total', 'free_disk', 'drive']) expect(keys).toContain(`fact.${f}`);
    for (const w of ['cpu', 'target', 'logical_threads', 'profile', 'threads', 'build', 'work', 'memory', 'warmup', 'methodology', 'io_mode', 'storage']) expect(keys).toContain(`warn.${w}`);
  });

  it('says no more than the comparison rule allows', () => {
    const en = (k: keyof typeof dicts.en, v?: Record<string, string | number>) => translate('en', k, v);
    const de = (k: keyof typeof dicts.en, v?: Record<string, string | number>) => translate('de', k, v);
    const a = { category: null, tests: 16, faster: 0, slower: 2, insufficient: 0, blocked: [] };
    expect(areaText(en, { ...a, change: 'partly_slower' })).toBe('This computer is slower in 2 of 16 tests; the rest shows no clear difference.');
    expect(areaText(de, { ...a, slower: 0, change: 'same' })).toBe('Dieser Computer ist innerhalb der Streuung so schnell wie früher (verglichene Tests: 16).');
    expect(areaText(de, { ...a, category: 'memory', change: 'insufficient' })).toContain('zu wenige Messwerte');
    expect(blockedText(de, { code: 'profile', base: 'quick', other: 'standard' })).toBe('Unterschiedliches Profil: Schnell → Standard');
    const f = { code: 'power_source', state: 'not_recorded' as const, reference: null, run: 'battery' };
    expect(factValue(de, f, f.reference, 'de-CH')).toBe('nicht aufgezeichnet');
    expect(factValue(de, f, f.run, 'de-CH')).toBe('Akku');
    expect(factValue(en, { ...f, code: 'cpu_load' }, 45, 'en-GB')).toBe('45.0 %');
  });

  it('builds work descriptions from the core spec', () => {
    const t = (l: 'en' | 'de') => (k: keyof typeof dicts.en, v?: Record<string, string | number>) => translate(l, k, v);
    expect(workText(t('en'), 'cpu.integer.single', { size: 1048576, rounds: 24 }, 'en-GB')).toBe('24 × sort of 1,048,576 pseudo-random 32-bit keys');
    expect(workText(t('de'), 'cpu.sha256.multi', { size: 33554432, rounds: 12 }, 'de-CH')).toBe('12 × SHA-256 über 32 MiB pseudozufällige Daten');
    expect(workText(t('en'), 'memory.copy', { mib: 256, passes: 32, steps: 1, lines: 1 }, 'en-GB')).toBe('32 × copy of 128 MiB within a 256 MiB buffer');
    expect(workText(t('de'), 'storage.rand_read', { file_mib: 256, seconds: 3 }, 'de-CH')).toBe('4-KiB-Lesezugriffe an zufälligen Stellen, Warteschlangentiefe 1, 3 s');
    expect(workText(t('en'), 'memory.copy_mt', { mib: 256, passes: 128 }, 'en-GB')).toBe('128 × copy of 128 MiB within a 256 MiB buffer, split between all threads');
  });

  it('translates known core errors and keeps unknown ones', () => {
    const de = (k: keyof typeof dicts.en, v?: Record<string, string | number>) => translate('de', k, v);
    expect(trError(de, '/dev is a device or system path. OpenBench only writes a temporary test file into a normal folder and never opens raw devices.')).toContain('/dev ist ein Geräte- oder Systempfad');
    expect(trError(de, 'not enough free space in /x: the test file needs 1024 MiB plus a 64 MiB margin, 10 MiB are free')).toBe('Zu wenig freier Speicher in /x: Die Testdatei braucht 1024 MiB plus 64 MiB Reserve, frei sind 10 MiB');
    expect(trError(de, 'stopped by the thermal safeguard: CPU temperature 97.0 °C is above the limit')).toContain('97.0 °C');
    expect(trError(de, 'something else')).toBe('something else');
  });
});
