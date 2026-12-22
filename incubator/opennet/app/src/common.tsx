import { createContext, useContext, type ReactNode } from 'react';
import type { Info, TargetRow } from './api';
import type { Key, Lang, Tr } from './i18n';
import { nextSort, type Locale, type Sort } from './model';
import type { ConfirmSpec } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type View = 'connection' | 'internetlog' | 'targets' | 'devices' | 'history' | 'topology' | 'latency' | 'trace' | 'dns' | 'snmp' | 'bandwidth' | 'interfaces' | 'routes' | 'scope' | 'reports';
export interface Prefill { address?: string; id?: number; port?: number | null }

export interface Ctx {
  t: Tr;
  lang: Lang;
  locale: Locale;
  tErr: (e: unknown) => string;
  toast: Notify;
  fail: (e: unknown) => void;
  info: Info | null;
  reloadInfo: () => Promise<void>;
  targets: TargetRow[];
  reloadTargets: () => Promise<void>;
  reloadMonitor: () => Promise<void>;
  go: (v: View, p?: Prefill) => void;
  prefill: Prefill | null;
  q: string;
  detW: number;
  detHandle: Record<string, unknown>;
  editTarget: (id: number | null, address?: string) => void;
  confirm: (spec: ConfirmSpec) => void;
}

export const C = createContext<Ctx>(null as unknown as Ctx);
export const useC = () => useContext(C);

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog on-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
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

export function Field({ label, error, children, wide, hint, className }: { label: string; error?: string; children: ReactNode; wide?: boolean; hint?: string; className?: string }) {
  return (
    <label className={`ou-field on-field${wide ? ' on-wide' : ''}${className ? ` ${className}` : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

export function SortTh<K extends string>({ k, sort, setSort, children, num, className }: { k: K; sort: Sort<K>; setSort: (s: Sort<K>) => void; children: ReactNode; num?: boolean; className?: string }) {
  return (
    <th className={[num ? 'ou-num' : '', className ?? ''].join(' ').trim() || undefined} aria-sort={sort.key === k ? (sort.dir === 1 ? 'ascending' : 'descending') : 'none'} onClick={() => setSort(nextSort(sort, k))}>{children}</th>
  );
}

export function Frame({ title, sub, actions, children, details, detailsTitle, className }: {
  title: string; sub?: ReactNode; actions?: ReactNode; children: ReactNode; details?: ReactNode; detailsTitle?: string; className?: string;
}) {
  const c = useC();
  return (
    <>
      <main className={`ou-panel on-main${className ? ` ${className}` : ''}`}>
        <div className="on-head">
          <div className="on-head-text"><b>{title}</b>{sub != null && <span>{sub}</span>}</div>
          {actions}
        </div>
        {children}
      </main>
      {details !== undefined && (
        <>
          <div {...c.detHandle} aria-label={c.t('resizeDetails')} />
          <aside className="ou-panel on-details" style={{ flex: `0 0 ${c.detW}px` }} aria-label={detailsTitle ?? c.t('details')}>
            <div className="ou-panel-head">{detailsTitle ?? c.t('details')}</div>
            <div className="ou-panel-body on-details-scroll">{details}</div>
          </aside>
        </>
      )}
    </>
  );
}

export function Dot({ up, title }: { up: boolean | null | undefined; title?: string }) {
  return <span className={`ou-dot ${up == null ? 'on-dot-none' : up ? 'ou-ok' : 'ou-error'}`} title={title} />;
}

export function Unavailable({ reason, detail }: { reason: string; detail?: string | null }) {
  const { t } = useC();
  return <span className="on-unavail" title={detail ?? undefined}>{t('unavailable')} · {t(`reason.${reason}` as Key)}</span>;
}

export function KV({ k, children, mono }: { k: string; children: ReactNode; mono?: boolean }) {
  return <><span className="ou-key">{k}</span><span className={`ou-val${mono ? ' ou-mono' : ''}`}>{children}</span></>;
}

export function Empty({ title, hint, children }: { title: string; hint?: string; children?: ReactNode }) {
  return <div className="ou-empty on-empty"><b>{title}</b>{hint && <span>{hint}</span>}{children}</div>;
}

export function filterRows<T>(rows: T[], q: string, text: (r: T) => string) {
  const s = q.trim().toLowerCase();
  if (!s) return rows;
  return rows.filter((r) => text(r).toLowerCase().includes(s));
}
