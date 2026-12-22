import { useEffect, useState } from 'react';
import { api, REPORT_KINDS, type LowRow, type MovementReport, type ReportKind, type ReportParams, type SlowRow, type ValueRow } from './api';
import { PathInput, type Notify, type TErr } from './dialogs';
import type { Key, Tr } from './i18n';
import { dayEnd, dayStart, fmtCount, fmtDay, fmtMoney, fmtQty, presetRange, type Locale, type Preset } from './model';
import { Icon } from './ui';

type Data = { kind: ReportKind; rows: unknown };

export function useReportState() {
  const [kind, setKind] = useState<ReportKind>(() => (localStorage.getItem('openparts.report') as ReportKind) || 'value_location');
  const init = presetRange('d30', Date.now());
  const [from, setFrom] = useState(init.from);
  const [to, setTo] = useState(init.to);
  const [days, setDays] = useState('180');
  useEffect(() => { localStorage.setItem('openparts.report', kind); }, [kind]);
  return { kind, setKind, from, setFrom, to, setTo, days, setDays };
}
export type ReportState = ReturnType<typeof useReportState>;

export function reportParams(s: ReportState, lang: string): ReportParams | null {
  const f = dayStart(s.from);
  const e = dayEnd(s.to);
  const d = Number(s.days);
  if (f == null || e == null || !Number.isInteger(d) || d < 1 || d > 3650) return null;
  return { from_ms: f, to_ms: e, days: d, offset_min: -new Date(f).getTimezoneOffset(), lang };
}

export function ReportHead({ t, s }: { t: Tr; s: ReportState }) {
  const preset = (p: Preset) => { const r = presetRange(p, Date.now()); s.setFrom(r.from); s.setTo(r.to); };
  return (
    <div className="op-head op-report-head">
      <div className="ou-tabs op-report-tabs" role="tablist" aria-label={t('view.reports')}>
        {REPORT_KINDS.map((k) => <button key={k} role="tab" aria-selected={s.kind === k} onClick={() => s.setKind(k)}>{t(`report.${k}` as Key)}</button>)}
      </div>
      <span className="ou-grow" />
      {s.kind === 'movements' && (
        <div className="op-row op-period">
          <input className="ou-input" type="date" aria-label={t('periodFrom')} value={s.from} onChange={(e) => s.setFrom(e.target.value)} />
          <span>–</span>
          <input className="ou-input" type="date" aria-label={t('periodTo')} value={s.to} onChange={(e) => s.setTo(e.target.value)} />
          <select className="ou-select" aria-label={t('periodPreset')} value="" onChange={(e) => e.target.value && preset(e.target.value as Preset)}>
            <option value="">{t('periodPreset')}</option>
            {(['month', 'lastMonth', 'd30', 'year'] as Preset[]).map((p) => <option key={p} value={p}>{t(`preset.${p}` as Key)}</option>)}
          </select>
        </div>
      )}
      {s.kind === 'slow' && (
        <label className="op-row op-days">{t('slowDays')}
          <input className="ou-input op-numin" aria-label={t('slowDays')} inputMode="numeric" value={s.days} onChange={(e) => s.setDays(e.target.value)} />
        </label>
      )}
    </div>
  );
}

export function ReportBody({ t, tErr, locale, lang, s, version, onArticle }: {
  t: Tr; tErr: TErr; locale: Locale; lang: string; s: ReportState; version: number; onArticle: (id: number) => void;
}) {
  const [data, setData] = useState<Data | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const p = reportParams(s, lang);
  const key = JSON.stringify([s.kind, p, version]);
  useEffect(() => {
    if (!p) { setErr(t('invalidPeriod')); return; }
    let live = true;
    setErr(null);
    api.report<unknown>(s.kind, p).then((rows) => live && setData({ kind: s.kind, rows }), (e) => live && setErr(tErr(e)));
    return () => { live = false; };
  }, [key]);
  if (err) return <div className="ou-inline-msg ou-error op-report-err" role="alert">{err}</div>;
  if (!data || data.kind !== s.kind) return <span className="ou-spinner" />;
  const money = (v: number, c: string | null) => (c ? fmtMoney(v, c, locale) : '');
  if (data.kind === 'value_location' || data.kind === 'value_category') {
    const rows = data.rows as ValueRow[];
    if (!rows.length) return <Empty t={t} />;
    const totals = new Map<string, number>();
    for (const r of rows) if (r.currency) totals.set(r.currency, (totals.get(r.currency) ?? 0) + r.value);
    return (
      <table className="ou-table op-report" data-report={data.kind}>
        <thead><tr><th>{t(data.kind === 'value_location' ? 'field.location' : 'field.category')}</th><th>{t('field.description')}</th><th className="ou-num">{t('col.value')}</th><th className="ou-num">{t('col.articles')}</th></tr></thead>
        <tbody>{rows.map((r, i) => (
          <tr key={i}>
            <td className={data.kind === 'value_location' ? 'ou-mono' : undefined}>{r.group || <span className="op-dim">{t(data.kind === 'value_location' ? 'noLocation' : 'noCategory')}</span>}</td>
            <td>{r.label}</td>
            <td className="ou-num">{r.currency ? money(r.value, r.currency) : <span className="op-dim" title={t('unpricedHint')}>{t('unpricedN', { n: r.unpriced })}</span>}</td>
            <td className="ou-num">{fmtCount(r.articles, locale)}</td>
          </tr>
        ))}</tbody>
        <tfoot><tr><td>{t('total')}</td><td colSpan={2} className="ou-num" data-total>{[...totals].map(([c, v]) => money(Math.round(v * 100) / 100, c)).join(' · ') || '–'}</td><td /></tr></tfoot>
      </table>
    );
  }
  if (data.kind === 'low') {
    const rows = data.rows as LowRow[];
    if (!rows.length) return <Empty t={t} text={t('empty.low')} />;
    return (
      <table className="ou-table op-report" data-report="low">
        <thead><tr><th>{t('col.number')}</th><th>{t('col.name')}</th><th className="ou-num">{t('col.stock')}</th><th className="ou-num">{t('col.min')}</th><th className="ou-num">{t('col.onOrder')}</th><th className="ou-num">{t('col.shortfall')}</th><th className="ou-num">{t('col.afterOrders')}</th></tr></thead>
        <tbody>{rows.map((r) => (
          <tr key={r.id} onClick={() => onArticle(r.id)} data-number={r.number}>
            <td className="ou-mono">{r.number}</td><td title={r.name}>{r.name}</td>
            <td className="ou-num">{fmtQty(r.stock, locale)} {r.unit}</td><td className="ou-num">{fmtQty(r.min_stock, locale)}</td>
            <td className="ou-num">{r.on_order ? fmtQty(r.on_order, locale) : '–'}</td>
            <td className="ou-num op-short">{fmtQty(r.shortfall, locale)}</td>
            <td className="ou-num">{r.covered ? <span className="ou-badge ou-ok">{t('covered')}</span> : <span className="op-short">{fmtQty(r.after_orders, locale)}</span>}</td>
          </tr>
        ))}</tbody>
      </table>
    );
  }
  if (data.kind === 'movements') {
    const m = data.rows as MovementReport;
    return (
      <>
        <p className="op-report-sub">{t('movementsSummary', { n: fmtCount(m.count, locale), f: fmtDay(m.from_ms, locale), t: fmtDay(m.to_ms - 1, locale) })}{m.by_kind.length ? ` · ${m.by_kind.map(([k, n]) => `${t(`kind.${k}` as Key)} ${fmtCount(n, locale)}`).join(' · ')}` : ''}</p>
        {!m.rows.length ? <Empty t={t} text={t('noMovementsInPeriod')} /> : (
          <table className="ou-table op-report" data-report="movements">
            <thead><tr><th>{t('col.number')}</th><th>{t('col.name')}</th><th className="ou-num">{t('col.receipts')}</th><th className="ou-num">{t('col.issues')}</th><th className="ou-num">{t('col.adjustments')}</th><th className="ou-num">{t('col.net')}</th><th className="ou-num">{t('col.movements')}</th></tr></thead>
            <tbody>{m.rows.map((r) => (
              <tr key={r.id} onClick={() => onArticle(r.id)} data-number={r.number}>
                <td className="ou-mono">{r.number}</td><td title={r.name}>{r.name}</td>
                <td className="ou-num">{fmtQty(r.receipts, locale)}</td><td className="ou-num">{fmtQty(r.issues, locale)}</td><td className="ou-num">{fmtQty(r.adjustments, locale)}</td>
                <td className="ou-num">{fmtQty(r.net, locale)} {r.unit}</td><td className="ou-num">{fmtCount(r.count, locale)}</td>
              </tr>
            ))}</tbody>
          </table>
        )}
      </>
    );
  }
  const rows = data.rows as SlowRow[];
  if (!rows.length) return <Empty t={t} text={t('noSlowMovers')} />;
  return (
    <table className="ou-table op-report" data-report="slow">
      <thead><tr><th>{t('col.number')}</th><th>{t('col.name')}</th><th className="ou-num">{t('col.stock')}</th><th>{t('col.lastIssue')}</th><th className="ou-num">{t('col.value')}</th></tr></thead>
      <tbody>{rows.map((r) => (
        <tr key={r.id} onClick={() => onArticle(r.id)} data-number={r.number}>
          <td className="ou-mono">{r.number}</td><td title={r.name}>{r.name}</td>
          <td className="ou-num">{fmtQty(r.stock, locale)} {r.unit}</td>
          <td>{r.last_issue ? fmtDay(r.last_issue, locale) : <span className="op-dim">{t('never')}</span>}</td>
          <td className="ou-num">{r.value == null ? <span className="op-dim">{t('noPriceShort')}</span> : fmtMoney(r.value, r.currency, locale)}</td>
        </tr>
      ))}</tbody>
    </table>
  );
}

function Empty({ t, text }: { t: Tr; text?: string }) {
  return <div className="ou-empty"><Icon name="apps" /><b>{text ?? t('reportEmpty')}</b></div>;
}

export function ReportSide({ t, tErr, lang, s, delimiter, dir, setDir, toast }: {
  t: Tr; tErr: TErr; lang: string; s: ReportState; delimiter: string; dir: string; setDir: (d: string) => void; toast: Notify;
}) {
  const [busy, setBusy] = useState(false);
  const p = reportParams(s, lang);
  const run = async (format: 'csv' | 'pdf') => {
    if (!p || !dir.trim()) return;
    setBusy(true);
    try {
      const r = await api.exportReport(format, s.kind, dir.trim(), delimiter, p);
      toast('ok', format === 'pdf' ? t('reportPdfWritten') : t('reportCsvWritten', { n: r.rows ?? 0 }), r.path);
    } catch (e) { toast('error', t('failed'), tErr(e)); } finally { setBusy(false); }
  };
  return (
    <div className="op-details-body">
      <div className="op-dhead"><b>{t(`report.${s.kind}` as Key)}</b></div>
      <p className="op-side-note">{t(`reportHelp.${s.kind}` as Key)}</p>
      <div className="op-section">
        <h4>{t('exportReport')}</h4>
        <PathInput t={t} value={dir} onChange={setDir} placeholder={t('exportFolder')} label={t('exportFolder')} browse={api.pickFolder} testid="report-dir" />
        <div className="op-row">
          <button className="ou-btn" disabled={!p || !dir.trim() || busy} onClick={() => void run('csv')}>{t('saveCsv')}</button>
          <button className="ou-btn" disabled={!p || !dir.trim() || busy} onClick={() => void run('pdf')}>{t('savePdfReport')}</button>
        </div>
        <p className="op-side-note">{t('reportPdfHint')}</p>
      </div>
    </div>
  );
}
