import { useCallback, useEffect, useState } from 'react';
import { api, isDesktop, type Connection, type LogDay, type LogOutage, type LogSegment, type LogTotals, type Netlog } from './api';
import { Empty, Frame, KV, useC } from './common';
import { InternetDialog } from './connection';
import type { Key } from './i18n';
import { dayTicks, fmtDay, fmtDate, fmtDuration, fmtMs, fmtNumber, fmtTime, type Locale } from './model';
import { ErrMsg } from './tools';
import { Icon } from './ui';

const KINDS = ['ok', 'internet', 'router', 'unmeasured'] as const;

export function fmtAvail(p: number | null, locale: Locale) {
  if (p == null) return '–';
  const d = p === 100 ? 0 : p > 99 ? 2 : 1;
  return `${fmtNumber(Math.floor(p * 10 ** d) / 10 ** d, locale, d, d)} %`;
}

function Strip({ day, big, label }: { day: LogDay; big?: boolean; label: string }) {
  const { t, locale } = useC();
  const span = day.to - day.from;
  const pct = (ms: number) => `${(ms / span) * 100}%`;
  const text = (s: LogSegment) => `${t(`logKind.${s.kind}` as Key)}: ${fmtTime(s.from, locale)}–${fmtTime(s.to, locale)} (${fmtDuration(s.to - s.from)})`;
  return (
    <div className={`on-day${big ? ' on-day-big' : ''}`} role="img" aria-label={label}>
      {day.segments.map((s) => <i key={s.from} className={`on-k-${s.kind}`} style={{ left: pct(s.from - day.from), width: pct(s.to - s.from) }} title={text(s)} />)}
    </div>
  );
}

function Ticks({ day }: { day: LogDay }) {
  const { locale } = useC();
  return (
    <div className="on-ticks" aria-hidden="true">
      {dayTicks(day.from, day.to).map((x) => <span key={x} style={{ left: `${((x - day.from) / (day.to - day.from)) * 100}%` }}>{fmtTime(x, locale).slice(0, 5)}</span>)}
    </div>
  );
}

function outageNotes(o: LogOutage): Key[] {
  const v: Key[] = [];
  if (o.ongoing) v.push('logOngoing');
  if (o.start_open) v.push('logStartOpen');
  if (o.end_open) v.push('logEndOpen');
  if (!o.router_known) v.push('logRouterUnknown');
  return v;
}

export function InternetLogView() {
  const c = useC();
  const { t, locale } = c;
  const [d, setD] = useState<Netlog | null>(null);
  const [conn, setConn] = useState<Connection | null>(null);
  const [sel, setSel] = useState<string | null>(null);
  const [all, setAll] = useState(false);
  const [dlg, setDlg] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [dir, setDir] = useState(() => localStorage.getItem('opennet.reportDir') ?? '');
  const [out, setOut] = useState<{ outages: string; days: string } | null>(null);
  const load = useCallback(async () => {
    try { const [x, y] = await Promise.all([api.netlog(), api.connection()]); setD(x); setConn(y); } catch (e) { setErr(c.tErr(e)); }
  }, [c.tErr]);
  useEffect(() => {
    void load();
    const h = setInterval(() => void load(), 30_000);
    return () => clearInterval(h);
  }, [load]);
  const start = async (allowed = false) => {
    setErr(null);
    if (!allowed && d && !d.internet_in_scope) { setDlg(true); return; }
    setBusy(true);
    try {
      setD(await api.netlogStart());
      c.toast('ok', t('logStarted'));
      await Promise.all([c.reloadTargets(), c.reloadMonitor(), c.reloadInfo()]);
    } catch (e) { setErr(c.tErr(e)); } finally { setBusy(false); }
  };
  const exp = async () => {
    setErr(null);
    setBusy(true);
    try {
      setOut(await api.netlogExport(dir.trim(), c.lang));
      localStorage.setItem('opennet.reportDir', dir.trim());
      c.toast('ok', t('csvSaved'));
    } catch (e) { setErr(c.tErr(e)); } finally { setBusy(false); }
  };
  const browse = async () => { try { const x = await api.pickFolder(); if (x) setDir(x); } catch (e) { c.fail(e); } };

  const log = d?.log ?? null;
  const recording = !!d?.monitor && !!d.router?.monitor && !!d.internet?.monitor;
  const changed = !!d?.router && !!d.internet && ((!!d.gateway && d.gateway !== d.router.address) || (!!d.internet_address && d.internet_address !== d.internet.address));
  const day = log?.days.find((x) => x.date === sel) ?? log?.days[0];
  const list = (log?.outages ?? []).filter((o) => all || !day || (o.from < day.to && o.to > day.from));
  const howto = conn && (
    <ul className="on-rules" data-log-how>
      <li>{t('logHow1', { s: d?.rule.interval_s ?? 60 })}</li>
      <li>{t('logHow2', { r: conn.router_port, i: conn.internet_port })}</li>
      <li>{t('logHow3', { n: d?.rule.fails ?? 2 })}</li>
      <li>{t('logHow4')}</li>
      <li>{t('logHow5')}</li>
    </ul>
  );

  const details = log && day ? (
    <div className="on-dbody">
      <div className="on-dhead">
        <b className="on-grow">{all ? t('logLast30') : fmtDay(day.date, locale)}</b>
        <div className="on-seg" role="group" aria-label={t('range')}>
          <button className="ou-btn" aria-pressed={!all} onClick={() => setAll(false)}>{t('logOneDay')}</button>
          <button className="ou-btn" aria-pressed={all} onClick={() => setAll(true)} data-log-all>{t('logAllDays')}</button>
        </div>
      </div>
      {list.length ? (
        <ul className="on-outages" data-outages>
          {list.map((o) => (
            <li key={o.from} data-kind={o.kind}>
              <span className={`on-swatch on-k-${o.kind}`} />
              <span><b>{t(`logKind.${o.kind}` as Key)}</b> · {(o.start_open || o.end_open) && `${t('atLeast')} `}{fmtDuration(o.to - o.from)}
                <span className="on-out-t">{fmtDate(o.from, locale)} – {fmtDay(day.date, locale) === fmtDate(o.to, locale).slice(0, 10) && !all ? fmtTime(o.to, locale) : fmtDate(o.to, locale)}</span>
                {outageNotes(o).map((k) => <span key={k} className="on-out-t">{t(k)}</span>)}
              </span>
            </li>
          ))}
        </ul>
      ) : <p className="on-note">{t('logNone')}</p>}
      {all && (d?.outages_total ?? 0) > (log.outages.length) && <p className="on-note">{t('logMore', { n: fmtNumber((d?.outages_total ?? 0) - log.outages.length, locale) })}</p>}
      <h4>{t('logRules')}</h4>
      {howto}
    </div>
  ) : undefined;

  const totals = (label: string, x: LogTotals, key: string) => (
    <tr key={key} data-total={key}>
      <td>{label}</td>
      <td className="ou-num">{fmtNumber(x.outages, locale)}</td>
      <td className="ou-num">{fmtDuration(x.internet_ms)}</td>
      <td className="ou-num">{fmtDuration(x.router_ms)}</td>
      <td className="ou-num">{fmtAvail(x.pct, locale)}</td>
      <td className="ou-num on-muted">{fmtDuration(x.unmeasured_ms)}</td>
      <td className="ou-num">{fmtMs(x.avg_ms, locale)}</td>
      <td className="ou-num">{fmtMs(x.max_ms, locale)}</td>
    </tr>
  );
  const heads = <><th className="ou-num">{t('col.outages')}</th><th className="ou-num">{t('logKind.internet')}</th><th className="ou-num">{t('logKind.router')}</th><th className="ou-num">{t('availability')}</th><th className="ou-num">{t('logKind.unmeasured')}</th></>;

  return (
    <Frame title={t('nav.internetlog')} details={details} detailsTitle={t('logOutages')}
      sub={!d ? t('loading') : !log ? t('logSub') : recording ? t('logRecording', { r: d.router!.address, i: d.internet!.address }) : t('logPaused')}
      actions={log ? <button className="ou-btn" onClick={() => setExporting(!exporting)} aria-expanded={exporting} data-log-csv><Icon name="download" />{t('csvExport')}</button> : undefined}>
      <div className="ou-panel-body on-scroll">
        <ErrMsg err={err} />
        {d && !log && (
          <div className="on-setup" data-log-setup>
            <Empty title={t('logEmpty')} hint={t('logEmptyHint')}>
              <button className="ou-btn ou-primary" disabled={busy || !c.info?.scope_confirmed} onClick={() => void start()} data-log-start><Icon name="play" />{t('logStart')}</button>
              {c.info && !c.info.scope_confirmed && <button className="ou-btn" onClick={() => c.go('scope')}><Icon name="shield" />{t('openScope')}</button>}
            </Empty>
            {howto}
          </div>
        )}
        {log && !recording && <p className="ou-inline-msg ou-warn on-msg"><span className="on-grow">{t('logPausedLong')}</span><button className="ou-btn" disabled={busy} onClick={() => void start()} data-log-start>{t('logResume')}</button></p>}
        {log && recording && changed && <p className="ou-inline-msg ou-warn on-msg"><span className="on-grow">{t('logChanged', { r: d?.gateway ?? '–', i: d?.internet_address ?? '–' })}</span><button className="ou-btn" disabled={busy} onClick={() => void start()}>{t('logAgain')}</button></p>}
        {exporting && (
          <section className="on-section" data-log-export>
            <div className="on-row on-export">
              <input className="ou-input on-grow" aria-label={t('field.folder')} placeholder={t('folderPh')} value={dir} onChange={(e) => setDir(e.target.value)} spellCheck={false} />
              {isDesktop() && <button className="ou-btn" onClick={() => void browse()}><Icon name="folder" />{t('browse')}</button>}
              <button className="ou-btn ou-primary" disabled={!dir.trim() || busy} onClick={() => void exp()}>{t('export')}</button>
            </div>
            <p className="on-note">{t('csvNote')}</p>
            {out && <div className="ou-props on-props on-props-wide" data-log-exported><KV k={t('logOutages')} mono>{out.outages}</KV><KV k={t('logDays')} mono>{out.days}</KV></div>}
          </section>
        )}
        {log && day && (
          <>
            <table className="ou-table on-log-totals" data-log-totals>
              <thead><tr><th>{t('col.period')}</th>{heads}<th className="ou-num">{t('logAvg')}</th><th className="ou-num">{t('logWorst')}</th></tr></thead>
              <tbody>
                {totals(t('today'), log.days[0].totals, 'today')}
                {totals(t('range.7d'), log.week, 'week')}
                {totals(t('range.30d'), log.month, 'month')}
              </tbody>
            </table>
            <section className="on-section" data-log-day={day.date}>
              <h4>{fmtDay(day.date, locale)}</h4>
              <div><Strip day={day} big label={t('logDayLabel', { d: fmtDay(day.date, locale), n: day.totals.outages })} /><Ticks day={day} /></div>
              <div className="on-log-legend">{KINDS.map((k) => <span key={k}><span className={`on-swatch on-k-${k}`} />{t(`logKind.${k}` as Key)}</span>)}</div>
            </section>
            <table className="ou-table on-log-days" data-log-days>
              <thead><tr><th>{t('col.day')}</th><th>{t('logDay')}</th><th className="ou-num">{t('col.outages')}</th><th className="ou-num">{t('availability')}</th><th className="ou-num">{t('logAvg')}</th><th className="ou-num">{t('logWorst')}</th></tr></thead>
              <tbody>
                {log.days.map((x) => (
                  <tr key={x.date} data-date={x.date} aria-selected={x.date === day.date} onClick={() => { setSel(x.date); setAll(false); }}>
                    <td><button className="on-daylink" onClick={() => { setSel(x.date); setAll(false); }}>{fmtDay(x.date, locale)}</button></td>
                    <td><Strip day={x} label={t('logDayLabel', { d: fmtDay(x.date, locale), n: x.totals.outages })} /></td>
                    <td className="ou-num">{x.totals.measured_ms ? fmtNumber(x.totals.outages, locale) : '–'}</td>
                    <td className="ou-num">{x.totals.measured_ms ? fmtAvail(x.totals.pct, locale) : <span className="on-muted">{t('logKind.unmeasured')}</span>}</td>
                    <td className="ou-num">{fmtMs(x.totals.avg_ms, locale)}</td>
                    <td className="ou-num">{fmtMs(x.totals.max_ms, locale)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </>
        )}
      </div>
      {dlg && conn && <InternetDialog conn={conn} forLog onClose={() => setDlg(false)}
        onAllowed={() => { localStorage.setItem('opennet.internetAsked', '1'); setDlg(false); void start(true); }} />}
    </Frame>
  );
}
