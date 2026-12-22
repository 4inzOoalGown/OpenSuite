import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import type { ApiError, Config, Info, Outcome, Status } from './api';
import type { Key, Lang, Tr } from './i18n';
import { chartTicks, fmtCount, fmtDay, fmtTime, type Locale } from './model';
import type { ConfirmSpec } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type TErr = (e: unknown) => string;
export type Page = 'overview' | 'log' | 'stats' | 'lists' | 'rules' | 'groups' | 'records' | 'upstreams' | 'settings';
export const PAGES: Page[] = ['overview', 'log', 'stats', 'lists', 'rules', 'groups', 'records', 'upstreams', 'settings'];

export interface RuleAsk { kind: 'block' | 'allow'; name: string; group: string; client: string }

export interface Ctx {
  t: Tr;
  tErr: TErr;
  locale: Locale;
  lang: Lang;
  setLang: (l: Lang) => void;
  theme: string;
  setTheme: (t: string) => void;
  info: Info | null;
  status: Status | null;
  config: Config | null;
  save: (mutate: (c: Config) => void, okTitle?: string) => Promise<Config | null>;
  saveWhole: (c: Config) => Promise<Config>;
  reloadConfig: () => Promise<void>;
  refreshStatus: () => Promise<void>;
  toast: Notify;
  fail: (e: unknown) => void;
  confirm: (c: ConfirmSpec) => void;
  go: (p: Page) => void;
  testDomain: (name: string, group?: string) => void;
  askRule: (a: RuleAsk) => void;
  detW: number;
  detHandle: Record<string, unknown>;
}

export function Layout({ ctx, head, body, details, detailsTitle, note }: {
  ctx: Ctx; head: ReactNode; body: ReactNode; details?: ReactNode; detailsTitle?: string; note?: ReactNode;
}) {
  return (
    <>
      <main className="ou-panel od-main">
        {head}
        {body}
        {note}
      </main>
      {details !== undefined && (
        <>
          <div {...ctx.detHandle} aria-label={ctx.t('resizeDetails')} />
          <aside className="ou-panel od-details" style={{ flex: `0 0 ${ctx.detW}px` }} aria-label={detailsTitle ?? ctx.t('details')}>
            <div className="ou-panel-head">{detailsTitle ?? ctx.t('details')}</div>
            <div className="ou-panel-body od-details-scroll">{details}</div>
          </aside>
        </>
      )}
    </>
  );
}

export function Head({ title, sub, children }: { title: string; sub?: ReactNode; children?: ReactNode }) {
  return (
    <div className="od-head">
      <div className="od-head-text"><b>{title}</b>{sub != null && <span>{sub}</span>}</div>
      {children}
    </div>
  );
}

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog od-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
      <header id={`${id}-title`}>{title}</header>
      {onSubmit ? (
        <form onSubmit={(e) => { e.preventDefault(); onSubmit(); }} noValidate>
          {body}
          <footer>{footer}</footer>
        </form>
      ) : (<>{body}<footer>{footer}</footer></>)}
    </dialog>
  );
}

export function Field({ label, error, children, wide, hint }: { label: string; error?: string; children: ReactNode; wide?: boolean; hint?: ReactNode }) {
  return (
    <label className={`ou-field od-field${wide ? ' od-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

export function Check({ label, checked, onChange, testid, disabled }: { label: string; checked: boolean; onChange: (v: boolean) => void; testid?: string; disabled?: boolean }) {
  return (
    <label className="od-check">
      <input type="checkbox" className="ou-check" checked={checked} disabled={disabled} data-testid={testid} onChange={(e) => onChange(e.target.checked)} />
      <span>{label}</span>
    </label>
  );
}

export const fieldError = (err: ApiError | null, fields: string[], tErr: TErr) =>
  err && typeof err.params.field === 'string' && fields.includes(err.params.field) ? tErr(err) : undefined;

const OUTCOME_CLASS: Record<Outcome, string> = {
  forwarded: 'od-o-fwd', cached: 'od-o-cache', blocked: 'ou-error', local: 'od-o-local', refused: 'ou-warn', rate_limited: 'ou-warn', failed: 'ou-error', rejected: '',
};

export function OutcomeBadge({ o, t }: { o: Outcome; t: Tr }) {
  return <span className={`ou-badge od-outcome ${OUTCOME_CLASS[o] ?? ''}`} data-outcome={o}>{t(`outcome.${o}` as Key)}</span>;
}

export function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [w, setW] = useState(0);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    setW(el.clientWidth);
    const ro = new ResizeObserver(() => setW(el.clientWidth));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, w] as const;
}

export function HourChart({ hours, t, locale, height = 170 }: {
  hours: { hour: number; total: number; blocked: number }[]; t: Tr; locale: Locale; height?: number;
}) {
  const [ref, width] = useWidth<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const max = Math.max(1, ...hours.map((h) => h.total));
  const ticks = chartTicks(4, max);
  const top = ticks[ticks.length - 1] || 1;
  const left = 44;
  const bottom = 20;
  const w = Math.max(0, width - left - 8);
  const h = height - bottom - 8;
  const bw = hours.length ? w / hours.length : 0;
  const every = Math.max(1, Math.ceil(hours.length / Math.max(2, Math.floor(w / 70))));
  const label = (hour: number) => {
    const ms = hour * 3600000;
    return hours.length > 48 ? fmtDay(ms, locale).slice(0, 6) : fmtTime(ms, locale);
  };
  const hv = hover != null ? hours[hover] : null;
  return (
    <div className="od-chart" ref={ref}>
      {width > 0 && (
        <svg className="ou-chart" width={width} height={height} role="img" aria-label={t('chartLabel')} onMouseLeave={() => setHover(null)}>
          <g className="ou-grid">
            {ticks.map((v) => { const y = 8 + h - (v / top) * h; return <line key={v} x1={left} x2={left + w} y1={y} y2={y} />; })}
          </g>
          <g className="ou-axis">
            {ticks.map((v) => <text key={v} x={left - 6} y={8 + h - (v / top) * h + 4} textAnchor="end">{fmtCount(v, locale)}</text>)}
            {hours.map((p, i) => (i % every === 0 ? <text key={p.hour} x={left + i * bw + bw / 2} y={height - 5} textAnchor="middle">{label(p.hour)}</text> : null))}
          </g>
          {hours.map((p, i) => {
            const x = left + i * bw + Math.min(1, bw * 0.15);
            const bwi = Math.max(1, bw - Math.min(2, bw * 0.3));
            const th = (p.total / top) * h;
            const bh = (p.blocked / top) * h;
            return (
              <g key={p.hour} onMouseEnter={() => setHover(i)}>
                <rect x={left + i * bw} y={8} width={bw} height={h} fill="transparent" />
                <rect className="od-bar-total" x={x} y={8 + h - th} width={bwi} height={th} />
                <rect className="od-bar-blocked" x={x} y={8 + h - bh} width={bwi} height={bh} />
              </g>
            );
          })}
        </svg>
      )}
      <div className="od-legend">
        <span><i className="od-sw od-sw-total" />{t('legendAnswered')}</span>
        <span><i className="od-sw od-sw-blocked" />{t('legendBlocked')}</span>
        {hv && <span className="od-legend-hover">{t('chartHover', { d: `${fmtDay(hv.hour * 3600000, locale)} ${fmtTime(hv.hour * 3600000, locale)}`, n: fmtCount(hv.total, locale), b: fmtCount(hv.blocked, locale) })}</span>}
      </div>
    </div>
  );
}

export function useInterval(fn: () => void, ms: number, on = true) {
  const r = useRef(fn);
  r.current = fn;
  useEffect(() => {
    if (!on) return;
    const h = setInterval(() => r.current(), ms);
    return () => clearInterval(h);
  }, [ms, on]);
}
