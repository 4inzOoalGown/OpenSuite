import { useEffect, useState, type ReactNode } from 'react';
import { api, isDesktop, parseError, type ApiError, type Engine, type ExportFormat, type Info, type Settings } from './api';
import type { Key, Lang, Tr } from './i18n';
import { langLabel, PSM, splitPaths } from './model';
import { Icon } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type TErr = (e: unknown) => string;

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog oc-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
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

export function Field({ label, error, children, hint }: { label: string; error?: string; children: ReactNode; hint?: string }) {
  return (
    <label className="ou-field oc-field">
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

export function LangChecks({ all, value, onChange, lang, t }: { all: string[]; value: string[]; onChange: (v: string[]) => void; lang: Lang; t: Tr }) {
  if (!all.length) return <p className="oc-muted">{t('noLangs')}</p>;
  return (
    <div className="oc-langs" role="group" aria-label={t('languages')}>
      {all.map((l) => (
        <label key={l} className="ou-check">
          <input type="checkbox" checked={value.includes(l)} onChange={(e) => onChange(e.target.checked ? [...value, l] : value.filter((x) => x !== l))} />
          {langLabel(l, lang)}
        </label>
      ))}
    </div>
  );
}

export function AddDialog({ t, tErr, lang, engine, settings, onClose, onDone }: {
  t: Tr; tErr: TErr; lang: Lang; engine: Engine | null; settings: Settings | null; onClose: () => void;
  onDone: (r: { added: number[]; existing: number[]; rejected: number; queued: boolean }) => void;
}) {
  const [paths, setPaths] = useState('');
  const [folder, setFolder] = useState('');
  const [langs, setLangs] = useState<string[]>(() => (settings?.langs ?? ['eng']).filter((l) => !engine?.found || engine.langs.includes(l)));
  const [queue, setQueue] = useState(!!engine?.found);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    setBusy(true);
    setErr(null);
    try {
      const r = await api.importFiles(splitPaths(paths), folder.trim() || null, queue && !!engine?.found, { langs });
      if (r.rejected.length && !r.added.length && !r.existing.length) {
        setErr(parseError(r.rejected[0].error));
        return;
      }
      onDone({ added: r.added, existing: r.existing, rejected: r.rejected.length, queued: queue && !!engine?.found });
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="add" title={t('addTitle')} onClose={onClose} onSubmit={() => void submit()} footer={<>
      <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
      <button type="submit" className="ou-btn ou-primary" disabled={busy || (!paths.trim() && !folder.trim()) || (queue && !langs.length)}>{busy ? <span className="ou-spinner" /> : null}{queue && engine?.found ? t('addAndRecognise') : t('add')}</button>
    </>}>
      <Field label={t('files')} hint={t('filesHint')}>
        <div className="oc-path">
          <textarea className="ou-textarea ou-mono" rows={4} aria-label={t('files')} data-testid="add-paths" spellCheck={false} value={paths} onChange={(e) => setPaths(e.target.value)} autoFocus />
          {isDesktop() && <button type="button" className="ou-btn" onClick={() => void api.pickFiles().then((p) => p && setPaths((x) => [...splitPaths(x), ...p].join('\n')))}><Icon name="file" />{t('browse')}</button>}
        </div>
      </Field>
      <Field label={t('folder')} hint={t('folderHint')}>
        <div className="oc-path">
          <input className="ou-input ou-mono" aria-label={t('folder')} data-testid="add-folder" spellCheck={false} value={folder} onChange={(e) => setFolder(e.target.value)} />
          {isDesktop() && <button type="button" className="ou-btn" onClick={() => void api.pickFolder().then((p) => p && setFolder(p))}><Icon name="folder" />{t('browse')}</button>}
        </div>
      </Field>
      <div className="ou-field oc-field">
        <span className="ou-label">{t('languages')}</span>
        <LangChecks all={engine?.langs ?? []} value={langs} onChange={setLangs} lang={lang} t={t} />
      </div>
      <label className="ou-check"><input type="checkbox" checked={queue && !!engine?.found} disabled={!engine?.found} onChange={(e) => setQueue(e.target.checked)} />{t('recogniseNow')}</label>
      {!engine?.found && <p className="ou-inline-msg ou-warn">{t('addNoEngine')}</p>}
      {err && <p className="ou-inline-msg ou-error" role="alert">{tErr(err)}</p>}
    </Modal>
  );
}

export function ExportDialog({ t, tErr, name, initial, onClose, onDone }: {
  t: Tr; tErr: TErr; name: string; initial: ExportFormat; onClose: () => void; onDone: (format: ExportFormat, dir: string) => Promise<void>;
}) {
  const [format, setFormat] = useState<ExportFormat>(initial);
  const [dir, setDir] = useState(() => localStorage.getItem('openocr.exportDir') ?? '');
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    setBusy(true);
    setErr(null);
    try {
      await onDone(format, dir.trim());
      localStorage.setItem('openocr.exportDir', dir.trim());
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const formats: ExportFormat[] = ['pdf', 'docx', 'txt', 'json'];
  return (
    <Modal id="export" title={t('exportTitle', { n: name })} onClose={onClose} onSubmit={() => void submit()} footer={<>
      <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
      <button type="submit" className="ou-btn ou-primary" disabled={busy || !dir.trim()}>{busy ? <span className="ou-spinner" /> : null}{t('export')}</button>
    </>}>
      <div className="oc-formats" role="radiogroup" aria-label={t('format')}>
        {formats.map((f) => (
          <label key={f} className={`oc-format${format === f ? ' oc-on' : ''}`}>
            <input type="radio" name="format" value={f} checked={format === f} onChange={() => setFormat(f)} />
            <span><b>{t(`fmt.${f}` as Key)}</b><small>{t(`fmtHint.${f}` as Key)}</small></span>
          </label>
        ))}
      </div>
      <Field label={t('targetFolder')} hint={t('noOverwrite')} error={err && err.params.field === 'dir' ? tErr(err) : undefined}>
        <div className="oc-path">
          <input className="ou-input ou-mono" aria-label={t('targetFolder')} data-testid="export-dir" spellCheck={false} value={dir} onChange={(e) => setDir(e.target.value)} autoFocus />
          {isDesktop() && <button type="button" className="ou-btn" onClick={() => void api.pickFolder().then((p) => p && setDir(p))}><Icon name="folder" />{t('browse')}</button>}
        </div>
      </Field>
      {err && err.params.field !== 'dir' && <p className="ou-inline-msg ou-error" role="alert">{tErr(err)}</p>}
    </Modal>
  );
}

export function SettingsDialog({ t, tErr, lang, setLang, theme, setTheme, info, engine, settings, onClose, onSaved }: {
  t: Tr; tErr: TErr; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (s: string) => void; info: Info | null; engine: Engine | null; settings: Settings | null;
  onClose: () => void; onSaved: (s: Settings, e: Engine) => void;
}) {
  const [s, setS] = useState<Settings | null>(settings);
  const [eng, setEng] = useState<Engine | null>(engine);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { if (!s) api.settings().then(setS, (e) => setErr(parseError(e))); }, []);
  if (!s) return null;
  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => setS({ ...s, [k]: v });
  const setPrep = (k: keyof Settings['prep'], v: boolean) => setS({ ...s, prep: { ...s.prep, [k]: v } });
  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      const saved = await api.saveSettings({ ...s, tesseract_path: s.tesseract_path?.trim() || null });
      const e = await api.engine(true);
      setEng(e);
      onSaved(saved, e);
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const fieldErr = (f: string) => (err && err.params.field === f ? tErr(err) : undefined);
  return (
    <Modal id="settings" title={t('settings')} className="oc-settings" onClose={onClose} onSubmit={() => void save()} footer={<>
      <button type="button" className="ou-btn" onClick={onClose}>{t('close')}</button>
      <button type="submit" className="ou-btn ou-primary" disabled={busy}>{busy ? <span className="ou-spinner" /> : null}{t('save')}</button>
    </>}>
      <div className="oc-grid2">
        <Field label={t('uiLanguage')}>
          <select className="ou-select" aria-label={t('uiLanguage')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}>
            <option value="en">English</option><option value="de">Deutsch</option>
          </select>
        </Field>
        <Field label={t('theme')}>
          <select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>
            <option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option>
          </select>
        </Field>
      </div>
      <h4 className="oc-h">{t('engine')}</h4>
      <Field label={t('tesseractPath')} hint={info?.env_tesseract ? t('envOverride', { p: info.env_tesseract }) : t('tesseractPathHint')} error={fieldErr('tesseract_path')}>
        <div className="oc-path">
          <input className="ou-input ou-mono" aria-label={t('tesseractPath')} data-testid="tesseract-path" spellCheck={false} placeholder={t('autoDetect')} value={s.tesseract_path ?? ''} onChange={(e) => set('tesseract_path', e.target.value)} />
          {isDesktop() && <button type="button" className="ou-btn" onClick={() => void api.pickFile().then((p) => p && set('tesseract_path', p))}><Icon name="file" />{t('browse')}</button>}
        </div>
      </Field>
      <p className={`ou-inline-msg ${eng?.found ? 'ou-ok' : 'ou-warn'}`} data-testid="engine-state">{eng?.found ? t('engineFound', { v: eng.version ?? '', p: eng.path ?? '' }) : t('engineNotFound')}</p>
      <div className="ou-field oc-field">
        <span className="ou-label">{t('defaultLangs')}</span>
        <LangChecks all={eng?.langs ?? []} value={s.langs} onChange={(v) => set('langs', v)} lang={lang} t={t} />
        {fieldErr('langs') && <span className="ou-error-text" role="alert">{fieldErr('langs')}</span>}
      </div>
      <div className="oc-grid2">
        <Field label={t('psm')}>
          <select className="ou-select" aria-label={t('psm')} value={s.psm} onChange={(e) => set('psm', Number(e.target.value))}>
            {PSM.map((p) => <option key={p} value={p}>{t(`psm.${p}` as Key)}</option>)}
          </select>
        </Field>
        <Field label={t('defaultDpi')} hint={t('defaultDpiHint')} error={fieldErr('default_dpi')}>
          <input className="ou-input" type="number" aria-label={t('defaultDpi')} min={50} max={2400} value={s.default_dpi} onChange={(e) => set('default_dpi', Number(e.target.value))} />
        </Field>
        <Field label={t('lowConf')} hint={t('lowConfHint')} error={fieldErr('low_conf')}>
          <input className="ou-input" type="number" aria-label={t('lowConf')} min={0} max={100} value={s.low_conf} onChange={(e) => set('low_conf', Number(e.target.value))} />
        </Field>
        <Field label={t('pageTimeout')} error={fieldErr('page_timeout_s')}>
          <input className="ou-input" type="number" aria-label={t('pageTimeout')} min={5} max={7200} value={s.page_timeout_s} onChange={(e) => set('page_timeout_s', Number(e.target.value))} />
        </Field>
        <Field label={t('jpegQuality')} hint={t('jpegQualityHint')} error={fieldErr('jpeg_quality')}>
          <input className="ou-input" type="number" aria-label={t('jpegQuality')} min={30} max={100} value={s.jpeg_quality} onChange={(e) => set('jpeg_quality', Number(e.target.value))} />
        </Field>
      </div>
      <h4 className="oc-h">{t('prepDefaults')}</h4>
      <div className="oc-langs">
        {(['auto_rotate', 'deskew', 'binarize', 'despeckle'] as const).map((k) => (
          <label key={k} className="ou-check"><input type="checkbox" checked={s.prep[k]} onChange={(e) => setPrep(k, e.target.checked)} />{t(`prep.${k}` as Key)}</label>
        ))}
      </div>
      {err && !err.params.field && <p className="ou-inline-msg ou-error" role="alert">{tErr(err)}</p>}
    </Modal>
  );
}
