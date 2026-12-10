import { describe, expect, it } from 'vitest';
import { KINDS } from './api';
import { dicts, translate } from './i18n';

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

  it('fills placeholders', () => {
    expect(translate('en', 'aiItems', { n: 3, m: 25 })).toBe('3 of 25 questions are AI-generated');
    expect(translate('de', 'aiItems', { n: 3, m: 25 })).toBe('3 von 25 Fragen sind KI-erzeugt');
  });

  it('labels every value the core emits', () => {
    const keys = Object.keys(dicts.en);
    for (const k of KINDS) expect(keys).toContain(`kind.${k}`);
    for (const s of ['ok', 'error', 'duplicate']) expect(keys).toContain(`rowStatus.${s}`);
    for (const o of ['all', 'user', 'imported', 'ai', 'not_ai']) expect(keys).toContain(`originFilter.${o}`);
    for (const m of ['exact', 'normalised']) expect(keys).toContain(`match.${m}`);
    for (const v of ['library', 'practice', 'exam', 'history', 'stats', 'material']) expect(keys).toContain(`view.${v}`);
  });
});
