import { useEffect, useRef, useState } from 'react';
import type { Bucket, Sample, Stats, TrendPoint } from './api';
import { bucketPosition, fmtDate, fmtInt, fmtNum, rowMax, trendScale } from './model';

export function useWidth<T extends HTMLElement>(): [React.RefObject<T | null>, number] {
  const ref = useRef<T>(null);
  const [w, setW] = useState(0);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setW(Math.floor(el.clientWidth)));
    ro.observe(el);
    setW(Math.floor(el.clientWidth));
    return () => ro.disconnect();
  }, []);
  return [ref, w];
}

export interface BarRow {
  key: string;
  label: string;
  unit: string;
  stats: Stats | null;
  samples?: Sample[];
  base?: Stats | null;
  baseSamples?: Sample[];
  lowerBetter?: boolean;
}

const ROW = 30;

function Whisker({ s, x, y, h, cls }: { s: Stats; x: (v: number) => number; y: number; h: number; cls: string }) {
  const m = y + h / 2;
  return (
    <g className={`ob-whisker ${cls}`}>
      <line x1={x(s.min)} x2={x(s.max)} y1={m} y2={m} />
      <line x1={x(s.min)} x2={x(s.min)} y1={m - 4} y2={m + 4} />
      <line x1={x(s.max)} x2={x(s.max)} y1={m - 4} y2={m + 4} />
    </g>
  );
}

export function BarChart({ rows, locale, selected, onSelect, labelWidth = 210, legend }: {
  rows: BarRow[]; locale: string; selected?: string | null; onSelect?: (k: string) => void; labelWidth?: number;
  legend?: { base: string; other: string };
}) {
  const [ref, width] = useWidth<HTMLDivElement>();
  const lw = Math.min(labelWidth, Math.max(120, width * 0.3));
  const valW = 150;
  const plotW = Math.max(60, width - lw - valW - 16);
  const h = rows.length * ROW + 4;
  return (
    <div className="ob-chart" ref={ref}>
      {legend && (
        <div className="ob-legend">
          <span><i className="ob-sw ob-sw-base" />{legend.base}</span>
          <span><i className="ob-sw ob-sw-other" />{legend.other}</span>
        </div>
      )}
      {width > 0 && (
        <svg className="ou-chart ob-bars" width={width} height={h} role="img" aria-label="bars">
          {rows.map((r, i) => {
            const max = rowMax(r.stats, r.base);
            const x = (v: number) => lw + (Math.max(0, v) / max) * plotW;
            const y = i * ROW + 2;
            const two = r.base !== undefined;
            const bh = two ? 9 : 14;
            const yo = two ? y + 5 : y + 8;
            const yb = y + 15;
            return (
              <g key={r.key} className={`ob-barrow${selected === r.key ? ' ob-sel' : ''}`} onClick={() => onSelect?.(r.key)}>
                <rect className="ob-rowbg" x={0} y={y} width={width} height={ROW - 2} />
                <text className="ob-lbl" x={6} y={y + 18}>{r.label}</text>
                <line className="ob-track" x1={lw} x2={lw + plotW} y1={y + ROW - 4} y2={y + ROW - 4} />
                {(r.stats || r.base) && <text className="ob-axis" x={lw + plotW + 4} y={y + ROW - 4} dominantBaseline="middle">{fmtNum(max, locale, max < 10 ? 1 : 0)}</text>}
                {two && r.base && (
                  <>
                    <rect className="ob-bar-base" x={lw} y={yb} width={Math.max(1, x(r.base.mean) - lw)} height={bh} />
                    <Whisker s={r.base} x={x} y={yb} h={bh} cls="ob-w-base" />
                  </>
                )}
                {r.stats && (
                  <>
                    <rect className="ob-bar" x={lw} y={yo} width={Math.max(1, x(r.stats.mean) - lw)} height={bh} />
                    <Whisker s={r.stats} x={x} y={yo} h={bh} cls="" />
                    {!two && r.samples?.map((s, j) => <circle key={j} className="ob-dot" cx={x(s.value)} cy={yo + bh / 2} r={2} />)}
                  </>
                )}
                <text className="ob-val" x={width - 6} y={y + 18} textAnchor="end">
                  {r.stats ? `${fmtNum(r.stats.mean, locale)} ${r.unit}` : '–'}
                </text>
              </g>
            );
          })}
        </svg>
      )}
    </div>
  );
}

export function LatencyChart({ hist, p50, p95, p99, locale, label }: { hist: Bucket[]; p50: number; p95: number; p99: number; locale: string; label: (le: number) => string }) {
  const [ref, width] = useWidth<HTMLDivElement>();
  const H = 150;
  const pad = { l: 40, r: 8, t: 18, b: 34 };
  const n = hist.length;
  const total = hist.reduce((a, b) => a + b.count, 0) || 1;
  const maxPct = Math.max(...hist.map((b) => (b.count / total) * 100), 1);
  const top = maxPct > 50 ? 100 : Math.ceil(maxPct / 10) * 10;
  const pw = Math.max(40, width - pad.l - pad.r);
  const ph = H - pad.t - pad.b;
  const bw = n ? pw / n : pw;
  const xp = (pos: number) => pad.l + pos * bw;
  const marks: [string, number][] = [['p50', p50], ['p95', p95], ['p99', p99]];
  return (
    <div className="ob-chart" ref={ref}>
      {width > 0 && (
        <svg className="ou-chart ob-lat" width={width} height={H} role="img" aria-label="latency distribution">
          <g className="ou-grid">
            {[0, 0.5, 1].map((f) => <line key={f} x1={pad.l} x2={pad.l + pw} y1={pad.t + ph * (1 - f)} y2={pad.t + ph * (1 - f)} />)}
          </g>
          <g className="ou-axis">
            {[0, 0.5, 1].map((f) => <text key={f} x={pad.l - 4} y={pad.t + ph * (1 - f) + 3} textAnchor="end">{fmtInt(top * f, locale)} %</text>)}
            {hist.map((b, i) => (i % Math.max(1, Math.ceil(n / Math.max(1, Math.floor(pw / 46)))) === 0 ? (
              <text key={i} x={xp(i + 1)} y={H - pad.b + 13} textAnchor="middle">{label(b.le_us)}</text>
            ) : null))}
          </g>
          {hist.map((b, i) => {
            const hh = ((b.count / total) * 100 / top) * ph;
            return <rect key={i} className="ob-hbar" x={xp(i) + 1} y={pad.t + ph - hh} width={Math.max(1, bw - 2)} height={hh}><title>{`${label(b.le_us)}: ${fmtInt(b.count, locale)}`}</title></rect>;
          })}
          {marks.map(([k, v], i) => {
            const x = xp(bucketPosition(hist, v));
            return (
              <g key={k} className={`ob-mark ob-${k}`}>
                <line x1={x} x2={x} y1={pad.t - 2} y2={pad.t + ph} />
                <text x={x + 3} y={pad.t + 8 + i * 10}>{k}</text>
              </g>
            );
          })}
          <text className="ob-axis-title" x={pad.l + pw / 2} y={H - 4} textAnchor="middle">µs</text>
        </svg>
      )}
    </div>
  );
}

export function TrendChart({ points, unit, locale, reference, current, label }: { points: TrendPoint[]; unit: string; locale: string; reference: string | null; current: string; label: string }) {
  const [ref, width] = useWidth<HTMLDivElement>();
  const H = 128;
  const pad = { l: 56, r: 12, t: 8, b: 20 };
  const [lo, hi] = trendScale(points);
  const pw = Math.max(40, width - pad.l - pad.r);
  const ph = H - pad.t - pad.b;
  const n = points.length;
  const x = (i: number) => pad.l + (n === 1 ? pw / 2 : 6 + (i * (pw - 12)) / (n - 1));
  const y = (v: number) => pad.t + ph * (1 - (v - lo) / (hi - lo || 1));
  const cap = Math.min(4, pw / n / 3);
  const day = (ms: number) => fmtDate(ms, locale).slice(0, 10);
  const base = points.find((p) => p.run === reference);
  return (
    <div className="ob-chart" ref={ref}>
      {width > 0 && (
        <svg className="ou-chart ob-trend" width={width} height={H} role="img" aria-label={label}>
          <g className="ou-grid">{[0, 0.5, 1].map((f) => <line key={f} x1={pad.l} x2={pad.l + pw} y1={pad.t + ph * f} y2={pad.t + ph * f} />)}</g>
          <g className="ou-axis">
            {[0, 0.5, 1].map((f) => <text key={f} x={pad.l - 5} y={pad.t + ph * f + 3} textAnchor="end">{fmtNum(hi - (hi - lo) * f, locale)}</text>)}
            <text x={n === 1 ? x(0) : pad.l} y={H - 5} textAnchor={n === 1 ? 'middle' : 'start'}>{day(points[0].started)}</text>
            {n > 1 && <text x={pad.l + pw} y={H - 5} textAnchor="end">{day(points[n - 1].started)}</text>}
          </g>
          {base && <line className="ob-refline" x1={pad.l} x2={pad.l + pw} y1={y(base.mean)} y2={y(base.mean)} />}
          {n > 1 && <polyline className="ob-trendline" points={points.map((p, i) => `${x(i)},${y(p.mean)}`).join(' ')} />}
          {points.map((p, i) => (
            <g key={p.run} data-run={p.run} className={`ob-tp${p.run === reference ? ' ob-tp-ref' : ''}${p.run === current ? ' ob-tp-cur' : ''}`}>
              <title>{`${fmtDate(p.started, locale)}${p.label ? ` · ${p.label}` : ''}\n${fmtNum(p.mean, locale)} ${unit} (${fmtNum(p.min, locale)} – ${fmtNum(p.max, locale)}, n ${p.n})\nOpenBench ${p.app_version}`}</title>
              <rect className="ob-hit" x={x(i) - Math.max(4, pw / n / 2)} y={pad.t} width={Math.max(8, pw / n)} height={ph} />
              <line x1={x(i)} x2={x(i)} y1={y(p.min)} y2={y(p.max)} />
              <line x1={x(i) - cap} x2={x(i) + cap} y1={y(p.min)} y2={y(p.min)} />
              <line x1={x(i) - cap} x2={x(i) + cap} y1={y(p.max)} y2={y(p.max)} />
              {p.run === reference
                ? <rect className="ob-tdot" x={x(i) - 4} y={y(p.mean) - 4} width={8} height={8} transform={`rotate(45 ${x(i)} ${y(p.mean)})`} />
                : <circle className="ob-tdot" cx={x(i)} cy={y(p.mean)} r={p.run === current ? 4 : 3} />}
            </g>
          ))}
        </svg>
      )}
    </div>
  );
}
