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
    expect(translate('en', 'counts', { n: 3, c: 2, t: 1 })).toBe('3 found · 2 complete · 1 truncated');
    expect(translate('de', 'counts', { n: 3, c: 2, t: 1 })).toBe('3 gefunden · 2 vollständig · 1 abgeschnitten');
  });

  it('labels every type, status, end and outcome the core emits', () => {
    const keys = Object.keys(dicts.en);
    for (const k of KINDS) expect(keys).toContain(`kind.${k}`);
    for (const s of ['complete', 'truncated']) expect(keys).toContain(`status.${s}`);
    for (const e of ['footer', 'length_field', 'max_size', 'end_of_image', 'invalid_data', 'next_header']) expect(keys).toContain(`end.${e}`);
    for (const o of ['completed', 'cancelled', 'no_space', 'failed']) expect(keys).toContain(`outcome.${o}`);
  });

  it('labels every file system value the core emits', () => {
    const keys = Object.keys(dicts.en);
    for (const f of ['fat12', 'fat16', 'fat32', 'ntfs', 'exfat', 'ext', 'bitlocker', 'luks', 'apfs', 'hfs', 'empty', 'unknown']) expect(keys).toContain(`fs.${f}`);
    for (const s of ['mbr', 'gpt', 'none']) expect(keys).toContain(`scheme.${s}`);
    for (const l of ['runs', 'resident', 'contiguous_assumed', 'empty', 'unreadable']) expect(keys).toContain(`layout.${l}`);
    for (const o of ['none', 'partial', 'full']) for (const k of [`ow.${o}`, `ow.${o}.long`]) expect(keys).toContain(k);
    for (const c of ['high', 'medium', 'low']) for (const k of [`conf.${c}`, `conf.${c}.why`]) expect(keys).toContain(k);
    for (const s of ['mft', 'folders', 'copy', 'done']) expect(keys).toContain(`stage.${s}`);
    for (const n of ['contiguity_assumed', 'first_char_unknown', 'short_name_only', 'in_deleted_folder', 'path_unknown', 'compressed', 'encrypted', 'sparse',
      'outside_volume', 'record_damaged', 'runs_incomplete', 'named_streams', 'folder_overwritten']) expect(keys).toContain(`note.${n}`);
  });
});
