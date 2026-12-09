import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import type { Origin } from './api';
import type { Key } from './i18n';
import { fmtDate, sortBy, type SortDir } from './model';

export type Tr = (k: Key, v?: Record<string, string | number>) => string;

export interface MenuItem { label?: string; onClick?: () => void; disabled?: boolean; kbd?: string; checked?: boolean; sep?: boolean; id?: string }
export interface Menu { label: string; items: MenuItem[] }

export function MenuList({ items, x, y, onClose, label }: { items: MenuItem[]; x: number; y: number; onClose: () => void; label: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ x, y });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    setPos({ x: Math.max(4, Math.min(x, window.innerWidth - r.width - 4)), y: Math.max(4, Math.min(y, window.innerHeight - r.height - 4)) });
    (el.querySelector('[role="menuitem"]:not([aria-disabled="true"])') as HTMLElement | null)?.focus();
  }, [x, y]);
  useEffect(() => {
    const down = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) onClose(); };
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.stopPropagation(); e.preventDefault(); onClose(); } };
    document.addEventListener('mousedown', down, true);
    document.addEventListener('keydown', key, true);
    return () => { document.removeEventListener('mousedown', down, true); document.removeEventListener('keydown', key, true); };
  }, [onClose]);
  const onKey = (e: React.KeyboardEvent) => {
    const all = [...(ref.current?.querySelectorAll<HTMLElement>('[role="menuitem"]:not([aria-disabled="true"])') ?? [])];
    const i = all.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown') { e.preventDefault(); all[(i + 1) % all.length]?.focus(); }
    if (e.key === 'ArrowUp') { e.preventDefault(); all[(i - 1 + all.length) % all.length]?.focus(); }
  };
  return (
    <div className="ou-menu" role="menu" aria-label={label} ref={ref} style={{ left: pos.x, top: pos.y }} onKeyDown={onKey}>
      {items.map((it, i) => it.sep ? <hr key={i} /> : (
        <button key={i} role="menuitem" data-id={it.id} aria-disabled={it.disabled || undefined} tabIndex={-1}
          onClick={() => { if (it.disabled) return; onClose(); it.onClick?.(); }}>
          <span className="ol-mcheck">{it.checked ? '✓' : ''}</span>
          <span>{it.label}</span>
          {it.kbd && <kbd>{it.kbd}</kbd>}
        </button>
      ))}
    </div>
  );
}

export function Menubar({ menus, children }: { menus: Menu[]; children?: ReactNode }) {
  const [open, setOpen] = useState<number | null>(null);
  const [at, setAt] = useState({ x: 0, y: 0 });
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const show = (i: number) => {
    const r = refs.current[i]?.getBoundingClientRect();
    if (r) setAt({ x: r.left, y: r.bottom + 2 });
    setOpen(i);
  };
  return (
    <div className="ou-menubar ol-menubar" role="menubar">
      {menus.map((m, i) => (
        <button key={m.label} ref={(el) => { refs.current[i] = el; }} role="menuitem" aria-haspopup="menu" aria-expanded={open === i}
          onMouseDown={(e) => { e.preventDefault(); if (open === i) setOpen(null); else show(i); }}
          onMouseEnter={() => { if (open !== null && open !== i) show(i); }}
          onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ' || e.key === 'ArrowDown') { e.preventDefault(); show(i); } }}>
          {m.label}
        </button>
      ))}
      {children}
      {open !== null && <MenuList items={menus[open].items} x={at.x} y={at.y} label={menus[open].label} onClose={() => setOpen(null)} />}
    </div>
  );
}

export interface Col<T> { key: string; label: string; num?: boolean; width?: number; render: (r: T) => ReactNode; sort?: (r: T) => string | number | null | undefined; title?: (r: T) => string }

export function DataTable<T extends { id: number }>(p: {
  cols: Col<T>[]; rows: T[]; sel: number | null; onSelect: (id: number) => void; onOpen?: (r: T) => void; onDelete?: (r: T) => void;
  onContext?: (r: T, x: number, y: number) => void; label: string; empty: ReactNode; className?: string; rowClass?: (r: T) => string; initialSort?: [string, SortDir];
}) {
  const [sort, setSort] = useState<[string, SortDir]>(p.initialSort ?? ['', 'asc']);
  const col = p.cols.find((c) => c.key === sort[0]);
  const rows = col?.sort ? sortBy(p.rows, col.sort, sort[1]) : p.rows;
  const wrap = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (p.sel == null) return;
    wrap.current?.querySelector(`tr[data-id="${p.sel}"]`)?.scrollIntoView({ block: 'nearest' });
  }, [p.sel]);
  const onKey = (e: React.KeyboardEvent) => {
    if (!rows.length || e.target !== e.currentTarget) return;
    const i = rows.findIndex((r) => r.id === p.sel);
    if (e.key === 'ArrowDown') { e.preventDefault(); p.onSelect(rows[Math.min(rows.length - 1, i + 1)].id); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); p.onSelect(rows[Math.max(0, i < 0 ? 0 : i - 1)].id); }
    else if (e.key === 'Home') { e.preventDefault(); p.onSelect(rows[0].id); }
    else if (e.key === 'End') { e.preventDefault(); p.onSelect(rows[rows.length - 1].id); }
    else if (e.key === 'Enter' && i >= 0 && p.onOpen) { e.preventDefault(); p.onOpen(rows[i]); }
    else if (e.key === 'Delete' && i >= 0 && p.onDelete) { e.preventDefault(); p.onDelete(rows[i]); }
  };
  return (
    <div className={`ou-panel-body ol-tablewrap ${p.className ?? ''}`} ref={wrap} tabIndex={0} onKeyDown={onKey} aria-label={p.label}>
      {!p.rows.length ? <div className="ou-empty ol-empty-small">{p.empty}</div> : (
        <table className="ou-table ol-table">
          <colgroup>{p.cols.map((c) => <col key={c.key} className={`ol-col-${c.key}`} style={c.width ? { width: c.width } : undefined} />)}</colgroup>
          <thead>
            <tr>{p.cols.map((c) => (
              <th key={c.key} data-col={c.key} className={c.num ? 'ou-num' : undefined} aria-sort={c.sort ? (sort[0] === c.key ? (sort[1] === 'asc' ? 'ascending' : 'descending') : 'none') : undefined}
                onClick={() => c.sort && setSort(([k, d]) => [c.key, k === c.key && d === 'asc' ? 'desc' : 'asc'])}>{c.label}</th>
            ))}</tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.id} data-id={r.id} aria-selected={r.id === p.sel} className={p.rowClass?.(r)}
                onClick={() => p.onSelect(r.id)} onDoubleClick={() => p.onOpen?.(r)}
                onContextMenu={(e) => { if (p.onContext) { e.preventDefault(); p.onSelect(r.id); p.onContext(r, e.clientX, e.clientY); } }}>
                {p.cols.map((c) => <td key={c.key} data-col={c.key} className={c.num ? 'ou-num' : undefined} title={c.title?.(r)}>{c.render(r)}</td>)}
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

export function originLabel(o: Origin, t: Tr, locale: string): string {
  if (o.kind === 'ai') return t('origin.aiLong', { model: o.model, date: fmtDate(o.date, locale) });
  if (o.kind === 'imported') return t('origin.importedLong', { source: o.source });
  return t('origin.userLong');
}

export function OriginBadge({ o, t, locale, short }: { o: Origin; t: Tr; locale: string; short?: boolean }) {
  const long = originLabel(o, t, locale);
  if (o.kind === 'ai') return <span className="ou-badge ol-ai" title={long}>{short ? t('origin.aiShort') : long}</span>;
  return <span className={`ol-origin ol-origin-${o.kind}`} title={long}>{short ? t(o.kind === 'user' ? 'origin.user' : 'origin.imported') : long}</span>;
}

export function AiNotice({ o, t, locale }: { o: Origin; t: Tr; locale: string }) {
  if (o.kind !== 'ai') return null;
  return (
    <div className="ol-ai-notice" role="note">
      <span className="ou-badge ol-ai">{t('origin.aiShort')}</span>
      <span>{t('aiNotice', { model: o.model, date: fmtDate(o.date, locale) })}</span>
    </div>
  );
}

export function Modal({ title, onClose, children, footer, className, label }: { title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; label?: string }) {
  return (
    <dialog className={`ou-dialog ${className ?? ''}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} onCancel={(e) => { e.preventDefault(); onClose(); }} aria-label={label ?? title}>
      <header>{title}</header>
      <div className="ou-dialog-body">{children}</div>
      <footer>{footer}</footer>
    </dialog>
  );
}
