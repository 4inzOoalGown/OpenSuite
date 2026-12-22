import { useEffect, useMemo, useState } from 'react';
import { api, PERIODS, type Game, type Library, type Period, type PlayStats } from './api';
import type { Key, Tr } from './i18n';
import { barTicks, fmtBucket, fmtCount, fmtDuration, fmtTick, localOffsets, type Locale } from './model';
import { Icon } from './ui';

export function ChartIcon() {
  return <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M2 13.5h12M4.5 11V8M8 11V3M11.5 11V6" /></svg>;
}

export function initialPeriod(): Period {
  const p = localStorage.getItem('openlauncher.statsPeriod') as Period | null;
  return p && PERIODS.includes(p) ? p : '7d';
}

export function PeriodButtons({ t, period, setPeriod }: { t: Tr; period: Period; setPeriod: (p: Period) => void }) {
  return (
    <div className="ol-seg" role="group" aria-label={t('statsPeriod')}>
      {PERIODS.map((p) => <button key={p} className="ou-btn" aria-pressed={p === period} onClick={() => setPeriod(p)}>{t(`period.${p}` as Key)}</button>)}
    </div>
  );
}

function Chart({ t, locale, st }: { t: Tr; locale: Locale; st: PlayStats }) {
  const [hover, setHover] = useState<number | null>(null);
  const n = st.buckets.length;
  const { max, ticks } = barTicks(Math.max(...st.buckets.map((b) => b.play_ms)));
  const every = n <= 7 ? 1 : Math.ceil(n / 6);
  const top = st.buckets.reduce((a, b) => (b.play_ms > a.play_ms ? b : a));
  const long = (i: number) => fmtBucket(st.buckets[i].date, st.unit, locale, true);
  const label = `${t(`statsPer.${st.unit}` as Key)}: ${long(0)} – ${long(n - 1)}. ${t('statsMax', { d: fmtDuration(top.play_ms), w: fmtBucket(top.date, st.unit, locale, true) })}`;
  return (
    <div className="ol-chart" role="img" aria-label={label}>
      <div className="ol-chart-y">{ticks.map((v) => <span key={v} style={{ bottom: `${(v / max) * 100}%` }}>{fmtTick(v)}</span>)}</div>
      <div className="ol-chart-plot" onMouseLeave={() => setHover(null)}>
        {ticks.map((v) => <i key={v} className={v ? 'ol-grid' : 'ol-grid ol-base'} style={{ bottom: `${(v / max) * 100}%` }} />)}
        {st.buckets.map((b, i) => (
          <div key={b.date} className={`ol-bar${hover === i ? ' ol-on' : ''}`} data-date={b.date} data-ms={b.play_ms} onMouseEnter={() => setHover(i)}>
            {b.play_ms > 0 && <span style={{ height: `max(2px, ${(b.play_ms / max) * 100}%)` }} />}
            {(n - 1 - i) % every === 0 && <em>{fmtBucket(b.date, st.unit, locale, false)}</em>}
            {hover === i && <div className={`ol-tip${i < n / 3 ? ' ol-tip-l' : i >= (2 * n) / 3 ? ' ol-tip-r' : ''}`}><b>{fmtDuration(b.play_ms)}</b>{long(i)}</div>}
          </div>
        ))}
      </div>
    </div>
  );
}

export function StatsView({ t, locale, period, lib, onError, openGame }: {
  t: Tr; locale: Locale; period: Period; lib: Library | null; onError: (e: unknown) => void; openGame: (key: string) => void;
}) {
  const [st, setSt] = useState<PlayStats | null>(null);
  const [busy, setBusy] = useState(true);
  const [asTable, setAsTable] = useState(false);
  useEffect(() => {
    let live = true;
    setBusy(true);
    api.playStats(period, localOffsets(Date.now())).then((r) => { if (live) setSt(r); }, (e) => { if (live) onError(e); }).finally(() => { if (live) setBusy(false); });
    return () => { live = false; };
  }, [period, lib]);
  const games = useMemo(() => new Map((lib?.games ?? []).map((g): [string, Game] => [g.key, g])), [lib]);

  if (!st) return busy ? <div className="ou-empty"><span className="ou-spinner" /></div> : null;
  if (!st.sessions) {
    return (
      <div className="ou-empty" data-period={busy ? undefined : st.period}>
        <Icon name="clock" /><b>{t(st.period === 'all' ? 'empty.recent' : 'statsEmpty')}</b><span>{t('statsScope')}</span>
      </div>
    );
  }
  const untimed = st.sessions - st.tracked_sessions;
  return (
    <div className={`ol-stats${busy ? ' ol-busy' : ''}`} data-period={busy ? undefined : st.period}>
      <div className="ol-tiles">
        <div data-testid="stats-time"><span>{t('col.playTime')}</span><b>{st.tracked_sessions ? fmtDuration(st.play_ms) : '–'}</b>{st.partial_sessions > 0 && <small>{t('partialN', { n: fmtCount(st.partial_sessions, locale) })}</small>}</div>
        <div data-testid="stats-sessions"><span>{t('statsSessions')}</span><b>{fmtCount(st.sessions, locale)}</b>{untimed > 0 && <small>{t('statsUntimed', { n: fmtCount(untimed, locale) })}</small>}</div>
      </div>
      <section aria-label={t(`statsPer.${st.unit}` as Key)}>
        <header><h4>{t(`statsPer.${st.unit}` as Key)}</h4><button className="ou-btn ol-small" aria-pressed={asTable} onClick={() => setAsTable(!asTable)}>{t('statsAsTable')}</button></header>
        {asTable ? (
          <table className="ou-table ou-dense ol-stats-time">
            <thead><tr><th>{t(`statsUnit.${st.unit}` as Key)}</th><th className="ou-num">{t('col.playTime')}</th></tr></thead>
            <tbody>{[...st.buckets].reverse().map((b) => <tr key={b.date} data-date={b.date}><td>{fmtBucket(b.date, st.unit, locale, true)}</td><td className="ou-num">{fmtDuration(b.play_ms)}</td></tr>)}</tbody>
          </table>
        ) : <Chart t={t} locale={locale} st={st} />}
      </section>
      <section aria-label={t('statsTop')}>
        <header><h4>{t('statsTop')}</h4>{st.games_total > st.games.length && <span className="ol-muted">{t('statsTopOf', { n: st.games.length, m: fmtCount(st.games_total, locale) })}</span>}</header>
        <table className="ou-table ol-stats-games">
          <colgroup><col /><col className="ol-c-store" /><col className="ol-c-n" /><col className="ol-c-time" /></colgroup>
          <thead><tr><th>{t('field.key')}</th><th>{t('col.store')}</th><th className="ou-num">{t('statsSessions')}</th><th className="ou-num">{t('col.playTime')}</th></tr></thead>
          <tbody>
            {st.games.map((x) => {
              const g = games.get(x.key);
              return (
                <tr key={x.key} data-key={x.key} onClick={g && (() => openGame(x.key))}>
                  <td title={g?.name ?? x.key}>{g ? <button className="ol-link" onClick={(e) => { e.stopPropagation(); openGame(x.key); }}>{g.name}</button> : <span className="ol-muted">{t('statsGone', { k: x.key })}</span>}</td>
                  <td>{g ? <span className={`ou-badge ol-s-${g.store}`}>{t(`store.${g.store}` as Key)}</span> : '–'}</td>
                  <td className="ou-num">{fmtCount(x.sessions, locale)}</td>
                  <td className="ou-num">{x.tracked_sessions ? fmtDuration(x.play_ms) : <span className="ol-muted">{t('notTracked')}</span>}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </section>
    </div>
  );
}
