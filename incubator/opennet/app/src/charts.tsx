import { useEffect, useRef, useState } from 'react';
import { fmtAxisTime, fmtNumber, niceMax, type Locale } from './model';

export interface Point { t: number; v: number | null; up: boolean }

function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [w, setW] = useState(600);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => setW(Math.max(200, Math.floor(e.contentRect.width))));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, w] as const;
}

export function TimeChart({ points, from, to, locale, height = 220, label, downLabel }: {
  points: Point[]; from: number; to: number; locale: Locale; height?: number; label: string; downLabel: string;
}) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const L = 52, R = 12, T = 10, B = 34;
  const iw = w - L - R, ih = height - T - B - 10;
  const max = niceMax(Math.max(0, ...points.map((p) => p.v ?? 0)) * 1.1);
  const x = (t: number) => L + ((t - from) / Math.max(1, to - from)) * iw;
  const y = (v: number) => T + ih - (v / max) * ih;
  let d = '';
  let pen = false;
  for (const p of points) {
    if (p.v == null) { pen = false; continue; }
    d += `${pen ? 'L' : 'M'}${x(p.t).toFixed(1)},${y(p.v).toFixed(1)}`;
    pen = true;
  }
  const yt = [0, 0.25, 0.5, 0.75, 1].map((f) => f * max);
  const nx = Math.max(2, Math.min(7, Math.floor(iw / 110)));
  const xt = Array.from({ length: nx }, (_, i) => from + (i / (nx - 1)) * (to - from));
  const span = to - from;
  return (
    <div ref={ref} className="on-chartbox">
      <svg className="ou-chart on-chart" width={w} height={height} role="img" aria-label={label}>
        <g className="ou-grid">{yt.map((v) => <line key={v} x1={L} x2={w - R} y1={y(v)} y2={y(v)} />)}</g>
        <g className="ou-axis">
          {yt.map((v) => <text key={v} x={L - 6} y={y(v) + 3} textAnchor="end">{fmtNumber(v, locale, 0, max <= 0.5 ? 2 : max < 5 ? 1 : 0)}</text>)}
          {xt.map((t, i) => <text key={i} x={x(t)} y={height - 6} textAnchor={i === 0 ? 'start' : i === xt.length - 1 ? 'end' : 'middle'}>{fmtAxisTime(t, span, locale)}</text>)}
          <text x={8} y={T + 8}>ms</text>
        </g>
        <path className="ou-series" d={d} />
        {points.filter((p) => p.v != null).length < 60 && points.filter((p) => p.v != null).map((p, i) => <circle key={i} className="on-pt" cx={x(p.t)} cy={y(p.v!)} r={2.5} />)}
        <g className="on-strip" aria-label={downLabel}>
          <rect x={L} y={T + ih + 4} width={iw} height={6} className="on-strip-bg" />
          {points.map((p, i) => <rect key={i} x={x(p.t) - 1.5} y={T + ih + 4} width={3} height={6} className={p.up ? 'on-strip-up' : 'on-strip-down'} />)}
        </g>
      </svg>
    </div>
  );
}

export function SampleChart({ values, locale, label, height = 160 }: { values: (number | null)[]; locale: Locale; label: string; height?: number }) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const L = 52, R = 12, T = 10, B = 22;
  const iw = w - L - R, ih = height - T - B;
  const max = niceMax(Math.max(0, ...values.map((v) => v ?? 0)) * 1.1);
  const bw = Math.max(4, Math.min(40, iw / Math.max(1, values.length) - 6));
  const step = iw / Math.max(1, values.length);
  const y = (v: number) => T + ih - (v / max) * ih;
  const yt = [0, 0.5, 1].map((f) => f * max);
  return (
    <div ref={ref} className="on-chartbox">
      <svg className="ou-chart on-chart" width={w} height={height} role="img" aria-label={label}>
        <g className="ou-grid">{yt.map((v) => <line key={v} x1={L} x2={w - R} y1={y(v)} y2={y(v)} />)}</g>
        <g className="ou-axis">
          {yt.map((v) => <text key={v} x={L - 6} y={y(v) + 3} textAnchor="end">{fmtNumber(v, locale, 0, max <= 0.5 ? 2 : max < 5 ? 1 : 0)}</text>)}
          {values.map((_, i) => <text key={i} x={L + step * i + step / 2} y={height - 6} textAnchor="middle">{i + 1}</text>)}
          <text x={8} y={T + 8}>ms</text>
        </g>
        {values.map((v, i) => v == null
          ? <rect key={i} className="on-bar-lost" x={L + step * i + (step - bw) / 2} y={T + ih - 3} width={bw} height={3} />
          : <rect key={i} className="ou-bar on-bar" x={L + step * i + (step - bw) / 2} y={y(v)} width={bw} height={Math.max(1, T + ih - y(v))} />)}
      </svg>
    </div>
  );
}
