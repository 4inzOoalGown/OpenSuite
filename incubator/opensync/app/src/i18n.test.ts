import { describe, expect, it } from 'vitest';
import { codeText, dicts, skipText, translate, translateError, type Key, type Tr } from './i18n';
import { parseError } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/opensync-core/src/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');
const tDe: Tr = (k, v) => translate('de', k, v);

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    expect(Object.keys(dicts.de).length).toBe(Object.keys(dicts.en).length);
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'nFiles', { n: '1' })).toBe('1 file');
    expect(translate('en', 'nFiles', { n: '2' })).toBe('2 files');
    expect(translate('de', 'nBlocks', { n: 1 })).toBe('1 Block');
    expect(translate('de', 'nFiles', { n: '1’234' })).toBe('1’234 Dateien');
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(200);
    for (const k of used) expect(k in dicts.en, k).toBe(true);
    for (const s of ['missing', 'marker_missing', 'needs_decision', 'paused', 'unshared', 'syncing', 'synced', 'incomplete', 'error', 'remote_unavailable', 'waiting']) expect(`state.${s}` in dicts.en, s).toBe(true);
    for (const s of ['paused', 'syncing', 'error', 'ok', 'never']) expect(`dstate.${s}` in dicts.en, s).toBe(true);
    for (const s of ['synced', 'incomplete', 'error', 'paused', 'remote_unavailable']) expect(`fstate.${s}` in dicts.en, s).toBe(true);
    for (const s of ['limit', 'failed']) expect(`watch.${s}` in dicts.en, s).toBe(true);
    for (const s of ['files', 'conflicts', 'versions', 'deleted']) expect(`tab.${s}` in dicts.en, s).toBe(true);
  });

  it('every state, error code and skip reason of the core has a translation', () => {
    const codes = new Set([
      ...[...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]),
      ...[...core.matchAll(/code: "([a-z_]+)"/g)].map((m) => m[1]),
    ]);
    for (const c of ['required', 'invalid', 'not_found', 'io', 'network']) codes.add(c);
    expect(codes.size).toBeGreaterThan(40);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
    const skips = new Set([...core.matchAll(/reason: (?:format!\()?"([a-z_]+)[":]/g)].map((m) => m[1]).filter((r) => !['user', 'mass_deletion', 'local_mass_deletion'].includes(r)));
    expect(skips.size).toBeGreaterThan(3);
    for (const r of skips) expect(`skip.${r}` in dicts.en, r).toBe(true);
    const states = new Set([...core.matchAll(/^\s*"([a-z_]+)"\s*$/gm)].map((m) => m[1]));
    for (const s of ['marker_missing', 'needs_decision', 'remote_unavailable']) expect(states.has(s) || core.includes(`"${s}"`), s).toBe(true);
  });

  it('translates errors with field names and Swiss number formats', () => {
    expect(translateError('de', { code: 'required', message: '', params: { field: 'name' } }, 'de-CH')).toBe('Name ist erforderlich');
    expect(translateError('en', { code: 'too_long', message: '', params: { field: 'label', max: 1200 } }, 'en-GB')).toBe('Label: at most 1,200 characters');
    expect(translateError('de', { code: 'too_long', message: '', params: { field: 'label', max: 1200 } }, 'de-CH')).toBe('Bezeichnung: höchstens 1’200 Zeichen');
    expect(translateError('de', { code: 'out_of_range', message: '', params: { field: 'interval_secs', min: 5, max: 86400 } }, 'de-CH')).toBe('Synchronisationsintervall (Sekunden) liegt ausserhalb des Bereichs (5–86’400)');
    expect(translateError('en', parseError(new Error('{"code":"bad_address","message":"m","params":{"address":"nohost"}}')), 'en-GB')).toBe('Not a valid address with port: nohost');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
  });

  it('translates failure codes, including those reported by the other device', () => {
    expect(codeText(tDe, 'integrity', 'x')).toBe('Hash-Prüfung fehlgeschlagen; die Daten wurden verworfen');
    expect(codeText(tDe, 'peer_paused', 'x')).toBe('Der Ordner ist auf dem anderen Gerät angehalten');
    expect(codeText(tDe, 'peer_not_found', 'x')).toBe('Auf dem anderen Gerät: x');
    expect(codeText(tDe, 'peer_folder_busy', 'x')).toBe('Auf dem anderen Gerät: Ein anderer OpenSync-Prozess arbeitet an diesem Ordner');
    expect(codeText(tDe, 'peer_weird', 'raw')).toBe('Auf dem anderen Gerät: raw');
    expect(codeText(tDe, 'weird', 'raw')).toBe('raw');
    expect(codeText(tDe, 'case_clash', 'x')).toContain('Gross- und Kleinschreibung');
    expect(skipText(tDe, 'unreadable: denied')).toBe('nicht lesbar');
    expect(skipText(tDe, 'symlink')).toBe('symbolischer Link, wird nicht synchronisiert');
  });
});
