import { describe, expect, it } from 'vitest';
import { dicts, reasonKey, translate } from './i18n';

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
    const k = (Object.keys(dicts.en) as (keyof typeof dicts.en)[]).find((x) => vars(dicts.en[x]).length > 0)!;
    const filled = Object.fromEntries(vars(dicts.en[k]).map((v) => [v, 'X']));
    expect(translate('en', k, filled)).not.toMatch(/\{\w+\}/);
  });

  it('names the common reasons for unreadable folders', () => {
    expect(reasonKey('permission denied (Permission denied (os error 13))')).toBe('why.permission');
    expect(reasonKey('access denied: no permission, read-only')).toBe('why.permission');
    expect(reasonKey('no longer available (x)')).toBe('why.gone');
    expect(reasonKey('something else')).toBeNull();
  });
});
