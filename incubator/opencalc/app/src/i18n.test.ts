import { describe, expect, it } from 'vitest';
import { dicts, translate } from './i18n';

const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

describe('i18n', () => {
  it('has the same keys and placeholders in every language', () => {
    const keys = Object.keys(dicts.en);
    expect(Object.keys(dicts.de).sort()).toEqual([...keys].sort());
    for (const k of keys) {
      const de = dicts.de[k as keyof typeof dicts.de];
      expect(de.trim(), k).not.toBe('');
      expect(vars(de), k).toEqual(vars(dicts.en[k as keyof typeof dicts.en]));
    }
  });

  it('fills placeholders', () => {
    expect(translate('en', 'savedTo', { project: 'Workshop' })).toBe('Saved in Workshop');
    expect(translate('de', 'savedTo', { project: 'Werkstatt' })).toBe('In Werkstatt gespeichert');
    expect(translate('de', 'copyOf', { name: 'A' })).toBe('A (Kopie)');
  });

  it('describes every shortcut in both languages', () => {
    for (const k of Object.keys(dicts.en).filter((k) => k.startsWith('sc.'))) expect(dicts.de[k as keyof typeof dicts.de]).not.toBe(dicts.en[k as keyof typeof dicts.en]);
  });
});
