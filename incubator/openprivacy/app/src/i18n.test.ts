import { describe, expect, it } from 'vitest';
import { dicts, translate } from './i18n';
import { BAD_SNAPSHOTS, CATEGORIES, ENTRY_STATES, JOURNAL_STATES, STATES } from './model';

const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
const keys = Object.keys(dicts.en);

describe('i18n', () => {
  it('has the same keys and placeholders in both languages', () => {
    expect(Object.keys(dicts.de).sort()).toEqual([...keys].sort());
    for (const k of keys) {
      const de = dicts.de[k as keyof typeof dicts.de];
      expect(de.trim(), k).not.toBe('');
      expect(vars(de), k).toEqual(vars(dicts.en[k as keyof typeof dicts.en]));
      expect(de, k).not.toContain('ß');
    }
  });

  it('fills placeholders', () => {
    expect(translate('en', 'entriesOf', { n: 3, item: 'Startup apps' })).toBe('3 entries of «Startup apps»');
    expect(translate('de', 'sbCount', { n: 11, e: 1234 })).toBe('11 Einträge · 1234 Unterpunkte');
  });

  it('labels every value the core sends', () => {
    const need = [
      ...CATEGORIES.map((x) => `cat.${x}`), ...STATES.map((x) => `state.${x}`), ...ENTRY_STATES.map((x) => `entry.${x}`),
      ...['read', 'missing', 'denied', 'error'].map((x) => `read.${x}`), 'platform.windows', 'platform.linux', 'platform.none', 'origin.live', 'origin.fixture', 'origin.simulated',
      ...JOURNAL_STATES.map((x) => `js.${x}`), ...BAD_SNAPSHOTS.map((x) => `bad.${x}`),
    ];
    for (const k of need) expect(keys, k).toContain(k);
  });
});
