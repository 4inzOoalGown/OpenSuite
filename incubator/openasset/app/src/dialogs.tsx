import { useEffect, useState, type ReactNode } from 'react';
import { api, isDesktop, type Asset, type CacheStats, type GroupKind, type Info } from './api';
import type { Lang, Tr } from './i18n';
import { fmtBytes, listLines, type Locale } from './model';
import { Icon } from './ui';
import { PreviewPane } from './Viewer';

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

export function AddFolderDialog({ t, tErr, onClose, onAdded }: { t: Tr; tErr: TErr; onClose: () => void; onAdded: (id: number, path: string, index: boolean) => void }) {
  const [path, setPath] = useState('');
  const [index, setIndex] = useState(true);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    setBusy(true); setErr('');
    try {
      const r = await api.addLibrary(path.trim());
      onAdded(r.id, r.path, index);
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="add-folder" title={t('addFolderTitle')} onClose={onClose} onSubmit={() => void submit()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={busy || !path.trim()}>{t('addFolder')}</button></>}>
      <p className="oa-help">{t('addFolderHelp')}</p>
      <label className="ou-field">
        <span className="ou-label">{t('field.folder')}</span>
        <div className="oa-path">
          <input className="ou-input ou-mono" data-testid="folder-path" aria-label={t('field.folder')} placeholder={t('folderPlaceholder')} value={path} spellCheck={false} autoFocus
            aria-invalid={!!err} onChange={(e) => setPath(e.target.value)} />
          {isDesktop() && <button type="button" className="ou-btn" onClick={() => void api.pickFolder().then((p) => p && setPath(p), (e) => setErr(tErr(e)))}><Icon name="folder" />{t('browse')}</button>}
        </div>
        {err && <span className="ou-error-text" role="alert">{err}</span>}
      </label>
      <label className="ou-check"><input type="checkbox" checked={index} onChange={(e) => setIndex(e.target.checked)} />{t('indexNow')}</label>
    </Modal>
  );
}

export function NameDialog({ t, tErr, kind, initial, ids, id, onClose, onDone }: {
  t: Tr; tErr: TErr; kind: GroupKind; initial?: string; ids?: number[]; id?: number; onClose: () => void; onDone: (name: string) => void;
}) {
  const [name, setName] = useState(initial ?? '');
  const [err, setErr] = useState('');
  const submit = async () => {
    setErr('');
    try {
      if (id != null) await api.renameGroup(kind, id, name);
      else await api.createGroup(kind, name, ids ?? []);
      onDone(name.trim());
    } catch (e) { setErr(tErr(e)); }
  };
  const title = id != null ? t('renameTitle', { n: initial ?? '' }) : t(kind === 'collection' ? 'newCollection' : 'newProject');
  return (
    <Modal id="name" title={title} onClose={onClose} onSubmit={() => void submit()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!name.trim()}>{t(id != null ? 'rename' : 'create')}</button></>}>
      <label className="ou-field">
        <span className="ou-label">{t('field.name')}</span>
        <input className="ou-input" data-testid="group-name" aria-label={t('field.name')} value={name} autoFocus aria-invalid={!!err} onChange={(e) => setName(e.target.value)} maxLength={120} />
        {err ? <span className="ou-error-text" role="alert">{err}</span> : ids && ids.length > 0 ? <span className="ou-hint">{t('groupAddsN', { n: ids.length })}</span> : null}
      </label>
    </Modal>
  );
}

export function SettingsDialog({ t, tErr, lang, setLang, theme, setTheme, info, locale, onClose, onSaved }: {
  t: Tr; tErr: TErr; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (t: string) => void; info: Info | null; locale: Locale;
  onClose: () => void; onSaved: () => void;
}) {
  const [cache, setCache] = useState('');
  const [folders, setFolders] = useState('');
  const [suffixes, setSuffixes] = useState('');
  const [stats, setStats] = useState<CacheStats | null>(null);
  const [log, setLog] = useState<string[]>([]);
  const [err, setErr] = useState('');
  const [loaded, setLoaded] = useState(false);
  const refreshStats = () => { api.cacheStats().then(setStats, () => setStats(null)); api.log().then(setLog, () => setLog([])); };
  useEffect(() => {
    api.settings().then((s) => {
      setCache(String(s.cache_mb)); setFolders(s.texture_folders.join(', ')); setSuffixes(s.texture_suffixes.join(', ')); setLoaded(true);
    }, (e) => setErr(tErr(e)));
    refreshStats();
  }, []);
  const save = async () => {
    setErr('');
    const mb = Number(cache);
    if (!Number.isInteger(mb)) { setErr(t('err.invalid', { field: t('field.cache_mb') })); return; }
    try {
      await api.saveSettings({ cache_mb: mb, texture_folders: listLines(folders), texture_suffixes: listLines(suffixes) });
      onSaved();
    } catch (e) { setErr(tErr(e)); }
  };
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} className="oa-settings" onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('close')}</button><button type="submit" className="ou-btn ou-primary" disabled={!loaded}>{t('save')}</button></>}>
      <div className="oa-form">
        <label className="ou-field"><span className="ou-label">{t('language')}</span>
          <select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}>
            <option value="de">Deutsch (Schweiz)</option>
            <option value="en">English (UK)</option>
          </select>
        </label>
        <label className="ou-field"><span className="ou-label">{t('theme')}</span>
          <select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>
            <option value="system">{t('theme.system')}</option>
            <option value="light">{t('theme.light')}</option>
            <option value="dark">{t('theme.dark')}</option>
          </select>
        </label>
      </div>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
      <h4>{t('thumbCache')}</h4>
      <div className="oa-form">
        <label className="ou-field"><span className="ou-label">{t('field.cache_mb')}</span>
          <input className="ou-input" data-testid="cache-mb" inputMode="numeric" value={cache} onChange={(e) => setCache(e.target.value)} />
          <span className="ou-hint">{t('cacheHint')}</span>
        </label>
        <div className="ou-field"><span className="ou-label">{t('cacheUsed')}</span>
          <span data-testid="cache-stats">{stats ? t('cacheStats', { b: fmtBytes(stats.bytes, locale), n: stats.files, e: stats.errors }) : '–'}</span>
          <button type="button" className="ou-btn oa-fit" onClick={() => void api.clearCache().then(refreshStats)}>{t('clearCache')}</button>
        </div>
      </div>
      <h4>{t('textureRules')}</h4>
      <p className="oa-help">{t('textureRulesHelp')}</p>
      <label className="ou-field"><span className="ou-label">{t('field.texture_folders')}</span>
        <input className="ou-input" value={folders} onChange={(e) => setFolders(e.target.value)} spellCheck={false} />
      </label>
      <label className="ou-field"><span className="ou-label">{t('field.texture_suffixes')}</span>
        <textarea className="ou-textarea" rows={2} value={suffixes} onChange={(e) => setSuffixes(e.target.value)} spellCheck={false} />
      </label>
      <h4>{t('previewLog')}</h4>
      {log.length ? <pre className="oa-log" data-testid="preview-log">{log.slice(-20).join('\n')}</pre> : <p className="oa-help">{t('logEmpty')}</p>}
      {info && <>
        <h4>{t('dataFolder')}</h4>
        <p className="ou-mono oa-wrap">{info.data}</p>
        <p className="oa-help">{t('version', { v: info.version })} · {info.fts5 ? t('ftsOn') : t('ftsOff')}</p>
      </>}
    </Modal>
  );
}

export function PreviewDialog({ asset, t, tErr, locale, thumb, onClose }: { asset: Asset; t: Tr; tErr: TErr; locale: Locale; thumb?: string; onClose: () => void }) {
  return (
    <Modal id="preview" title={asset.name} onClose={onClose} className="oa-preview-dialog"
      footer={<><span className="ou-muted oa-grow oa-trunc ou-mono">{asset.path}</span><button type="button" className="ou-btn" onClick={onClose} autoFocus>{t('close')}</button></>}>
      <div className={`oa-bigview oa-pk-${asset.kind}`}><PreviewPane asset={asset} t={t} tErr={tErr} locale={locale} thumb={thumb} large /></div>
    </Modal>
  );
}
