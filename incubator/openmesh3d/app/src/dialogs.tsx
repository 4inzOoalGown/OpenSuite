import { useState, type ReactNode } from 'react';
import { api, isDesktop, parseError, type ApiError, type Info, type ObjectSummary, type Settings } from './api';
import type { Key, Lang, Tr } from './i18n';
import { exportName, fmtBytes, unitAbbr } from './model';
import { NumField, type C } from './panels';
import { Icon } from './ui';

export function Modal({ id, title, onClose, children, footer, onSubmit, wide }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; onSubmit: () => void; wide?: boolean;
}) {
  return (
    <dialog className={`ou-dialog om-dialog${wide ? ' om-wide-dlg' : ''}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
      <header id={`${id}-title`}>{title}</header>
      <form onSubmit={(e) => { e.preventDefault(); onSubmit(); }} noValidate>
        <div className="ou-dialog-body">{children}</div>
        <footer>{footer}</footer>
      </form>
    </dialog>
  );
}

function Field({ label, children, hint, error }: { label: string; children: ReactNode; hint?: string; error?: string }) {
  return (
    <label className="ou-field om-field">
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

function Footer({ t, busy, ok, label, onClose, note }: { t: Tr; busy: boolean; ok: boolean; label: string; onClose: () => void; note?: string }) {
  return (
    <>
      {note && <span className="om-foot-note">{note}</span>}
      <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
      <button type="submit" className="ou-btn ou-primary" disabled={!ok || busy} data-testid="dlg-ok">{busy && <span className="ou-spinner" />}{label}</button>
    </>
  );
}

function useBusy() {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<ApiError | null>(null);
  const run = async (f: () => Promise<void>) => {
    if (busy) return;
    setBusy(true); setErr(null);
    try { await f(); } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  return { busy, err, run };
}

function PathInput({ value, onChange, placeholder, browse, label, t, testid }: { value: string; onChange: (v: string) => void; placeholder: string; browse: () => Promise<string | null>; label: string; t: Tr; testid: string }) {
  return (
    <div className="om-path">
      <input className="ou-input ou-mono" aria-label={label} placeholder={placeholder} value={value} spellCheck={false} data-testid={testid} autoFocus onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && <button type="button" className="ou-btn" onClick={() => void browse().then((p) => p && onChange(p))}><Icon name="folder" />{t('browse')}</button>}
    </div>
  );
}

export function OpenDialog({ c, info, onClose, onOpened }: { c: C; info: Info | null; onClose: () => void; onOpened: (objs: ObjectSummary[], ms: number) => void }) {
  const { t } = c;
  const [path, setPath] = useState('');
  const [unit, setUnit] = useState('');
  const { busy, err, run } = useBusy();
  return (
    <Modal id="open" title={t('openTitle')} onClose={onClose}
      onSubmit={() => void run(async () => { const r = await api.open(path.trim(), unit || undefined); onOpened(r.objects, r.ms); })}
      footer={<Footer t={t} busy={busy} ok={!!path.trim()} label={t('open')} onClose={onClose} />}>
      <p className="om-dlg-note">{t('openHint')}</p>
      <Field label={t('pathPlaceholder')} error={err ? c.tErr(err) : undefined}>
        <PathInput value={path} onChange={setPath} placeholder={t('pathPlaceholder')} browse={() => api.pickFile(false)} label={t('pathPlaceholder')} t={t} testid="open-path" />
      </Field>
      <Field label={t('unitOnImport')}>
        <select className="ou-select" value={unit} onChange={(e) => setUnit(e.target.value)} data-testid="open-unit">
          <option value="">{t('unitFromFile')}</option>
          {(info?.units ?? []).map((u) => <option key={u} value={u}>{t(`unit.${u}` as Key)} ({unitAbbr(u)})</option>)}
        </select>
      </Field>
    </Modal>
  );
}

export function ExportDialog({ c, selected, visible, units, onClose, onDone }: { c: C; selected: ObjectSummary | null; visible: ObjectSummary[]; units: string[]; onClose: () => void; onDone: (msg: string) => void }) {
  const { t, locale } = c;
  const [what, setWhat] = useState<'sel' | 'vis'>(selected ? 'sel' : 'vis');
  const [format, setFormat] = useState('stl');
  const [ascii, setAscii] = useState(false);
  const [unit, setUnit] = useState(selected?.unit ?? visible[0]?.unit ?? 'millimeter');
  const [path, setPath] = useState('');
  const { busy, err, run } = useBusy();
  const ids = what === 'sel' && selected ? [selected.id] : visible.map((o) => o.id);
  const name = exportName(what === 'sel' && selected ? selected.name : 'scene', format);
  const swapExt = (p: string, f: string) => (p ? p.replace(/\.(stl|obj|ply|3mf)$/i, '') + `.${f}` : p);
  return (
    <Modal id="export" title={t('exportTitle')} onClose={onClose}
      onSubmit={() => void run(async () => { const r = await api.exportFile(ids, path.trim(), format, ascii, unit); onDone(`${r.path} (${fmtBytes(r.bytes, locale)})`); })}
      footer={<Footer t={t} busy={busy} ok={!!path.trim() && ids.length > 0} label={t('export')} onClose={onClose} note={format === 'stl' ? t('exportNoteStl') : format === '3mf' ? t('exportNote3mf') : undefined} />}>
      <fieldset className="om-set">
        <legend>{t('exportWhat')}</legend>
        <label className="ou-check"><input type="radio" name="what" checked={what === 'sel'} disabled={!selected} onChange={() => setWhat('sel')} />{t('exportSelected')}{selected ? `: ${selected.name}` : ''}</label>
        <label className="ou-check"><input type="radio" name="what" checked={what === 'vis'} onChange={() => setWhat('vis')} data-testid="export-visible" />{t('exportVisible', { n: visible.length })}</label>
      </fieldset>
      <div className="om-form2">
        <Field label={t('format')}>
          <select className="ou-select" value={format} onChange={(e) => { setFormat(e.target.value); setPath((p) => swapExt(p, e.target.value)); }} data-testid="export-format">
            <option value="stl">STL</option><option value="obj">OBJ</option><option value="ply">PLY</option><option value="3mf">3MF</option>
          </select>
        </Field>
        <Field label={t('exportUnit')}>
          <select className="ou-select" value={unit} onChange={(e) => setUnit(e.target.value)}>
            {units.map((u) => <option key={u} value={u}>{t(`unit.${u}` as Key)} ({unitAbbr(u)})</option>)}
          </select>
        </Field>
      </div>
      {(format === 'stl' || format === 'ply') && <label className="ou-check"><input type="checkbox" checked={ascii} onChange={(e) => setAscii(e.target.checked)} />{t('asciiOption')}</label>}
      <Field label={t('exportPath')} error={err ? c.tErr(err) : undefined}>
        <PathInput value={path} onChange={setPath} placeholder={name} browse={() => api.pickFile(true, name)} label={t('exportPath')} t={t} testid="export-path" />
      </Field>
    </Modal>
  );
}

export function SettingsDialog({ c, info, settings, theme, setTheme, setLang, onClose, onSaved }: {
  c: C; info: Info | null; settings: Settings | null; theme: string; setTheme: (t: string) => void; setLang: (l: Lang) => void; onClose: () => void; onSaved: (s: Settings) => void;
}) {
  const { t, locale, lang } = c;
  const [tol, setTol] = useState(settings?.weld_tolerance ?? 1e-6);
  const [unit, setUnit] = useState(settings?.default_unit ?? 'millimeter');
  const { busy, err, run } = useBusy();
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose}
      onSubmit={() => void run(async () => { const s = await api.saveSettings({ weld_tolerance: tol, default_unit: unit }); onSaved(s); })}
      footer={<Footer t={t} busy={busy} ok label={t('save')} onClose={onClose} />}>
      <div className="om-form2">
        <Field label={t('language')}>
          <select className="ou-select" value={lang} onChange={(e) => setLang(e.target.value as Lang)} data-testid="set-lang">
            <option value="en">English</option><option value="de">Deutsch (Schweiz)</option>
          </select>
        </Field>
        <Field label={t('theme')}>
          <select className="ou-select" value={theme} onChange={(e) => setTheme(e.target.value)} data-testid="set-theme">
            {['system', 'light', 'dark'].map((x) => <option key={x} value={x}>{t(`theme.${x}` as Key)}</option>)}
          </select>
        </Field>
        <Field label={t('defaultUnit')}>
          <select className="ou-select" value={unit} onChange={(e) => setUnit(e.target.value)}>
            {(info?.units ?? []).map((u) => <option key={u} value={u}>{t(`unit.${u}` as Key)} ({unitAbbr(u)})</option>)}
          </select>
        </Field>
        <Field label={t('weldTolerance')} hint={t('weldToleranceHint')} error={err ? c.tErr(err) : undefined}>
          <NumField label={t('weldTolerance')} locale={locale} value={tol} min={0} onChange={setTol} />
        </Field>
      </div>
      {info && (
        <div className="om-propsgrid">
          <span>{t('versionLabel')}</span><code>{info.version} · {info.os}</code>
          <span>{t('dataFolder')}</span><code>{info.data}</code>
          <span>{t('booleanEngine')}</span><code>{info.boolean_engine}</code>
        </div>
      )}
    </Modal>
  );
}
