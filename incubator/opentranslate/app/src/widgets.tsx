import { createContext, useContext, useEffect, useRef, useState, type ReactNode } from 'react';
import { isDesktop, type EngineId, type EngineStatus, type Info, type Settings } from './api';
import type { Key, Lang, Tr } from './i18n';
import type { Locale } from './model';
import { Icon, useSplitter } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export interface AskSpec { title: string; body: ReactNode; action: string; danger?: boolean; testid?: string }
export interface Counts { total: number; done: number; approved: number; issues: number }
export interface Ctx {
  t: Tr; tErr: (e: unknown) => string; lang: Lang; locale: Locale; setLang: (l: Lang) => void; theme: string; setTheme: (t: string) => void;
  settings: Settings; saveSettings: (s: Settings) => Promise<boolean>;
  engines: EngineStatus[]; reloadEngines: () => Promise<void>;
  info: Info | null; reloadInfo: () => Promise<void>;
  toast: Notify; fail: (e: unknown) => void; ask: (s: AskSpec) => Promise<boolean>;
  setCounts: (c: Counts | null) => void; openHistory: (id: number) => void; openDocument: (id: number) => void;
  pending: { view: string; id: number } | null; clearPending: () => void;
}
export const AppCtx = createContext<Ctx>(null as unknown as Ctx);
export const useCtx = () => useContext(AppCtx);

const names = new Map<string, Intl.DisplayNames | null>();
export function langName(code: string, lang: Lang) {
  if (!names.has(lang)) {
    try { names.set(lang, new Intl.DisplayNames([lang === 'de' ? 'de-CH' : 'en-GB'], { type: 'language' })); } catch { names.set(lang, null); }
  }
  const n = names.get(lang)?.of(code);
  return n && n !== code ? n : code;
}

export function engineName(t: Tr, id: string) {
  return t(`engine.${id}` as Key);
}

export function originName(t: Tr, o: string) {
  return o ? t(`origin.${o}` as Key) : '';
}

export function isCloud(id: EngineId | string) { return id === 'deepl' || id === 'google'; }

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog ot-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} onCancel={(e) => { e.preventDefault(); onClose(); }} aria-labelledby={`${id}-title`} data-dialog={id}>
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

export function AskDialog({ spec, onDone }: { spec: AskSpec; onDone: (ok: boolean) => void }) {
  const { t } = useCtx();
  return (
    <Modal id={spec.testid ?? 'ask'} title={spec.title} onClose={() => onDone(false)}
      footer={<>
        <button type="button" className="ou-btn" onClick={() => onDone(false)} autoFocus>{t('cancel')}</button>
        <button type="button" className={`ou-btn ${spec.danger ? 'ou-danger' : 'ou-primary'}`} data-testid="ask-ok" onClick={() => onDone(true)}>{spec.action}</button>
      </>}>
      {typeof spec.body === 'string' ? <p className="ot-dlg-text">{spec.body}</p> : spec.body}
    </Modal>
  );
}

export function Field({ label, error, children, wide, hint }: { label: string; error?: string; children: ReactNode; wide?: boolean; hint?: string }) {
  return (
    <label className={`ou-field ot-field${wide ? ' ot-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

export function PathInput({ value, onChange, placeholder, browse, label, testid, autoFocus }: {
  value: string; onChange: (v: string) => void; placeholder: string; browse: () => Promise<string | null>; label: string; testid: string; autoFocus?: boolean;
}) {
  const { t, fail } = useCtx();
  return (
    <div className="ot-path">
      <input className="ou-input ou-mono" aria-label={label} placeholder={placeholder} value={value} spellCheck={false} data-testid={testid} autoFocus={autoFocus}
        onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && (
        <button type="button" className="ou-btn" onClick={() => void browse().then((p) => p && onChange(p)).catch(fail)}><Icon name="folder" />{t('browse')}</button>
      )}
    </div>
  );
}

export type MenuItem = { label: string; run: () => void; kbd?: string; disabled?: boolean; danger?: boolean } | 'sep';
export function ContextMenu({ at, items, onClose }: { at: { x: number; y: number }; items: MenuItem[]; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    ref.current?.querySelector<HTMLButtonElement>('button:not([disabled])')?.focus();
    const close = () => onClose();
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose(); };
    window.addEventListener('click', close);
    window.addEventListener('blur', close);
    window.addEventListener('keydown', key);
    return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); window.removeEventListener('keydown', key); };
  }, [onClose]);
  const onKey = (e: React.KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const list = [...(ref.current?.querySelectorAll<HTMLButtonElement>('button:not([disabled])') ?? [])];
    const i = list.indexOf(document.activeElement as HTMLButtonElement);
    list[(i + (e.key === 'ArrowDown' ? 1 : list.length - 1)) % list.length]?.focus();
  };
  return (
    <div ref={ref} className="ou-menu ot-menu" role="menu" onKeyDown={onKey} style={{ left: Math.min(at.x, window.innerWidth - 260), top: Math.min(at.y, window.innerHeight - items.length * 30 - 20) }} onClick={(e) => e.stopPropagation()}>
      {items.map((it, i) => it === 'sep' ? <hr key={i} /> : (
        <button key={i} role="menuitem" disabled={it.disabled} className={it.danger ? 'ot-danger-item' : undefined} onClick={() => { onClose(); it.run(); }}>{it.label}{it.kbd && <kbd>{it.kbd}</kbd>}</button>
      ))}
    </div>
  );
}

export function useMenu() {
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const open = (e: React.MouseEvent | { clientX: number; clientY: number }, items: MenuItem[]) => {
    if ('preventDefault' in e) e.preventDefault();
    setMenu({ x: e.clientX, y: e.clientY, items });
  };
  const node = menu ? <ContextMenu at={menu} items={menu.items} onClose={() => setMenu(null)} /> : null;
  return [open, node] as const;
}

export function Layout({ head, children, inspector, inspectorTitle, wide }: { head?: ReactNode; children: ReactNode; inspector?: ReactNode; inspectorTitle?: string; wide?: boolean }) {
  const { t } = useCtx();
  const [w, handle] = useSplitter(Math.round(Math.min(wide ? 520 : 440, Math.max(340, window.innerWidth * 0.27))), 280, 900, 'after', 'opentranslate.inspector');
  return (
    <>
      <main className="ou-panel ot-main">
        {head && <div className="ot-head">{head}</div>}
        {children}
      </main>
      {inspector !== undefined && (
        <>
          <div {...handle} aria-label={t('resizeInspector')} />
          <aside className="ou-panel ot-inspector" style={{ flex: `0 0 ${w}px` }} aria-label={inspectorTitle ?? t('inspector')}>
            <div className="ou-panel-head">{inspectorTitle ?? t('inspector')}</div>
            <div className="ou-panel-body ot-insp-body">{inspector}</div>
          </aside>
        </>
      )}
    </>
  );
}

export function Empty({ title, text, children }: { title: string; text?: string; children?: ReactNode }) {
  return <div className="ou-empty ot-empty"><b>{title}</b>{text && <span>{text}</span>}{children}</div>;
}

export function LangSelect({ value, onChange, label, testid, exclude }: { value: string; onChange: (v: string) => void; label: string; testid?: string; exclude?: string }) {
  const { info, lang } = useCtx();
  const langs = info?.langs ?? [value];
  const sorted = [...langs].sort((a, b) => langName(a, lang).localeCompare(langName(b, lang)));
  return (
    <select className="ou-select ot-lang" aria-label={label} title={label} value={value} data-testid={testid} onChange={(e) => onChange(e.target.value)}>
      {sorted.map((c) => <option key={c} value={c} disabled={c === exclude}>{langName(c, lang)} ({c})</option>)}
    </select>
  );
}

export function rowKeys(e: React.KeyboardEvent, ids: number[], sel: number | null, setSel: (id: number) => void, onEnter?: () => void) {
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Home' || e.key === 'End' || e.key === 'PageDown' || e.key === 'PageUp') {
    e.preventDefault();
    if (!ids.length) return;
    const i = sel == null ? -1 : ids.indexOf(sel);
    const step = e.key === 'PageDown' ? 15 : e.key === 'PageUp' ? -15 : e.key === 'ArrowDown' ? 1 : -1;
    const j = e.key === 'Home' ? 0 : e.key === 'End' ? ids.length - 1 : Math.max(0, Math.min(ids.length - 1, i < 0 ? 0 : i + step));
    setSel(ids[j]);
    requestAnimationFrame(() => (e.target as HTMLElement).querySelector?.('tr[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' }));
  } else if (e.key === 'Enter' && onEnter) {
    e.preventDefault();
    onEnter();
  }
}

export async function copyText(text: string) {
  await navigator.clipboard.writeText(text);
}

export async function pasteText(): Promise<string> {
  return navigator.clipboard.readText();
}
