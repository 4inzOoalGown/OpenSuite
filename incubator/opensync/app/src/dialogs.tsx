import { useState, type ReactNode } from 'react';
import { api, isDesktop, parseError, type ApiError, type Device, type Discovery, type Info, type PendingFolder } from './api';
import type { Lang, Tr } from './i18n';
import { groupId, shortId, validId } from './model';
import { Icon } from './ui';

export type Notify = (kind: 'ok' | 'warn' | 'error' | 'info', title: string, text?: string) => void;
export type TErr = (e: unknown) => string;

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog os-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} aria-labelledby={`${id}-title`} data-dialog={id}>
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
    <label className={`ou-field os-field${wide ? ' os-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

function PathInput({ value, onChange, label, t, testid, autoFocus }: { value: string; onChange: (v: string) => void; label: string; t: Tr; testid: string; autoFocus?: boolean }) {
  return (
    <div className="os-path">
      <input className="ou-input ou-mono" aria-label={label} placeholder={t('pathPlaceholder')} value={value} spellCheck={false} data-testid={testid} autoFocus={autoFocus}
        onChange={(e) => onChange(e.target.value)} />
      {isDesktop() && <button type="button" className="ou-btn" onClick={() => void api.pickFolder().then((p) => p && onChange(p))}><Icon name="folder" />{t('browse')}</button>}
    </div>
  );
}

const fieldError = (err: ApiError | null, field: string, tErr: TErr) => (err && err.params.field === field ? tErr(err) : undefined);

function Footer({ t, onClose, busy, valid, action }: { t: Tr; onClose: () => void; busy: boolean; valid: boolean; action: string }) {
  return (
    <>
      <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
      <button type="submit" className="ou-btn ou-primary" disabled={!valid || busy}>{busy && <span className="ou-spinner" />}{action}</button>
    </>
  );
}

export function DeviceDialog({ t, tErr, info, discovery, prefill, onClose, onDone }: {
  t: Tr; tErr: TErr; info: Info | null; discovery: Discovery | null; prefill?: { id: string; address?: string | null }; onClose: () => void; onDone: (name: string) => void;
}) {
  const [f, setF] = useState({ id: prefill ? groupId(prefill.id) : '', name: '', address: prefill?.address ?? '' });
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const valid = validId(f.id);
  const found = (discovery?.devices ?? []).filter((d) => !d.paired).slice(0, 50);
  const save = async () => {
    if (!valid || busy) return;
    setBusy(true);
    try {
      await api.addDevice(f.id, f.name, f.address);
      onDone(f.name || groupId(f.id).slice(0, 9));
    } catch (x) { setErr(parseError(x)); } finally { setBusy(false); }
  };
  return (
    <Modal id="device" title={t('addDevice')} onClose={onClose} className="os-wide-dlg" onSubmit={() => void save()} footer={<Footer t={t} onClose={onClose} busy={busy} valid={valid} action={t('pair')} />}>
      <p className="os-dlg-text">{t('pairHelp')}</p>
      <div className="os-idbox">
        <span>{t('thisDeviceId')}</span>
        <code className="ou-mono" data-testid="own-id">{info?.id_grouped ?? '…'}</code>
      </div>
      {err && !err.params.field && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="os-form">
        <Field label={`${t('field.deviceId')} *`} error={fieldError(err, 'id', tErr) ?? (f.id && !valid ? t('idInvalid') : undefined)} hint={t('deviceIdHint')} wide>
          <input className="ou-input ou-mono" aria-label={t('field.deviceId')} data-testid="device-id" value={f.id} spellCheck={false} autoFocus={!prefill} onChange={(e) => setF({ ...f, id: e.target.value })} />
        </Field>
        <Field label={t('field.name')} error={fieldError(err, 'name', tErr)}>
          <input className="ou-input" aria-label={t('field.name')} value={f.name} autoFocus={!!prefill} onChange={(e) => setF({ ...f, name: e.target.value })} />
        </Field>
        <Field label={t('field.address')} error={fieldError(err, 'address', tErr)} hint={t('addressHint')}>
          <input className="ou-input ou-mono" aria-label={t('field.address')} data-testid="device-address" placeholder="192.168.1.20:22700" value={f.address} spellCheck={false} onChange={(e) => setF({ ...f, address: e.target.value })} />
        </Field>
      </div>
      <div className="os-found" data-testid="found">
        <span className="ou-label">{t('foundTitle')}</span>
        {!info?.discovery ? <span className="ou-hint">{t('foundOff')}</span>
          : found.length === 0 ? <span className="ou-hint">{discovery?.status.error ? t('discoveryError', { e: discovery.status.error }) : t('foundNone')}</span> : (
            <>
              <ul>
                {found.map((d) => (
                  <li key={`${d.id}|${d.addresses.join()}`}>
                    <span className="ou-trunc" title={d.name}>{d.name || t('foundUnnamed')}</span>
                    <span className="ou-mono os-muted">{shortId(d.id)}</span>
                    <span className="ou-mono ou-trunc" title={d.addresses.join('\n')}>{d.addresses[0]}</span>
                    <button type="button" className="ou-btn os-small" onClick={() => setF({ ...f, address: d.addresses[0] })}>{t('useAddress')}</button>
                  </li>
                ))}
              </ul>
              <span className="ou-hint">{t('foundHint')}</span>
            </>
          )}
      </div>
      {valid && <p className="os-verify" data-testid="verify-id">{t('compareId')} <code className="ou-mono">{groupId(f.id)}</code></p>}
    </Modal>
  );
}

export function FolderDialog({ t, tErr, devices, accept, onClose, onDone }: {
  t: Tr; tErr: TErr; devices: Device[]; accept?: PendingFolder; onClose: () => void; onDone: (id: string, label: string) => void;
}) {
  const [f, setF] = useState({ path: '', label: accept?.label ?? '', id: accept?.id ?? '', create: true, devices: accept ? [accept.device] : [] as string[] });
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const valid = f.path.trim() !== '';
  const save = async () => {
    if (!valid || busy) return;
    setBusy(true);
    try {
      const r = accept ? await api.acceptFolder(accept.id, accept.device, f.path, f.label, f.create) : await api.addFolder(f.path, f.label, f.id, f.devices, f.create);
      onDone(r.id, f.label || r.id);
    } catch (x) { setErr(parseError(x)); } finally { setBusy(false); }
  };
  const from = accept ? devices.find((d) => d.id === accept.device) : undefined;
  return (
    <Modal id="folder" title={accept ? t('acceptFolderTitle', { n: accept.label || accept.id }) : t('addFolder')} onClose={onClose} className="os-wide-dlg" onSubmit={() => void save()}
      footer={<Footer t={t} onClose={onClose} busy={busy} valid={valid} action={accept ? t('accept') : t('add')} />}>
      {accept && <p className="os-dlg-text">{t('acceptHelp', { d: from?.name || accept.device.slice(0, 7) })}</p>}
      {!accept && <p className="os-dlg-text">{t('folderHelp')}</p>}
      {err && !err.params.field && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="os-form">
        <Field label={`${t('field.path')} *`} error={fieldError(err, 'path', tErr)} wide>
          <PathInput value={f.path} onChange={(v) => setF({ ...f, path: v })} label={t('field.path')} t={t} testid="folder-path" autoFocus />
        </Field>
        <Field label={t('field.label')} error={fieldError(err, 'label', tErr)}>
          <input className="ou-input" aria-label={t('field.label')} value={f.label} onChange={(e) => setF({ ...f, label: e.target.value })} />
        </Field>
        <Field label={t('field.folderId')} error={fieldError(err, 'id', tErr)} hint={accept ? t('folderIdFixed') : t('folderIdHint')}>
          <input className="ou-input ou-mono" aria-label={t('field.folderId')} data-testid="folder-id" value={f.id} readOnly={!!accept} spellCheck={false} onChange={(e) => setF({ ...f, id: e.target.value })} />
        </Field>
        <label className="ou-check os-wide"><input type="checkbox" checked={f.create} onChange={(e) => setF({ ...f, create: e.target.checked })} />{t('createFolder')}</label>
        {!accept && (
          <fieldset className="os-wide os-shares">
            <legend className="ou-label">{t('shareWith')}</legend>
            {devices.length === 0 && <span className="ou-hint">{t('noDevicesYet')}</span>}
            {devices.map((d) => (
              <label key={d.id} className="ou-check">
                <input type="checkbox" checked={f.devices.includes(d.id)} onChange={(e) => setF({ ...f, devices: e.target.checked ? [...f.devices, d.id] : f.devices.filter((x) => x !== d.id) })} />
                {d.name || d.id.slice(0, 7)} <span className="os-muted ou-mono">{d.id.slice(0, 7)}</span>
              </label>
            ))}
          </fieldset>
        )}
      </div>
    </Modal>
  );
}

export function SettingsDialog({ t, tErr, info, lang, setLang, theme, setTheme, onClose, onSaved }: {
  t: Tr; tErr: TErr; info: Info | null; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (s: string) => void; onClose: () => void; onSaved: () => void;
}) {
  const [f, setF] = useState({
    name: info?.name ?? '', listen: info?.listen ?? '', interval: String(info?.interval_secs ?? 60),
    up: String(info?.limits.up_kib ?? 0), down: String(info?.limits.down_kib ?? 0),
    watch: info?.watch ?? true, discovery: info?.discovery ?? false,
  });
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const num = (s: string) => /^\d+$/.test(s.trim());
  const valid = f.name.trim() !== '' && num(f.up) && num(f.down) && num(f.interval);
  const save = async () => {
    if (!valid || busy) return;
    setBusy(true);
    try {
      await api.saveSettings({ device_name: f.name, listen: f.listen, interval_secs: Number(f.interval), up_kib: Number(f.up), down_kib: Number(f.down), watch: f.watch, discovery: f.discovery });
      onSaved();
    } catch (x) { setErr(parseError(x)); } finally { setBusy(false); }
  };
  const fe = (k: string) => fieldError(err, k, tErr);
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} className="os-wide-dlg" onSubmit={() => void save()} footer={<Footer t={t} onClose={onClose} busy={busy} valid={valid} action={t('save')} />}>
      {err && !err.params.field && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="os-form">
        <Field label={t('field.deviceName')} error={fe('device_name')}><input className="ou-input" aria-label={t('field.deviceName')} value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} /></Field>
        <Field label={t('field.listen')} error={fe('listen')} hint={t('listenHint')}><input className="ou-input ou-mono" aria-label={t('field.listen')} value={f.listen} spellCheck={false} onChange={(e) => setF({ ...f, listen: e.target.value })} /></Field>
        <Field label={t('field.down')} hint={t('limitHint')} error={num(f.down) ? undefined : t('numberNeeded')}><input className="ou-input" inputMode="numeric" aria-label={t('field.down')} data-testid="limit-down" value={f.down} onChange={(e) => setF({ ...f, down: e.target.value })} /></Field>
        <Field label={t('field.up')} hint={t('limitHint')} error={num(f.up) ? undefined : t('numberNeeded')}><input className="ou-input" inputMode="numeric" aria-label={t('field.up')} data-testid="limit-up" value={f.up} onChange={(e) => setF({ ...f, up: e.target.value })} /></Field>
        <Field label={t('field.interval')} error={fe('interval_secs')} hint={t('intervalHint')}><input className="ou-input" inputMode="numeric" aria-label={t('field.interval')} value={f.interval} onChange={(e) => setF({ ...f, interval: e.target.value })} /></Field>
        <span />
        <div className="os-wide os-switch">
          <label className="ou-check"><input type="checkbox" data-testid="set-watch" checked={f.watch} onChange={(e) => setF({ ...f, watch: e.target.checked })} />{t('field.watch')}</label>
          <span className="ou-hint">{t('watchHelp')}</span>
        </div>
        <div className="os-wide os-switch">
          <label className="ou-check"><input type="checkbox" data-testid="set-discovery" checked={f.discovery} onChange={(e) => setF({ ...f, discovery: e.target.checked })} />{t('field.discovery')}</label>
          <span className="ou-hint">{t('discoveryHelp')}</span>
        </div>
        <Field label={t('language')}>
          <select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}>
            <option value="en">English</option><option value="de">Deutsch (Schweiz)</option>
          </select>
        </Field>
        <Field label={t('theme')}>
          <select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>
            <option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option>
          </select>
        </Field>
      </div>
      <p className="ou-hint">{t('dataFolder', { p: info?.data ?? '' })}</p>
    </Modal>
  );
}
