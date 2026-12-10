import { describe, expect, it } from 'vitest';
import { dicts, translate, translateError, type Key } from './i18n';
import { parseError } from './api';

const raw = (m: Record<string, unknown>) => Object.values(m as Record<string, string>).join('\n');
const src = raw(import.meta.glob(['./*.tsx', '!./*.test.*'], { query: '?raw', import: 'default', eager: true }));
const core = raw(import.meta.glob(['../../crates/opendns-core/src/*.rs'], { query: '?raw', import: 'default', eager: true }));
const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(',');

function firstArgs(text: string) {
  const out: string[] = [];
  for (const m of text.matchAll(/\bt\(/g)) {
    let depth = 0;
    let i = m.index! + 2;
    const start = i;
    for (; i < text.length; i++) {
      const c = text[i];
      if (c === '(' || c === '{' || c === '[') depth++;
      else if (c === ')' || c === '}' || c === ']') { if (depth === 0) break; depth--; }
      else if (c === ',' && depth === 0) break;
    }
    out.push(text.slice(start, i));
  }
  return out;
}

describe('i18n', () => {
  it('German has every key with the same placeholders', () => {
    for (const k of Object.keys(dicts.en) as Key[]) {
      expect(dicts.de[k], k).toBeTruthy();
      expect(holes(dicts.de[k]), k).toBe(holes(dicts.en[k]));
    }
  });

  it('every key used in the UI exists, including both sides of conditional keys', () => {
    const args = firstArgs(src);
    const literal = new Set(args.flatMap((a) => [...a.matchAll(/(?<!(?:[=!]==|\?\?)\s*)'([A-Za-z][\w.-]*)'/g)].map((m) => m[1])));
    expect(literal.size).toBeGreaterThan(300);
    for (const k of literal) expect(k in dicts.en, k).toBe(true);
    const prefixes = new Set(args.flatMap((a) => [...a.matchAll(/`([\w.]+)\.\$\{/g)].map((m) => m[1])));
    expect(prefixes.size).toBeGreaterThan(10);
    for (const p of prefixes) expect(Object.keys(dicts.en).some((k) => k.startsWith(`${p}.`)), p).toBe(true);
    const navKeys = [...src.matchAll(/\{ h: '([\w.]+)'/g)].map((m) => m[1]);
    expect(navKeys.length).toBe(4);
    for (const k of navKeys) expect(k in dicts.en, k).toBe(true);
    for (const k of [...src.matchAll(/\['(ctr\.\w+)'/g)].map((m) => m[1])) expect(k in dicts.en, k).toBe(true);
  });

  it('has every value of enumerated keys', () => {
    const groups: Record<string, string[]> = {
      outcome: ['forwarded', 'cached', 'blocked', 'local', 'refused', 'rate_limited', 'failed', 'rejected'],
      cat: ['ads', 'tracking', 'malware', 'other', 'custom'], mode: ['in_process', 'external', 'stale', 'stopped'],
      scope: ['loopback', 'private', 'unspecified', 'public'], logmode: ['off', 'anonymised', 'full'], proto: ['udp', 'tcp', 'tls', 'https'],
      blockMode: ['null_ip', 'nxdomain', 'refused'], blockModeHint: ['null_ip', 'nxdomain', 'refused'], logModeHint: ['off', 'anonymised', 'full'],
      page: ['overview', 'log', 'stats', 'lists', 'rules', 'groups', 'records', 'upstreams', 'settings'], valueHint: ['A', 'AAAA', 'CNAME'],
      roots: ['system', 'webpki-roots'], kind: ['block', 'allow'], hint: ['privileged_port', 'port_in_use'],
    };
    for (const [g, vs] of Object.entries(groups)) for (const v of vs) expect(`${g}.${v}` in dicts.en, `${g}.${v}`).toBe(true);
    for (const k of [...core.matchAll(/"hint", "?([a-z_]+)"?\)/g)].map((m) => m[1])) expect(k).toBeTruthy();
  });

  it('every error code and field of the core has a translation', () => {
    const codes = new Set([...core.matchAll(/Error::new\(\s*"([a-z_]+)"/g)].map((m) => m[1]));
    for (const c of ['required', 'invalid', 'not_found', 'io', 'db']) codes.add(c);
    expect(codes.size).toBeGreaterThan(35);
    for (const c of codes) expect(`err.${c}` in dicts.en, c).toBe(true);
    const fields = new Set([
      ...[...core.matchAll(/"field",\s*"([a-z_.]+)"/g)].map((m) => m[1]),
      ...[...core.matchAll(/(?:invalid|required|check_text|check_id|check_https|parse_socket|too_many|out_of_range)\(\s*"([a-z_.]+)"/g)].map((m) => m[1]),
    ]);
    expect(fields.size).toBeGreaterThan(25);
    for (const f of fields) expect(`fld.${f}` in dicts.en, f).toBe(true);
  });

  it('uses the singular form for one and Swiss number formats', () => {
    expect(translate('en', 'recordsSub', { n: 1 })).toBe('1 record');
    expect(translate('en', 'recordsSub', { n: 2 })).toBe('2 records');
    expect(translate('de', 'logCleared', { n: '1’234' })).toBe('1’234 Protokolleinträge gelöscht');
  });

  it('translates errors with field names, hints and raw ports', () => {
    expect(translateError('de', { code: 'required', message: '', params: { field: 'list.name' } }, 'de-CH')).toBe('Name ist erforderlich');
    expect(translateError('de', { code: 'out_of_range', message: '', params: { field: 'limits.upstream_timeout_ms', min: 100, max: 30000 } }, 'de-CH')).toBe('Upstream-Zeitlimit: 100 bis 30’000');
    expect(translateError('en', { code: 'out_of_range', message: '', params: { field: 'limits.upstream_timeout_ms', min: 100, max: 30000 } }, 'en-GB')).toBe('Upstream timeout: 100 to 30,000');
    expect(translateError('en', { code: 'bind_failed', message: '', params: { address: '0.0.0.0', port: 5335, detail: 'in use', hint: 'port_in_use' } }, 'de-CH'))
      .toBe('Cannot listen on 0.0.0.0 port 5335: in use Another program probably uses this port.');
    expect(translateError('en', parseError(new Error('{"code":"public_bind","message":"m","params":{"field":"listen.address","value":"0.0.0.0"}}')), 'en-GB'))
      .toBe('0.0.0.0 can be reachable from the internet. Confirm public exposure to listen there.');
    expect(translateError('de', { code: 'something_new', message: 'raw text', params: {} }, 'de-CH')).toBe('raw text');
    expect(parseError('plain').code).toBe('other');
  });
});
