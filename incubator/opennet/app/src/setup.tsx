import { useEffect, useMemo, useState } from 'react';
import { api, isDesktop, parseError, type Caps, type Exported, type Limits, type ScopeTest, type ScopeView as Scope, type Target } from './api';
import { Empty, Field, Frame, KV, Modal, useC } from './common';
import type { Key, Lang, Tr } from './i18n';
import { fmtDate, fmtMs, fmtNumber, fmtPct, parsePorts, type Locale } from './model';
import { Icon } from './ui';

type Row = { net: string; label: string; public: boolean };

export function ScopeView() {
  const c = useC();
  const { t, locale } = c;
  const [scope, setScope] = useState<Scope | null>(null);
  const [rows, setRows] = useState<Row[]>([]);
  const [ack, setAck] = useState(false);
  const [err, setErr] = useState<{ text: string; index: number | null } | null>(null);
  const [test, setTest] = useState('');
  const [tres, setTres] = useState<ScopeTest | null>(null);
  const [terr, setTerr] = useState<string | null>(null);
  const load = async () => {
    try {
      const s = await api.scope();
      setScope(s);
      setRows(s.entries.map((e) => ({ net: e.net, label: e.label, public: e.public })));
      setAck(false);
    } catch (e) { c.fail(e); }
  };
  useEffect(() => { void load(); }, []);
  const dirty = useMemo(() => JSON.stringify(rows) !== JSON.stringify(scope?.entries.map((e) => ({ net: e.net, label: e.label, public: e.public })) ?? []), [rows, scope]);
  const set = (i: number, p: Partial<Row>) => setRows((r) => r.map((x, j) => (j === i ? { ...x, ...p } : x)));
  const save = async (confirm: boolean) => {
    setErr(null);
    try {
      const s = await api.scopeSave(rows.filter((r) => r.net.trim()), confirm);
      setScope(s);
      setRows(s.entries.map((e) => ({ net: e.net, label: e.label, public: e.public })));
      setAck(false);
      await c.reloadInfo();
      c.toast(confirm ? 'ok' : 'warn', t(confirm ? 'scopeConfirmed' : 'scopeSavedUnconfirmed'));
    } catch (e) {
      const pe = parseError(e);
      setErr({ text: c.tErr(pe), index: typeof pe.params.index === 'number' ? pe.params.index : null });
    }
  };
  const runTest = async () => {
    setTerr(null);
    try { setTres(await api.scopeTest(test.trim())); } catch (e) { setTres(null); setTerr(c.tErr(e)); }
  };
  const byNet = (n: string) => scope?.entries.find((e) => e.net === n);
  const details = (
    <div className="on-dbody">
      <h4>{t('scopeTest')}</h4>
      <form className="on-row" onSubmit={(e) => { e.preventDefault(); void runTest(); }}>
        <input className="ou-input" aria-label={t('scopeTest')} placeholder={t('scopeTestPh')} value={test} onChange={(e) => setTest(e.target.value)} spellCheck={false} />
        <button className="ou-btn" type="submit" disabled={!test.trim()}>{t('test')}</button>
      </form>
      {terr && <p className="ou-inline-msg ou-error" role="alert">{terr}</p>}
      {tres && (
        <table className="ou-table ou-dense on-scope-test" data-scope-test>
          <thead><tr><th>{t('col.ip')}</th><th>{t('col.class')}</th><th>{t('col.result')}</th></tr></thead>
          <tbody>{tres.addresses.map((a) => (
            <tr key={a.ip} data-allowed={a.allowed}>
              <td className="ou-mono">{a.ip}</td><td>{t(`class.${a.class}` as Key)}</td>
              <td>{a.allowed ? <span className="on-ok">{t('allowed')}</span> : <span className="on-bad">{t(`err.${a.reason ?? 'out_of_scope'}` as Key)}</span>}</td>
            </tr>
          ))}</tbody>
        </table>
      )}
      <p className="on-note">{t('scopeTestNote')}</p>
      <h4>{t('scopeRules')}</h4>
      <ul className="on-rules">
        <li>{t('rule.private')}</li><li>{t('rule.public')}</li><li>{t('rule.forbidden')}</li><li>{t('rule.confirm')}</li><li>{t('rule.ports')}</li>
      </ul>
    </div>
  );
  return (
    <Frame title={t('nav.scope')} sub={scope ? (scope.confirmed && scope.confirmed_at ? t('scopeConfirmedAt', { d: fmtDate(scope.confirmed_at, locale) }) : t('scopeNotConfirmed')) : t('loading')} details={details} detailsTitle={t('scopeTest')}
      actions={<>
        <button className="ou-btn" onClick={() => setRows((r) => [...r, { net: '', label: '', public: false }])}><Icon name="plus" />{t('addEntry')}</button>
        <button className="ou-btn" onClick={() => scope && setRows(scope.defaults.map((d) => ({ ...d })))}><Icon name="undo" />{t('privateDefaults')}</button>
      </>}>
      <div className="ou-panel-body on-scroll">
        <table className="ou-table on-scope" data-scope-table>
          <colgroup><col className="on-c-net" /><col /><col className="on-c-pub" /><col className="on-c-class" /><col className="on-c-size" /><col className="on-c-x" /></colgroup>
          <thead><tr><th>{t('col.network')}</th><th>{t('col.label')}</th><th title={t('publicHint')}>{t('col.public')}</th><th>{t('col.class')}</th><th className="ou-num">{t('col.addresses')}</th><th aria-label={t('remove')} /></tr></thead>
          <tbody>
            {rows.map((r, i) => {
              const v = byNet(r.net);
              const bad = err?.index === i;
              return (
                <tr key={i} className={bad ? 'on-bad-row' : undefined} data-net={r.net}>
                  <td><input className="ou-input ou-mono on-cell-in" aria-label={t('col.network')} value={r.net} onChange={(e) => set(i, { net: e.target.value })} placeholder="192.168.1.0/24" spellCheck={false} aria-invalid={bad || undefined} /></td>
                  <td><input className="ou-input on-cell-in" aria-label={t('col.label')} value={r.label} onChange={(e) => set(i, { label: e.target.value })} /></td>
                  <td><label className="on-check" title={t('publicHint')}><input type="checkbox" aria-label={t('publicAck')} checked={r.public} onChange={(e) => set(i, { public: e.target.checked })} /></label></td>
                  <td>{v?.class ? t(`class.${v.class}` as Key) : v?.error ? <span className="on-bad">{t(`err.${v.error.code}` as Key)}</span> : <span className="on-muted">{t('unsaved')}</span>}</td>
                  <td className="ou-num">{v?.addresses ? (/^\d+$/.test(v.addresses) ? fmtNumber(Number(v.addresses), locale) : v.addresses) : '–'}</td>
                  <td><button className="ou-icon-btn" aria-label={t('removeEntry', { n: r.net || '–' })} title={t('remove')} onClick={() => setRows((x) => x.filter((_, j) => j !== i))}><Icon name="x" /></button></td>
                </tr>
              );
            })}
          </tbody>
        </table>
        {!rows.length && <Empty title={t('scopeEmpty')} hint={t('scopeEmptyHint')} />}
        {err && <p className="ou-inline-msg ou-error on-msg" role="alert" data-error>{err.text}</p>}
        <div className="on-confirm-box">
          <label className="on-check on-ack"><input type="checkbox" checked={ack} onChange={(e) => setAck(e.target.checked)} data-ack />{t('authorisation')}</label>
          <div className="on-row">
            <button className="ou-btn ou-primary" disabled={!ack || !rows.some((r) => r.net.trim())} onClick={() => void save(true)} data-confirm-scope><Icon name="shield" />{t('saveConfirm')}</button>
            <button className="ou-btn" disabled={!dirty && !scope?.confirmed} onClick={() => void save(false)}>{scope?.confirmed && !dirty ? t('withdraw') : t('saveDraft')}</button>
            {dirty && <span className="on-warn">{t('unsavedChanges')}</span>}
          </div>
          <p className="on-note">{t('confirmNote')}</p>
        </div>
      </div>
    </Frame>
  );
}

const RRANGES = ['24h', '7d', '30d', '90d'] as const;
type ReportTarget = { id: number; name: string; address: string; range: { checks: number; up: number; pct: number | null; avg_rtt_ms: number | null }; down_periods: number; methods: string[] };

export function ReportsView() {
  const c = useC();
  const { t, locale } = c;
  const [range, setRange] = useState('7d');
  const [r, setR] = useState<Record<string, unknown> | null>(null);
  const [dir, setDir] = useState(() => localStorage.getItem('opennet.reportDir') ?? '');
  const [out, setOut] = useState<Exported | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const load = async () => { try { setR(await api.report(range)); } catch (e) { c.fail(e); } };
  useEffect(() => { void load(); }, [range]);
  const browse = async () => { try { const d = await api.pickFolder(); if (d) setDir(d); } catch (e) { c.fail(e); } };
  const exp = async () => {
    setErr(null);
    setBusy(true);
    try {
      const x = await api.reportExport(dir.trim(), range);
      setOut(x);
      localStorage.setItem('opennet.reportDir', dir.trim());
      c.toast('ok', t('reportSaved'), x.markdown);
    } catch (e) { setErr(c.tErr(e)); } finally { setBusy(false); }
  };
  const targets = (r?.targets as ReportTarget[] | undefined) ?? [];
  const count = (k: string) => ((r?.[k] as unknown[] | undefined) ?? []).length;
  const nl = r?.internet_log as { outages_total: number } | null | undefined;
  const sc = r?.scope as { confirmed: boolean; entries: unknown[] } | undefined;
  return (
    <Frame title={t('nav.reports')} sub={t('reportsSub')}
      actions={<div className="on-seg" role="group" aria-label={t('range')}>{RRANGES.map((x) => <button key={x} className="ou-btn" aria-pressed={range === x} onClick={() => setRange(x)}>{t(`range.${x}` as Key)}</button>)}</div>}>
      <div className="ou-panel-body on-scroll">
        <section className="on-section">
          <h4>{t('export')}</h4>
          <div className="on-row on-export">
            <input className="ou-input on-grow" aria-label={t('field.folder')} placeholder={t('folderPh')} value={dir} onChange={(e) => setDir(e.target.value)} spellCheck={false} />
            {isDesktop() && <button className="ou-btn" onClick={() => void browse()}><Icon name="folder" />{t('browse')}</button>}
            <button className="ou-btn ou-primary" disabled={!dir.trim() || busy} onClick={() => void exp()} data-export>{busy ? <span className="ou-spinner" /> : <Icon name="download" />}{t('exportReport')}</button>
          </div>
          <p className="on-note">{t('exportNote')}</p>
          {err && <p className="ou-inline-msg ou-error" role="alert" data-error>{err}</p>}
          {out && (
            <div className="ou-props on-props on-props-wide" data-exported>
              <KV k="Markdown" mono>{out.markdown}</KV>
              <KV k="JSON" mono>{out.json}</KV>
            </div>
          )}
        </section>
        <section className="on-section">
          <h4>{t('preview')}</h4>
          {!r ? <p className="on-note">{t('loading')}</p> : (
            <>
              <div className="on-summary">
                <span>{t('generated')}: <b>{fmtDate(Number(r.generated_ms), locale)}</b></span>
                <span>{t('nav.scope')}: <b>{sc?.confirmed ? t('confirmed') : t('notConfirmed')}</b> · {t('entriesN', { n: sc?.entries.length ?? 0 })}</span>
                <span>{t('logCounts', { c: count('connection'), t: count('traces'), l: count('latency'), d: count('dns'), b: count('bandwidth'), s: count('snmp') })}</span>
              </div>
              {nl && <p className="on-note" data-report-log>{t('logInReport', { n: fmtNumber(nl.outages_total, locale) })}</p>}
              {targets.length ? (
                <table className="ou-table on-report" data-report-table>
                  <thead><tr><th>{t('col.name')}</th><th>{t('col.address')}</th><th className="ou-num">{t('col.checks')}</th><th className="ou-num">{t('availability')}</th><th className="ou-num">{t('avgRtt')}</th><th className="ou-num">{t('col.outages')}</th><th>{t('col.method')}</th></tr></thead>
                  <tbody>{targets.map((x) => (
                    <tr key={x.id}>
                      <td>{x.name}</td><td className="ou-mono">{x.address}</td>
                      <td className="ou-num">{fmtNumber(x.range.checks, locale)}</td><td className="ou-num">{fmtPct(x.range.pct, locale)}</td>
                      <td className="ou-num">{fmtMs(x.range.avg_rtt_ms, locale)}</td><td className="ou-num">{fmtNumber(x.down_periods, locale)}</td>
                      <td>{x.methods.map((m) => t(`method.${m}` as Key)).join(', ') || '–'}</td>
                    </tr>
                  ))}</tbody>
                </table>
              ) : <p className="on-note">{t('noTargets')}</p>}
            </>
          )}
        </section>
      </div>
    </Frame>
  );
}

export function TargetDialog({ target, address, caps, onClose, onSaved }: { target: Target | null; address?: string; caps: Caps | null; onClose: () => void; onSaved: (id: number, name: string) => void }) {
  const c = useC();
  const { t } = c;
  const [name, setName] = useState(target?.name ?? '');
  const [addr, setAddr] = useState(target?.address ?? address ?? '');
  const [ports, setPorts] = useState(target?.ports.join(', ') ?? '');
  const [monitor, setMonitor] = useState(target?.monitor ?? true);
  const [interval, setInterval_] = useState(String(target?.interval_s ?? 300));
  const [notes, setNotes] = useState(target?.notes ?? '');
  const [err, setErr] = useState<string | null>(null);
  const [scopeHint, setScopeHint] = useState<{ ok: boolean; text: string } | null>(null);
  const pp = parsePorts(ports);
  const maxPorts = caps?.ports ?? 4;
  const minI = caps?.monitor_interval_s ?? 30;
  const portErr = pp == null ? t('badPorts') : pp.length > maxPorts ? t('tooManyPorts', { n: maxPorts }) : undefined;
  const iv = Number(interval);
  const ivErr = !Number.isInteger(iv) || iv < minI || iv > 86400 ? t('intervalRange', { min: minI }) : undefined;
  const checkScope = async () => {
    const a = addr.trim();
    if (!a) { setScopeHint(null); return; }
    try {
      const r = await api.scopeTest(a);
      const ok = r.addresses.length > 0 && r.addresses.every((x) => x.allowed);
      setScopeHint({ ok, text: ok ? t('inScopeAll', { n: r.addresses.map((x) => x.ip).join(', ') }) : r.addresses.map((x) => `${x.ip}: ${x.allowed ? t('allowed') : t(`err.${x.reason}` as Key)}`).join(' · ') });
    } catch (e) { setScopeHint({ ok: false, text: c.tErr(e) }); }
  };
  useEffect(() => { if (addr) void checkScope(); }, []);
  const submit = async () => {
    if (!name.trim() || !addr.trim() || portErr || ivErr) { setErr(t('fixFields')); return; }
    try {
      const r = await api.targetSave({ ...(target ? { id: target.id } : {}), name: name.trim(), address: addr.trim(), ports: pp ?? [], monitor, interval_s: iv, notes });
      onSaved(r.id, r.target.name);
    } catch (e) { setErr(c.tErr(e)); }
  };
  return (
    <Modal id="target" title={target ? t('editTarget') : t('addTarget')} onClose={onClose} onSubmit={() => void submit()} className="on-target-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary">{t('save')}</button></>}>
      <div className="on-form">
        <Field label={t('field.name')} error={!name.trim() && err ? t('required') : undefined}><input className="ou-input" value={name} onChange={(e) => setName(e.target.value)} autoFocus maxLength={120} data-field="name" /></Field>
        <Field label={t('field.address')} error={!addr.trim() && err ? t('required') : undefined} hint={t('addressHint')}>
          <input className="ou-input ou-mono" value={addr} onChange={(e) => setAddr(e.target.value)} onBlur={() => void checkScope()} spellCheck={false} data-field="address" />
        </Field>
        {scopeHint && <p className={`ou-inline-msg ${scopeHint.ok ? 'ou-ok' : 'ou-warn'} on-wide`} data-scope-hint={scopeHint.ok}>{scopeHint.text}</p>}
        <Field label={t('field.ports')} error={portErr} hint={t('portsHint', { n: maxPorts })}><input className="ou-input" value={ports} onChange={(e) => setPorts(e.target.value)} placeholder="22, 443" data-field="ports" /></Field>
        <Field label={t('field.interval')} error={monitor ? ivErr : undefined}><input className="ou-input" inputMode="numeric" value={interval} onChange={(e) => setInterval_(e.target.value)} disabled={!monitor} data-field="interval" /></Field>
        <label className="on-check on-wide"><input type="checkbox" checked={monitor} onChange={(e) => setMonitor(e.target.checked)} />{t('monitorTarget')}</label>
        <Field label={t('field.notes')} wide><textarea className="ou-textarea" rows={3} value={notes} onChange={(e) => setNotes(e.target.value)} maxLength={2000} /></Field>
      </div>
      {err && <p className="ou-inline-msg ou-error" role="alert" data-error>{err}</p>}
    </Modal>
  );
}

export function SettingsDialog({ t, tErr, lang, setLang, theme, setTheme, onClose, onSaved, locale }: {
  t: Tr; tErr: (e: unknown) => string; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (s: string) => void; onClose: () => void; onSaved: () => void; locale: Locale;
}) {
  const [lim, setLim] = useState<Limits | null>(null);
  const [caps, setCaps] = useState<Caps | null>(null);
  const [defs, setDefs] = useState<Limits | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { api.limits().then((r) => { setLim((l) => l ?? r.limits); setCaps(r.caps); setDefs(r.defaults); }, (e) => setErr(tErr(e))); }, []);
  const set = (k: keyof Limits, v: string) => setLim((l) => (l ? { ...l, [k]: Math.round(Number(v)) } : l));
  const save = async () => {
    if (!lim) return;
    setErr(null);
    try { await api.limitsSave(lim); onSaved(); } catch (e) { setErr(tErr(e)); }
  };
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} onSubmit={() => void save()} className="on-settings"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!lim}>{t('save')}</button></>}>
      <section className="on-section">
        <h4>{t('appearance')}</h4>
        <div className="on-form">
          <Field label={t('language')}><select className="ou-select" value={lang} onChange={(e) => setLang(e.target.value as Lang)} data-field="lang"><option value="en">English</option><option value="de">Deutsch</option></select></Field>
          <Field label={t('theme')}><select className="ou-select" value={theme} onChange={(e) => setTheme(e.target.value)} data-field="theme"><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></Field>
        </div>
      </section>
      <section className="on-section">
        <h4>{t('rateLimits')}</h4>
        <p className="on-note">{t('limitsNote')}</p>
        {lim && caps && (
          <div className="on-form">
            <Field label={t('limit.rate')} hint={t('maxN', { n: fmtNumber(caps.rate, locale) })}><input className="ou-input" type="number" min={1} step={1} max={caps.rate} value={lim.rate} onChange={(e) => set('rate', e.target.value)} data-field="rate" /></Field>
            <Field label={t('limit.concurrency')} hint={t('maxN', { n: caps.concurrency })}><input className="ou-input" type="number" min={1} max={caps.concurrency} value={lim.concurrency} onChange={(e) => set('concurrency', e.target.value)} data-field="concurrency" /></Field>
            <Field label={t('limit.hostInterval')} hint={t('minN', { n: fmtNumber(caps.host_interval_ms, locale) })}><input className="ou-input" type="number" min={caps.host_interval_ms} step={50} value={lim.host_interval_ms} onChange={(e) => set('host_interval_ms', e.target.value)} data-field="host_interval_ms" /></Field>
            <Field label={t('limit.timeout')} hint={t('rangeN', { a: fmtNumber(caps.timeout_ms[0], locale), b: fmtNumber(caps.timeout_ms[1], locale) })}><input className="ou-input" type="number" min={caps.timeout_ms[0]} max={caps.timeout_ms[1]} step={100} value={lim.timeout_ms} onChange={(e) => set('timeout_ms', e.target.value)} data-field="timeout_ms" /></Field>
          </div>
        )}
        {defs && <button type="button" className="ou-btn on-self-start" onClick={() => setLim({ ...defs })}><Icon name="undo" />{t('restoreDefaults')}</button>}
      </section>
      {err && <p className="ou-inline-msg ou-error" role="alert" data-error>{err}</p>}
    </Modal>
  );
}
