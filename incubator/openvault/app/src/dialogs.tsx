import { useEffect, useRef, useState, type ReactNode } from 'react';
import { api, ApiError, isDesktop, parseError, type Detail, type ImportFormat, type ImportSummary, type ItemInput, type Kdf, type Kind, type Status, type TotpInfo, type VaultSettings } from './api';
import type { Key, Lang, Tr } from './i18n';
import { Ic } from './icons';
import { fmtNumber, linesToList, mib, parseTags, type Locale } from './model';
import { isWeakKdf, KdfFields, StrengthMeter, useStrength } from './views';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string, keep?: boolean) => void;
export type TErr = (e: unknown) => string;

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog ov-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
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
    <label className={`ou-field ov-field${wide ? ' ov-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

function PathInput({ value, onChange, placeholder, browse, label, t, testid }: {
  value: string; onChange: (v: string) => void; placeholder: string; browse: () => Promise<string | null>; label: string; t: Tr; testid: string;
}) {
  return (
    <div className="ov-path">
      <input className="ou-input ou-mono" aria-label={label} placeholder={placeholder} value={value} spellCheck={false} data-testid={testid} onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && <button type="button" className="ou-btn" onClick={() => void browse().then((p) => p && onChange(p))}><Ic name="folder" />{t('browse')}</button>}
    </div>
  );
}

const fieldError = (err: ApiError | null, field: string, tErr: TErr) => (err && err.params.field === field ? tErr(err) : undefined);

export function ItemDialog({ t, tErr, locale, edit, kind, password, folders, tags, defaultFolder, onClose, onSaved }: {
  t: Tr; tErr: TErr; locale: Locale; edit: Detail | null; kind: Kind; password?: string; folders: string[]; tags: string[]; defaultFolder: string; onClose: () => void; onSaved: (id: string, title: string) => void;
}) {
  const k: Kind = edit?.kind ?? kind;
  const [f, setF] = useState(() => ({
    title: edit?.title ?? '', username: edit?.username ?? '', password: password ?? '', urls: (edit?.urls ?? []).join('\n'), totp: '', folder: edit?.folder ?? defaultFolder,
    tags: (edit?.tags ?? []).join(', '), notes: '', favourite: edit?.favourite ?? false,
  }));
  const [notesLoaded, setNotesLoaded] = useState(!edit?.has_notes);
  const [removeTotp, setRemoveTotp] = useState(false);
  const [show, setShow] = useState(!!password);
  const [totpInfo, setTotpInfo] = useState<TotpInfo | null>(null);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const est = useStrength(f.password, [f.username, f.title]);
  const set = (key: keyof typeof f) => (v: string | boolean) => setF((x) => ({ ...x, [key]: v }));
  useEffect(() => {
    if (!f.totp.trim()) { setTotpInfo(null); return; }
    let live = true;
    const h = setTimeout(() => void api.parseOtpauth(f.totp).then((i) => live && setTotpInfo(i), () => live && setTotpInfo(null)), 200);
    return () => { live = false; clearTimeout(h); };
  }, [f.totp]);
  const loadNotes = async () => { if (!edit) return; try { set('notes')((await api.reveal(edit.id, 'notes')).value); setNotesLoaded(true); } catch (e) { setErr(parseError(e)); } };
  const loadPassword = async () => { if (!edit) return; try { set('password')((await api.reveal(edit.id, 'password')).value); setShow(true); } catch (e) { setErr(parseError(e)); } };
  const gen = async () => { try { set('password')((await api.generate(JSON.parse(localStorage.getItem('openvault.generator') ?? '{}'))).password); setShow(true); } catch (e) { setErr(parseError(e)); } };
  const [reading, setReading] = useState(false);
  const readQr = async (read: () => Promise<{ value: string } | null>) => {
    if (reading) return;
    setReading(true);
    try {
      const r = await read();
      if (r) { set('totp')(r.value); setErr((x) => (x?.params.field === 'totp' ? null : x)); }
    } catch (e) {
      const x = parseError(e);
      setErr(new ApiError(x.code, x.message, { ...x.params, field: 'totp' }));
    } finally { setReading(false); }
  };
  const pickQr = () => readQr(async () => { const p = await api.pickFile('image'); return p ? api.readTotpQr(p) : null; });
  const onPaste = useRef<(e: ClipboardEvent) => void>(() => {});
  onPaste.current = (e) => {
    const c = e.clipboardData;
    const image = [...(c?.files ?? [])].find((x) => x.type.startsWith('image/'));
    if (k !== 'login' || !image || c?.getData('text/plain')) return;
    e.preventDefault();
    void readQr(() => api.readTotpQrImage(image));
  };
  useEffect(() => {
    const h = (e: ClipboardEvent) => onPaste.current(e);
    document.addEventListener('paste', h);
    return () => document.removeEventListener('paste', h);
  }, []);
  const valid = f.title.trim() !== '';
  const save = async () => {
    if (!valid || busy) return;
    setBusy(true);
    const item: ItemInput = { title: f.title, username: f.username, urls: linesToList(f.urls), folder: f.folder, tags: parseTags(f.tags), favourite: f.favourite };
    if (!edit) item.kind = k;
    if (!edit || f.password !== '') item.password = f.password;
    if (f.totp.trim()) item.totp = f.totp;
    else if (removeTotp || !edit) item.totp = '';
    if (notesLoaded) item.notes = f.notes;
    try {
      if (edit) { await api.update(edit.id, item); onSaved(edit.id, f.title.trim()); } else { const r = await api.add(item); onSaved(r.id, f.title.trim()); }
    } catch (x) { setErr(parseError(x)); } finally { setBusy(false); }
  };
  const fe = (key: string) => fieldError(err, key, tErr);
  const title = edit ? t('editItem', { n: edit.title }) : k === 'note' ? t('newNote') : t('newLogin');
  return (
    <Modal id="item" title={title} onClose={onClose} className="ov-item-dlg" onSubmit={() => void save()}
      footer={<><span className="ov-foot-note">{t('itemFootNote')}</span><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!valid || busy}>{t('save')}</button></>}>
      {err && !err.params.field && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="ov-form">
        <Field label={`${t('field.title')} *`} error={fe('title')} wide><input className="ou-input" aria-label={t('field.title')} value={f.title} onChange={(x) => set('title')(x.target.value)} autoFocus /></Field>
        {k === 'login' && (
          <>
            <Field label={t('field.username')} error={fe('username')} wide><input className="ou-input" aria-label={t('field.username')} value={f.username} autoComplete="off" spellCheck={false} onChange={(x) => set('username')(x.target.value)} /></Field>
            <Field label={t('field.password')} error={fe('password')} wide hint={edit?.has_password && f.password === '' ? t('pwUnchanged') : undefined}>
              <div className="ov-pwrow">
                <input className="ou-input ou-mono" type={show ? 'text' : 'password'} aria-label={t('field.password')} autoComplete="new-password" spellCheck={false} value={f.password}
                  placeholder={edit?.has_password ? t('pwKeep') : ''} onChange={(x) => set('password')(x.target.value)} data-testid="item-password" />
                <button type="button" className="ou-icon-btn" aria-label={t(show ? 'hide' : 'show')} title={t(show ? 'hide' : 'show')} aria-pressed={show} onClick={() => setShow(!show)}><Ic name={show ? 'eyeoff' : 'eye'} /></button>
                {edit?.has_password && f.password === '' && <button type="button" className="ou-btn" onClick={() => void loadPassword()}>{t('pwLoad')}</button>}
                <button type="button" className="ou-btn" onClick={() => void gen()}><Ic name="dice" />{t('gen.generate')}</button>
              </div>
              <StrengthMeter t={t} est={est} locale={locale} />
            </Field>
            <Field label={t('field.urls')} error={fe('urls')} hint={t('urlsHint')} wide><textarea className="ou-textarea ou-mono" rows={2} aria-label={t('field.urls')} value={f.urls} spellCheck={false} onChange={(x) => set('urls')(x.target.value)} /></Field>
            <Field label={t('field.totp')} error={fe('totp')} hint={edit?.has_totp && !f.totp ? t('totpKeep') : t('totpHint')} wide>
              <div className="ov-pwrow">
                <input className="ou-input ou-mono" aria-label={t('field.totp')} value={f.totp} autoComplete="off" spellCheck={false} placeholder={edit?.has_totp ? t('totpConfigured') : 'otpauth://totp/…'}
                  onChange={(x) => set('totp')(x.target.value)} data-testid="item-totp" />
                <button type="button" className="ou-btn" disabled={reading} onClick={() => void pickQr()} data-testid="totp-qr">{reading ? <span className="ou-spinner" /> : <Ic name="folder" />}{t('totpQr')}</button>
              </div>
            </Field>
            {totpInfo && <p className="ov-side-note ov-wide" data-testid="totp-preview">{t('totpPreview', { i: totpInfo.issuer || '–', a: totpInfo.account || '–', d: totpInfo.digits, p: totpInfo.period, h: totpInfo.algorithm })}</p>}
            {edit?.has_totp && !f.totp && <label className="ov-check ov-wide"><input type="checkbox" checked={removeTotp} onChange={(e) => setRemoveTotp(e.target.checked)} />{t('totpRemove')}</label>}
          </>
        )}
        <Field label={t('field.folder')} error={fe('folder')}>
          <input className="ou-input" aria-label={t('field.folder')} list="ov-folders" value={f.folder} onChange={(x) => set('folder')(x.target.value)} />
          <datalist id="ov-folders">{folders.map((x) => <option key={x} value={x} />)}</datalist>
        </Field>
        <Field label={t('field.tags')} error={fe('tags')} hint={t('tagsHint')}>
          <input className="ou-input" aria-label={t('field.tags')} list="ov-tags" value={f.tags} onChange={(x) => set('tags')(x.target.value)} />
          <datalist id="ov-tags">{tags.map((x) => <option key={x} value={x} />)}</datalist>
        </Field>
        <Field label={k === 'note' ? t('field.noteText') : t('field.notes')} error={fe('notes')} wide>
          {notesLoaded ? <textarea className="ou-textarea" rows={k === 'note' ? 10 : 4} aria-label={t('field.notes')} value={f.notes} onChange={(x) => set('notes')(x.target.value)} data-testid="item-notes" />
            : <div className="ov-notes-locked"><span className="ov-muted">{t('notesKeep')}</span><button type="button" className="ou-btn" onClick={() => void loadNotes()}><Ic name="eye" />{t('notesLoad')}</button></div>}
        </Field>
        <label className="ov-check ov-wide"><input type="checkbox" checked={f.favourite} onChange={(e) => set('favourite')(e.target.checked)} />{t('favourite')}</label>
      </div>
    </Modal>
  );
}

export function FolderDialog({ t, tErr, rename, onClose, onDone }: { t: Tr; tErr: TErr; rename: string | null; onClose: () => void; onDone: (name: string) => void }) {
  const [name, setName] = useState(rename ?? '');
  const [err, setErr] = useState<string | null>(null);
  const save = async () => {
    try {
      if (rename) await api.renameFolder(rename, name.trim()); else await api.addFolder(name.trim());
      onDone(name.trim());
    } catch (e) { setErr(tErr(e)); }
  };
  return (
    <Modal id="folder" title={rename ? t('renameFolderTitle', { n: rename }) : t('newFolder')} onClose={onClose} onSubmit={() => void save()} className="ov-small-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!name.trim()}>{t('save')}</button></>}>
      <Field label={t('field.name')} error={err ?? undefined}><input className="ou-input" aria-label={t('field.name')} value={name} onChange={(e) => setName(e.target.value)} autoFocus /></Field>
    </Modal>
  );
}

export function MoveDialog({ t, tErr, ids, folder, folders, onClose, onDone }: { t: Tr; tErr: TErr; ids: string[]; folder: string; folders: string[]; onClose: () => void; onDone: () => void }) {
  const [f, setF] = useState(folder);
  const [err, setErr] = useState<string | null>(null);
  const save = async () => { try { await api.move(ids, f); onDone(); } catch (e) { setErr(tErr(e)); } };
  return (
    <Modal id="move" title={t('moveTo')} onClose={onClose} onSubmit={() => void save()} className="ov-small-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary">{t('moveNow')}</button></>}>
      <Field label={t('field.folder')} error={err ?? undefined} hint={t('moveHint')}>
        <input className="ou-input" aria-label={t('field.folder')} list="ov-move-folders" value={f} onChange={(e) => setF(e.target.value)} autoFocus />
        <datalist id="ov-move-folders">{folders.map((x) => <option key={x} value={x} />)}</datalist>
      </Field>
    </Modal>
  );
}

export function SettingsDialog({ t, tErr, locale, lang, setLang, theme, setTheme, status, notify, onClose }: {
  t: Tr; tErr: TErr; locale: Locale; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (s: string) => void; status: Status; notify: Notify; onClose: () => void;
}) {
  const [s, setS] = useState<VaultSettings>(status.settings ?? { lock_minutes: 5, clipboard_seconds: 30, lock_on_sleep: true });
  const [err, setErr] = useState<ApiError | null>(null);
  const [cur, setCur] = useState('');
  const [n1, setN1] = useState('');
  const [n2, setN2] = useState('');
  const [kdf, setKdf] = useState<Kdf>(status.kdf ?? status.default_kdf);
  const [weakOk, setWeakOk] = useState(false);
  const [pwErr, setPwErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [calib, setCalib] = useState<string | null>(null);
  const est = useStrength(n1, []);
  const weak = isWeakKdf(kdf);
  const saveSettings = async () => {
    try { await api.saveSettings(s); setErr(null); notify('ok', t('settingsSaved')); } catch (e) { setErr(parseError(e)); }
  };
  const changePw = async () => {
    setBusy(true);
    setPwErr(null);
    try {
      const r = await api.changePassword(cur, n1, kdf, weak && weakOk);
      setCur(''); setN1(''); setN2('');
      notify('ok', t('pwChanged'), t('pwChangedText', { m: mib(r.kdf.m_kib), t: r.kdf.t, ms: fmtNumber(r.ms, locale) }));
    } catch (e) { setPwErr(tErr(e)); } finally { setBusy(false); }
  };
  const calibrate = async () => {
    try {
      const r = await api.calibrate(kdf.m_kib, 1000);
      setKdf({ ...kdf, t: r.kdf.t, p: 1 });
      setCalib(t('calibrated', { t: r.kdf.t, ms: fmtNumber(r.estimated_ms, locale), one: fmtNumber(r.pass_ms, locale) }));
    } catch (e) { setPwErr(tErr(e)); }
  };
  const canPw = !busy && cur !== '' && n1 !== '' && n1 === n2 && (!weak || weakOk);
  const fe = (f: string) => (err && err.params.field === f ? tErr(err) : undefined);
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} className="ov-settings"
      footer={<button type="button" className="ou-btn ou-primary" onClick={onClose}>{t('close')}</button>}>
      <section className="ov-section">
        <h4>{t('appearance')}</h4>
        <div className="ov-form">
          <Field label={t('language')}><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="en">English</option><option value="de">Deutsch</option></select></Field>
          <Field label={t('theme')}><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>{['system', 'light', 'dark'].map((x) => <option key={x} value={x}>{t(`theme.${x}` as Key)}</option>)}</select></Field>
        </div>
      </section>
      <section className="ov-section">
        <h4>{t('security')}</h4>
        <div className="ov-form">
          <Field label={t('lockMinutes')} error={fe('lock_minutes')} hint={t('lockHint')}><input className="ou-input" type="number" min={1} max={720} aria-label={t('lockMinutes')} value={s.lock_minutes} onChange={(e) => setS({ ...s, lock_minutes: Number(e.target.value) })} /></Field>
          <Field label={t('clipSeconds')} error={fe('clipboard_seconds')} hint={t('clipHint')}><input className="ou-input" type="number" min={5} max={600} aria-label={t('clipSeconds')} value={s.clipboard_seconds} onChange={(e) => setS({ ...s, clipboard_seconds: Number(e.target.value) })} /></Field>
          <label className="ov-check ov-wide"><input type="checkbox" checked={s.lock_on_sleep} onChange={(e) => setS({ ...s, lock_on_sleep: e.target.checked })} />{t('lockOnSleep')}</label>
          <p className="ov-side-note ov-wide">{t('lockDetectNote')}</p>
        </div>
        <div className="ov-actions"><button type="button" className="ou-btn" onClick={() => void saveSettings()} data-testid="save-settings">{t('saveSettings')}</button></div>
      </section>
      <section className="ov-section">
        <h4>{t('changeMaster')}</h4>
        <p className="ov-side-note">{t('kdfExplain')}</p>
        {status.kdf && <p className="ov-side-note">{t('kdfCurrent', { m: mib(status.kdf.m_kib), t: status.kdf.t, p: status.kdf.p })}</p>}
        <div className="ov-form">
          <Field label={t('currentMaster')} wide><input className="ou-input ou-mono" type="password" autoComplete="current-password" aria-label={t('currentMaster')} value={cur} onChange={(e) => setCur(e.target.value)} /></Field>
          <Field label={t('newMaster')}><input className="ou-input ou-mono" type="password" autoComplete="new-password" aria-label={t('newMaster')} value={n1} onChange={(e) => setN1(e.target.value)} /></Field>
          <Field label={t('repeatMaster')} error={n2 && n1 !== n2 ? t('mismatch') : undefined}><input className="ou-input ou-mono" type="password" autoComplete="new-password" aria-label={t('repeatMaster')} value={n2} onChange={(e) => setN2(e.target.value)} /></Field>
          <div className="ov-wide"><StrengthMeter t={t} est={est} locale={locale} /></div>
        </div>
        <KdfFields t={t} kdf={kdf} setKdf={setKdf} />
        <div className="ov-actions"><button type="button" className="ou-btn" onClick={() => void calibrate()}><Ic name="clock" />{t('calibrate')}</button>{calib && <span className="ov-side-note">{calib}</span>}</div>
        {weak && <label className="ov-check ov-warn"><input type="checkbox" checked={weakOk} onChange={(e) => setWeakOk(e.target.checked)} />{t('kdfWeakConfirm')}</label>}
        {pwErr && <p className="ou-inline-msg ou-error" role="alert">{pwErr}</p>}
        <div className="ov-actions"><button type="button" className="ou-btn ou-primary" disabled={!canPw} onClick={() => void changePw()}>{busy && <span className="ou-spinner" />}{t('changeMasterNow')}</button></div>
      </section>
      <section className="ov-section ov-about">
        <h4>{t('about')}</h4>
        <p className="ov-side-note">{t('version', { v: status.version })} · {status.path}</p>
        <p className="ov-side-note">{t('notImplemented')}</p>
      </section>
    </Modal>
  );
}

export function ImportDialog({ t, tErr, locale, onClose, onImported }: { t: Tr; tErr: TErr; locale: Locale; onClose: () => void; onImported: (n: string, path: string) => void }) {
  const [path, setPath] = useState('');
  const [format, setFormat] = useState<ImportFormat>('auto');
  const [skip, setSkip] = useState(true);
  const [folder, setFolder] = useState('');
  const [prev, setPrev] = useState<ImportSummary | null>(null);
  const [where, setWhere] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { setPrev(null); }, [path, format, skip, folder]);
  const check = async () => {
    setBusy(true); setErr(null);
    try { setPrev(await api.importPreview(path.trim(), format, skip, folder)); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  const commit = async () => {
    setBusy(true);
    try { const r = await api.importCommit(path.trim(), format, skip, folder); onImported(fmtNumber(r.imported ?? 0, locale), path.trim()); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="import" title={t('importTitle')} onClose={onClose} className="ov-wide-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
        <button type="button" className="ou-btn" disabled={!path.trim() || busy} onClick={() => void check()}>{t('checkFile')}</button>
        <button type="button" className="ou-btn ou-primary" disabled={!prev || !prev.items || busy} onClick={() => void commit()}>{t('importNow', { n: prev?.items ?? 0 })}</button></>}>
      <p className="ov-dlg-text">{t('importHelp')}</p>
      <button type="button" className="ov-linkbtn" aria-expanded={where} onClick={() => setWhere(!where)}>{t('importWhere')}</button>
      {where && (
        <div className="ov-props-grid" data-testid="import-where">
          <span>Chrome</span><div>{t('where.chrome')}</div>
          <span>Edge</span><div>{t('where.edge')}</div>
          <span>Brave</span><div>{t('where.brave')}</div>
          <span>Opera</span><div>{t('where.opera')}</div>
          <span>Firefox</span><div>{t('where.firefox')}</div>
          <span>Safari</span><div>{t('where.safari')}</div>
          <span /><div className="ov-side-note">{t('where.note')}</div>
        </div>
      )}
      <div className="ov-form">
        <Field label={t('importFile')} wide><PathInput value={path} onChange={setPath} placeholder={t('filePlaceholder')} browse={() => api.pickFile('csv')} label={t('importFile')} t={t} testid="import-path" /></Field>
        <Field label={t('importFormat')} hint={t('formatNote')}>
          <select className="ou-select" aria-label={t('importFormat')} value={format} onChange={(e) => setFormat(e.target.value as ImportFormat)}>
            {(['auto', 'generic', 'chromium', 'firefox', 'apple', 'bitwarden', 'keepassxc', 'keepass2'] as const).map((x) => <option key={x} value={x}>{t(`fmt.${x}` as Key)}</option>)}
          </select>
        </Field>
        <Field label={t('importFolder')} hint={t('importFolderHint')}><input className="ou-input" aria-label={t('importFolder')} value={folder} onChange={(e) => setFolder(e.target.value)} /></Field>
        <label className="ov-check ov-wide"><input type="checkbox" checked={skip} onChange={(e) => setSkip(e.target.checked)} />{t('skipDupes')}</label>
      </div>
      <p className="ou-inline-msg ou-warn">{t('importWarn')}</p>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
      {prev && (
        <div className="ov-import" data-testid="import-summary">
          <p className="ou-inline-msg ou-info">{t('importReady', { f: t(`fmt.${prev.format}` as Key), n: prev.items, l: prev.logins, o: prev.notes, x: prev.with_totp, d: prev.duplicates, p: prev.problems.length })}</p>
          {prev.problems.length > 0 && (
            <table className="ou-table ou-dense ov-issues ov-rows"><thead><tr><th>{t('col.row')}</th><th>{t('col.problem')}</th></tr></thead>
              <tbody>{prev.problems.slice(0, 50).map((p, i) => <tr key={i}><td>{p.row}</td><td>{t(`imp.${p.code}` as Key) ?? p.code}{p.field ? ` (${p.field})` : ''}</td></tr>)}</tbody></table>
          )}
          {prev.titles.length > 0 && (
            <table className="ou-table ou-dense ov-issues"><thead><tr><th>{t('col.title')}</th><th>{t('col.username')}</th><th>{t('col.folder')}</th></tr></thead>
              <tbody>{prev.titles.slice(0, 50).map((x, i) => <tr key={i}><td>{x.title}</td><td>{x.username || '–'}</td><td>{x.folder || '–'}</td></tr>)}</tbody></table>
          )}
        </div>
      )}
    </Modal>
  );
}

export function ExportDialog({ t, tErr, locale, notify, onClose }: { t: Tr; tErr: TErr; locale: Locale; notify: Notify; onClose: () => void }) {
  const [bak, setBak] = useState('');
  const [csv, setCsv] = useState('');
  const [ok, setOk] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [done, setDone] = useState<string | null>(null);
  const backup = async () => {
    try { const r = await api.backup(bak.trim()); setErr(null); setDone(t('backupDone', { p: r.path, n: fmtNumber(r.items, locale) })); notify('ok', t('backupDoneTitle'), r.path); } catch (e) { setErr(tErr(e)); }
  };
  const exportCsv = async () => {
    try { const r = await api.exportCsv(csv.trim()); setErr(null); setDone(t('csvDone', { p: r.path, n: fmtNumber(r.items, locale) })); notify('warn', t('csvDoneTitle'), r.path); setOk(false); } catch (e) { setErr(tErr(e)); }
  };
  return (
    <Modal id="export" title={t('exportBackup')} onClose={onClose} className="ov-wide-dlg" footer={<button type="button" className="ou-btn ou-primary" onClick={onClose}>{t('close')}</button>}>
      <section className="ov-section">
        <h4>{t('backupTitle')}</h4>
        <p className="ov-side-note">{t('backupHelp')}</p>
        <div className="ov-path-row">
          <PathInput value={bak} onChange={setBak} placeholder={t('newFilePlaceholder')} browse={() => api.saveFile('vault', 'openvault-backup.ovault')} label={t('backupFile')} t={t} testid="backup-path" />
          <button type="button" className="ou-btn ou-primary" disabled={!bak.trim()} onClick={() => void backup()}>{t('writeBackup')}</button>
        </div>
      </section>
      <section className="ov-section">
        <h4>{t('csvTitle')}</h4>
        <p className="ou-inline-msg ou-error">{t('csvWarn')}</p>
        <div className="ov-path-row">
          <PathInput value={csv} onChange={setCsv} placeholder={t('newFilePlaceholder')} browse={() => api.saveFile('csv', 'openvault-export.csv')} label={t('csvFile')} t={t} testid="csv-path" />
          <button type="button" className="ou-btn ou-danger" disabled={!csv.trim() || !ok} onClick={() => void exportCsv()}>{t('exportCsv')}</button>
        </div>
        <label className="ov-check ov-warn"><input type="checkbox" checked={ok} onChange={(e) => setOk(e.target.checked)} data-testid="csv-confirm" />{t('csvConfirm')}</label>
      </section>
      {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
      {done && <p className="ou-inline-msg ou-ok" role="status" data-testid="export-done">{done}</p>}
    </Modal>
  );
}
