import { useEffect, useState, type ReactNode } from 'react';
import { api, isDesktop, parseError, STORES, type ApiError, type Game, type ImportPreview, type Info, type Plan, type StoreId } from './api';
import type { Key, Lang, Tr } from './i18n';
import { fmtCount, linesToList, parseTags, type Locale } from './model';
import { Icon } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type TErr = (e: unknown) => string;

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog ol-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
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

function Field({ label, error, children, wide, hint }: { label: string; error?: string; children: ReactNode; wide?: boolean; hint?: string }) {
  return (
    <label className={`ou-field ol-field${wide ? ' ol-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

function PathInput({ value, onChange, placeholder, browse, label, t, testid, autoFocus }: {
  value: string; onChange: (v: string) => void; placeholder: string; browse: () => Promise<string | null>; label: string; t: Tr; testid: string; autoFocus?: boolean;
}) {
  return (
    <div className="ol-path">
      <input className="ou-input ou-mono" aria-label={label} placeholder={placeholder} value={value} spellCheck={false} data-testid={testid} autoFocus={autoFocus}
        onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && (
        <button type="button" className="ou-btn" onClick={() => void browse().then((p) => p && onChange(p))}><Icon name="folder" />{t('browse')}</button>
      )}
    </div>
  );
}

const fieldError = (err: ApiError | null, field: string, tErr: TErr) => (err && err.params.field === field ? tErr(err) : undefined);

export function EntryDialog({ t, tErr, game, tags, onClose, onSaved }: {
  t: Tr; tErr: TErr; game: Game | null; tags: string[]; onClose: () => void; onSaved: (key: string, name: string) => void;
}) {
  const e = game?.entry;
  const [f, setF] = useState(() => ({ name: e?.name ?? '', program: e?.program ?? '', args: e?.args ?? '', working_dir: e?.working_dir ?? '', tags: (game?.tags ?? []).join(', ') }));
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const set = (k: keyof typeof f) => (v: string) => setF((x) => ({ ...x, [k]: v }));
  const valid = f.name.trim() !== '' && f.program.trim() !== '';
  const save = async () => {
    if (!valid || busy) return;
    setBusy(true);
    try {
      const r = await api.saveEntry({ id: e?.id ?? null, name: f.name, program: f.program, args: f.args, working_dir: f.working_dir, tags: parseTags(f.tags) });
      onSaved(r.key, r.entry.name);
    } catch (x) { setErr(parseError(x)); } finally { setBusy(false); }
  };
  const fe = (k: string) => fieldError(err, k, tErr);
  return (
    <Modal id="entry" title={game ? t('editEntry', { n: game.name }) : t('addGame')} onClose={onClose} className="ol-entry-dlg" onSubmit={() => void save()}
      footer={<><span className="ol-foot-note">{t('entryFootNote')}</span><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!valid || busy}>{t('save')}</button></>}>
      {err && !err.params.field && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="ol-form">
        <Field label={`${t('field.name')} *`} error={fe('name')} wide><input className="ou-input" aria-label={t('field.name')} value={f.name} onChange={(x) => set('name')(x.target.value)} autoFocus /></Field>
        <Field label={`${t('field.program')} *`} error={fe('program')} hint={t('programHint')} wide>
          <PathInput value={f.program} onChange={set('program')} placeholder={t('programPlaceholder')} browse={() => api.pickFile('program')} label={t('field.program')} t={t} testid="entry-program" />
        </Field>
        <Field label={t('field.args')} error={fe('args')} hint={t('argsHint')} wide><input className="ou-input ou-mono" aria-label={t('field.args')} value={f.args} onChange={(x) => set('args')(x.target.value)} spellCheck={false} /></Field>
        <Field label={t('field.workingDir')} error={fe('working_dir')} hint={t('workingDirHint')} wide>
          <PathInput value={f.working_dir} onChange={set('working_dir')} placeholder={t('folderPlaceholder')} browse={api.pickFolder} label={t('field.workingDir')} t={t} testid="entry-cwd" />
        </Field>
        <Field label={t('col.tags')} error={fe('tags')} hint={t('tagsHint')} wide>
          <input className="ou-input" aria-label={t('col.tags')} value={f.tags} onChange={(x) => set('tags')(x.target.value)} list="ol-entry-tags" />
          <datalist id="ol-entry-tags">{tags.map((x) => <option key={x} value={x} />)}</datalist>
        </Field>
      </div>
    </Modal>
  );
}

export function LaunchDialog({ t, game, plan, onClose, onLaunch }: { t: Tr; game: Game; plan: Plan; onClose: () => void; onLaunch: () => Promise<void> }) {
  const [busy, setBusy] = useState(false);
  return (
    <Modal id="launch" title={t('confirmTitle', { n: game.name })} onClose={onClose} className="ol-launch-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose} autoFocus>{t('cancel')}</button><button type="button" className="ou-btn ou-primary" disabled={busy} onClick={() => { setBusy(true); void onLaunch().finally(() => setBusy(false)); }}><Icon name="play" />{t('startNow')}</button></>}>
      <p className="ol-dlg-text">{t('confirmBody')}</p>
      <div className="ol-props-grid">
        <span>{t('field.program')}</span><code className="ou-mono" data-testid="confirm-program">{plan.program}</code>
        <span>{t('field.args')}</span><code className="ou-mono">{plan.args.length ? plan.args.map((a, i) => <span key={i} className="ol-arg">{a}</span>) : t('noArgs')}</code>
        <span>{t('field.workingDir')}</span><code className="ou-mono">{plan.cwd ?? t('cwdDefault')}</code>
        <span>{t('fullCommand')}</span><code className="ou-mono" data-testid="confirm-command">{plan.display}</code>
      </div>
      {plan.warnings.map((w) => <div key={w} className="ou-inline-msg ou-warn">{t(`warn.${w}` as Key)}</div>)}
      <p className="ol-side-note">{plan.tracked ? t('trackedNote') : t('untrackedShortcut')} {t('confirmOnce')}</p>
    </Modal>
  );
}

export function ExportDialog({ t, tErr, onClose, onDone }: { t: Tr; tErr: TErr; onClose: () => void; onDone: (title: string, text: string) => void }) {
  const [dir, setDir] = useState(() => localStorage.getItem('openlauncher.exportDir') ?? '');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const run = async () => {
    if (!dir.trim() || busy) return;
    setBusy(true); setErr('');
    try {
      const r = await api.exportTo(dir.trim());
      localStorage.setItem('openlauncher.exportDir', dir.trim());
      onDone(t('exported', { e: r.entries, m: r.meta, p: r.plays }), r.path);
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="export" title={t('exportTitle')} onClose={onClose} onSubmit={() => void run()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!dir.trim() || busy}>{t('export')}</button></>}>
      <p className="ol-dlg-text">{t('exportHelp')}</p>
      <Field label={t('targetFolder')} error={err || undefined} hint={t('exportHint')}>
        <PathInput value={dir} onChange={setDir} placeholder={t('folderPlaceholder')} browse={api.pickFolder} label={t('targetFolder')} t={t} testid="export-dir" autoFocus />
      </Field>
    </Modal>
  );
}

export function ImportDialog({ t, tErr, locale, onClose, onImported }: { t: Tr; tErr: TErr; locale: Locale; onClose: () => void; onImported: (m: string) => void }) {
  const [path, setPath] = useState('');
  const [p, setP] = useState<ImportPreview | null>(null);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  const check = async () => {
    if (!path.trim()) return;
    setBusy(true); setErr(''); setP(null);
    try { setP(await api.importPreview(path.trim())); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  const commit = async () => {
    setBusy(true);
    try {
      const r = await api.importCommit(path.trim());
      onImported(t('importDone', { n: r.entries_new, c: r.entries_changed, m: r.meta, p: r.plays }));
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  const ok = p && p.issues.length === 0;
  return (
    <Modal id="import" title={t('importTitle')} onClose={onClose} className="ol-wide-dlg" onSubmit={() => void check()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn" disabled={!path.trim() || busy}>{t('checkFile')}</button><button type="button" className="ou-btn ou-primary" disabled={!ok || busy} onClick={() => void commit()}>{t('importNow')}</button></>}>
      <p className="ol-dlg-text">{t('importHelp')}</p>
      <Field label={t('importFile')} error={err || undefined}>
        <PathInput value={path} onChange={(v) => { setPath(v); setP(null); }} placeholder={t('filePlaceholder')} browse={() => api.pickFile('json')} label={t('importFile')} t={t} testid="import-path" autoFocus />
      </Field>
      {p && (
        <div className="ol-import-summary" data-testid="import-summary">
          <div className={`ou-inline-msg ${ok ? 'ou-ok' : 'ou-error'}`}>{ok ? t('importReady', { n: p.new_entries.length, c: p.changed_entries.length, m: p.meta_changes, p: p.new_plays }) : t('importBlocked', { n: p.issues.length })}</div>
          <div className="ou-props ol-props">
            <span className="ou-key">{t('exportedAt')}</span><span className="ou-val">{p.exported_at || '–'}</span>
            <span className="ou-key">{t('newEntries')}</span><span className="ou-val">{p.new_entries.join(', ') || '–'}</span>
            <span className="ou-key">{t('changedEntries')}</span><span className="ou-val">{p.changed_entries.join(', ') || '–'}</span>
            <span className="ou-key">{t('sameEntries')}</span><span className="ou-val">{fmtCount(p.same_entries, locale)}</span>
            <span className="ou-key">{t('knownPlays')}</span><span className="ou-val">{fmtCount(p.known_plays, locale)}</span>
          </div>
          {p.issues.length > 0 && (
            <table className="ou-table ou-dense ol-issues">
              <thead><tr><th>{t('col.where')}</th><th>{t('col.problem')}</th></tr></thead>
              <tbody>{p.issues.map((i, n) => <tr key={n} className="ol-bad-row"><td className="ou-mono">{i.at}</td><td>{tErr(i)}</td></tr>)}</tbody>
            </table>
          )}
          <p className="ol-side-note">{t('importConfirmNote')}</p>
        </div>
      )}
    </Modal>
  );
}

export function SettingsDialog({ t, tErr, lang, setLang, theme, setTheme, info, focusStore, onClose, onSaved }: {
  t: Tr; tErr: TErr; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (t: string) => void; info: Info | null; focusStore?: StoreId;
  onClose: () => void; onSaved: () => void;
}) {
  const [dirs, setDirs] = useState<Partial<Record<StoreId, string>> | null>(null);
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    api.settings().then((s) => setDirs(Object.fromEntries(STORES.map((k) => [k, (s.extra_dirs[k] ?? []).join('\n')]))), (e) => setErr(tErr(e)));
  }, []);
  const save = async () => {
    if (!dirs) return;
    setBusy(true); setErr('');
    try {
      await api.saveSettings(Object.fromEntries(STORES.map((k) => [k, linesToList(dirs[k] ?? '')])));
      onSaved();
    } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} className="ol-settings" onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('close')}</button><button type="submit" className="ou-btn ou-primary" disabled={!dirs || busy}>{t('saveFolders')}</button></>}>
      <div className="ol-section">
        <div className="ol-form">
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
      </div>
      <div className="ol-section">
        <h4>{t('storeFolders')}</h4>
        <p className="ol-side-note">{t('storeFoldersHelp')}</p>
        {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
        {dirs && STORES.map((s) => (
          <Field key={s} label={t(`store.${s}` as Key)} hint={t(`folderHint.${s}` as Key)}>
            <textarea className="ou-textarea ou-mono ol-dirs" rows={2} aria-label={t('foldersFor', { s: t(`store.${s}` as Key) })} value={dirs[s] ?? ''} spellCheck={false}
              autoFocus={s === focusStore} onChange={(e) => setDirs((d) => ({ ...d, [s]: e.target.value }))} />
          </Field>
        ))}
      </div>
      {info && (
        <div className="ol-section ol-datapath">
          <h4>{t('dataFolder')}</h4>
          <p className="ou-mono">{info.data}</p>
          <p className="ol-side-note">{t('version', { v: info.version })}</p>
        </div>
      )}
    </Modal>
  );
}
