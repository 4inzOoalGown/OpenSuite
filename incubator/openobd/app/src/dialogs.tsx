import { useEffect, useState, type ReactNode } from 'react';
import { api, isDesktop, type ClearPrep, type Info, type Settings } from './api';
import type { Key, Lang, Tr } from './i18n';
import { fmtNumber, type Locale } from './model';
import { Icon } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type TErr = (e: unknown) => string;

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog ob-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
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

export function Field({ label, children, wide, hint }: { label: string; children: ReactNode; wide?: boolean; hint?: string }) {
  return (
    <label className={`ou-field ob-field${wide ? ' ob-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

function FolderInput({ value, onChange, t }: { value: string; onChange: (v: string) => void; t: Tr }) {
  return (
    <div className="ob-path">
      <input className="ou-input ou-mono" aria-label={t('targetFolder')} placeholder={t('folderPlaceholder')} value={value} spellCheck={false} data-testid="export-dir"
        onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && (
        <button type="button" className="ou-btn" onClick={() => void api.pickFolder().then((p) => p && onChange(p))}><Icon name="folder" />{t('browse')}</button>
      )}
    </div>
  );
}

export function SettingsDialog({ t, tErr, lang, setLang, theme, setTheme, info, onClose, onSaved }: {
  t: Tr; tErr: TErr; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (t: string) => void; info: Info | null; onClose: () => void; onSaved: (s: Settings) => void;
}) {
  const [s, setS] = useState<Settings | null>(null);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => { api.settings().then(setS, (e) => setErr(tErr(e))); }, []);
  const num = (k: keyof Settings) => (e: React.ChangeEvent<HTMLInputElement>) => setS((x) => x && { ...x, [k]: Number(e.target.value) });
  const save = async () => {
    if (!s) return;
    setBusy(true); setErr('');
    try { onSaved(await api.saveSettings(s)); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} className="ob-settings" onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('close')}</button><button type="submit" className="ou-btn ou-primary" disabled={!s || busy}>{t('save')}</button></>}>
      <div className="ob-form">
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
      </div>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
      {s && (
        <div className="ob-form">
          <Field label={t('set.poll')} hint={t('set.pollHint', { min: 100, max: fmtNumber(10000, lang === 'de' ? 'de-CH' : 'en-GB') })}>
            <input className="ou-input" type="number" min={100} max={10000} step={50} aria-label={t('set.poll')} value={s.poll_interval_ms} onChange={num('poll_interval_ms')} />
          </Field>
          <Field label={t('set.log')} hint={t('set.logHint', { min: 100 })}>
            <input className="ou-input" type="number" min={100} max={60000} step={100} aria-label={t('set.log')} value={s.log_interval_ms} onChange={num('log_interval_ms')} />
          </Field>
          <Field label={t('set.timeout')} hint={t('set.timeoutHint')}>
            <input className="ou-input" type="number" min={200} max={30000} step={100} aria-label={t('set.timeout')} value={s.timeout_ms} onChange={num('timeout_ms')} />
          </Field>
          <Field label={t('set.maxRows')}>
            <input className="ou-input" type="number" min={1000} max={10000000} step={1000} aria-label={t('set.maxRows')} value={s.max_log_rows} onChange={num('max_log_rows')} />
          </Field>
          <div className="ou-setting ob-wide">
            <div>{t('set.clear')}<p>{t('set.clearHint')}</p></div>
            <input type="checkbox" className="ou-switch" aria-label={t('set.clear')} checked={s.allow_clear_dtc} onChange={(e) => setS({ ...s, allow_clear_dtc: e.target.checked })} />
          </div>
          <div className="ou-setting ob-wide">
            <div>{t('set.garage')}<p>{t('set.garageHint')}</p></div>
            <input type="checkbox" className="ou-switch" aria-label={t('set.garage')} checked={s.garage} onChange={(e) => setS({ ...s, garage: e.target.checked })} />
          </div>
        </div>
      )}
      {info && (
        <div className="ob-props-grid">
          <span>{t('dataFolder')}</span><code className="ou-mono">{info.data}</code>
          <span>{t('version', { v: info.version })}</span><span />
        </div>
      )}
    </Modal>
  );
}

export function ClearDialog({ t, tErr, prep, onClose, onDone }: { t: Tr; tErr: TErr; prep: ClearPrep; onClose: () => void; onDone: (ecus: string[]) => void }) {
  const [ack, setAck] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const run = async () => {
    setBusy(true); setErr('');
    try {
      const r = await api.clearDtcs(prep.token);
      onDone(r.result.acknowledged_by);
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="clear" title={t('clearTitle')} onClose={onClose} className="ob-clear-dlg"
      footer={<><button className="ou-btn" onClick={onClose} autoFocus>{t('cancel')}</button><button className="ou-btn ou-danger" disabled={!ack || busy} onClick={() => void run()}>{busy ? <span className="ou-spinner" /> : null}{t('clearDo')}</button></>}>
      <p className="ob-dlg-text">{t('clearIntro', { v: prep.vin ?? '–' })}</p>
      <ul className="ob-cons">
        {prep.consequences.map((c) => <li key={c}>{t(`cons.${c}` as Key, { s: prep.stored, p: prep.pending })}</li>)}
      </ul>
      <p className={`ou-inline-msg ${prep.engine === 'off' ? 'ou-info' : 'ou-warn'}`}>{t(prep.engine === 'off' ? 'engineOff' : 'engineUnknown')}</p>
      <label className="ou-check ob-ack"><input type="checkbox" checked={ack} onChange={(e) => setAck(e.target.checked)} data-testid="clear-ack" />{t('clearAck')}</label>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
    </Modal>
  );
}

export function ExportDialog({ t, tErr, kind, lang, onClose, onDone, run }: {
  t: Tr; tErr: TErr; kind: 'report' | 'log'; lang: Lang; onClose: () => void; onDone: (paths: string[]) => void;
  run: (dir: string, formats: string[], lang: Lang) => Promise<string[]>;
}) {
  const [dir, setDir] = useState(() => localStorage.getItem('openobd.exportDir') ?? '');
  const [formats, setFormats] = useState<string[]>(kind === 'report' ? ['html', 'md', 'json'] : ['csv']);
  const [rlang, setRlang] = useState<Lang>(lang);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const go = async () => {
    setBusy(true); setErr('');
    try {
      const p = await run(dir.trim(), formats, rlang);
      localStorage.setItem('openobd.exportDir', dir.trim());
      onDone(p);
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  const toggle = (f: string) => setFormats((x) => (x.includes(f) ? x.filter((y) => y !== f) : [...x, f]));
  return (
    <Modal id="export" title={t(kind === 'report' ? 'exportReport' : 'exportLog')} onClose={onClose} onSubmit={() => void go()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={busy || !dir.trim() || !formats.length}>{busy ? <span className="ou-spinner" /> : null}{t('export')}</button></>}>
      <Field label={t('targetFolder')} hint={t('exportHint')} wide><FolderInput value={dir} onChange={setDir} t={t} /></Field>
      {kind === 'report' && (
        <>
          <fieldset className="ob-fieldset">
            <legend className="ou-label">{t('formats')}</legend>
            {(['html', 'md', 'json', 'garage'] as const).map((f) => (
              <label key={f} className="ou-check"><input type="checkbox" checked={formats.includes(f)} onChange={() => toggle(f)} data-format={f} />{t(`fmt.${f}`)}</label>
            ))}
            {formats.includes('garage') && <span className="ou-hint">{t('garageHint')}</span>}
          </fieldset>
          <Field label={t('reportLang')}>
            <select className="ou-select" aria-label={t('reportLang')} value={rlang} onChange={(e) => setRlang(e.target.value as Lang)}>
              <option value="de">Deutsch</option>
              <option value="en">English</option>
            </select>
          </Field>
        </>
      )}
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
    </Modal>
  );
}

export function ReportDialog({ t, tErr, onClose, onDone }: { t: Tr; tErr: TErr; onClose: () => void; onDone: (id: number) => void }) {
  const [notes, setNotes] = useState('');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const go = async () => {
    setBusy(true); setErr('');
    try { onDone((await api.reportCreate(notes)).id); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="report" title={t('createReportTitle')} onClose={onClose} onSubmit={() => void go()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={busy}>{busy ? <span className="ou-spinner" /> : null}{t('createReport')}</button></>}>
      <p className="ob-dlg-text">{t('createReportHelp')}</p>
      <Field label={t('notes')} wide>
        <textarea className="ou-textarea" rows={4} aria-label={t('notes')} placeholder={t('notesPlaceholder')} value={notes} onChange={(e) => setNotes(e.target.value)} />
      </Field>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
    </Modal>
  );
}

export const localeOf = (l: Lang): Locale => (l === 'de' ? 'de-CH' : 'en-GB');
