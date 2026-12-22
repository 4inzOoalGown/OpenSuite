import { describe, expect, it } from 'vitest';
import { dicts, translate } from './i18n';
import { trError, workText } from './labels';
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

  it('builds work descriptions from the core spec', () => {
    const t = (l: 'en' | 'de') => (k: keyof typeof dicts.en, v?: Record<string, string | number>) => translate(l, k, v);
    expect(workText(t('en'), 'cpu.integer.single', { size: 1048576, rounds: 24 }, 'en-GB')).toBe('24 × sort of 1,048,576 pseudo-random 32-bit keys');
    expect(workText(t('de'), 'cpu.sha256.multi', { size: 33554432, rounds: 12 }, 'de-CH')).toBe('12 × SHA-256 über 32 MiB pseudozufällige Daten');
    expect(workText(t('en'), 'memory.copy', { mib: 256, passes: 32, steps: 1, lines: 1 }, 'en-GB')).toBe('32 × copy of 128 MiB within a 256 MiB buffer');
    expect(workText(t('de'), 'storage.rand_read', { file_mib: 256, seconds: 3 }, 'de-CH')).toBe('4-KiB-Lesezugriffe an zufälligen Stellen, Warteschlangentiefe 1, 3 s');
  });

  it('translates known core errors and keeps unknown ones', () => {
    const de = (k: keyof typeof dicts.en, v?: Record<string, string | number>) => translate('de', k, v);
    expect(trError(de, '/dev is a device or system path. OpenBench only writes a temporary test file into a normal folder and never opens raw devices.')).toContain('/dev ist ein Geräte- oder Systempfad');
    expect(trError(de, 'not enough free space in /x: the test file needs 1024 MiB plus a 64 MiB margin, 10 MiB are free')).toBe('Zu wenig freier Speicher in /x: Die Testdatei braucht 1024 MiB plus 64 MiB Reserve, frei sind 10 MiB');
    expect(trError(de, 'stopped by the thermal safeguard: CPU temperature 97.0 °C is above the limit')).toContain('97.0 °C');
    expect(trError(de, 'something else')).toBe('something else');
  });
});
