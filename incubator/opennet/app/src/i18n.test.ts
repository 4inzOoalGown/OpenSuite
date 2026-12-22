import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/opennet-core/src/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');
const has = (k: string) => k in dicts.en;

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('uses the singular form for one', () => {
    expect(translate('en', 'targetsSub', { n: '1' })).toBe('1 target');
    expect(translate('en', 'targetsSub', { n: '2' })).toBe('2 targets');
    expect(translate('de', 'sbIssued', { n: '1’234' })).toBe('1’234 Anfragen gesendet');
  });

  it('every literal key used in the UI exists', () => {
    const used = new Set([
      ...[...src.matchAll(/\bt\('([^']+)'/g)].map((m) => m[1]),
      ...[...src.matchAll(/\bt\([^()]*\?\s*'([^']+)'\s*:\s*'([^']+)'/g)].flatMap((m) => [m[1], m[2]]),
    ]);
    expect(used.size).toBeGreaterThan(250);
    for (const k of used) expect(has(k), k).toBe(true);
    const fam: Record<string, string[]> = {
      nav: ['own', 'connection', 'internetlog', 'monitor', 'diagnostics', 'local', 'setup', 'targets', 'history', 'devices', 'topology', 'latency', 'trace', 'dns', 'snmp', 'bandwidth', 'interfaces', 'routes', 'scope', 'reports'],
      state: ['open', 'closed', 'timeout', 'unreachable', 'error', 'reply', 'unavailable'],
      method: ['auto', 'icmp', 'tcp', 'icmp+tcp', 'local', 'dns'],
      mech: ['icmp_dgram', 'icmp_win', 'udp_recverr'],
      hop: ['hop', 'reached', 'unreachable', 'no_reply'],
      class: ['loopback', 'private', 'link_local', 'shared', 'unique_local', 'public', 'forbidden'],
      source: ['neighbour', 'check'],
      range: ['1h', '24h', '7d', '30d', '90d'],
      node: ['host', 'interface', 'gateway', 'hop', 'device', 'target'],
      edge: ['local', 'route', 'neighbour', 'trace', 'inferred'],
      bwMode: ['up', 'down'],
      stepName: ['adapter', 'router', 'dns', 'internet'],
      stepAbout: ['adapter', 'router', 'dns', 'internet'],
      stepState: ['ok', 'problem', 'unchecked', 'none'],
      logKind: ['ok', 'internet', 'router', 'unmeasured'],
      snmpNote: ['limit_reached', 'not_increasing'],
    };
    for (const [f, xs] of Object.entries(fam)) for (const x of xs) expect(has(`${f}.${x}`), `${f}.${x}`).toBe(true);
  });

  it('every error code, reason, note and hop kind of the core has a translation', () => {
    const codes = new Set([
      ...[...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]),
      ...[...core.matchAll(/at\(\s*"([a-z_]+)"/g)].map((m) => m[1]),
      ...[...core.matchAll(/=> "((?:dns|snmp)_[a-z]+)"/g)].map((m) => m[1]),
      ...[...core.matchAll(/"(scope_unconfirmed|forbidden_target|out_of_scope)",/g)].map((m) => m[1]),
    ]);
    for (const c of ['required', 'invalid', 'not_found', 'io']) codes.add(c);
    expect(codes.size).toBeGreaterThan(45);
    for (const c of codes) expect(has(`err.${c}`), c).toBe(true);
    const reasons = new Set([
      ...[...core.matchAll(/reason: (?:Some\()?"([a-z_0-9]+)"/g)].map((m) => m[1]),
      ...[...core.matchAll(/unavailable: (?:Some\()?"([a-z_]+)"/g)].map((m) => m[1]),
      ...[...core.matchAll(/Some\("(icmp_[a-z_]+|trace_[a-z_]+|[a-z]+_unreadable|[a-z_]+_unsupported_os)"\)/g)].map((m) => m[1]),
      ...[...core.matchAll(/then_some\("([a-z_]+)"\)/g)].map((m) => m[1]),
      ...[...core.matchAll(/unwrap_or\("((?:icmp|trace)_[a-z0-9_]+)"\)/g)].map((m) => m[1]),
      'trace_error',
    ].filter((r) => !['icmp_dgram', 'icmp_win'].includes(r)));
    expect(reasons.size).toBeGreaterThan(8);
    for (const r of reasons) expect(has(`reason.${r}`), r).toBe(true);
    const notes = new Set([...core.matchAll(/notes(?:\.push\(|: vec!\[)"([a-z0-9_]+)"/g)].map((m) => m[1]));
    expect(notes.size).toBe(4);
    for (const n of notes) expect(has(`note.${n}`), n).toBe(true);
    const mech = new Set([...core.matchAll(/(?:mechanism|method): Some\("([a-z_]+)"\)/g)].map((m) => m[1]));
    expect(mech.size).toBe(3);
    for (const m of mech) expect(has(`mech.${m}`), m).toBe(true);
  });

  it('every step and hint of the connection check has a text', () => {
    const src2 = core.slice(core.indexOf('pub const ROUTER_PORT'));
    const body = src2.slice(0, src2.indexOf('mod tests'));
    const steps = new Set([...body.matchAll(/"((?:adapter|router|dns|internet)_[a-z_]+)"/g)].map((m) => m[1]).filter((x) => x !== 'router_no_internet' && x !== 'internet_away'));
    expect(steps.size).toBeGreaterThan(14);
    for (const x of [...steps, 'skipped', 'scope_unconfirmed', 'out_of_scope', 'forbidden_target']) expect(has(`step.${x}`), x).toBe(true);
    const explain = body.slice(body.indexOf('pub fn explain'));
    const hints = new Set([...explain.matchAll(/"([a-z_]+)"(?= (?:=>|\|))/g)].map((m) => m[1]));
    expect(hints.size).toBe(13);
    for (const x of hints) for (const f of ['hint', 'todo']) expect(has(`${f}.${x}`), `${f}.${x}`).toBe(true);
  });

  it('translates errors with field names and Swiss number formats', () => {
    expect(translateError('de', { code: 'limit_range', message: '', params: { field: 'host_interval_ms', min: 250, max: 60000 } }, 'de-CH')).toBe('Abstand pro Host (ms) muss zwischen 250 und 60’000 liegen');
    expect(translateError('en', { code: 'limit_range', message: '', params: { field: 'rate', min: 1, max: 10 } }, 'en-GB')).toBe('Probes per second must be between 1 and 10');
    expect(translateError('en', { code: 'out_of_scope', message: '', params: { ip: '8.8.8.8' } }, 'en-GB')).toBe('8.8.8.8 is outside the confirmed scope. No probe was sent.');
    expect(translateError('de', { code: 'out_of_scope', message: '', params: { target: 'example.org', resolved: '93.184.216.34' } }, 'de-CH')).toContain('example.org liegt ausserhalb');
    expect(translateError('en', parseError(new Error('{"code":"scope_unconfirmed","message":"m","params":{}}')), 'en-GB')).toBe('The scope is not confirmed. No probe was sent.');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
  });
});
