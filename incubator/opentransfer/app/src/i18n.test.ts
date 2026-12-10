import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob('../../crates/opentransfer-core/src/*.rs', { query: '?raw', import: 'default', eager: true })).replace(/\r\n/g, '\n');
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');
const has = (k: string) => k in dicts.en;

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
      expect(dicts.de[k], k).not.toContain('ß');
    }
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]));
    expect(used.size).toBeGreaterThan(150);
    for (const k of used) expect(has(k), k).toBe(true);
  });

  it('every dynamic key family is complete', () => {
    for (const v of ['all', 'active', 'requests', 'done', 'problems', 'devices', 'nearby', 'log']) expect(has(`view.${v}`), v).toBe(true);
    for (const v of ['all', 'active', 'requests', 'done', 'problems', 'devices']) expect(has(`empty.${v}`), v).toBe(true);
    for (const s of ['hashing', 'connecting', 'waiting', 'pending', 'running', 'completed', 'failed', 'interrupted', 'cancelled', 'cancelled_by_peer', 'declined', 'refused']) expect(has(`status.${s}`), s).toBe(true);
    for (const s of ['hashing', 'connecting', 'waiting', 'pending', 'running']) expect(has(`statusHelp.${s}`), s).toBe(true);
    for (const s of ['connecting', 'confirm', 'paired', 'rejected', 'rejected_by_peer', 'failed', 'timeout']) expect(has(`pair.${s}`), s).toBe(true);
    for (const s of ['rejected', 'rejected_by_peer', 'failed', 'timeout']) expect(has(`pairShort.${s}`), s).toBe(true);
    const fileStates = [...core.matchAll(/files\[i\]\.status = "([a-z]+)"\.into\(\)|fr\.status = "([a-z]+)"/g)].map((m) => m[1] ?? m[2]);
    expect(new Set(fileStates).size).toBeGreaterThan(5);
    for (const s of new Set([...fileStates, 'queued', 'sending', 'sent', 'verified', 'mismatch', 'already', 'receiving', 'notSent', 'stopped'])) expect(has(`file.${s}`), s).toBe(true);
    const kinds = new Set([...core.matchAll(/\.log\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    expect(kinds.size).toBeGreaterThan(10);
    for (const k of kinds) expect(has(`ev.${k}`) && has(`evHelp.${k}`), k).toBe(true);
  });

  it('every error code and refusal reason of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::(?:new|with)\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    codes.add('connection_lost');
    expect(codes.size).toBeGreaterThan(30);
    for (const c of codes) expect(has(`err.${c}`), c).toBe(true);
    const reasons = new Set([
      ...[...core.matchAll(/"reason"\],?\s*"([a-z_]+)"/g)].map((m) => m[1]),
      ...[...core.matchAll(/\.with\("reason", "([a-z_]+)"\)/g)].map((m) => m[1]),
      ...[...core.matchAll(/"reason": "([a-z_]+)"/g)].map((m) => m[1]),
      ...[...core.matchAll(/Err\("([a-z_]+)"\)/g)].map((m) => m[1]),
      ...[...core.matchAll(/fn validate_rel[\s\S]*?\n}\n/g)].flatMap((m) => [...m[0].matchAll(/"([a-z_]+)"/g)].map((x) => x[1])),
    ]);
    for (const r of ['unsafe_path', 'no_space', 'invalid_offer', 'declined', 'user', 'failed', 'receive_off', 'not_paired', 'wrong_code', 'expired', 'no_invite', 'self']) reasons.add(r);
    expect(reasons.size).toBeGreaterThan(20);
    for (const r of reasons) expect(has(`reason.${r}`), r).toBe(true);
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'nFiles', { n: 1 })).toBe('1 file');
    expect(translate('en', 'nFiles', { n: '1’234' })).toBe('1’234 files');
    expect(translate('de', 'nTransfers', { n: '1' })).toBe('1 Übertragung');
    expect(translate('de', 'nTransfers', { n: 3 })).toBe('3 Übertragungen');
  });

  it('translates errors with fields, reasons and Swiss number formats', () => {
    expect(translateError('de', { code: 'required', message: '', params: { field: 'device_name' } }, 'de-CH')).toBe('Gerätename ist erforderlich');
    expect(translateError('en', { code: 'too_long', message: '', params: { field: 'device_name', max: 1200 } }, 'en-GB')).toBe('Device name: at most 1,200 characters');
    expect(translateError('de', { code: 'too_long', message: '', params: { field: 'device_name', max: 1200 } }, 'de-CH')).toBe('Gerätename: höchstens 1’200 Zeichen');
    expect(translateError('en', parseError(new Error('{"code":"unsafe_path","message":"m","params":{"path":"../x","reason":"dot_component"}}')), 'en-GB')).toBe('Unsafe file name ../x: . or .. in path');
    expect(translateError('de', { code: 'pair_refused', message: '', params: { reason: 'wrong_code' } }, 'de-CH')).toBe('Das andere Gerät hat die Kopplung abgewiesen: falscher Code');
    expect(translateError('en', { code: 'fingerprint_mismatch', message: '', params: { address: '127.0.0.1:47100' } }, 'en-GB')).toContain('127.0.0.1:47100 presented a different key');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(translateError('en', { code: 'unreachable', message: '', params: { status: 502 } }, 'en-GB')).toBe('The OpenTransfer service is not reachable');
    expect(parseError('plain').code).toBe('other');
  });
});
