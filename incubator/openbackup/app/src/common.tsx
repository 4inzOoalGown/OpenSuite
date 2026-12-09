import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from 'react';
import { pickFolder, type Outcome, type Problem, type Stat } from './api';
import { has, type Key } from './i18n';
import { formatBytes, formatCount, formatDuration, outcomeTone } from './model';
import { Icon, type Toast } from './ui';

export type Tr = (k: Key, v?: Record<string, string | number>) => string;

export interface Ui {
  t: Tr;
  locale: string;
  toast: (x: Omit<Toast, 'id'>) => void;
  fail: (e: unknown) => void;
}

export const UiCtx = createContext<Ui>(null as unknown as Ui);
export const useUi = () => useContext(UiCtx);
export const errText = (e: unknown) => String((e as Error)?.message ?? e);

export function OutcomeBadge({ o }: { o: Outcome }) {
  const { t } = useUi();
  return <span className={`ou-badge ou-${outcomeTone(o)}`}>{t(`outcome.${o}` as Key)}</span>;
}

export function statValue(s: Stat, locale: string): string {
  if (s.unit === 'bytes') return formatBytes(s.value, locale);
  if (s.unit === 'ms') return formatDuration(s.value, locale);
  return formatCount(s.value, locale);
}

export function statLabel(t: Tr, key: string): string {
  const k = `stat.${key}`;
  return has(k) ? t(k) : key;
}

export function StatsGrid({ stats }: { stats: Stat[] }) {
  const { t, locale } = useUi();
  return (
    <div className="ou-props ob-props ob-stats">
      {stats.map((s) => (
        <Row key={s.key} k={statLabel(t, s.key)}><span className="ob-num" data-stat={s.key}>{statValue(s, locale)}</span></Row>
      ))}
    </div>
  );
}

export function Row({ k, children, title }: { k: string; children: ReactNode; title?: string }) {
  return (
    <>
      <span className="ou-key" title={k}>{k}</span>
      <span className="ou-val" title={title}>{children}</span>
    </>
  );
}

export function ProblemsTable({ problems, total }: { problems: Problem[]; total: number }) {
  const { t } = useUi();
  if (!problems.length) return <p className="ob-muted">{t('noProblems')}</p>;
  return (
    <>
      <table className="ou-table ou-dense ob-problems">
        <colgroup><col className="ob-c-kind" /><col className="ob-c-path" /><col /></colgroup>
        <tbody>
          {problems.slice(0, 500).map((p, i) => (
            <tr key={i}><td title={p.kind}>{has(`problem.${p.kind}`) ? t(`problem.${p.kind}` as Key) : p.kind}</td><td className="ou-mono" title={p.path}>{p.path}</td><td title={p.message}>{p.message}</td></tr>
          ))}
        </tbody>
      </table>
      {total > Math.min(problems.length, 500) && <p className="ob-muted">{t('problemsMore', { n: total - Math.min(problems.length, 500) })}</p>}
    </>
  );
}

export function PathField({ label, value, onChange, onCommit, placeholder, invalid, disabled, info }: {
  label: string; value: string; onChange: (v: string) => void; onCommit?: (v: string) => void; placeholder?: string; invalid?: string | null; disabled?: boolean; info?: ReactNode;
}) {
  const { t, toast } = useUi();
  const browse = async () => {
    try {
      const p = await pickFolder();
      if (p) { onChange(p); onCommit?.(p); }
    } catch {
      toast({ kind: 'info', title: t('browse'), text: t('pickInBrowser') });
    }
  };
  return (
    <div className="ob-field">
      <label className="ou-label">{label}</label>
      <div className="ob-pathrow">
        <input className="ou-input ou-mono" aria-label={label} value={value} placeholder={placeholder} disabled={disabled} spellCheck={false} aria-invalid={!!invalid}
          onChange={(e) => onChange(e.target.value)} onBlur={() => onCommit?.(value)} onKeyDown={(e) => { if (e.key === 'Enter') onCommit?.(value); }} />
        <button type="button" className="ou-btn" disabled={disabled} aria-label={`${t('browse')}: ${label}`} title={t('browse')} onClick={() => void browse()}><Icon name="folder" /></button>
      </div>
      {invalid ? <div className="ou-error-text ob-fieldmsg" role="alert">{invalid}</div> : info ? <div className="ob-fieldmsg ob-muted">{info}</div> : null}
    </div>
  );
}

export interface MenuItem { label: string; run: () => void; disabled?: boolean; title?: string; kbd?: string }

export function Menu({ at, items, onClose }: { at: { x: number; y: number }; items: MenuItem[]; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const off = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) onClose(); };
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose(); };
    window.addEventListener('mousedown', off);
    window.addEventListener('keydown', key);
    ref.current?.querySelector<HTMLElement>('[role="menuitem"]:not([aria-disabled="true"])')?.focus();
    return () => { window.removeEventListener('mousedown', off); window.removeEventListener('keydown', key); };
  }, [onClose]);
  const x = Math.min(at.x, window.innerWidth - 280);
  const y = Math.min(at.y, window.innerHeight - items.length * 28 - 12);
  return (
    <div className="ou-menu ob-menu" role="menu" ref={ref} style={{ left: x, top: y }}>
      {items.map((m) => (
        <div key={m.label} role="menuitem" tabIndex={-1} aria-disabled={m.disabled || undefined} title={m.title}
          onClick={() => { if (!m.disabled) { onClose(); m.run(); } }}
          onKeyDown={(e) => {
            if ((e.key === 'Enter' || e.key === ' ') && !m.disabled) { e.preventDefault(); onClose(); m.run(); }
            if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              e.preventDefault();
              const all = [...(ref.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
              const i = all.indexOf(e.currentTarget);
              all[(i + (e.key === 'ArrowDown' ? 1 : all.length - 1)) % all.length]?.focus();
            }
          }}>
          {m.label}{m.kbd && <kbd className="ou-kbd">{m.kbd}</kbd>}
        </div>
      ))}
    </div>
  );
}

export function useMenu() {
  const [menu, setMenu] = useState<{ at: { x: number; y: number }; items: MenuItem[] } | null>(null);
  const open = (e: { clientX: number; clientY: number; preventDefault: () => void }, items: MenuItem[]) => { e.preventDefault(); setMenu({ at: { x: e.clientX, y: e.clientY }, items }); };
  const node = menu ? <Menu at={menu.at} items={menu.items} onClose={() => setMenu(null)} /> : null;
  return [open, node] as const;
}

export function Dialog({ title, children, footer, onClose, className, label }: { title: string; children: ReactNode; footer: ReactNode; onClose: () => void; className?: string; label?: string }) {
  return (
    <dialog className={`ou-dialog ${className ?? ''}`} aria-label={label ?? title} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} onCancel={(e) => { e.preventDefault(); onClose(); }}>
      <header>{title}</header>
      <div className="ou-dialog-body">{children}</div>
      <footer>{footer}</footer>
    </dialog>
  );
}
