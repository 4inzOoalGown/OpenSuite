import { useEffect, useRef, useState, type ReactNode } from 'react';

const paths: Record<string, ReactNode> = {
  search: <><circle cx="7" cy="7" r="4.5" /><path d="m10.5 10.5 3.5 3.5" /></>,
  refresh: <><path d="M13 3v3.5H9.5" /><path d="M12.6 6.4A5 5 0 1 0 13 9" /></>,
  download: <><path d="M8 2.5v8M4.5 7 8 10.5 11.5 7" /><path d="M2.5 13.5h11" /></>,
  apps: <><rect x="2" y="2" width="5" height="5" /><rect x="9" y="2" width="5" height="5" /><rect x="2" y="9" width="5" height="5" /><rect x="9" y="9" width="5" height="5" /></>,
  check: <><circle cx="8" cy="8" r="6" /><path d="m5.3 8.2 1.9 1.9 3.6-3.7" /></>,
  up: <><circle cx="8" cy="8" r="6" /><path d="M8 11V5M5.5 7.5 8 5l2.5 2.5" /></>,
  tree: <><rect x="6" y="1.5" width="4" height="3" /><rect x="1.5" y="11.5" width="4" height="3" /><rect x="10.5" y="11.5" width="4" height="3" /><path d="M8 4.5v3.5M3.5 11.5V8h9v3.5" /></>,
  clock: <><circle cx="8" cy="8" r="6" /><path d="M8 4.5V8l2.5 1.5" /></>,
  gear: <><circle cx="8" cy="8" r="2" /><path d="M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M3.4 12.6l1.4-1.4M11.2 4.8l1.4-1.4" /></>,
  play: <path d="M5 3.5v9l7-4.5z" />,
  trash: <><path d="M2.5 4.5h11M6 4.5V3h4v1.5M4 4.5l.7 9h6.6l.7-9" /></>,
  undo: <><path d="M4.5 6.5h6a3 3 0 0 1 0 6H7" /><path d="M6.5 4 4 6.5 6.5 9" /></>,
  shield: <><path d="M8 1.5 2.5 3.5v4c0 3.2 2.4 5.8 5.5 7 3.1-1.2 5.5-3.8 5.5-7v-4z" /><path d="m5.6 8 1.7 1.7 3.2-3.3" /></>,
  alert: <><path d="M8 2 1.5 13.5h13z" /><path d="M8 6.5v3.2M8 11.6v.1" /></>,
  chev: <path d="m4.5 2.5 3.5 3.5-3.5 3.5" />,
  folder: <path d="M1.5 3.5h4.5l1.5 1.5h7v8.5h-13z" />,
  box: <><path d="M8 1.5 14 4.5v7L8 14.5 2 11.5v-7z" /><path d="M2 4.5 8 7.5l6-3M8 7.5v7" /></>,
  file: <><path d="M3.5 1.5h6l3 3v10h-9z" /><path d="M9.5 1.5v3h3" /></>,
  link: <><path d="M6.5 9.5 9.5 6.5" /><path d="M7 4.5 8.5 3a2.5 2.5 0 0 1 3.5 3.5L10.5 8M9 11.5 7.5 13A2.5 2.5 0 0 1 4 9.5L5.5 8" /></>,
  copy: <><rect x="5" y="5" width="8.5" height="9" /><path d="M3 11V2.5h7.5" /></>,
  open: <><path d="M9 2.5h4.5V7M13.5 2.5 7.5 8.5" /><path d="M11.5 9.5v4h-9v-9h4" /></>,
  plus: <path d="M8 3v10M3 8h10" />,
  x: <path d="m4 4 8 8M12 4l-8 8" />,
  star: <path d="m8 2 1.8 3.8 4.2.5-3.1 2.9.8 4.1L8 11.3l-3.7 2 .8-4.1L2 6.3l4.2-.5z" />,
  stop: <rect x="4" y="4" width="8" height="8" />,
  filter: <path d="M2 3h12l-4.5 5.5V13l-3-1.5v-3z" />,
  pencil: <><path d="M10.5 2.5 13.5 5.5 5.5 13.5H2.5v-3z" /><path d="m9 4 3 3" /></>,
};

export function Icon({ name, className = 'ou-icon' }: { name: keyof typeof paths | string; className?: string }) {
  return (
    <svg className={className} viewBox={name === 'chev' ? '0 0 12 12' : '0 0 16 16'} aria-hidden="true">
      {paths[name]}
    </svg>
  );
}

export interface Toast {
  id: number;
  kind: 'ok' | 'warn' | 'error' | 'info';
  title: string;
  text?: string;
}

export function Toasts({ items, dismiss, closeLabel = 'Close' }: { items: Toast[]; dismiss: (id: number) => void; closeLabel?: string }) {
  return (
    <div className="ou-toasts" aria-live="polite">
      {items.map((t) => (
        <div key={t.id} className={`ou-toast ou-${t.kind}`} role={t.kind === 'error' ? 'alert' : 'status'}>
          <span className={`ou-dot ou-${t.kind}`} style={{ marginTop: 5 }} />
          <div>
            <b>{t.title}</b>
            {t.text && <p>{t.text}</p>}
          </div>
          <button className="ou-icon-btn" style={{ width: 20, height: 20 }} aria-label={closeLabel} onClick={() => dismiss(t.id)}>×</button>
        </div>
      ))}
    </div>
  );
}

export interface ConfirmSpec {
  title: string;
  body: string;
  action: string;
  danger?: boolean;
  run: () => void;
}

export function Confirm({ spec, cancelLabel, onClose }: { spec: ConfirmSpec | null; cancelLabel: string; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (spec && !d.open) d.showModal();
    if (!spec && d.open) d.close();
  }, [spec]);
  return (
    <dialog className="ou-dialog" ref={ref} onClose={onClose} aria-labelledby="confirm-title">
      {spec && (
        <>
          <header id="confirm-title">{spec.title}</header>
          <div className="ou-dialog-body"><p style={{ margin: 0 }}>{spec.body}</p></div>
          <footer>
            <button className="ou-btn" onClick={onClose} autoFocus>{cancelLabel}</button>
            <button className={`ou-btn ${spec.danger ? 'ou-danger' : 'ou-primary'}`} onClick={() => { spec.run(); onClose(); }}>{spec.action}</button>
          </footer>
        </>
      )}
    </dialog>
  );
}

export function useSplitter(initial: number, min: number, max: number, side: 'before' | 'after', storageKey?: string) {
  const [size, setSize] = useState(() => {
    const saved = storageKey ? Number(localStorage.getItem(storageKey)) : NaN;
    return Number.isFinite(saved) && saved >= min && saved <= max ? saved : initial;
  });
  useEffect(() => { if (storageKey) localStorage.setItem(storageKey, String(size)); }, [size, storageKey]);
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    const start = e.clientX;
    const base = size;
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    el.classList.add('ou-dragging');
    const move = (ev: PointerEvent) => setSize(Math.max(min, Math.min(max, base + (side === 'before' ? 1 : -1) * (ev.clientX - start))));
    const up = () => { el.classList.remove('ou-dragging'); el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up); };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    const d = (e.key === 'ArrowRight' ? 10 : e.key === 'ArrowLeft' ? -10 : 0) * (side === 'before' ? 1 : -1);
    if (d) { e.preventDefault(); setSize((s) => Math.max(min, Math.min(max, s + d))); }
  };
  const handle = { role: 'separator', 'aria-orientation': 'vertical' as const, tabIndex: 0, className: 'ou-splitter', onPointerDown, onKeyDown, 'aria-valuenow': size };
  return [size, handle] as const;
}
