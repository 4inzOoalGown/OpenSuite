import { useMemo, useState, type MouseEvent, type ReactNode } from 'react';
import type { DeviceSnapshot, Snapshot } from './api';
import type { Key } from './i18n';
import { domain, gapLimit, nearest, PERIODS, points, runs, writtenPerDay, yRange, type Bar, type Period, type Reading, type Scale } from './history';
import { formatBytes, formatCount, formatTemp, formatTime, type Point } from './model';
import { Icon } from './ui';

type Tr = (k: Key, v?: Record<string, string | number>) => string;
type Fmt = (v: number) => string;
const W = 1000;
const H = 100;
const ROWS = 500;

function Frame({ title, t, locale, from, to, top, bottom, gaps, hoverAt, value, onMove, children }: {
  title: string; t: Tr; locale: string; from: number; to: number; top: string; bottom: string; gaps: [number, number][];
  hoverAt: number | null; value: string; onMove: (at: number | null) => void; children: ReactNode;
}) {
  const x = (at: number) => ((at - from) / (to - from)) * W;
  const move = (e: MouseEvent<SVGSVGElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    onMove(from + ((e.clientX - r.left) / r.width) * (to - from));
  };
  const date = (at: number) => new Date(at * 1000).toLocaleDateString(locale, { day: '2-digit', month: '2-digit', year: 'numeric' });
  return (
    <section className="od-chart" aria-label={title}>
      <div className="od-chart-head"><b>{title}</b><span className="ou-grow" /><span className="od-chart-val">{value}</span></div>
      <div className="od-chart-plot">
        <div className="od-chart-axis"><span>{top}</span><span>{bottom}</span></div>
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label={`${title}: ${value}`} onMouseMove={move} onMouseLeave={() => onMove(null)}>
          {gaps.map(([a, b]) => <rect key={a} className="od-gap" x={x(a)} width={x(b) - x(a)} y="0" height={H}><title>{t('gap')}</title></rect>)}
          <line x1="0" x2={W} y1={H / 2} y2={H / 2} className="od-grid" vectorEffect="non-scaling-stroke" />
          {children}
          {hoverAt !== null && <line x1={x(hoverAt)} x2={x(hoverAt)} y1="0" y2={H} className="od-cross" vectorEffect="non-scaling-stroke" />}
        </svg>
      </div>
      <div className="od-chart-x"><span>{date(from)}</span><span>{date(to)}</span></div>
    </section>
  );
}

function Empty({ title, text }: { title: string; text: string }) {
  return (
    <section className="od-chart" aria-label={title}>
      <div className="od-chart-head"><b>{title}</b></div>
      <div className="od-chart-empty od-dim">{text}</div>
    </section>
  );
}

function LineChart({ title, list, scale, fmt, t, locale, from, to }: { title: string; list: Point[]; scale: Scale; fmt: Fmt; t: Tr; locale: string; from: number; to: number }) {
  const [hover, setHover] = useState<number | null>(null);
  const s = useMemo(() => runs(list, gapLimit(to - from)), [list, from, to]);
  const flat: Reading[] = s.runs.flat();
  if (!flat.length) return <Empty title={title} text={t('noReadings')} />;
  const [lo, hi] = yRange(flat.map((p) => p.value), scale);
  const x = (at: number) => (((at - from) / (to - from)) * W).toFixed(2);
  const y = (v: number) => (H - 3 - ((v - lo) / (hi - lo)) * (H - 6)).toFixed(2);
  const at = hover === null ? null : nearest(flat, hover);
  const shown = at ?? flat[flat.length - 1];
  return (
    <Frame title={title} t={t} locale={locale} from={from} to={to} top={fmt(hi)} bottom={fmt(lo)} gaps={s.gaps} hoverAt={at ? at.at : null} onMove={setHover}
      value={at ? `${formatTime(at.at, locale)} · ${fmt(at.value)}` : fmt(shown.value)}>
      {s.runs.map((r) => (r.length > 1
        ? <path key={r[0].at} className="od-line" vectorEffect="non-scaling-stroke" d={r.map((p, i) => `${i ? 'L' : 'M'}${x(p.at)},${y(p.value)}`).join(' ')} />
        : <path key={r[0].at} className="od-dot" vectorEffect="non-scaling-stroke" d={`M${x(r[0].at)},${y(r[0].value)}h0.01`} />))}
      {at && <path className="od-dot" vectorEffect="non-scaling-stroke" d={`M${x(at.at)},${y(at.value)}h0.01`} />}
    </Frame>
  );
}

function BarChart({ title, bars, gaps, fmt, t, locale, from, to }: { title: string; bars: Bar[]; gaps: [number, number][]; fmt: Fmt; t: Tr; locale: string; from: number; to: number }) {
  const [hover, setHover] = useState<Bar | null>(null);
  if (!bars.length) return <Empty title={title} text={t('noDaily')} />;
  const hi = Math.max(1, ...bars.map((b) => b.value));
  const x = (at: number) => ((at - from) / (to - from)) * W;
  const shown = hover ?? bars[bars.length - 1];
  return (
    <Frame title={title} t={t} locale={locale} from={from} to={to} top={fmt(hi)} bottom={fmt(0)} gaps={gaps} hoverAt={null}
      onMove={(at) => setHover(at === null ? null : bars.find((b) => at >= b.from && at <= b.to) ?? null)}
      value={`${hover ? `${formatTime(shown.from, locale)} – ${formatTime(shown.to, locale)} · ` : ''}${fmt(shown.value)}`}>
      {bars.map((b) => {
        const w = x(b.to) - x(b.from);
        const h = Math.max(1, (b.value / hi) * (H - 4));
        return <rect key={b.from} className={`od-bar ${b === hover ? 'od-bar-on' : ''}`} x={x(b.from) + w * 0.08} width={w * 0.84} y={H - h} height={h} />;
      })}
    </Frame>
  );
}

export function History({ hist, driveKey, now, skipped, truncated, t, locale }: { hist: Snapshot[]; driveKey: string; now: number; skipped: number; truncated: boolean; t: Tr; locale: string }) {
  const [period, setPeriod] = useState<Period>('30d');
  const [table, setTable] = useState(false);
  const own = useMemo(() => hist.filter((h) => h.at <= now && h.devices.some((d) => d.key === driveKey)).sort((a, b) => a.at - b.at), [hist, driveKey, now]);
  const first = own.length ? own[0].at : now;
  const [from, to] = domain(period, first, now);
  const pct: Fmt = (v) => `${formatCount(v, locale)} %`;
  const count: Fmt = (v) => formatCount(v, locale);
  const hours: Fmt = (v) => t('hours', { n: formatCount(v, locale) });
  const temp: Fmt = (v) => formatTemp(v, locale);
  const size: Fmt = (v) => formatBytes(v, locale);
  const lines: { id: Key; pick: (d: DeviceSnapshot) => number | null | undefined; scale: Scale; fmt: Fmt }[] = [
    { id: 'temperature', pick: (d) => d.temperature_c, scale: 'fit', fmt: temp },
    { id: 'percentageUsedShort', pick: (d) => d.percentage_used, scale: 'percent', fmt: pct },
    { id: 'availableSpare', pick: (d) => d.available_spare, scale: 'percent', fmt: pct },
    { id: 'mediaErrors', pick: (d) => d.media_errors, scale: 'count', fmt: count },
    { id: 'reallocated', pick: (d) => d.reallocated_sectors, scale: 'count', fmt: count },
    { id: 'pending', pick: (d) => d.pending_sectors, scale: 'count', fmt: count },
    { id: 'offline', pick: (d) => d.offline_uncorrectable, scale: 'count', fmt: count },
    { id: 'uncorrected', pick: (d) => d.uncorrected_errors, scale: 'count', fmt: count },
    { id: 'powerOnHours', pick: (d) => d.power_on_hours, scale: 'fit', fmt: hours },
  ];
  const recorded = (pick: (d: DeviceSnapshot) => number | null | undefined) => own.some((h) => h.devices.some((d) => d.key === driveKey && (pick(d) ?? null) !== null));
  const shown = lines.filter((l) => recorded(l.pick));
  const writes = recorded((d) => d.data_written_bytes);
  const missing = [...lines.filter((l) => !shown.includes(l)).map((l) => t(l.id)), ...(writes ? [] : [t('writtenPerDay')])];
  const inPeriod = own.filter((h) => h.at >= from);
  const written = writtenPerDay(points(hist, driveKey, (d) => d.data_written_bytes, from, to), gapLimit(to - from));
  const cell = (v: number | null | undefined, f: Fmt) => ((v ?? null) === null ? <span className="od-dim">–</span> : f(v!));
  if (!own.length) return <div className="ou-empty"><Icon name="clock" /><b>{t('noHistory')}</b><span>{t('noHistoryHint')}</span></div>;
  return (
    <>
      <div className="od-histbar">
        <div className="od-periods" role="group" aria-label={t('period')}>
          {PERIODS.map((p) => <button key={p} className="ou-btn" aria-pressed={period === p} onClick={() => setPeriod(p)}>{t(`period.${p}`)}</button>)}
        </div>
        <div className="od-periods" role="group" aria-label={t('display')}>
          <button className="ou-btn" aria-pressed={!table} onClick={() => setTable(false)}>{t('charts')}</button>
          <button className="ou-btn" aria-pressed={table} onClick={() => setTable(true)}>{t('table')}</button>
        </div>
        <span className="od-sub">{t('snapshots', { n: formatCount(inPeriod.length, locale) })}</span>
      </div>
      {writes && <p className="od-note od-average">{t('averageWritten')}: {written.average === null ? <span className="od-dim">{t('averageTooShort')}</span> : <><b>{size(written.average)}</b> <span className="od-dim">{t('averageDays', { n: written.days.toLocaleString(locale, { maximumFractionDigits: 1 }) })}</span></>}</p>}
      {skipped > 0 && <p className="od-note od-skipped">{t('historySkipped', { n: formatCount(skipped, locale) })}</p>}
      {truncated && <p className="od-note od-skipped">{t('historyTruncated')}</p>}
      {!table ? (
        <>
          <div className="od-cols od-charts">
            {shown.map((l) => <LineChart key={l.id} title={t(l.id)} list={points(hist, driveKey, l.pick, from, to)} scale={l.scale} fmt={l.fmt} t={t} locale={locale} from={from} to={to} />)}
            {writes && <BarChart title={t('writtenPerDay')} bars={written.bars} gaps={written.gaps} fmt={size} t={t} locale={locale} from={from} to={to} />}
          </div>
          {missing.length > 0 && <p className="od-note od-missing od-dim">{t('notRecorded')}: {missing.join(', ')}</p>}
        </>
      ) : (
        <section className="od-section">
          <div className="od-tablewrap">
            <table className="ou-table ou-dense od-history" aria-label={t('tab.history')}>
              <colgroup><col className="od-c-when" /></colgroup>
              <thead><tr><th>{t('when')}</th><th className="ou-num" title={t('temperature')}>{t('col.temp')}</th><th className="ou-num" title={t('powerOnHours')}>{t('col.poh')}</th><th className="ou-num" title={t('powerCycles')}>{t('col.cycles')}</th><th className="ou-num" title={t('percentageUsedShort')}>{t('col.wear')}</th><th className="ou-num" title={t('availableSpare')}>{t('col.spare')}</th><th className="ou-num" title={t('mediaErrors')}>{t('col.media')}</th><th className="ou-num" title={t('reallocated')}>{t('col.realloc')}</th><th className="ou-num" title={t('pending')}>{t('col.pending')}</th><th className="ou-num" title={t('dataWritten')}>{t('col.written')}</th></tr></thead>
              <tbody>
                {[...inPeriod].reverse().slice(0, ROWS).map((h, i) => {
                  const d = h.devices.find((y) => y.key === driveKey)!;
                  return (
                    <tr key={i}>
                      <td>{formatTime(h.at, locale, true)}</td>
                      <td className="ou-num">{cell(d.temperature_c, temp)}</td>
                      <td className="ou-num">{cell(d.power_on_hours, hours)}</td>
                      <td className="ou-num">{cell(d.power_cycles, count)}</td>
                      <td className="ou-num">{cell(d.percentage_used, pct)}</td>
                      <td className="ou-num">{cell(d.available_spare, pct)}</td>
                      <td className="ou-num">{cell(d.media_errors, count)}</td>
                      <td className="ou-num">{cell(d.reallocated_sectors, count)}</td>
                      <td className="ou-num">{cell(d.pending_sectors, count)}</td>
                      <td className="ou-num">{cell(d.data_written_bytes, size)}</td>
                    </tr>
                  );
                })}
                {!inPeriod.length && <tr><td colSpan={10}>{t('noReadings')}</td></tr>}
              </tbody>
            </table>
          </div>
          {inPeriod.length > ROWS && <p className="od-note od-dim">{t('newestRows', { n: formatCount(ROWS, locale) })}</p>}
        </section>
      )}
    </>
  );
}
