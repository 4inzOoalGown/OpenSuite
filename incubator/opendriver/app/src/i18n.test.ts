import { describe, expect, it } from 'vitest';
import { dicts, translate } from './i18n';
import { FIELDS, PAGES, STATUSES, VIEWS, WHATS } from './model';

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
    expect(translate('en', 'sbCount', { n: 25, p: 4, u: 1, m: 0 })).toBe('25 devices · 4 problems · 1 unsigned · 0 modules');
    expect(translate('de', 'problemCode', { c: 43 })).toBe('Code 43');
  });

  it('labels every value the core sends', () => {
    const need = [
      ...VIEWS.map((x) => `view.${x}`), ...STATUSES.map((x) => `status.${x}`),
      ...['problem', 'unsigned', 'no_driver', 'not_present', 'tainted'].map((x) => `flag.${x}`),
      ...PAGES.map((x) => `page.${x}`), ...WHATS.map((x) => `what.${x}`), ...FIELDS.map((x) => `field.${x}`),
      ...['damaged', 'newer', 'too_large', 'other_source', 'io'].map((x) => `bad.${x}`), 'kind.auto', 'kind.manual',
      'platform.windows', 'platform.linux', 'platform.none', 'origin.live', 'origin.fixture',
    ];
    for (const k of need) expect(keys, k).toContain(k);
  });

  it('says in both languages that no driver is installed or changed', () => {
    expect(dicts.en.aboutNone).toContain('does not install, update, replace or download drivers');
    expect(dicts.de.aboutNone).toContain('installiert, aktualisiert, ersetzt und lädt keine Treiber herunter');
  });
});
