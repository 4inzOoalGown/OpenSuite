import { useEffect, useRef, type ReactNode } from 'react';
import { isDesktop } from './api';
import type { Tr } from './i18n';
import { LABEL_COLOURS, type Locale } from './model';
import { Icon } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type TErr = (e: unknown) => string;
export interface UI { t: Tr; locale: Locale; toast: Notify; fail: (e: unknown) => void; tErr: TErr }

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog op-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} onCancel={(e) => { e.preventDefault(); onClose(); }} aria-labelledby={`${id}-title`} data-dialog={id}>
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

export function Field({ label, error, children, wide, hint }: { label: string; error?: string; children: ReactNode; wide?: boolean; hint?: string }) {
  return (
    <label className={`ou-field op-field${wide ? ' op-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

export function PathInput({ value, onChange, placeholder, browse, label, t, testid, autoFocus }: {
  value: string; onChange: (v: string) => void; placeholder: string; browse: () => Promise<string | null>; label: string; t: Tr; testid: string; autoFocus?: boolean;
}) {
  return (
    <div className="op-path">
      <input className="ou-input ou-mono" aria-label={label} placeholder={placeholder} value={value} spellCheck={false} data-testid={testid} autoFocus={autoFocus}
        onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && (
        <button type="button" className="ou-btn" onClick={() => void browse().then((p) => p && onChange(p))}><Icon name="folder" />{t('browse')}</button>
      )}
    </div>
  );
}

export function Stars({ value, onChange, t, small }: { value: number; onChange?: (v: number) => void; t: Tr; small?: boolean }) {
  return (
    <span className={`op-stars${small ? ' op-stars-sm' : ''}`} role={onChange ? 'radiogroup' : undefined} aria-label={t('field.rating')}>
      {[1, 2, 3, 4, 5].map((i) => onChange ? (
        <button key={i} type="button" role="radio" aria-checked={value === i} aria-label={t('starsN', { n: i })} className={i <= value ? 'op-on' : ''}
          onClick={(e) => { e.stopPropagation(); onChange(value === i ? 0 : i); }}><Icon name="star" /></button>
      ) : (
        <span key={i} className={i <= value ? 'op-on' : ''}><Icon name="star" /></span>
      ))}
    </span>
  );
}

export function LabelDot({ label, t }: { label: string; t: Tr }) {
  if (!label) return null;
  return <span className="op-label-dot" style={{ background: LABEL_COLOURS[label] }} title={t(`label.${label}` as never)} aria-label={t(`label.${label}` as never)} />;
}

export function FlagMark({ flag, t }: { flag: number; t: Tr }) {
  if (!flag) return null;
  return <span className={`op-flag ${flag > 0 ? 'op-pick' : 'op-reject'}`} title={t(flag > 0 ? 'flag.pick' : 'flag.reject')}>{flag > 0 ? '⚑' : '✕'}</span>;
}

export function Thumb({ url, load, alt }: { url: string | null | undefined; load: () => void; alt: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (url !== undefined) return;
    const el = ref.current;
    if (!el) return;
    const io = new IntersectionObserver((es) => { if (es.some((e) => e.isIntersecting)) { load(); io.disconnect(); } }, { rootMargin: '200px' });
    io.observe(el);
    return () => io.disconnect();
  }, [url, load]);
  return (
    <div className="op-thumb" ref={ref}>
      {url ? <img src={url} alt={alt} draggable={false} /> : url === null ? <span className="op-thumb-missing">!</span> : null}
    </div>
  );
}
