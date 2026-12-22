import { useEffect, useMemo, useRef, useState } from 'react';
import { decimate, niceMax, percentileOf } from './model';

export interface Series { ft: ArrayLike<number>; color: string; label?: string }

function css(name: string, fallback: string): string {
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return v || fallback;
}

function useSize(ref: React.RefObject<HTMLElement | null>) {
  const [size, setSize] = useState({ w: 0, h: 0 });
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    setSize({ w: el.clientWidth, h: el.clientHeight });
    return () => ro.disconnect();
  }, [ref]);
  return size;
}

function cumulative(ft: ArrayLike<number>): Float64Array {
  const c = new Float64Array(ft.length);
  let t = 0;
  for (let i = 0; i < ft.length; i++) { t += ft[i]; c[i] = t; }
  return c;
}

export const PAD = { l: 46, r: 10, t: 8, b: 20 };

export function FrameGraph({ series, theme, onRender, label, empty, fmt, yFloor = 20, testid, startMs = 0, firstFrame = 0, marks, focus }: {
  series: Series[]; theme: string; onRender?: (ms: number, frames: number) => void; label: string; empty?: string;
  fmt: (v: number, d?: number) => string; yFloor?: number; testid?: string; startMs?: number; firstFrame?: number; marks?: number[]; focus?: number | null;
}) {
  const wrap = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const { w, h } = useSize(wrap);
  const [hover, setHover] = useState<{ x: number; text: string } | null>(null);
  const { cums, yMax, prepMs } = useMemo(() => {
    const t0 = performance.now();
    const cums = series.map((s) => cumulative(s.ft));
    let m = yFloor;
    for (const s of series) if (s.ft.length) m = Math.max(m, percentileOf(s.ft, 99.9) * 1.15);
    return { cums, yMax: niceMax(m), prepMs: performance.now() - t0 };
  }, [series, yFloor]);
  const total = series.reduce((a, s) => a + s.ft.length, 0);

  useEffect(() => {
    const c = canvas.current;
    if (!c || w < 50 || h < 40) return;
    const t0 = performance.now();
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(w * dpr);
    c.height = Math.round(h * dpr);
    const g = c.getContext('2d');
    if (!g) return;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    const pw = w - PAD.l - PAD.r;
    const ph = h - PAD.t - PAD.b;
    const line = css('--ou-line', '#ddd');
    const text3 = css('--ou-text-3', '#888');
    g.font = `11px ${css('--ou-font-ui', 'sans-serif')}`;
    g.fillStyle = text3;
    g.strokeStyle = line;
    g.lineWidth = 1;
    const y = (v: number) => PAD.t + ph - Math.min(1, v / yMax) * ph;
    const ticks = [0, 0.25, 0.5, 0.75, 1].map((f) => f * yMax);
    g.textAlign = 'right';
    g.textBaseline = 'middle';
    for (const v of ticks) {
      const yy = Math.round(y(v)) + 0.5;
      g.beginPath(); g.moveTo(PAD.l, yy); g.lineTo(PAD.l + pw, yy); g.stroke();
      g.fillText(`${fmt(v, v < 10 ? 1 : 0)} ms`, PAD.l - 6, yy);
    }
    g.setLineDash([3, 3]);
    for (const r of [16.667, 33.333]) {
      if (r >= yMax) continue;
      const yy = Math.round(y(r)) + 0.5;
      g.strokeStyle = css('--ou-warn', '#c80');
      g.globalAlpha = 0.5;
      g.beginPath(); g.moveTo(PAD.l, yy); g.lineTo(PAD.l + pw, yy); g.stroke();
    }
    g.setLineDash([]);
    g.globalAlpha = 1;
    const longest = cums.reduce((m, c) => Math.max(m, c.length ? c[c.length - 1] : 0), 0);
    g.textAlign = 'center';
    g.textBaseline = 'top';
    g.fillStyle = text3;
    if (longest > 0) {
      const secs = longest / 1000;
      const step = [0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600].find((s) => secs / s <= Math.max(2, pw / 90)) ?? 7200;
      const s0 = startMs / 1000;
      for (let s = Math.max(0, Math.ceil(s0 / step - 1e-9)) * step; s <= s0 + secs + 1e-9; s += step) {
        const xx = PAD.l + ((s - s0) / secs) * pw;
        g.fillText(`${fmt(s, step < 1 ? 1 : 0)} s`, Math.max(PAD.l + (startMs > 0 ? 12 : 0), Math.min(PAD.l + pw - 12, xx)), PAD.t + ph + 4);
      }
    }
    series.forEach((s, si) => {
      const n = s.ft.length;
      if (!n) return;
      const cum = cums[si];
      const span = longest > 0 ? cum[n - 1] / longest : 1;
      const cols = Math.max(1, Math.floor(pw * span));
      const b = decimate(s.ft, cols);
      g.fillStyle = s.color;
      g.globalAlpha = series.length > 1 ? 0.45 : 0.6;
      for (let i = 0; i < b.count; i++) {
        const x = PAD.l + (i / b.count) * pw * span;
        const top = y(b.max[i]);
        const bot = y(b.min[i]);
        g.fillRect(x, top, Math.max(1, (pw * span) / b.count), Math.max(1, bot - top));
      }
      g.globalAlpha = 1;
      g.strokeStyle = s.color;
      g.lineWidth = 1.25;
      g.beginPath();
      for (let i = 0; i < b.count; i++) {
        const x = PAD.l + ((i + 0.5) / b.count) * pw * span;
        if (i === 0) g.moveTo(x, y(b.avg[i])); else g.lineTo(x, y(b.avg[i]));
      }
      g.stroke();
      g.lineWidth = 1;
    });
    const n0 = series[0]?.ft.length ?? 0;
    const xOf = (frame: number) => PAD.l + ((frame - firstFrame - 0.5) / n0) * pw;
    if (n0 && focus != null) {
      g.strokeStyle = css('--ou-error', '#c33');
      g.setLineDash([4, 3]);
      g.beginPath(); g.moveTo(xOf(focus), PAD.t); g.lineTo(xOf(focus), PAD.t + ph); g.stroke();
      g.setLineDash([]);
    }
    let shown = 0;
    g.fillStyle = css('--ou-error', '#c33');
    for (const f of marks ?? []) {
      if (f <= firstFrame || f > firstFrame + n0) continue;
      const x = xOf(f);
      g.beginPath(); g.moveTo(x - 4, PAD.t); g.lineTo(x + 4, PAD.t); g.lineTo(x, PAD.t + 7); g.fill();
      shown++;
    }
    g.strokeStyle = line;
    g.strokeRect(PAD.l + 0.5, PAD.t + 0.5, pw, ph);
    const draw = performance.now() - t0;
    const ms = draw + prepMs;
    const host = wrap.current;
    if (host) {
      host.dataset.renderMs = ms.toFixed(2);
      host.dataset.prepMs = prepMs.toFixed(2);
      host.dataset.drawMs = draw.toFixed(2);
      host.dataset.frames = String(total);
      host.dataset.marks = String(shown);
    }
    onRender?.(ms, total);
  }, [series, cums, w, h, yMax, prepMs, theme, fmt, total, onRender, startMs, firstFrame, marks, focus]);

  const onMove = (e: React.PointerEvent) => {
    const r = canvas.current?.getBoundingClientRect();
    if (!r || !series[0]?.ft.length) return;
    const x = e.clientX - r.left;
    const pw = r.width - PAD.l - PAD.r;
    if (x < PAD.l || x > PAD.l + pw) { setHover(null); return; }
    const longest = cums.reduce((m, c) => Math.max(m, c.length ? c[c.length - 1] : 0), 0);
    const tAt = ((x - PAD.l) / pw) * longest;
    const parts = series.map((s, si) => {
      const c = cums[si];
      let lo = 0;
      let hi = c.length - 1;
      while (lo < hi) { const m = (lo + hi) >> 1; if (c[m] < tAt) lo = m + 1; else hi = m; }
      return `${s.label ? `${s.label}: ` : ''}#${fmt(firstFrame + lo + 1)} · ${fmt(s.ft[lo], 2)} ms`;
    });
    setHover({ x, text: `${fmt((startMs + tAt) / 1000, 2)} s · ${parts.join(' · ')}` });
  };

  return (
    <div className="of-graph" ref={wrap} data-testid={testid} onPointerMove={onMove} onPointerLeave={() => setHover(null)}>
      <canvas ref={canvas} role="img" aria-label={label} style={{ width: w, height: h }} />
      {total === 0 && empty && <div className="of-graph-empty">{empty}</div>}
      {hover && <><div className="of-cross" style={{ left: hover.x }} /><div className="of-tip" style={{ left: Math.min(hover.x + 8, w - 260) }}>{hover.text}</div></>}
    </div>
  );
}

export function CurveGraph({ curves, theme, label, fmt }: { curves: { points: [number, number][]; color: string }[]; theme: string; label: string; fmt: (v: number, d?: number) => string }) {
  const wrap = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const { w, h } = useSize(wrap);
  useEffect(() => {
    const c = canvas.current;
    if (!c || w < 50 || h < 40) return;
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(w * dpr);
    c.height = Math.round(h * dpr);
    const g = c.getContext('2d');
    if (!g) return;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    const pw = w - PAD.l - PAD.r;
    const ph = h - PAD.t - PAD.b;
    const max = niceMax(Math.max(10, ...curves.flatMap((c) => c.points.map((p) => p[1]))) * 1.05);
    const n = Math.max(1, (curves[0]?.points.length ?? 1) - 1);
    const y = (v: number) => PAD.t + ph - Math.min(1, v / max) * ph;
    const x = (i: number) => PAD.l + (i / n) * pw;
    g.font = `11px ${css('--ou-font-ui', 'sans-serif')}`;
    g.strokeStyle = css('--ou-line', '#ddd');
    g.fillStyle = css('--ou-text-3', '#888');
    g.textAlign = 'right';
    g.textBaseline = 'middle';
    for (const f of [0, 0.25, 0.5, 0.75, 1]) {
      const yy = Math.round(y(f * max)) + 0.5;
      g.beginPath(); g.moveTo(PAD.l, yy); g.lineTo(PAD.l + pw, yy); g.stroke();
      g.fillText(`${fmt(f * max, f * max < 10 ? 1 : 0)} ms`, PAD.l - 6, yy);
    }
    g.textAlign = 'center';
    g.textBaseline = 'top';
    const pts = curves[0]?.points ?? [];
    pts.forEach((p, i) => { if ([0, 3, 5, 9, 13].includes(i)) g.fillText(`P${fmt(p[0], p[0] % 1 ? (p[0] * 100) % 10 ? 2 : 1 : 0)}`, Math.min(PAD.l + pw - 16, Math.max(PAD.l + 10, x(i))), PAD.t + ph + 4); });
    for (const cv of curves) {
      g.strokeStyle = cv.color;
      g.fillStyle = cv.color;
      g.lineWidth = 2;
      g.beginPath();
      cv.points.forEach((p, i) => (i ? g.lineTo(x(i), y(p[1])) : g.moveTo(x(i), y(p[1]))));
      g.stroke();
      cv.points.forEach((p, i) => g.fillRect(x(i) - 2, y(p[1]) - 2, 4, 4));
    }
    g.lineWidth = 1;
    g.strokeStyle = css('--ou-line', '#ddd');
    g.strokeRect(PAD.l + 0.5, PAD.t + 0.5, pw, ph);
  }, [curves, w, h, theme, fmt]);
  return <div className="of-graph" ref={wrap}><canvas ref={canvas} role="img" aria-label={label} style={{ width: w, height: h }} /></div>;
}

export function Trend({ runs, label, large }: { runs: { avg_fps: number; low1_fps: number }[]; label: string; large?: boolean }) {
  const w = large ? 300 : 96;
  const h = large ? 90 : 24;
  const all = runs.flatMap((r) => [r.avg_fps, r.low1_fps]);
  const lo = Math.min(...all);
  const hi = Math.max(...all);
  const x = (i: number) => (runs.length > 1 ? 4 + (i / (runs.length - 1)) * (w - 8) : w / 2);
  const y = (v: number) => (hi > lo ? h - 4 - ((v - lo) / (hi - lo)) * (h - 8) : h / 2);
  const line = (k: 'avg_fps' | 'low1_fps') => {
    const last = runs.length - 1;
    return (
      <g className={`of-trend-${k}`}>
        <polyline points={runs.map((r, i) => `${x(i).toFixed(1)},${y(r[k]).toFixed(1)}`).join(' ')} />
        {runs.map((r, i) => ((large && runs.length <= 40) || i === last) && <circle key={i} cx={x(i)} cy={y(r[k])} r={2.5} />)}
      </g>
    );
  };
  return <svg className="of-trend" viewBox={`0 0 ${w} ${h}`} width={large ? '100%' : w} height={h} role="img" aria-label={label}>{line('low1_fps')}{line('avg_fps')}</svg>;
}

export function MiniGraph({ ft, color, width, height }: { ft: number[]; color: string; width: number; height: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(width * dpr);
    c.height = Math.round(height * dpr);
    const g = c.getContext('2d');
    if (!g) return;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, width, height);
    if (!ft.length) return;
    const max = niceMax(Math.max(20, percentileOf(ft, 99) * 1.2));
    const b = decimate(ft, Math.floor(width));
    g.fillStyle = color;
    for (let i = 0; i < b.count; i++) {
      const top = height - Math.min(1, b.max[i] / max) * height;
      const bot = height - Math.min(1, b.min[i] / max) * height;
      g.fillRect((i / b.count) * width, top, Math.max(1, width / b.count), Math.max(1, bot - top));
    }
    g.globalAlpha = 0.5;
    g.strokeStyle = color;
    g.setLineDash([2, 2]);
    const r = height - Math.min(1, 16.667 / max) * height;
    g.beginPath(); g.moveTo(0, r); g.lineTo(width, r); g.stroke();
  }, [ft, color, width, height]);
  return <canvas ref={canvas} className="of-mini" style={{ width, height }} aria-hidden="true" />;
}
