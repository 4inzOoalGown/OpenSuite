import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { api, type BwResult, type BwServer, type DnsResult, type Latency, type LogEntry, type SnmpCreds, type SnmpResult, type SystemLookup, type Trace } from './api';
import { SampleChart } from './charts';
import { Dot, Empty, Field, Frame, KV, Unavailable, useC } from './common';
import type { Key } from './i18n';
import { fmtBps, fmtBytes, fmtDate, fmtMs, fmtNumber, fmtPct, fmtTime } from './model';
import { Icon } from './ui';

export function useLogs<T>(kind: string) {
  const c = useC();
  const [logs, setLogs] = useState<LogEntry<T>[]>([]);
  const load = useCallback(async () => { try { setLogs(await api.logs<T>(kind, 50)); } catch (e) { c.fail(e); } }, [kind]);
  useEffect(() => { void load(); }, [load]);
  return [logs, load] as const;
}

export function Recent<T>({ logs, onPick, empty, label }: { logs: LogEntry<T>[]; onPick: (l: LogEntry<T>) => void; empty: string; label: (l: LogEntry<T>) => string }) {
  const { locale } = useC();
  if (!logs.length) return <p className="on-note on-pad">{empty}</p>;
  return (
    <ul className="on-recent">
      {logs.map((l) => (
        <li key={l.id}><button onClick={() => onPick(l)} title={label(l)}><span className="on-recent-t">{fmtDate(l.at, locale)}</span><span className="on-recent-s">{label(l)}</span></button></li>
      ))}
    </ul>
  );
}

export function ErrMsg({ err }: { err: string | null }) {
  return err ? <p className="ou-inline-msg ou-error on-msg" role="alert" data-error>{err}</p> : null;
}

function TargetInput({ value, onChange, label }: { value: string; onChange: (v: string) => void; label: string }) {
  const { targets } = useC();
  return (
    <>
      <input className="ou-input on-addr" list="on-target-list" aria-label={label} placeholder={label} value={value} onChange={(e) => onChange(e.target.value)} spellCheck={false} />
      <datalist id="on-target-list">{targets.map((r) => <option key={r.target.id} value={r.target.address}>{r.target.name}</option>)}</datalist>
    </>
  );
}

function Bar({ children, onRun }: { children: ReactNode; onRun: () => void }) {
  return <form className="on-toolbar" onSubmit={(e) => { e.preventDefault(); onRun(); }} noValidate>{children}</form>;
}

export function LatencyView() {
  const c = useC();
  const { t, locale, info } = c;
  const [addr, setAddr] = useState(c.prefill?.address ?? '');
  const [count, setCount] = useState(5);
  const [method, setMethod] = useState('auto');
  const [port, setPort] = useState(c.prefill?.port != null ? String(c.prefill.port) : '');
  const [res, setRes] = useState<Latency | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [logs, reload] = useLogs<Latency>('latency');
  useEffect(() => { if (c.prefill?.address) setAddr(c.prefill.address); }, [c.prefill]);
  const max = info?.caps.latency_count ?? 20;
  const run = async () => {
    setErr(null);
    const p = port.trim() ? Number(port) : null;
    if (p != null && !(Number.isInteger(p) && p >= 1 && p <= 65535)) { setErr(t('badPort')); return; }
    const tg = c.targets.find((r) => r.target.address === addr.trim());
    setRunning(true);
    try {
      const r = await api.latency({ ...(tg ? { id: tg.target.id } : { address: addr.trim() }), count, port: p, method });
      setRes(r);
      await reload();
    } catch (e) { setErr(c.tErr(e)); } finally { setRunning(false); }
  };
  const icmp = info?.icmp;
  const details = <Recent logs={logs} empty={t('noRuns')} onPick={(l) => setRes(l.data)}
    label={(l) => `${l.data.address} · ${t(`method.${l.data.method}` as Key)} · ${t('sentRecv', { s: l.data.stats.sent, r: l.data.stats.received })} · ${fmtMs(l.data.stats.avg_ms, locale)}`} />;
  return (
    <Frame title={t('nav.latency')} sub={t('latencySub')} details={details} detailsTitle={t('recentRuns')}>
      <Bar onRun={() => void run()}>
        <TargetInput value={addr} onChange={setAddr} label={t('field.targetAddress')} />
        <label className="on-inl">{t('field.count')}<input className="ou-input on-num" type="number" min={1} max={max} value={count} onChange={(e) => setCount(Math.max(1, Math.min(max, Number(e.target.value) || 1)))} /></label>
        <label className="on-inl">{t('field.method')}
          <select className="ou-select" value={method} onChange={(e) => setMethod(e.target.value)}>
            <option value="auto">{t('method.auto')}</option>
            <option value="icmp" disabled={!icmp?.available}>{t('method.icmp')}</option>
            <option value="tcp">{t('method.tcp')}</option>
          </select>
        </label>
        <label className="on-inl">{t('field.port')}<input className="ou-input on-num" inputMode="numeric" value={port} placeholder="443" onChange={(e) => setPort(e.target.value)} /></label>
        <button className="ou-btn ou-primary" type="submit" disabled={!addr.trim() || running}>{running ? <span className="ou-spinner" /> : <Icon name="play" />}{t('run')}</button>
      </Bar>
      <p className="on-method-note">
        {icmp?.available ? t('icmpAvailable', { m: t(`mech.${icmp.mechanism}` as Key) }) : <><Unavailable reason={icmp?.reason ?? 'icmp_error'} detail={icmp?.detail} /> · {t('tcpFallback')}</>}
      </p>
      <ErrMsg err={err} />
      <div className="ou-panel-body on-scroll">
        {!res ? <Empty title={t('noResult')} hint={t('latencyHint')} /> : (
          <div className="on-result" data-result="latency">
            <div className="on-summary">
              <span>{t('measuredWith')}: <b data-method={res.method}>{res.method === 'icmp' ? t('method.icmp') : t('tcpPort', { p: res.port ?? 0 })}</b></span>
              <span className="ou-mono">{res.address}{res.address !== res.ip ? ` → ${res.ip}` : ''}</span>
              <span>{t('sentRecv', { s: res.stats.sent, r: res.stats.received })}</span>
              <span>{t('loss')}: <b>{fmtPct(res.stats.loss_pct, locale)}</b></span>
              <span>{t('minAvgMax')}: <b>{fmtMs(res.stats.min_ms, locale)} / {fmtMs(res.stats.avg_ms, locale)} / {fmtMs(res.stats.max_ms, locale)}</b></span>
              <span>{t('jitter')}: <b>{fmtMs(res.stats.jitter_ms, locale)}</b></span>
            </div>
            <SampleChart values={res.samples.map((s) => (s.ok ? s.rtt_ms : null))} locale={locale} label={t('latencyChart')} />
            <table className="ou-table on-samples">
              <thead><tr><th className="ou-num on-c-n">#</th><th>{t('col.time')}</th><th>{t('col.state')}</th><th className="ou-num">{t('col.rtt')}</th></tr></thead>
              <tbody>
                {res.samples.map((s, i) => (
                  <tr key={i} title={s.detail ?? undefined}>
                    <td className="ou-num">{i + 1}</td>
                    <td>{fmtTime(s.at, locale)}</td>
                    <td><Dot up={s.ok} />{t(`state.${s.state}` as Key)}</td>
                    <td className="ou-num">{fmtMs(s.rtt_ms, locale)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </Frame>
  );
}

export function TraceView() {
  const c = useC();
  const { t, locale, info } = c;
  const [addr, setAddr] = useState(c.prefill?.address ?? '');
  const [hops, setHops] = useState(info?.caps.hops ?? 30);
  const [res, setRes] = useState<Trace | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [logs, reload] = useLogs<Trace>('trace');
  useEffect(() => { if (c.prefill?.address) setAddr(c.prefill.address); }, [c.prefill]);
  const max = info?.caps.hops ?? 30;
  const run = async () => {
    setErr(null);
    const tg = c.targets.find((r) => r.target.address === addr.trim());
    setRunning(true);
    try {
      setRes(await api.trace({ ...(tg ? { id: tg.target.id } : { address: addr.trim() }), max_hops: hops }));
      await reload();
    } catch (e) { setErr(c.tErr(e)); } finally { setRunning(false); }
  };
  const st = info?.trace;
  const details = <Recent logs={logs} empty={t('noRuns')} onPick={(l) => setRes(l.data)}
    label={(l) => `${l.data.target} · ${l.data.unavailable ? t('unavailable') : t(l.data.reached ? 'traceReached' : 'traceNotReached', { n: l.data.hops.length })}`} />;
  return (
    <Frame title={t('nav.trace')} sub={t('traceSub')} details={details} detailsTitle={t('recentRuns')}>
      <Bar onRun={() => void run()}>
        <TargetInput value={addr} onChange={setAddr} label={t('field.targetAddress')} />
        <label className="on-inl">{t('field.maxHops')}<input className="ou-input on-num" type="number" min={1} max={max} value={hops} onChange={(e) => setHops(Math.max(1, Math.min(max, Number(e.target.value) || 1)))} /></label>
        <button className="ou-btn ou-primary" type="submit" disabled={!addr.trim() || running || !st?.available}>{running ? <span className="ou-spinner" /> : <Icon name="play" />}{t('run')}</button>
      </Bar>
      <p className="on-method-note">{st?.available ? t('traceMethod', { m: t(`mech.${st.method}` as Key) }) : <Unavailable reason={st?.reason ?? 'trace_error'} />}</p>
      <ErrMsg err={err} />
      <div className="ou-panel-body on-scroll">
        {!res ? <Empty title={t('noResult')} hint={t('traceHint')} /> : (
          <div className="on-result" data-result="trace">
            <div className="on-summary">
              <span className="ou-mono">{res.target}{res.target !== res.ip ? ` → ${res.ip}` : ''}</span>
              <span>{fmtDate(res.at, locale)}</span>
              {res.unavailable ? <Unavailable reason={res.unavailable} detail={res.detail} /> : <span data-reached={res.reached}><b>{res.reached ? t('traceReached', { n: res.hops.length }) : t('traceNotReached', { n: res.hops.length })}</b></span>}
              {res.method && <span>{t(`mech.${res.method}` as Key)}</span>}
            </div>
            {res.hops.length > 0 && (
              <table className="ou-table on-hops">
                <thead><tr><th className="ou-num on-c-n">TTL</th><th>{t('col.address')}</th><th className="ou-num">{t('col.rtt')}</th><th>{t('col.result')}</th></tr></thead>
                <tbody>
                  {res.hops.map((h) => (
                    <tr key={h.ttl} data-kind={h.kind}>
                      <td className="ou-num">{h.ttl}</td>
                      <td className="ou-mono">{h.ip ?? '*'}</td>
                      <td className="ou-num">{fmtMs(h.rtt_ms, locale)}</td>
                      <td>{t(`hop.${h.kind}` as Key)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        )}
      </div>
    </Frame>
  );
}

const RTYPES = ['A', 'AAAA', 'CNAME', 'MX', 'NS', 'PTR', 'SOA', 'TXT', 'SRV', 'CAA'];

export function DnsView() {
  const c = useC();
  const { t, locale } = c;
  const [server, setServer] = useState('');
  const [resolvers, setResolvers] = useState<string[]>([]);
  const [name, setName] = useState('');
  const [rtype, setRtype] = useState('A');
  const [res, setRes] = useState<DnsResult | null>(null);
  const [sys, setSys] = useState<SystemLookup | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [logs, reload] = useLogs<DnsResult>('dns');
  useEffect(() => {
    api.resolvers().then((r) => { setResolvers(r.items); setServer((s) => s || r.items[0] || ''); }, c.fail);
  }, []);
  const run = async () => {
    setErr(null);
    setRunning(true);
    try {
      setSys(null);
      setRes(await api.dnsQuery(server.trim(), name.trim(), rtype));
      await reload();
    } catch (e) { setErr(c.tErr(e)); } finally { setRunning(false); }
  };
  const system = async () => {
    setErr(null);
    setRunning(true);
    try { setRes(null); setSys(await api.dnsSystem(name.trim())); } catch (e) { setErr(c.tErr(e)); } finally { setRunning(false); }
  };
  const details = <Recent logs={logs} empty={t('noRuns')} onPick={(l) => { setSys(null); setRes(l.data); }}
    label={(l) => `${l.data.name} ${l.data.rtype} @${l.data.server} · ${l.data.rcode} · ${t('answers', { n: l.data.answers.length })}`} />;
  const answers = (rows: DnsResult['answers'], label: string) => (
    <>
      <h4>{label}</h4>
      {rows.length ? (
        <table className="ou-table on-answers">
          <thead><tr><th>{t('col.name')}</th><th className="on-c-type">{t('col.type')}</th><th className="ou-num on-c-ttl">TTL</th><th>{t('col.data')}</th></tr></thead>
          <tbody>{rows.map((a, i) => <tr key={i}><td className="ou-mono">{a.name}</td><td>{a.rtype}</td><td className="ou-num">{fmtNumber(a.ttl, locale)}</td><td className="ou-mono on-wrap">{a.data}</td></tr>)}</tbody>
        </table>
      ) : <p className="on-note">{t('noRecords')}</p>}
    </>
  );
  return (
    <Frame title={t('nav.dns')} sub={t('dnsSub')} details={details} detailsTitle={t('recentRuns')}>
      <Bar onRun={() => void run()}>
        <input className="ou-input on-addr" aria-label={t('field.name')} placeholder={t('dnsNamePh')} value={name} onChange={(e) => setName(e.target.value)} spellCheck={false} />
        <select className="ou-select" aria-label={t('col.type')} value={rtype} onChange={(e) => setRtype(e.target.value)}>{RTYPES.map((r) => <option key={r}>{r}</option>)}</select>
        <label className="on-inl">{t('field.server')}<input className="ou-input on-server" list="on-resolvers" value={server} onChange={(e) => setServer(e.target.value)} spellCheck={false} /></label>
        <datalist id="on-resolvers">{resolvers.map((r) => <option key={r} value={r} />)}</datalist>
        <button className="ou-btn ou-primary" type="submit" disabled={!name.trim() || !server.trim() || running}>{running ? <span className="ou-spinner" /> : <Icon name="search" />}{t('query')}</button>
        <button className="ou-btn" type="button" disabled={!name.trim() || running} title={t('systemLookupHint')} onClick={() => void system()}>{t('systemLookup')}</button>
      </Bar>
      <p className="on-method-note">{t('dnsNote')}</p>
      <ErrMsg err={err} />
      <div className="ou-panel-body on-scroll">
        {sys ? (
          <div className="on-result" data-result="dns-system">
            <div className="on-summary"><span className="ou-mono">{sys.name}</span><span>{t('systemLookup')}</span><span>{fmtMs(sys.rtt_ms, locale)}</span></div>
            {sys.error ? <p className="ou-inline-msg ou-warn">{sys.error}</p> : <ul className="on-list ou-mono">{sys.addresses.map((a) => <li key={a}>{a}</li>)}</ul>}
          </div>
        ) : !res ? <Empty title={t('noResult')} hint={t('dnsHint')} /> : (
          <div className="on-result" data-result="dns">
            <div className="ou-props on-props on-props-wide">
              <KV k={t('field.name')} mono>{res.name}</KV>
              <KV k={t('col.type')}>{res.rtype}</KV>
              <KV k={t('field.server')} mono>{res.server}</KV>
              <KV k={t('rcode')}><b data-rcode={res.rcode}>{res.rcode}</b></KV>
              <KV k={t('transport')}>{res.transport.toUpperCase()}{res.truncated ? ` · ${t('truncatedRetried')}` : ''}</KV>
              <KV k={t('flags')}>{[res.authoritative && t('authoritative'), res.recursion_available && t('recursionAvail')].filter(Boolean).join(', ') || '–'}</KV>
              <KV k={t('col.rtt')}>{fmtMs(res.rtt_ms, locale)}</KV>
              <KV k={t('col.time')}>{fmtDate(res.at, locale)}</KV>
            </div>
            {answers(res.answers, t('answers', { n: res.answers.length }))}
            {res.authority.length > 0 && answers(res.authority, t('authority'))}
          </div>
        )}
      </div>
    </Frame>
  );
}

const EMPTY_CREDS: SnmpCreds = { version: '2c', community: '', user: '', auth_protocol: 'sha256', auth_password: '', priv_protocol: 'aes128', priv_password: '' };

export function SnmpView() {
  const c = useC();
  const { t, locale, info } = c;
  const [target, setTarget] = useState(c.prefill?.address ?? '');
  const [port, setPort] = useState('161');
  const [creds, setCreds] = useState<SnmpCreds>(EMPTY_CREDS);
  const [op, setOp] = useState<'snmp_get' | 'snmp_walk' | 'snmp_if'>('snmp_get');
  const [root, setRoot] = useState('1.3.6.1.2.1.1');
  const [oids, setOids] = useState('');
  const [max, setMax] = useState(200);
  const [res, setRes] = useState<SnmpResult | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [logs, reload] = useLogs<Record<string, unknown>>('snmp');
  const set = (k: keyof SnmpCreds, v: string) => setCreds((x) => ({ ...x, [k]: v }));
  const cap = info?.caps.walk ?? 2000;
  const run = async () => {
    setErr(null);
    const p = Number(port);
    if (!Number.isInteger(p) || p < 1 || p > 65535) { setErr(t('badPort')); return; }
    setRunning(true);
    try {
      const list = oids.split(/[\s,]+/).filter(Boolean);
      setRes(await api.snmp(op, { target: target.trim(), port: p, creds, root, max, ...(op === 'snmp_get' && list.length ? { oids: list } : {}) }));
      await reload();
    } catch (e) { setErr(c.tErr(e)); } finally { setRunning(false); }
  };
  const v3 = creds.version === '3';
  const details = (
    <>
      <p className="on-note on-pad">{t('snmpReadOnly')}</p>
      <h4 className="on-pad-h">{t('recentRuns')}</h4>
      <Recent logs={logs} empty={t('noRuns')} onPick={() => undefined} label={(l) => `${l.target} · ${String(l.data.op)} ${String(l.data.root)} · ${t('valuesN', { n: Number(l.data.count) })}`} />
    </>
  );
  return (
    <Frame title={t('nav.snmp')} sub={t('snmpSub')} details={details} detailsTitle={t('details')}>
      <form className="on-form-grid" onSubmit={(e) => { e.preventDefault(); void run(); }} noValidate aria-label={t('nav.snmp')}>
        <Field label={t('field.agent')}><input className="ou-input" value={target} onChange={(e) => setTarget(e.target.value)} spellCheck={false} placeholder="192.168.1.1" /></Field>
        <Field label={t('field.port')}><input className="ou-input on-num" inputMode="numeric" value={port} onChange={(e) => setPort(e.target.value)} /></Field>
        <Field label={t('field.version')}>
          <select className="ou-select" value={creds.version} onChange={(e) => set('version', e.target.value)}><option value="2c">v2c</option><option value="3">{t('v3authpriv')}</option></select>
        </Field>
        {!v3 ? (
          <Field label={t('field.community')} hint={t('communityHint')}><input className="ou-input" type="password" autoComplete="off" value={creds.community} onChange={(e) => set('community', e.target.value)} /></Field>
        ) : (
          <>
            <Field label={t('field.user')}><input className="ou-input" autoComplete="off" value={creds.user} onChange={(e) => set('user', e.target.value)} /></Field>
            <Field label={t('field.authProto')}><select className="ou-select" value={creds.auth_protocol} onChange={(e) => set('auth_protocol', e.target.value)}>{['sha256', 'sha384', 'sha512', 'sha224', 'sha1', 'md5'].map((x) => <option key={x} value={x}>{x.toUpperCase()}</option>)}</select></Field>
            <Field label={t('field.authPass')}><input className="ou-input" type="password" autoComplete="off" value={creds.auth_password} onChange={(e) => set('auth_password', e.target.value)} /></Field>
            <Field label={t('field.privProto')}><select className="ou-select" value={creds.priv_protocol} onChange={(e) => set('priv_protocol', e.target.value)}>{['aes128', 'aes192', 'aes256', 'des'].map((x) => <option key={x} value={x}>{x.toUpperCase()}</option>)}</select></Field>
            <Field label={t('field.privPass')}><input className="ou-input" type="password" autoComplete="off" value={creds.priv_password} onChange={(e) => set('priv_password', e.target.value)} /></Field>
          </>
        )}
        <Field label={t('field.operation')}>
          <select className="ou-select" value={op} onChange={(e) => setOp(e.target.value as typeof op)}>
            <option value="snmp_get">{t('op.get')}</option><option value="snmp_walk">{t('op.walk')}</option><option value="snmp_if">{t('op.if')}</option>
          </select>
        </Field>
        {op === 'snmp_get' && <Field label={t('field.oids')} hint={t('oidsHint')} wide><input className="ou-input ou-mono" value={oids} onChange={(e) => setOids(e.target.value)} spellCheck={false} /></Field>}
        {op === 'snmp_walk' && (
          <>
            <Field label={t('field.root')}><input className="ou-input ou-mono" value={root} onChange={(e) => setRoot(e.target.value)} spellCheck={false} /></Field>
            <Field label={t('field.maxValues')}><input className="ou-input on-num" type="number" min={1} max={cap} value={max} onChange={(e) => setMax(Math.max(1, Math.min(cap, Number(e.target.value) || 1)))} /></Field>
          </>
        )}
        <div className="on-form-actions"><button className="ou-btn ou-primary" type="submit" disabled={!target.trim() || running}>{running ? <span className="ou-spinner" /> : <Icon name="play" />}{t('run')}</button></div>
      </form>
      <ErrMsg err={err} />
      <div className="ou-panel-body on-scroll">
        {!res ? <Empty title={t('noResult')} hint={t('snmpHint')} /> : (
          <div className="on-result" data-result="snmp">
            <div className="on-summary">
              <span className="ou-mono">{res.target}</span><span>v{res.version}</span>
              <span>{t('valuesN', { n: res.varbinds.length })}</span><span>{t('requestsN', { n: res.requests })}</span>
              {!res.complete && <span className="on-warn">{t(`snmpNote.${res.note ?? 'limit_reached'}` as Key)}</span>}
              <span>{fmtDate(res.at, locale)}</span>
            </div>
            {res.interfaces ? (
              <table className="ou-table on-snmp-if">
                <thead><tr><th className="ou-num on-c-n">#</th><th>{t('col.descr')}</th><th>{t('col.type')}</th><th className="ou-num">{t('col.speed')}</th><th>{t('col.state')}</th><th className="ou-num">{t('rxBytes')}</th><th className="ou-num">{t('txBytes')}</th></tr></thead>
                <tbody>{res.interfaces.map((r) => (
                  <tr key={r.index}><td className="ou-num">{r.index}</td><td>{r.descr}</td><td>{r.if_type}</td><td className="ou-num">{fmtBps(r.speed, locale)}</td><td><Dot up={r.oper === 'up'} />{r.oper}</td><td className="ou-num">{fmtBytes(r.in_octets, locale)}</td><td className="ou-num">{fmtBytes(r.out_octets, locale)}</td></tr>
                ))}</tbody>
              </table>
            ) : (
              <table className="ou-table on-varbinds">
                <thead><tr><th className="on-c-oid">OID</th><th className="on-c-type">{t('col.type')}</th><th>{t('col.value')}</th></tr></thead>
                <tbody>{res.varbinds.map((v) => (
                  <tr key={v.oid}><td className="ou-mono" title={v.oid}>{v.name ? <><b>{v.name}</b> <span className="on-muted">{v.oid}</span></> : v.oid}</td><td>{v.kind}</td><td className="ou-mono on-wrap">{v.value}</td></tr>
                ))}</tbody>
              </table>
            )}
          </div>
        )}
      </div>
    </Frame>
  );
}

export function BandwidthView() {
  const c = useC();
  const { t, locale, info } = c;
  const [srv, setSrv] = useState<BwServer | null>(null);
  const [bind, setBind] = useState('127.0.0.1');
  const [sport, setSport] = useState('47301');
  const [peer, setPeer] = useState('');
  const [port, setPort] = useState('47301');
  const [code, setCode] = useState('');
  const [mode, setMode] = useState('up');
  const [secs, setSecs] = useState(5);
  const [res, setRes] = useState<BwResult | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [logs, reload] = useLogs<BwResult>('bandwidth');
  const cap = info?.caps.bandwidth_secs ?? 10;
  const loadSrv = useCallback(async () => { try { setSrv(await api.bwStatus()); } catch (e) { c.fail(e); } }, [c.fail]);
  useEffect(() => { void loadSrv(); const i = window.setInterval(() => void loadSrv(), 4000); return () => window.clearInterval(i); }, [loadSrv]);
  const start = async () => {
    setErr(null);
    const p = Number(sport);
    if (!Number.isInteger(p) || p < 1 || p > 65535) { setErr(t('badPort')); return; }
    try { setSrv(await api.bwStart(bind.trim(), p)); await c.reloadInfo(); } catch (e) { setErr(c.tErr(e)); }
  };
  const stop = async () => { try { setSrv(await api.bwStop()); await c.reloadInfo(); } catch (e) { c.fail(e); } };
  const run = async () => {
    setErr(null);
    const p = Number(port);
    if (!Number.isInteger(p) || p < 1 || p > 65535) { setErr(t('badPort')); return; }
    setRunning(true);
    try { setRes(await api.bwRun({ peer: peer.trim(), port: p, code: code.trim(), mode, secs })); await reload(); } catch (e) { setErr(c.tErr(e)); } finally { setRunning(false); }
  };
  const s = srv?.server;
  const details = <Recent logs={logs} empty={t('noRuns')} onPick={(l) => setRes(l.data)}
    label={(l) => `${l.data.peer} · ${t(`bwMode.${l.data.mode}` as Key)} · ${fmtNumber(l.data.mbps, locale, 1, 1)} Mbit/s`} />;
  return (
    <Frame title={t('nav.bandwidth')} sub={t('bwSub')} details={details} detailsTitle={t('recentRuns')}>
      <div className="ou-panel-body on-scroll">
        <p className="on-method-note">{t('bwNote')}</p>
        <section className="on-section" aria-label={t('bwServer')}>
          <h4>{t('bwServer')}</h4>
          <form className="on-toolbar" onSubmit={(e) => { e.preventDefault(); void start(); }} noValidate>
            <label className="on-inl">{t('field.bind')}<input className="ou-input on-server" value={bind} onChange={(e) => setBind(e.target.value)} disabled={!!srv?.running} /></label>
            <label className="on-inl">{t('field.port')}<input className="ou-input on-num" inputMode="numeric" value={sport} onChange={(e) => setSport(e.target.value)} disabled={!!srv?.running} /></label>
            {srv?.running ? <button className="ou-btn" type="button" onClick={() => void stop()}><Icon name="stop" />{t('stopServer')}</button>
              : <button className="ou-btn ou-primary" type="submit"><Icon name="play" />{t('startServer')}</button>}
          </form>
          {s ? (
            <div className="ou-props on-props" data-bw-server>
              <KV k={t('listening')} mono>{s.addr}</KV>
              <KV k={t('accessCode')}><b className="ou-mono on-code" data-code={s.code}>{s.code}</b> <button className="ou-btn ou-ghost on-mini" onClick={() => void navigator.clipboard?.writeText(s.code)} title={t('copy')}><Icon name="copy" /></button></KV>
              <KV k={t('since')}>{fmtDate(s.started, locale)}</KV>
              {s.locked && <p className="on-note" role="alert" data-bw-locked>{t('bwLocked')}</p>}
              <KV k={t('sessions')}>{s.sessions.length ? s.sessions.slice(-5).reverse().map((x, i) => <div key={i}>{fmtTime(x.at, locale)} · {x.peer || '–'} · {x.mode ? t(`bwMode.${x.mode}` as Key) : '–'} · {fmtBytes(x.bytes, locale)} · {['ok', 'protocol', 'code', 'secs', 'locked'].includes(x.result) ? t(`bwResult.${x.result}` as Key) : x.result}</div>) : '–'}</KV>
            </div>
          ) : <p className="on-note">{t('serverStopped')}</p>}
        </section>
        <section className="on-section" aria-label={t('bwClient')}>
          <h4>{t('bwClient')}</h4>
          <form className="on-toolbar" onSubmit={(e) => { e.preventDefault(); void run(); }} noValidate>
            <label className="on-inl">{t('field.peer')}<input className="ou-input on-server" value={peer} onChange={(e) => setPeer(e.target.value)} placeholder="127.0.0.1" spellCheck={false} /></label>
            <label className="on-inl">{t('field.port')}<input className="ou-input on-num" inputMode="numeric" value={port} onChange={(e) => setPort(e.target.value)} /></label>
            <label className="on-inl">{t('accessCode')}<input className="ou-input on-num ou-mono" value={code} onChange={(e) => setCode(e.target.value)} autoComplete="off" /></label>
            <label className="on-inl">{t('field.direction')}<select className="ou-select" value={mode} onChange={(e) => setMode(e.target.value)}><option value="up">{t('bwMode.up')}</option><option value="down">{t('bwMode.down')}</option></select></label>
            <label className="on-inl">{t('field.seconds')}<input className="ou-input on-num" type="number" min={1} max={cap} value={secs} onChange={(e) => setSecs(Math.max(1, Math.min(cap, Number(e.target.value) || 1)))} /></label>
            <button className="ou-btn ou-primary" type="submit" disabled={!peer.trim() || !code.trim() || running}>{running ? <span className="ou-spinner" /> : <Icon name="play" />}{t('measure')}</button>
          </form>
          <ErrMsg err={err} />
          {res && (
            <div className="on-summary on-bw-result" data-result="bandwidth">
              <span><b data-mbps={res.mbps}>{fmtNumber(res.mbps, locale, 1, 1)} Mbit/s</b></span>
              <span>{t(`bwMode.${res.mode}` as Key)}</span>
              <span>{fmtBytes(res.bytes, locale)} · {fmtMs(res.ms, locale)}</span>
              <span className="ou-mono">{res.peer}</span>
              <span>{t(res.measured_by === 'server' ? 'measuredByServer' : 'measuredByClient')}</span>
            </div>
          )}
        </section>
      </div>
    </Frame>
  );
}
