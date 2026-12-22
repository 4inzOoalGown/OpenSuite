import type { ReactNode } from 'react';
import type { Avail } from './api';
import { hasKey, type Key } from './i18n';
import { path } from './model';

export type T = (k: Key, v?: Record<string, string | number>) => string;
export const SLOTS = 120;

export interface Series { label: string; values: (number | null)[]; cls: string; text: string }

export function Chart({ title, series, max, axis, id, extra }: { title: string; series: Series[]; max: number; axis: string; id: string; extra?: ReactNode }) {
  const W = 600;
  const H = 160;
  return (
    <section className="ou-panel om-card" aria-labelledby={`${id}-t`} data-chart={id}>
      <div className="om-card-head">
        <b id={`${id}-t`}>{title}</b>
        {extra}
        <span className="ou-grow" />
        {series.map((s) => <span key={s.label} className={`om-legend ${s.cls}`}><i />{s.label} <b className="om-val">{s.text}</b></span>)}
      </div>
      <div className="om-plot">
        <span className="om-axis">{axis}</span>
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label={title}>
          {[0.25, 0.5, 0.75].map((f) => <line key={f} x1="0" x2={W} y1={H * f} y2={H * f} className="om-grid" />)}
          {series.map((s) => <path key={s.label} d={path(s.values, max, W, H, SLOTS)} className={`om-line ${s.cls}`} vectorEffect="non-scaling-stroke" />)}
        </svg>
      </div>
    </section>
  );
}

export function reasonText(t: T, a: { code?: string; reason: string }): string {
  const k = `reason.${a.code ?? ''}`;
  return hasKey(k) ? t(k) : a.reason;
}

export function Unavail({ t, a }: { t: T; a: { code?: string; reason: string } }) {
  return <div className="om-unavail" title={reasonText(t, a)}><b>{t('unavailable')}</b><span>{reasonText(t, a)}</span></div>;
}

export function AvailText<V>({ t, a, fmt }: { t: T; a: Avail<V>; fmt: (v: V) => string }) {
  return a.state === 'available'
    ? <span>{fmt(a.value)}</span>
    : <span className="om-na" title={reasonText(t, a)}>{t('unavailable')} · {reasonText(t, a)}</span>;
}

export function Props({ rows, label }: { rows: [string, ReactNode][]; label?: string }) {
  return (
    <div className="ou-props om-props" aria-label={label}>
      {rows.map(([k, v]) => [<div key={`k${k}`} className="ou-key">{k}</div>, <div key={`v${k}`} className="ou-val">{v}</div>])}
    </div>
  );
}

const icons: Record<string, ReactNode> = {
  overview: <><rect x="2" y="2" width="5" height="5" /><rect x="9" y="2" width="5" height="5" /><rect x="2" y="9" width="5" height="5" /><path d="M9 13l1.8-2.5 1.4 1.3L14 9" /></>,
  cpu: <><rect x="4" y="4" width="8" height="8" /><rect x="6.5" y="6.5" width="3" height="3" /><path d="M6 1.5V4M10 1.5V4M6 12v2.5M10 12v2.5M1.5 6H4M1.5 10H4M12 6h2.5M12 10h2.5" /></>,
  memory: <><rect x="1.5" y="4.5" width="13" height="6" /><path d="M4 10.5v2M7 10.5v2M10 10.5v2M13 10.5v2M4.5 6.5v2M7.5 6.5v2M10.5 6.5v2" /></>,
  disk: <><rect x="1.5" y="3.5" width="13" height="9" rx="1" /><circle cx="11.5" cy="9.5" r="1" /><path d="M3.5 6.5h6" /></>,
  network: <><rect x="6" y="1.5" width="4" height="3.5" /><rect x="1.5" y="11" width="4" height="3.5" /><rect x="10.5" y="11" width="4" height="3.5" /><path d="M8 5v3M3.5 11V8h9v3" /></>,
  gpu: <><rect x="1.5" y="4" width="13" height="8" /><circle cx="6" cy="8" r="2" /><path d="M10 6.5h3M10 9.5h3M3.5 12v2" /></>,
  processes: <path d="M2 3.5h12M2 6.5h12M2 9.5h12M2 12.5h8" />,
  sensors: <><path d="M6.5 9.5V3a1.5 1.5 0 0 1 3 0v6.5a2.8 2.8 0 1 1-3 0z" /><path d="M8 6v5" /></>,
  stats: <path d="M2 14h12M3.5 12V8M6.5 12V4M9.5 12V6.5M12.5 12V9.5" />,
  alerts: <><path d="M4 11V7a4 4 0 0 1 8 0v4l1.3 1.5H2.7z" /><path d="M6.5 14a1.6 1.6 0 0 0 3 0" /></>,
  record: <circle cx="8" cy="8" r="4.5" />,
};

export function MIcon({ name }: { name: string }) {
  return <svg className="ou-icon" viewBox="0 0 16 16" aria-hidden="true">{icons[name]}</svg>;
}
