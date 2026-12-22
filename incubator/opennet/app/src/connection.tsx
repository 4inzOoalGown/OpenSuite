import { useEffect, useState } from 'react';
import { api, type Connection, type ConnectionResult, type ConnectionStep } from './api';
import { Field, Frame, Modal, useC } from './common';
import type { Key, Tr } from './i18n';
import { fmtDate, fmtMs, fmtNumber, type Locale } from './model';
import { ErrMsg, Recent, useLogs } from './tools';
import { Icon } from './ui';

const IDS = ['adapter', 'router', 'dns', 'internet'] as const;

export function InternetDialog({ conn, forLog, onClose, onAllowed, onSkip }: { conn: Connection; forLog?: boolean; onClose: () => void; onAllowed: () => void; onSkip?: () => void }) {
  const { t, tErr, reloadInfo } = useC();
  const [addr, setAddr] = useState(conn.address ?? conn.suggested);
  const [ack, setAck] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const allow = async () => {
    if (!ack || !addr.trim()) return;
    setErr(null);
    setBusy(true);
    try {
      await api.connectionAllow(addr.trim());
      await reloadInfo();
      onAllowed();
    } catch (e) { setErr(tErr(e)); setBusy(false); }
  };
  return (
    <Modal id="internet" title={t('internetTitle')} onClose={onClose} onSubmit={() => void allow()}
      footer={<>
        <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
        {onSkip && <button type="button" className="ou-btn" onClick={onSkip} data-skip>{t('internetSkip')}</button>}
        <button type="submit" className="ou-btn ou-primary" disabled={!ack || !addr.trim() || busy} data-allow>{t(forLog ? 'internetAllowLog' : 'internetAllow')}</button>
      </>}>
      <p className="on-para">{t('internetWhy')}</p>
      <ul className="on-rules">
        <li>{t('internetSent', { p: conn.internet_port })}</li>
        <li>{t('internetSees')}</li>
        <li>{t('internetWhen')}</li>
      </ul>
      <Field label={t('field.internet')} hint={t('internetSuggested', { a: conn.suggested })}>
        <input className="ou-input ou-mono" value={addr} onChange={(e) => setAddr(e.target.value)} spellCheck={false} maxLength={64} data-field="internet" />
      </Field>
      <label className="on-check on-ack"><input type="checkbox" checked={ack} onChange={(e) => setAck(e.target.checked)} data-internet-ack />{t('internetAck')}</label>
      <ErrMsg err={err} />
    </Modal>
  );
}

const stepText = (t: Tr, s: ConnectionStep, name: string) => t(`step.${s.code}` as Key, { a: s.address ?? '–', d: s.detail ?? '–', n: name });
const methodText = (t: Tr, s: ConnectionStep) => (s.method === 'none' ? '–' : t(`method.${s.method}` as Key));
const took = (s: ConnectionStep, locale: Locale) => (s.took_ms >= 1000 ? `${fmtNumber(s.took_ms / 1000, locale, 1, 1)} s` : fmtMs(s.took_ms, locale));

function asText(t: Tr, r: ConnectionResult, locale: Locale, name: string) {
  return [
    `OpenNet – ${t('nav.connection')}, ${fmtDate(r.at, locale)}`,
    t(`hint.${r.hint}` as Key),
    '',
    ...r.steps.map((s, i) => `${i + 1}. ${t(`stepName.${s.id}` as Key)}: ${t(`stepState.${s.status}` as Key)} – ${stepText(t, s, name)}${s.method === 'none' ? '' : ` (${methodText(t, s)}, ${took(s, locale)})`}`),
  ].join('\n');
}

export function ConnectionView() {
  const c = useC();
  const { t, locale } = c;
  const [conn, setConn] = useState<Connection | null>(null);
  const [res, setRes] = useState<ConnectionResult | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [dlg, setDlg] = useState<'run' | 'edit' | null>(null);
  const [logs, reload] = useLogs<ConnectionResult>('connection');
  const load = async () => { try { const x = await api.connection(); setConn(x); return x; } catch (e) { c.fail(e); return null; } };
  useEffect(() => { void load(); }, []);
  const check = async () => {
    setErr(null);
    setRunning(true);
    try {
      setRes(await api.connectionCheck());
      await Promise.all([reload(), c.reloadInfo()]);
    } catch (e) { setErr(c.tErr(e)); } finally { setRunning(false); }
  };
  const start = async () => {
    const x = await load();
    if (x && c.info?.scope_confirmed && !x.in_scope && !localStorage.getItem('opennet.internetAsked')) { setDlg('run'); return; }
    await check();
  };
  const asked = () => { localStorage.setItem('opennet.internetAsked', '1'); setDlg(null); };
  const copy = async () => {
    if (!res) return;
    try { await navigator.clipboard.writeText(asText(t, res, locale, conn?.dns_name ?? '')); c.toast('ok', t('copied')); } catch (e) { c.fail(e); }
  };
  const good = res?.hint === 'all_ok';
  const bad = res?.steps.some((s) => s.status === 'problem');
  const details = (
    <>
      <div className="on-dbody">
        <h4>{t('connHow')}</h4>
        {conn && (
          <ul className="on-rules" data-conn-how>
            <li>{t('connHow1', { p: conn.router_port })}</li>
            <li>{t('connHow2', { n: conn.dns_name })}</li>
            <li>{t('connHow3', { p: conn.internet_port })}</li>
            <li>{t('connHow4')}</li>
          </ul>
        )}
        <h4>{t('field.internet')}</h4>
        <div className="on-row">
          <span className="on-grow" data-internet-address>{conn?.address ? <><span className="ou-mono">{conn.address}</span>{!conn.in_scope && <span className="on-warn"> · {t('outOfScope')}</span>}</> : <span className="on-muted">{t('internetNone')}</span>}</span>
          <button className="ou-btn" disabled={!conn || !c.info?.scope_confirmed || running} onClick={() => setDlg('edit')} data-internet-edit>{t(conn?.address ? 'change' : 'setUp')}</button>
        </div>
        <h4>{t('recentRuns')}</h4>
      </div>
      <Recent logs={logs} empty={t('noRuns')} onPick={(l) => setRes(l.data)} label={(l) => t(`hint.${l.data.hint}` as Key)} />
    </>
  );
  return (
    <Frame title={t('nav.connection')} sub={res ? fmtDate(res.at, locale) : t('connSub')} details={details}
      actions={<>
        <button className="ou-btn" disabled={!res} onClick={() => void copy()} data-copy><Icon name="copy" />{t('copyText')}</button>
        <button className="ou-btn ou-primary" disabled={running || !c.info} onClick={() => void start()} data-run-connection>{running ? <span className="ou-spinner" /> : <Icon name="play" />}{t('nav.connection')}</button>
      </>}>
      <div className="ou-panel-body on-scroll">
        <div className="on-conn" data-hint={running ? undefined : res?.hint}>
          <p className={`ou-inline-msg ${running || !res ? '' : good ? 'ou-ok' : bad ? 'ou-error' : 'ou-warn'}`} role="status">
            <span>{running ? t('connRunning') : res ? <><b>{t(`hint.${res.hint}` as Key)}</b>{t(`todo.${res.hint}` as Key) !== '–' && <><br />{t(`todo.${res.hint}` as Key)}</>}</> : t('connIntro')}</span>
          </p>
          {res?.hint === 'scope_unconfirmed' && !running && <button className="ou-btn on-self-start" onClick={() => c.go('scope')}><Icon name="shield" />{t('openScope')}</button>}
          <ErrMsg err={err} />
          <ol className="on-steps">
            {IDS.map((id, i) => {
              const s = running ? undefined : res?.steps.find((x) => x.id === id);
              return (
                <li key={id} className={s ? `on-step-${s.status}` : undefined} data-step={id} data-status={s?.status} data-code={s?.code}>
                  <span className="on-step-n">{i + 1}</span>
                  <span className="on-step-main"><b>{t(`stepName.${id}` as Key)}</b><span>{s ? stepText(t, s, conn?.dns_name ?? '') : t(`stepAbout.${id}` as Key)}</span></span>
                  <span className="on-step-meta">{s && s.method !== 'none' && <><span>{methodText(t, s)}</span><span>{t('tookN', { n: took(s, locale) })}</span></>}</span>
                  <span className={`ou-badge ${s?.status === 'ok' ? 'ou-ok' : s?.status === 'problem' ? 'ou-error' : ''}`}>{t(s ? (`stepState.${s.status}` as Key) : 'stepState.none')}</span>
                </li>
              );
            })}
          </ol>
        </div>
      </div>
      {dlg && conn && (
        <InternetDialog conn={conn} onClose={() => setDlg(null)} onSkip={dlg === 'run' ? () => { asked(); void check(); } : undefined}
          onAllowed={() => { asked(); void load(); void check(); }} />
      )}
    </Frame>
  );
}
