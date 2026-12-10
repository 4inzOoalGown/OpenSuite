import { useState, type ReactNode } from 'react';
import { api, isDesktop, parseError, type ApiError, type Info, type Preview } from './api';
import type { Key, Lang, Tr } from './i18n';
import { fmtCount, fmtOpt, type Locale } from './model';
import { Icon } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type TErr = (e: unknown) => string;

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog of-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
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
    <label className="ou-field of-field">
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
    <div className="of-path">
      <input className="ou-input ou-mono" aria-label={label} placeholder={placeholder} value={value} spellCheck={false} data-testid={testid} autoFocus={autoFocus}
        onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && (
        <button type="button" className="ou-btn" onClick={() => void browse().then((p) => p && onChange(p)).catch(() => undefined)}><Icon name="folder" />{t('browse')}</button>
      )}
    </div>
  );
}

export function ImportDialog({ t, tErr, locale, onClose, onImported }: {
  t: Tr; tErr: TErr; locale: Locale; onClose: () => void; onImported: (id: number, name: string) => void;
}) {
  const [path, setPath] = useState('');
  const [preview, setPreview] = useState<Preview | null>(null);
  const [proc, setProc] = useState<string | null>(null);
  const [name, setName] = useState('');
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const check = async (p = path) => {
    if (!p.trim()) return;
    setBusy(true);
    setErr(null);
    try {
      const r = await api.importPreview(p.trim());
      setPreview(r);
      setProc(r.format === 'presentmon' ? r.processes[0]?.key ?? null : null);
      setName(r.format === 'presentmon' ? r.processes[0]?.app ?? '' : r.app);
    } catch (e) { setPreview(null); setErr(parseError(e)); } finally { setBusy(false); }
  };
  const doImport = async () => {
    if (!preview || busy) return;
    setBusy(true);
    try {
      const r = await api.importFile(path.trim(), proc, name);
      onImported(r.id, r.summary.name);
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const stats = (s: { frames: number; avg_fps: number; low1_fps: number }) => t('previewStats', { n: fmtCount(s.frames, locale), f: fmtOpt(s.avg_fps, locale, 1), l: fmtOpt(s.low1_fps, locale, 1) });
  return (
    <Modal id="import" title={t('importTitle')} onClose={onClose} className="of-import-dlg" onSubmit={() => void (preview ? doImport() : check())}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
        <button type="button" className="ou-btn" disabled={!path.trim() || busy} onClick={() => void check()}>{t('preview')}</button>
        <button type="submit" className="ou-btn ou-primary" disabled={!preview || busy} data-testid="import-commit">{t('importBtn')}</button></>}>
      <Field label={t('importPath')}>
        <PathInput value={path} onChange={(v) => { setPath(v); setPreview(null); }} placeholder={t('importPh')} label={t('importPath')} t={t} testid="import-path" autoFocus
          browse={async () => { const p = await api.pickFile('csv'); if (p) void check(p); return p; }} />
      </Field>
      {err && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      {preview?.format === 'presentmon' && (
        <>
          <p className="of-note" data-testid="import-format">{t('formatPm', { v: preview.version, c: preview.column })}</p>
          <table className="ou-table ou-dense of-procs">
            <thead><tr><th /><th>{t('importProcess')}</th><th className="ou-num">{t('col.frames')}</th><th className="ou-num">{t('col.avg')}</th><th className="ou-num">{t('col.low1')}</th></tr></thead>
            <tbody>{preview.processes.map((p) => (
              <tr key={p.key} aria-selected={proc === p.key} onClick={() => { setProc(p.key); setName(p.app); }}>
                <td><input type="radio" name="proc" aria-label={p.key} checked={proc === p.key} onChange={() => { setProc(p.key); setName(p.app); }} /></td>
                <td>{p.app} <span className="of-muted">({p.pid})</span></td>
                <td className="ou-num">{fmtCount(p.frames, locale)}</td>
                <td className="ou-num">{fmtOpt(p.stats.avg_fps, locale, 1)}</td>
                <td className="ou-num">{fmtOpt(p.stats.low1_fps, locale, 1)}</td>
              </tr>
            ))}</tbody>
          </table>
          {preview.bad_rows > 0 && <p className="of-warn">{t('warn.bad_rows', { n: preview.bad_rows })}</p>}
        </>
      )}
      {preview?.format === 'mangohud' && (
        <>
          <p className="of-note" data-testid="import-format">{t('formatMh', { a: preview.app })} · {stats(preview.stats)}</p>
          {preview.sampled && <p className="ou-inline-msg ou-warn">{t('sampledNote')}</p>}
          {preview.system && <p className="of-muted">{[preview.system.os, preview.system.cpu, ...preview.system.gpus].filter(Boolean).join(' · ')}</p>}
        </>
      )}
      {preview && (
        <Field label={t('importAs')}>
          <input className="ou-input" aria-label={t('importAs')} value={name} onChange={(e) => setName(e.target.value)} />
        </Field>
      )}
    </Modal>
  );
}

export const FORMATS = ['csv', 'telemetry', 'json', 'md', 'html'] as const;

export function ExportDialog({ t, tErr, ids, lang, onClose, onDone }: {
  t: Tr; tErr: TErr; ids: number[]; lang: Lang; onClose: () => void; onDone: (files: string[]) => void;
}) {
  const compare = ids.length > 1;
  const avail = compare ? ['md', 'html'] : [...FORMATS];
  const [dir, setDir] = useState(() => localStorage.getItem('openfps.exportDir') ?? '');
  const [formats, setFormats] = useState<string[]>(() => compare ? ['md', 'html'] : ['csv', 'json', 'html']);
  const [rlang, setRlang] = useState<string>(lang);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const run = async () => {
    if (!dir.trim() || !formats.length || busy) return;
    setBusy(true);
    try {
      const r = await api.exportTo(ids, dir.trim(), formats, rlang);
      localStorage.setItem('openfps.exportDir', dir.trim());
      onDone(r.files);
    } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="export" title={t(compare ? 'exportCompareTitle' : 'exportTitle')} onClose={onClose} onSubmit={() => void run()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!dir.trim() || !formats.length || busy}>{t('exportBtn')}</button></>}>
      <Field label={t('exportDir')}>
        <PathInput value={dir} onChange={setDir} placeholder={t('exportDirPh')} label={t('exportDir')} t={t} testid="export-dir" autoFocus browse={api.pickFolder} />
      </Field>
      <fieldset className="of-checks">
        <legend className="ou-label">{t('exportFormats')}</legend>
        {avail.map((f) => (
          <label key={f} className="ou-check">
            <input type="checkbox" checked={formats.includes(f)} data-format={f}
              onChange={(e) => setFormats((x) => (e.target.checked ? [...x, f] : x.filter((y) => y !== f)))} />{t(`fmt.${f}` as Key)}
          </label>
        ))}
      </fieldset>
      <Field label={t('exportLang')}>
        <select className="ou-select" aria-label={t('exportLang')} value={rlang} onChange={(e) => setRlang(e.target.value)}>
          <option value="en">{t('lang.en')}</option><option value="de">{t('lang.de')}</option>
        </select>
      </Field>
      {err && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
    </Modal>
  );
}

export function RenameDialog({ t, tErr, name, onClose, onSave }: { t: Tr; tErr: TErr; name: string; onClose: () => void; onSave: (n: string) => Promise<void> }) {
  const [v, setV] = useState(name);
  const [err, setErr] = useState<string | null>(null);
  return (
    <Modal id="rename" title={t('renameTitle')} onClose={onClose} onSubmit={() => void onSave(v).catch((e) => setErr(tErr(e)))}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!v.trim()}>{t('save')}</button></>}>
      <Field label={t('recName')} error={err ?? undefined}>
        <input className="ou-input" aria-label={t('recName')} value={v} autoFocus onChange={(e) => setV(e.target.value)} />
      </Field>
    </Modal>
  );
}

export function SettingsDialog({ t, lang, setLang, theme, setTheme, info, onClose }: {
  t: Tr; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (t: string) => void; info: Info | null; onClose: () => void;
}) {
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} footer={<button type="button" className="ou-btn ou-primary" onClick={onClose}>{t('close')}</button>}>
      <div className="of-form2">
        <Field label={t('language')}>
          <select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}>
            <option value="en">{t('lang.en')}</option><option value="de">{t('lang.de')}</option>
          </select>
        </Field>
        <Field label={t('theme')}>
          <select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>
            <option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option>
          </select>
        </Field>
      </div>
      {info && (
        <div className="ou-props of-about">
          <span className="ou-key">{t('version')}</span><span className="ou-val">OpenFPS {info.version}</span>
          <span className="ou-key">{t('dataFolder')}</span><span className="ou-val ou-mono">{info.data}</span>
          <span className="ou-key">{t('database')}</span><span className="ou-val ou-mono">{info.db}</span>
        </div>
      )}
    </Modal>
  );
}
