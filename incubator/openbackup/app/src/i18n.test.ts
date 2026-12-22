import { describe, expect, it } from 'vitest';
import { dicts, translate } from './i18n';

const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
const rust = Object.values(import.meta.glob<string>('../../crates/openbackup-core/src/*.rs', { query: '?raw', import: 'default', eager: true })).join('\n');
const found = (re: RegExp) => [...new Set([...rust.matchAll(re)].map((m) => m[1]))].sort();

describe('i18n', () => {
  it('has the same keys and placeholders in English and German', () => {
    const keys = Object.keys(dicts.en);
    expect(Object.keys(dicts.de).sort()).toEqual([...keys].sort());
    for (const k of keys) {
      const de = dicts.de[k as keyof typeof dicts.de];
      expect(de.trim(), k).not.toBe('');
      expect(vars(de), k).toEqual(vars(dicts.en[k as keyof typeof dicts.en]));
    }
  });

  it('fills placeholders', () => {
    expect(translate('en', 'selectionSummary', { n: 2, f: '3', b: '1 KiB' })).toBe('Items: 2 · files: 3 · 1 KiB');
    expect(translate('de', 'selectionSummary', { n: 2, f: '3', b: '1 KiB' })).toBe('Einträge: 2 · Dateien: 3 · 1 KiB');
  });

  it('labels every statistic, problem kind, phase, operation and outcome the core emits', () => {
    const keys = new Set(Object.keys(dicts.en));
    const stats = found(/\.stat\(\s*"([a-z_]+)"/g);
    const problems = [...found(/problem\(\s*"([a-z_]+)"/g), ...found(/=>\s*"([a-z_]+)",?\n/g).filter((k) => ['permission_denied', 'vanished', 'read_error'].includes(k)), 'chunk_missing', 'chunk_damaged'];
    const phases = found(/phase\s*=\s*"([a-z_]+)"/g).concat(found(/phase:\s*"([a-z_]+)"/g));
    expect(stats.length).toBeGreaterThan(20);
    expect(problems.length).toBeGreaterThan(20);
    for (const s of stats) expect(keys.has(`stat.${s}`), `stat.${s}`).toBe(true);
    for (const p of problems) expect(keys.has(`problem.${p}`), `problem.${p}`).toBe(true);
    for (const p of phases) expect(keys.has(`phase.${p}`), `phase.${p}`).toBe(true);
    for (const o of ['init', 'backup', 'restore', 'verify', 'forget', 'prune']) expect(keys.has(`op.${o}`)).toBe(true);
    for (const o of ['completed', 'warnings', 'damaged', 'cancelled', 'no_space', 'failed']) expect(keys.has(`outcome.${o}`)).toBe(true);
  });
});
