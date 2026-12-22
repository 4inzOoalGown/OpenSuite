import { useState, type ReactNode } from 'react';
import { api, isDesktop, type AcceptView, type CatalogEntry, type Finding, type Info, type ReportFormat, type RunMeta, type Settings } from './api';
import type { Key, Lang, Tr } from './i18n';
import { fmtDate, txt, untilLimits, type Locale } from './model';
import { Icon } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type TErr = (e: unknown) => string;

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog oa-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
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
    <label className={`ou-field oa-field${wide ? ' oa-wide' : ''}`}>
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
    <div className="oa-path">
      <input className="ou-input ou-mono" aria-label={label} placeholder={placeholder} value={value} spellCheck={false} data-testid={testid} autoFocus={autoFocus}
        onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && (
        <button type="button" className="ou-btn" onClick={() => void browse().then((p) => p && onChange(p))}><Icon name="folder" />{t('browse')}</button>
      )}
    </div>
  );
}

const FORMATS: ReportFormat[] = ['html', 'md', 'json', 'csv', 'inventory-csv'];

export function ExportDialog({ t, tErr, run, lang, hideDefault, locale, onClose, onDone }: {
  t: Tr; tErr: TErr; run: RunMeta; lang: Lang; hideDefault: boolean; locale: Locale; onClose: () => void; onDone: (path: string) => void;
}) {
  const [dir, setDir] = useState(() => localStorage.getItem('openaudit.exportDir') ?? '');
  const [format, setFormat] = useState<ReportFormat>(() => (localStorage.getItem('openaudit.exportFormat') as ReportFormat) || 'html');
  const [rlang, setRlang] = useState<string>(lang);
  const [hide, setHide] = useState(hideDefault);
  const [inventory, setInventory] = useState(false);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const go = async () => {
    if (!dir.trim() || busy) return;
    setBusy(true); setErr('');
    try {
      const r = await api.exportReport({ id: run.id, format, path: dir.trim(), hide_host: hide, lang: rlang, inventory });
      localStorage.setItem('openaudit.exportDir', dir.trim());
      localStorage.setItem('openaudit.exportFormat', format);
      onDone(r.path);
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="export" title={t('exportTitle')} onClose={onClose} className="oa-export" onSubmit={() => void go()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!dir.trim() || busy}>{t('export')}</button></>}>
      <p className="oa-dlg-text">{t('exportHelp', { d: fmtDate(run.started, locale) })}</p>
      <fieldset className="oa-radios">
        <legend>{t('format')}</legend>
        {FORMATS.map((f) => (
          <label key={f} className="ou-check"><input type="radio" name="fmt" value={f} checked={format === f} onChange={() => setFormat(f)} /><span>{t(`fmt.${f}` as Key)}</span><span className="oa-muted">{t(`fmtHint.${f}` as Key)}</span></label>
        ))}
      </fieldset>
      <div className="oa-form">
        <Field label={t('reportLanguage')}>
          <select className="ou-select" aria-label={t('reportLanguage')} value={rlang} onChange={(e) => setRlang(e.target.value)} disabled={format === 'json' || format === 'inventory-csv'}>
            <option value="de">Deutsch</option>
            <option value="en">English</option>
          </select>
        </Field>
        <div className="oa-checks">
          <label className="ou-check"><input type="checkbox" checked={hide} onChange={(e) => setHide(e.target.checked)} data-testid="hide-host" /><span>{t('hideHost')}</span></label>
          <label className="ou-check"><input type="checkbox" checked={inventory || format === 'inventory-csv'} disabled={format === 'inventory-csv' || format === 'csv'} onChange={(e) => setInventory(e.target.checked)} /><span>{t('includeInventory')}</span></label>
        </div>
      </div>
      <Field label={t('targetFolder')} error={err || undefined} hint={t('exportHint')}>
        <PathInput value={dir} onChange={setDir} placeholder={t('folderPlaceholder')} browse={api.pickFolder} label={t('targetFolder')} t={t} testid="export-dir" autoFocus />
      </Field>
    </Modal>
  );
}

export function PathDialog({ id, t, title, help, label, kind, action, onClose, run }: {
  id: string; t: Tr; title: string; help: string; label: string; kind: 'folder' | 'json' | 'any'; action: string; onClose: () => void; run: (path: string) => Promise<void>;
}) {
  const [path, setPath] = useState('');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const go = async () => {
    if (!path.trim() || busy) return;
    setBusy(true); setErr('');
    try { await run(path.trim()); } catch (e) { setErr(String((e as Error).message ?? e)); } finally { setBusy(false); }
  };
  return (
    <Modal id={id} title={title} onClose={onClose} onSubmit={() => void go()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!path.trim() || busy}>{busy && <span className="ou-spinner" />}{action}</button></>}>
      <p className="oa-dlg-text">{help}</p>
      <Field label={label} error={err || undefined}>
        <PathInput value={path} onChange={setPath} placeholder={kind === 'folder' ? t('folderPlaceholder') : t('filePlaceholder')} browse={kind === 'folder' ? api.pickFolder : () => api.pickFile(kind)} label={label} t={t} testid={`${id}-path`} autoFocus />
      </Field>
    </Modal>
  );
}

export function NameDialog({ id, t, title, label, initial, action, onClose, run }: {
  id: string; t: Tr; title: string; label: string; initial: string; action: string; onClose: () => void; run: (name: string) => Promise<void>;
}) {
  const [name, setName] = useState(initial);
  const [err, setErr] = useState('');
  const go = async () => {
    if (!name.trim()) return;
    try { await run(name.trim()); } catch (e) { setErr(String((e as Error).message ?? e)); }
  };
  return (
    <Modal id={id} title={title} onClose={onClose} onSubmit={() => void go()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!name.trim()}>{action}</button></>}>
      <Field label={label} error={err || undefined}><input className="ou-input" aria-label={label} value={name} maxLength={120} onChange={(e) => setName(e.target.value)} autoFocus data-testid={`${id}-name`} /></Field>
    </Modal>
  );
}

export function AcceptDialog({ t, tErr, lang, runId, f, onClose, onDone }: { t: Tr; tErr: TErr; lang: Lang; runId: string; f: Finding; onClose: () => void; onDone: (v: AcceptView) => void }) {
  const [limits] = useState(() => untilLimits(new Date()));
  const [reason, setReason] = useState('');
  const [until, setUntil] = useState(limits.initial);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const ready = !!reason.trim() && !!until && !busy;
  const go = async () => {
    if (!ready) return;
    setBusy(true); setErr('');
    try {
      const off = -new Date(`${until}T12:00:00`).getTimezoneOffset();
      onDone(await api.accept({ id: runId, rule: f.rule, reason: reason.trim(), until, utc_offset_min: Number.isFinite(off) ? off : 0 }));
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="accept" title={t('acceptTitle')} onClose={onClose} onSubmit={() => void go()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!ready}>{t('accept')}</button></>}>
      <p className="oa-dlg-text"><b>{txt(f.title, lang)}</b></p>
      <p className="oa-dlg-text">{t('acceptHelp')}</p>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
      <Field label={t('field.reason')} hint={t('acceptReasonHint')}><textarea className="ou-textarea" rows={3} maxLength={500} aria-label={t('field.reason')} value={reason} onChange={(e) => setReason(e.target.value)} autoFocus data-testid="accept-reason" /></Field>
      <Field label={t('field.until')} hint={t('acceptUntilHint')}><input className="ou-input" type="date" min={limits.min} max={limits.max} aria-label={t('field.until')} value={until} onChange={(e) => setUntil(e.target.value)} data-testid="accept-until" /></Field>
    </Modal>
  );
}

export function AddRuleDialog({ t, catalog, lang, os, existing, onClose, onAdd }: {
  t: Tr; catalog: CatalogEntry[]; lang: Lang; os: string; existing: string[]; onClose: () => void; onAdd: (id: string, check: string) => void;
}) {
  const [check, setCheck] = useState(() => catalog.find((c) => c.os === os)?.id ?? catalog[0]?.id ?? '');
  const [id, setId] = useState(() => { let n = 1; while (existing.includes(`OWN-${String(n).padStart(3, '0')}`)) n++; return `OWN-${String(n).padStart(3, '0')}`; });
  const dup = existing.includes(id.trim());
  return (
    <Modal id="addrule" title={t('addRule')} onClose={onClose} onSubmit={() => { if (id.trim() && !dup) onAdd(id.trim(), check); }}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!id.trim() || dup || !check}>{t('add')}</button></>}>
      <div className="oa-form">
        <Field label={t('col.rule')} error={dup ? t('ruleExists') : undefined}><input className="ou-input ou-mono" aria-label={t('col.rule')} value={id} maxLength={64} onChange={(e) => setId(e.target.value)} autoFocus /></Field>
        <Field label={t('col.check')} wide>
          <select className="ou-select" aria-label={t('col.check')} value={check} onChange={(e) => setCheck(e.target.value)}>
            {['linux', 'windows', 'macos'].map((o) => (
              <optgroup key={o} label={t(`os.${o}` as Key)}>
                {catalog.filter((c) => c.os === o).map((c) => <option key={c.id} value={c.id}>{lang === 'de' ? c.de : c.en} ({c.id})</option>)}
              </optgroup>
            ))}
          </select>
        </Field>
      </div>
    </Modal>
  );
}

export function SettingsDialog({ t, tErr, lang, setLang, theme, setTheme, info, settings, onClose, onSaved }: {
  t: Tr; tErr: TErr; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (t: string) => void; info: Info | null; settings: Settings | null;
  onClose: () => void; onSaved: (s: Settings) => void;
}) {
  const [hide, setHide] = useState(settings?.hide_host ?? false);
  const [keep, setKeep] = useState(String(settings?.keep_runs ?? 50));
  const [err, setErr] = useState('');
  const save = async () => {
    setErr('');
    try { onSaved(await api.saveSettings({ hide_host: hide, keep_runs: Number(keep) })); } catch (e) { setErr(tErr(e)); }
  };
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} className="oa-settings" onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('close')}</button><button type="submit" className="ou-btn ou-primary">{t('save')}</button></>}>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
      <div className="oa-section">
        <div className="oa-form">
          <Field label={t('language')}>
            <select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}>
              <option value="de">Deutsch (Schweiz)</option>
              <option value="en">English (UK)</option>
            </select>
          </Field>
          <Field label={t('theme')}>
            <select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>
              <option value="system">{t('theme.system')}</option>
              <option value="light">{t('theme.light')}</option>
              <option value="dark">{t('theme.dark')}</option>
            </select>
          </Field>
          <label className="ou-check oa-wide"><input type="checkbox" checked={hide} onChange={(e) => setHide(e.target.checked)} /><span>{t('hideHostDefault')}</span></label>
          <Field label={t('keepRuns')} hint={t('keepRunsHint')}><input className="ou-input" type="number" min={1} max={1000} aria-label={t('keepRuns')} value={keep} onChange={(e) => setKeep(e.target.value)} /></Field>
        </div>
      </div>
      <div className="oa-section">
        <h4>{t('shortcuts')}</h4>
        <table className="ou-table ou-dense oa-keys"><tbody>
          {(['F5', 'Ctrl+E', 'Ctrl+F', 'Ctrl+1 … 6', 'Ctrl+S', '↑ ↓ Home End', 'Shift+F10'] as const).map((k, i) => <tr key={k}><td><kbd>{k}</kbd></td><td>{t(`key.${i}` as Key)}</td></tr>)}
        </tbody></table>
      </div>
      {info && (
        <div className="oa-section oa-datapath">
          <h4>{t('dataFolder')}</h4>
          <p className="ou-mono">{info.data}</p>
          <p className="oa-side-note">{t('version', { v: info.version })}</p>
        </div>
      )}
    </Modal>
  );
}
