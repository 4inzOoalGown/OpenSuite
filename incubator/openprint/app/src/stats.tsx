import { useEffect, useState, type ReactNode } from 'react';
import { api, isDesktop, type Period, type Printer, type Stats, type Totals } from './api';
import { Modal, type TErr } from './dialogs';
import type { Key, Tr } from './i18n';
import { fmtBucket, fmtCount, fmtGrams, fmtHours, fmtMoney, fmtPercent, fmtPrice, niceMax, type Locale } from './model';
import { Icon } from './ui';

export interface StatsQuery { period: Period; printer: string | null }

export function printerOptions(st: Stats | null, printers: Printer[], selected: string | null) {
  const m = new Map(printers.map((p): [string, string] => [`id:${p.id}`, p.name]));
  for (const p of st?.printers ?? []) m.set(p.key, p.name);
  if (selected && !m.has(selected)) m.set(selected, selected.replace(/^(gone|id):/, ''));
  return [...m];
}

const costsText = (x: Totals, locale: Locale) => x.costs.map((c) => fmtMoney(c.total, c.currency, locale)).join(' + ');

interface Column { label: string; tip: string; parts: { cls: string; v: number }[] }

function Columns({ label, items, format, integer, legend }: { label: string; items: Column[]; format: (v: number) => string; integer?: boolean; legend?: ReactNode }) {
  const [hover, setHover] = useState<number | null>(null);
  const max = niceMax(Math.max(0, ...items.map((i) => i.parts.reduce((a, p) => a + p.v, 0))), !!integer);
  const every = Math.ceil(items.length / 7);
  return (
    <div className="op-cols" role="img" aria-label={label}>
      <div className="op-cols-plot" onMouseLeave={() => setHover(null)}>
        <span className="op-cols-y" style={{ bottom: '100%' }}>{format(max)}</span>
        {(!integer || max % 2 === 0) && <span className="op-cols-y" style={{ bottom: '50%' }}>{format(max / 2)}</span>}
        <span className="op-cols-y" style={{ bottom: 0 }}>{format(0)}</span>
        {items.map((i, n) => (
          <div key={i.label} className="op-col" title={i.tip} data-hover={hover === n || undefined} onMouseEnter={() => setHover(n)}>
            {i.parts.filter((p) => p.v > 0).map((p) => <i key={p.cls} className={p.cls} style={{ height: `${(p.v / max) * 100}%` }} />)}
          </div>
        ))}
      </div>
      <div className="op-cols-x">{items.map((i, n) => <span key={i.label}>{n % every === 0 ? i.label : ''}</span>)}</div>
      <div className="op-legend">{legend}<span className="op-cols-tip">{hover != null ? items[hover]?.tip : ''}</span></div>
    </div>
  );
}

export function StatsView({ t, locale, query, st, asTable, currency }: { t: Tr; locale: Locale; query: StatsQuery; st: Stats | null; asTable: boolean; currency: string }) {
  if (!st) return <div className="ou-empty"><span className="ou-spinner" /></div>;
  const x = st.total;
  if (!x.prints) return <div className="ou-empty op-empty" data-period={st.period}><b>{t('statsEmpty')}</b><span>{t('statsEmptyHint')}</span></div>;
  const cur = x.costs.find((c) => c.currency === currency)?.currency ?? x.costs[0]?.currency ?? null;
  const day = (d: string, long = false) => fmtBucket(d, locale, long);
  const maxG = Math.max(1e-9, ...st.materials.map((m) => m.grams));
  const name = (m: string | null) => m ?? t('notKnown');
  const unit = t(`statsUnit.${st.unit}` as Key);
  const costOf = (b: Totals) => b.costs.find((c) => c.currency === cur)?.total ?? 0;
  const result = (b: Totals) => t('statsTip', { n: fmtCount(b.prints, locale), f: b.finished, c: b.cancelled, e: b.failed });
  return (
    <div className="op-stats" data-period={st.period} data-printer={query.printer ?? ''}>
      <div className="op-tiles">
        <div data-testid="stat-prints"><span>{t('statsPrints')}</span><b>{fmtCount(x.prints, locale)}</b><small>{t('statsSplit', { c: x.cancelled, e: x.failed })}</small></div>
        <div data-testid="stat-success"><span>{t('statsSuccess')}</span><b>{fmtPercent(x.success_rate, locale)}</b><small>{t('statsOf', { n: x.finished, m: x.prints })}</small></div>
        <div data-testid="stat-hours"><span>{t('statsHours')}</span><b>{fmtHours(x.hours * 3600, locale)}</b></div>
        <div data-testid="stat-filament"><span>{t('filament')}</span><b>{x.grams_unknown === x.prints ? t('notKnown') : fmtGrams(x.grams, locale)}</b>{x.grams_unknown > 0 && <small>{t('statsGramsUnknown', { n: x.grams_unknown })}</small>}</div>
        <div data-testid="stat-cost"><span>{t('costs')}</span><b>{x.costs.length ? costsText(x, locale) : t('notKnown')}</b>{x.cost_incomplete > 0 && <small>{t('statsCostIncomplete', { n: x.cost_incomplete })}</small>}</div>
      </div>
      <section aria-label={t('statsResults')}>
        <h4>{t('statsResults')}</h4>
        {asTable ? (
          <table className="ou-table ou-dense op-st-time">
            <thead><tr><th>{unit}</th><th className="ou-num">{t('hist.finished')}</th><th className="ou-num">{t('hist.cancelled')}</th><th className="ou-num">{t('hist.error')}</th><th className="ou-num">{t('statsHours')}</th><th className="ou-num">{t('col.filament')}</th><th className="ou-num">{t('costs')}</th></tr></thead>
            <tbody>{[...st.buckets].reverse().filter((b) => b.prints).map((b) => <tr key={b.date}><td>{day(b.date, true)}</td><td className="ou-num">{b.finished}</td><td className="ou-num">{b.cancelled}</td><td className="ou-num">{b.failed}</td><td className="ou-num">{fmtHours(b.hours * 3600, locale)}</td><td className="ou-num">{fmtGrams(b.grams, locale)}</td><td className="ou-num">{costsText(b, locale) || '–'}</td></tr>)}</tbody>
          </table>
        ) : (
          <Columns label={t('statsResults')} integer format={(v) => fmtCount(v, locale)}
            items={st.buckets.map((b) => ({ label: day(b.date), tip: `${day(b.date, true)}: ${result(b)}`, parts: [{ cls: 'op-f-ok', v: b.finished }, { cls: 'op-f-cancel', v: b.cancelled }, { cls: 'op-f-fail', v: b.failed }] }))}
            legend={<><span><i className="op-box op-f-ok" />{t('hist.finished')}</span><span><i className="op-box op-f-cancel" />{t('hist.cancelled')}</span><span><i className="op-box op-f-fail" />{t('hist.error')}</span></>} />
        )}
      </section>
      {!asTable && cur && (
        <section aria-label={t('statsCostTime', { c: cur })}>
          <h4>{t('statsCostTime', { c: cur })}</h4>
          <Columns label={t('statsCostTime', { c: cur })} format={(v) => fmtPrice(v, cur, locale).slice(4)}
            items={st.buckets.map((b) => ({ label: day(b.date), tip: `${day(b.date, true)}: ${fmtMoney(costOf(b), cur, locale)}`, parts: [{ cls: 'op-f-ok', v: costOf(b) }] }))} />
        </section>
      )}
      <section aria-label={t('statsMaterials')}>
        <h4>{t('statsMaterials')}</h4>
        {!st.materials.length ? <p className="op-side-note">{t('notKnown')}</p> : asTable ? (
          <table className="ou-table ou-dense op-st-mat">
            <thead><tr><th>{t('col.material')}</th><th className="ou-num">{t('col.filament')}</th><th className="ou-num">{t('statsPrints')}</th></tr></thead>
            <tbody>{st.materials.map((m) => <tr key={m.material ?? ''}><td>{name(m.material)}</td><td className="ou-num">{fmtGrams(m.grams, locale)}</td><td className="ou-num">{m.prints}</td></tr>)}</tbody>
          </table>
        ) : (
          <div className="op-hbars">
            {st.materials.slice(0, 10).map((m) => (
              <div key={m.material ?? ''} title={`${name(m.material)}: ${fmtGrams(m.grams, locale)}`}><span>{name(m.material)}</span><div><i className="op-f-ok" style={{ width: `${(m.grams / maxG) * 100}%` }} /></div><b>{fmtGrams(m.grams, locale)}</b></div>
            ))}
            {st.materials.length > 10 && <p className="op-side-note">{t('statsMore', { n: st.materials.length - 10 })}</p>}
          </div>
        )}
      </section>
      {x.costs.length > 0 && (
        <section aria-label={t('statsCostParts')}>
          <h4>{t('statsCostParts')}</h4>
          <table className="ou-table ou-dense op-st-cost">
            <thead><tr><th>{t('currency')}</th><th className="ou-num">{t('cost.filament')}</th><th className="ou-num">{t('cost.energy')}</th><th className="ou-num">{t('cost.wear')}</th><th className="ou-num">{t('cost.total')}</th></tr></thead>
            <tbody>{x.costs.map((c) => <tr key={c.currency}><td>{c.currency}</td>{[c.filament, c.energy, c.wear, c.total].map((v, i) => <td key={i} className="ou-num">{fmtMoney(v, c.currency, locale)}</td>)}</tr>)}</tbody>
          </table>
        </section>
      )}
      <section aria-label={t('statsReasons')}>
        <h4>{t('statsReasons')}</h4>
        {!st.reasons.length ? <p className="op-side-note">{t('statsNoFailures')}</p> : (
          <table className="ou-table ou-dense op-st-reasons">
            <thead><tr><th>{t('statsReason')}</th><th className="ou-num">{t('statsPrints')}</th></tr></thead>
            <tbody>{st.reasons.map((r) => <tr key={r.reason ?? ''}><td title={r.reason ?? ''}>{r.reason === 'ATTENTION' ? t('attention') : r.reason ?? t('statsNoReason')}</td><td className="ou-num">{r.prints}</td></tr>)}</tbody>
          </table>
        )}
      </section>
      {!query.printer && (
        <section aria-label={t('statsPerPrinter')}>
          <h4>{t('statsPerPrinter')}</h4>
          <table className="ou-table ou-dense op-st-printers">
            <thead><tr><th>{t('col.printer')}</th><th className="ou-num">{t('statsPrints')}</th><th className="ou-num">{t('statsSuccess')}</th><th className="ou-num">{t('statsHours')}</th><th className="ou-num">{t('col.filament')}</th><th className="ou-num">{t('costs')}</th></tr></thead>
            <tbody>{st.printers.map((p) => <tr key={p.key} data-key={p.key}><td>{p.name}{p.key.startsWith('gone:') && <span className="op-muted"> · {t('statsGone')}</span>}</td><td className="ou-num">{fmtCount(p.prints, locale)}</td><td className="ou-num">{fmtPercent(p.success_rate, locale)}</td><td className="ou-num">{fmtHours(p.hours * 3600, locale)}</td><td className="ou-num">{p.grams_unknown === p.prints ? '–' : fmtGrams(p.grams, locale)}</td><td className="ou-num">{costsText(p, locale) || '–'}</td></tr>)}</tbody>
          </table>
        </section>
      )}
    </div>
  );
}

export function ExportDialog({ t, tErr, lang, query, onClose, onDone }: { t: Tr; tErr: TErr; lang: string; query: StatsQuery; onClose: () => void; onDone: (path: string, rows: number) => void }) {
  const [folder, setFolder] = useState(() => localStorage.getItem('openprint.export') ?? '');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => setErr(''), [folder]);
  const go = async () => {
    setBusy(true); setErr('');
    try {
      const r = await api.statsExport(query.period, query.printer, folder.trim(), lang);
      localStorage.setItem('openprint.export', folder.trim());
      onDone(r.path, r.rows);
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="export" title={t('exportTitle')} onClose={onClose} onSubmit={() => void go()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={busy || !folder.trim()}>{t('export')}</button></>}>
      <p className="op-dlg-text">{t('exportHelp')}</p>
      <label className="ou-field op-field"><span className="ou-label">{t('folder')}</span>
        <div className="op-path">
          <input className="ou-input ou-mono" aria-label={t('folder')} value={folder} autoFocus spellCheck={false} onChange={(e) => setFolder(e.target.value)} />
          {isDesktop() && <button type="button" className="ou-btn" onClick={() => void api.pickFolder().then((p) => { if (p) setFolder(p); }, (e) => setErr(tErr(e)))}><Icon name="folder" />{t('browse')}</button>}
        </div>
      </label>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
    </Modal>
  );
}
