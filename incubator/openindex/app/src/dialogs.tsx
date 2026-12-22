import { useEffect, useState, type ReactNode } from 'react';
import { api, isDesktop, parseError, type ApiError, type Info, type Settings } from './api';
import type { Lang, Tr } from './i18n';
import { fmtBytes, fmtNumber, lines, type Locale } from './model';
import { Icon } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type TErr = (e: unknown) => string;

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog oi-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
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
    <label className={`ou-field oi-field${wide ? ' oi-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

const fieldError = (err: ApiError | null, fields: string[], tErr: TErr) => (err && fields.includes(String(err.params.field ?? '')) ? tErr(err) : undefined);

export interface FolderForm { include: string; exclude: string; max_mb: string; hidden: boolean; watch: boolean }

export function FolderFields({ f, set, err, tErr, t }: { f: FolderForm; set: (f: FolderForm) => void; err: ApiError | null; tErr: TErr; t: Tr }) {
  return (
    <>
      <Field label={t('include')} hint={t('includeHint')} error={fieldError(err, ['include'], tErr)} wide>
        <textarea className="ou-textarea ou-mono oi-globs" aria-label={t('include')} rows={2} value={f.include} spellCheck={false} onChange={(e) => set({ ...f, include: e.target.value })} />
      </Field>
      <Field label={t('exclude')} hint={t('excludeHint')} error={fieldError(err, ['exclude'], tErr)} wide>
        <textarea className="ou-textarea ou-mono oi-globs" aria-label={t('exclude')} rows={2} value={f.exclude} spellCheck={false} onChange={(e) => set({ ...f, exclude: e.target.value })} />
      </Field>
      <Field label={t('maxMb')} error={fieldError(err, ['max_mb'], tErr)}>
        <input className="ou-input ou-num" aria-label={t('maxMb')} inputMode="numeric" value={f.max_mb} onChange={(e) => set({ ...f, max_mb: e.target.value })} />
      </Field>
      <label className="oi-check oi-align-end">
        <input type="checkbox" checked={f.hidden} onChange={(e) => set({ ...f, hidden: e.target.checked })} />{t('hidden')}
      </label>
      <div className="oi-wide">
        <label className="oi-check">
          <input type="checkbox" data-testid="folder-watch" checked={f.watch} onChange={(e) => set({ ...f, watch: e.target.checked })} />{t('watch')}
        </label>
        <span className="ou-hint">{t('watchHint')}</span>
      </div>
    </>
  );
}

export function folderInput(f: FolderForm) {
  return { include: lines(f.include), exclude: lines(f.exclude), max_mb: Number(f.max_mb) || 0, hidden: f.hidden, watch: f.watch };
}

export function AddFolderDialog({ t, tErr, onClose, onAdded }: { t: Tr; tErr: TErr; onClose: () => void; onAdded: (id: number) => void }) {
  const [path, setPath] = useState('');
  const [f, setF] = useState<FolderForm>({ include: '', exclude: '', max_mb: '100', hidden: false, watch: false });
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const save = async () => {
    if (!path.trim() || busy) return;
    setBusy(true);
    try {
      const r = await api.addFolder({ path: path.trim(), ...folderInput(f) });
      onAdded(r.id);
    } catch (x) { setErr(parseError(x)); } finally { setBusy(false); }
  };
  const pathErr = err && !['include', 'exclude', 'max_mb'].includes(String(err.params.field ?? '')) ? tErr(err) : undefined;
  return (
    <Modal id="add-folder" title={t('addFolderTitle')} onClose={onClose} onSubmit={() => void save()} className="oi-wide-dlg"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!path.trim() || busy}>{busy && <span className="ou-spinner" />}{t('addAndIndex')}</button></>}>
      <div className="oi-form">
        <Field label={t('folderPath')} error={pathErr} wide>
          <div className="oi-path">
            <input className="ou-input ou-mono" aria-label={t('folderPath')} data-testid="folder-path" placeholder={t('folderPlaceholder')} value={path} spellCheck={false} autoFocus onChange={(e) => setPath(e.target.value)} />
            {isDesktop() && <button type="button" className="ou-btn" onClick={() => void api.pickFolder().then((p) => p && setPath(p))}><Icon name="folder" />{t('browse')}</button>}
          </div>
        </Field>
        <FolderFields f={f} set={setF} err={err} tErr={tErr} t={t} />
      </div>
      <p className="oi-dlg-text oi-muted">{t('addFolderNote')}</p>
    </Modal>
  );
}

export function SendDialog({ t, locale, params, onClose, onSend }: {
  t: Tr; locale: Locale; params: Record<string, unknown>; onClose: () => void; onSend: () => void;
}) {
  const ps = (params.passages as { n: number; path: string; cite: string; chars: number }[]) ?? [];
  return (
    <Modal id="send" title={t('confirmSendTitle', { h: String(params.host ?? '') })} onClose={onClose} className="oi-wide-dlg"
      footer={<><button className="ou-btn" onClick={onClose} autoFocus>{t('cancel')}</button><button className="ou-btn ou-primary" onClick={onSend}>{t('sendNow', { n: ps.length })}</button></>}>
      <p className="oi-dlg-text">{t('confirmSendBody')}</p>
      <p className="oi-dlg-text ou-mono" data-testid="send-endpoint">{String(params.endpoint ?? '')}</p>
      <table className="ou-table ou-dense oi-send">
        <tbody>{ps.map((p) => (
          <tr key={p.n}><td className="ou-num">[{p.n}]</td><td className="ou-mono oi-ellipsis" title={p.path}>{p.path}</td><td>{p.cite}</td><td className="ou-num">{fmtNumber(p.chars, locale)}</td></tr>
        ))}</tbody>
      </table>
      <p className="oi-dlg-text oi-muted">{t('confirmSendChars', { c: fmtNumber(Number(params.chars ?? 0), locale) })}</p>
    </Modal>
  );
}

export function SettingsDialog({ t, tErr, lang, setLang, theme, setTheme, info, locale, onClose, onSaved, toast }: {
  t: Tr; tErr: TErr; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (t: string) => void; info: Info | null; locale: Locale;
  onClose: () => void; onSaved: () => void; toast: Notify;
}) {
  const [s, setS] = useState<Settings | null>(null);
  const [exclude, setExclude] = useState('');
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const [models, setModels] = useState<string | null>(null);
  useEffect(() => { api.settings().then((x) => { setS(x); setExclude(x.exclude.join('\n')); }, (e) => setErr(parseError(e))); }, []);
  const g = s?.generation;
  const setG = (k: string, v: unknown) => s && setS({ ...s, generation: { ...s.generation, [k]: v } });
  const save = async (after?: () => Promise<void>) => {
    if (!s || busy) return;
    setBusy(true);
    setErr(null);
    try {
      await api.saveSettings({ ...s, exclude: lines(exclude) });
      if (after) await after(); else onSaved();
    } catch (x) { setErr(parseError(x)); } finally { setBusy(false); }
  };
  const check = () => save(async () => {
    const r = await api.checkEndpoint();
    setModels(t('endpointOk', { m: r.models.length ? r.models.join(', ') : t('endpointNone') }));
  });
  const compact = async () => {
    try { const r = await api.compact(); toast('ok', t('compacted', { s: fmtBytes(r.bytes, locale) })); } catch (x) { toast('error', t('failed'), tErr(x)); }
  };
  const fe = (f: string[]) => fieldError(err, f, tErr);
  return (
    <Modal id="settings" title={t('settingsTitle')} onClose={onClose} onSubmit={() => void save()} className="oi-settings"
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!s || busy}>{t('save')}</button></>}>
      <section className="oi-section">
        <h4>{t('appearance')}</h4>
        <div className="oi-form">
          <Field label={t('language')}>
            <select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="en">English</option><option value="de">Deutsch</option></select>
          </Field>
          <Field label={t('theme')}>
            <select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>
              {['system', 'light', 'dark'].map((x) => <option key={x} value={x}>{t(`theme.${x}` as 'theme.system')}</option>)}
            </select>
          </Field>
        </div>
      </section>
      <section className="oi-section">
        <h4>{t('indexLocation')}</h4>
        <p className="oi-dlg-text ou-mono" data-testid="index-file">{info?.index_file}{info ? ` (${fmtBytes(info.index_bytes, locale)})` : ''}</p>
        <p className="ou-inline-msg ou-warn">{t('indexWarning')} {t('encryptionNote')}</p>
        <Field label={t('globalExclude')} hint={t('excludeHint')} error={fe(['exclude'])} wide>
          <textarea className="ou-textarea ou-mono oi-globs" aria-label={t('globalExclude')} rows={3} value={exclude} spellCheck={false} onChange={(e) => setExclude(e.target.value)} />
        </Field>
        <div className="oi-row"><button type="button" className="ou-btn" onClick={() => void compact()}>{t('compact')}</button><span className="oi-muted">{t('compactHint')}</span></div>
      </section>
      <section className="oi-section">
        <h4>{t('similarityTitle')}</h4>
        <p className="oi-dlg-text oi-muted">{t('similarityBody', { m: info?.embedding.method ?? '', d: info?.embedding.dims ?? '' })}</p>
      </section>
      <section className="oi-section">
        <h4>{t('genTitle')}</h4>
        <p className="oi-dlg-text oi-muted">{t('genNote')}</p>
        {g && (
          <div className="oi-form">
            <label className="oi-check oi-wide"><input type="checkbox" data-testid="gen-enabled" checked={g.enabled} onChange={(e) => setG('enabled', e.target.checked)} />{t('genEnable')}</label>
            <Field label={t('genEndpoint')} hint={t('genEndpointHint')} error={fe(['endpoint'])} wide>
              <input className="ou-input ou-mono" aria-label={t('genEndpoint')} data-testid="gen-endpoint" value={g.endpoint} spellCheck={false} placeholder="http://127.0.0.1:8080" onChange={(e) => setG('endpoint', e.target.value)} />
            </Field>
            <Field label={t('genModel')} error={fe(['model'])}>
              <input className="ou-input" aria-label={t('genModel')} data-testid="gen-model" value={g.model} spellCheck={false} onChange={(e) => setG('model', e.target.value)} />
            </Field>
            <Field label={t('genPassages')} error={fe(['max_passages'])}>
              <select className="ou-select" aria-label={t('genPassages')} value={g.max_passages} onChange={(e) => setG('max_passages', Number(e.target.value))}>
                {[1, 2, 3, 4, 5, 6, 7, 8].map((n) => <option key={n} value={n}>{n}</option>)}
              </select>
            </Field>
            <div className="oi-row oi-wide">
              <button type="button" className="ou-btn" disabled={!g.endpoint.trim() || busy} onClick={() => void check()}>{t('checkEndpoint')}</button>
              {models && <span className="oi-ok" data-testid="endpoint-models">{models}</span>}
            </div>
          </div>
        )}
        {err && !['exclude', 'endpoint', 'model', 'max_passages'].includes(String(err.params.field ?? '')) && <p className="ou-inline-msg ou-error" role="alert">{tErr(err)}</p>}
      </section>
      <section className="oi-section">
        <h4>{t('shortcuts')}</h4>
        <p className="oi-dlg-text oi-muted">{t('shortcutList')}</p>
      </section>
    </Modal>
  );
}
