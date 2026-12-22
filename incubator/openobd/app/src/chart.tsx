import { useEffect, useRef, useState } from 'react';
import { fmtNumber, niceRange, type Locale } from './model';

export function LineChart({ points, from, to, title, unit, decimals, locale, empty }: {
  points: [number, number][]; from: number; to: number; title: string; unit: string; decimals: number; locale: Locale; empty: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [w, setW] = useState(600);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver((e) => setW(Math.max(200, Math.floor(e[0].contentRect.width))));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const h = 132;
  const left = 56;
  const right = 10;
  const top = 8;
  const bottom = 20;
  const vals = points.map((p) => p[1]);
  const [lo, hi, step] = niceRange(vals.length ? Math.min(...vals) : 0, vals.length ? Math.max(...vals) : 1);
  const x = (t: number) => left + ((t - from) / Math.max(1, to - from)) * (w - left - right);
  const y = (v: number) => top + (1 - (v - lo) / Math.max(1e-9, hi - lo)) * (h - top - bottom);
  const ticks: number[] = [];
  for (let v = lo; v <= hi + step / 2; v += step) ticks.push(v);
  const d = points.map((p, i) => `${i ? 'L' : 'M'}${x(p[0]).toFixed(1)},${y(p[1]).toFixed(1)}`).join('');
  const last = points.length ? points[points.length - 1][1] : null;
  const secs = Math.round((to - from) / 1000);
  return (
    <figure className="ob-chart" ref={ref} data-points={points.length}>
      <figcaption><b>{title}</b><span className="ou-mono">{last != null ? `${fmtNumber(last, locale, decimals)} ${unit}` : empty}</span></figcaption>
      <svg className="ou-chart" width={w} height={h} viewBox={`0 0 ${w} ${h}`} role="img" aria-label={title}>
        <g className="ou-grid">{ticks.map((v) => <line key={v} x1={left} x2={w - right} y1={y(v)} y2={y(v)} />)}</g>
        <g className="ou-axis">
          {ticks.map((v) => <text key={v} x={left - 6} y={y(v) + 4} textAnchor="end">{fmtNumber(v, locale, step < 1 ? (step < 0.1 ? 2 : 1) : 0)}</text>)}
          <text x={left} y={h - 4}>−{secs} s</text>
          <text x={w - right} y={h - 4} textAnchor="end">0 s</text>
        </g>
        {points.length > 1 && <path className="ou-series" d={d} />}
      </svg>
    </figure>
  );
}
