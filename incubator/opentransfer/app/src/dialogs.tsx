import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api, isDesktop, parseError, type ApiError, type Info, type Link, type Offer, type Pairing, type Peer, type Preview, type Settings, type State } from './api';
import type { Key, Lang, Tr } from './i18n';
import { encodeText, fmtBytes, fmtCount, fmtTime, linesToList, shortFp, TEXT_MAX, type Locale } from './model';
import { Icon } from './ui';

export type TErr = (e: unknown) => string;

export function Modal({ id, title, onClose, children, footer, className = '', onSubmit }: {
  id: string; title: string; onClose: () => void; children: ReactNode; footer: ReactNode; className?: string; onSubmit?: () => void;
}) {
  const body = <div className="ou-dialog-body">{children}</div>;
  return (
    <dialog className={`ou-dialog ot-dialog ${className}`} ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={onClose} onCancel={(e) => { e.preventDefault(); onClose(); }} aria-labelledby={`${id}-title`} data-dialog={id}>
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
    <label className={`ou-field ot-field${wide ? ' ot-wide' : ''}`}>
      <span className="ou-label">{label}</span>
      {children}
      {error ? <span className="ou-error-text" role="alert">{error}</span> : hint ? <span className="ou-hint">{hint}</span> : null}
    </label>
  );
}

const fieldError = (err: ApiError | null, field: string, tErr: TErr) => (err && err.params.field === field ? tErr(err) : undefined);

function Sas({ code }: { code: string }) {
  return <div className="ot-sas" data-testid="sas" aria-label={code}>{code}</div>;
}

export function OfferDialog({ t, locale, offer, peer, onDecide, onLater }: {
  t: Tr; locale: Locale; offer: Offer; peer: Peer | undefined; onDecide: (accept: boolean) => void; onLater: () => void;
}) {
  const resumed = offer.files.filter((f) => f.offset > 0 && !f.already).length;
  const already = offer.files.filter((f) => f.already).length;
  const text = offer.kind === 'text';
  return (
    <Modal id="offer" title={t(text ? 'offerTextTitle' : 'offerTitle', { n: offer.peer_name })} onClose={onLater} className={text ? '' : 'ot-wide-dlg'}
      footer={<>
        <span className="ot-foot-note">{text ? '' : t('offerFoot')}</span>
        <button type="button" className="ou-btn" onClick={onLater}>{t('decideLater')}</button>
        <button type="button" className="ou-btn ou-danger" onClick={() => onDecide(false)} autoFocus>{t('decline')}</button>
        <button type="button" className="ou-btn ou-primary" onClick={() => onDecide(true)}>{t('accept')}</button>
      </>}>
      <div className="ot-props-grid" data-testid="offer-sender">
        <span>{t('field.device')}</span><b>{offer.peer_name}{offer.sender_name !== offer.peer_name && <span className="ot-muted"> · {t('callsItself', { n: offer.sender_name })}</span>}</b>
        <span>{t('field.fingerprint')}</span><code className="ou-mono">{shortFp(offer.peer_fp)}</code>
        {peer && <><span>{t('field.check')}</span><code className="ou-mono">{peer.sas}</code></>}
        {text && <><span>{t('field.length')}</span><span data-testid="offer-total">{fmtBytes(offer.total, locale)}</span></>}
        {!text && <><span>{t('field.size')}</span><span data-testid="offer-total">{t('offerSize', { s: fmtBytes(offer.total, locale), n: fmtCount(offer.file_count, locale), d: fmtCount(offer.dirs, locale) })}</span>
        <span>{t('field.destination')}</span><code className="ou-mono">{offer.dest_root}</code>
        <span>{t('field.freeSpace')}</span><span>{offer.free_space != null ? t('freeOf', { f: fmtBytes(offer.free_space, locale), n: fmtBytes(offer.needed, locale) }) : t('freeUnknown')}</span></>}
      </div>
      {(resumed > 0 || already > 0) && <p className="ou-inline-msg ou-info">{t('offerResume', { r: resumed, a: already })}</p>}
      {text && <p className="ot-dlg-text">{t('offerTextNote')}</p>}
      {!text && <div className="ot-offer-files">
        <table className="ou-table ou-dense">
          <thead><tr><th>{t('col.file')}</th><th className="ou-num">{t('col.size')}</th><th>{t('col.savedAs')}</th></tr></thead>
          <tbody>
            {offer.files.map((f) => (
              <tr key={f.path}>
                <td className="ou-trunc" title={f.path}>{f.path}</td>
                <td className="ou-num">{fmtBytes(f.size, locale)}</td>
                <td className="ou-trunc ou-mono" title={f.dest}>{f.dest}{f.already ? ` · ${t('alreadyHere')}` : f.offset > 0 ? ` · ${t('resumeFrom', { d: fmtBytes(f.offset, locale) })}` : ''}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {offer.file_count > offer.files.length && <p className="ot-side-note">{t('moreFiles', { n: fmtCount(offer.file_count - offer.files.length, locale) })}</p>}
      </div>}
    </Modal>
  );
}

export function PairConfirmDialog({ t, p, onDecide, onLater }: { t: Tr; p: Pairing; onDecide: (accept: boolean) => void; onLater: () => void }) {
  return (
    <Modal id="pair-confirm" title={t('pairConfirmTitle')} onClose={onLater} className="ot-pair-dlg"
      footer={<>
        <button type="button" className="ou-btn ou-danger" onClick={() => onDecide(false)} autoFocus>{t('codesDiffer')}</button>
        <button type="button" className="ou-btn ou-primary" onClick={() => onDecide(true)}>{t('codesMatch')}</button>
      </>}>
      <p className="ot-dlg-text">{t(p.role === 'inviter' ? 'pairConfirmInviter' : 'pairConfirmJoiner', { n: p.peer_name })}</p>
      <Sas code={p.sas} />
      <div className="ot-props-grid">
        <span>{t('field.device')}</span><b>{p.peer_name}</b>
        <span>{t('field.fingerprint')}</span><code className="ou-mono">{shortFp(p.peer_fp)}</code>
        <span>{t('field.address')}</span><code className="ou-mono">{p.address}</code>
      </div>
      <p className="ot-side-note">{t('pairConfirmNote')}</p>
    </Modal>
  );
}

export function PairDialog({ t, tErr, locale, st, onClose }: { t: Tr; tErr: TErr; locale: Locale; st: State | null; onClose: () => void }) {
  const [tab, setTab] = useState<'show' | 'enter'>('show');
  const [addrs, setAddrs] = useState<string[]>([]);
  const [addr, setAddr] = useState('');
  const [code, setCode] = useState('');
  const [err, setErr] = useState<string | null>(null);
  const [joinId, setJoinId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [started] = useState(Date.now());
  useEffect(() => { api.addresses().then((a) => { setAddrs(a); setAddr((x) => x || a[0] || '127.0.0.1'); }).catch(() => setAddr('127.0.0.1')); }, []);
  const invite = st?.invite ?? null;
  const mine = (st?.pairings ?? []).filter((p) => (joinId ? p.id === joinId : p.role === 'inviter' && p.started >= started));
  const cur = mine[mine.length - 1];
  const create = async () => {
    setErr(null); setBusy(true);
    try { await api.inviteStart(addr || null); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  const join = async () => {
    setErr(null); setBusy(true);
    try { const r = await api.pair(code); setJoinId(r.id); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  const close = () => { if (invite && !cur) void api.inviteCancel(); onClose(); };
  const statusLine = cur && (
    <div className={`ou-inline-msg ${cur.status === 'paired' ? 'ou-ok' : ['failed', 'rejected', 'rejected_by_peer', 'timeout'].includes(cur.status) ? 'ou-error' : 'ou-info'}`} role="status" data-testid="pair-status">
      {t(`pair.${cur.status}` as Key, { n: cur.peer_name })}{cur.error ? ` ${tErr(cur.error)}` : ''}
      {cur.status === 'confirm' && cur.local === true && ` ${t('waitingOther')}`}
    </div>
  );
  return (
    <Modal id="pair" title={t('pairTitle')} onClose={close} className="ot-pair-dlg"
      footer={<>
        {invite && !cur && <button type="button" className="ou-btn" onClick={() => void api.inviteCancel()}>{t('stopCode')}</button>}
        <button type="button" className="ou-btn" onClick={close}>{t('close')}</button>
        {tab === 'show' && !invite && <button type="button" className="ou-btn ou-primary" disabled={busy} onClick={() => void create()}>{t('createCode')}</button>}
        {tab === 'enter' && <button type="button" className="ou-btn ou-primary" disabled={busy || !code.trim() || (!!cur && !['failed', 'rejected', 'rejected_by_peer', 'timeout'].includes(cur.status))} onClick={() => void join()}>{t('connect')}</button>}
      </>}>
      <div className="ou-tabs" role="tablist">
        <button role="tab" aria-selected={tab === 'show'} onClick={() => setTab('show')}>{t('tabShow')}</button>
        <button role="tab" aria-selected={tab === 'enter'} onClick={() => setTab('enter')}>{t('tabEnter')}</button>
      </div>
      {tab === 'show' ? (
        <div className="ot-section">
          <p className="ot-dlg-text">{t('showHelp')}</p>
          {!invite ? (
            <Field label={t('field.codeAddress')} hint={t('codeAddressHint')}>
              <select className="ou-select" aria-label={t('field.codeAddress')} value={addr} onChange={(e) => setAddr(e.target.value)}>
                {[...new Set([...addrs, '127.0.0.1'])].map((a) => <option key={a} value={a}>{a}</option>)}
              </select>
            </Field>
          ) : (
            <div className="ot-invite">
              {invite.qr_svg && <img className="ot-qr" alt={t('qrLabel')} src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(invite.qr_svg)}`} />}
              <div className="ot-invite-text">
                <span className="ou-label">{t('pairingCode')}</span>
                <code className="ot-code" data-testid="pair-code">{invite.code}</code>
                <div className="ot-actions"><button type="button" className="ou-btn" onClick={() => void navigator.clipboard?.writeText(invite.code).catch((e) => setErr(tErr(e)))}><Icon name="copy" />{t('copyCode')}</button></div>
                <span className="ot-muted">{t('codeInfo', { a: invite.address, d: fmtTime(invite.expires, locale) })}</span>
                {invite.attempts > 0 && <span className="ot-warn">{t('wrongAttempts', { n: invite.attempts })}</span>}
                {!cur && <span className="ot-wait"><span className="ou-spinner" />{t('waitingForDevice')}</span>}
              </div>
            </div>
          )}
          {st && !st.receive && <p className="ot-side-note">{t('pairReceiveNote')}</p>}
        </div>
      ) : (
        <div className="ot-section">
          <p className="ot-dlg-text">{t('enterHelp')}</p>
          <Field label={t('pairingCode')}>
            <textarea className="ou-textarea ou-mono ot-code-input" aria-label={t('pairingCode')} value={code} rows={2} spellCheck={false} data-testid="code-input"
              onChange={(e) => setCode(e.target.value)} placeholder="OT1-XXXXX-XXXXX-…" autoFocus />
          </Field>
        </div>
      )}
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
      {statusLine}
    </Modal>
  );
}

function Recipients({ t, peers, to, setTo }: { t: Tr; peers: Peer[]; to: string[]; setTo: (v: string[]) => void }) {
  return (
    <fieldset className="ot-recipients ot-wide">
      <legend className="ou-label">{t('field.recipients')}</legend>
      <div className="ot-recipient-list">
        {peers.map((p) => (
          <label key={p.fingerprint} className="ou-check" title={shortFp(p.fingerprint)}>
            <input type="checkbox" aria-label={p.name} data-fp={p.fingerprint} checked={to.includes(p.fingerprint)}
              onChange={(e) => setTo(e.target.checked ? [...to, p.fingerprint] : to.filter((x) => x !== p.fingerprint))} />
            <span className="ou-trunc">{p.name}<span className="ot-muted"> · {p.address}</span></span>
          </label>
        ))}
      </div>
      {to.length > 1 && <span className="ou-hint">{t('eachDevice')}</span>}
    </fieldset>
  );
}

interface SendProps {
  t: Tr; tErr: TErr; locale: Locale; peers: Peer[]; initialPeer?: string; onClose: () => void; onSent: (ids: string[], names: string) => void;
}

function useRecipients(peers: Peer[], initialPeer?: string) {
  const [to, setTo] = useState(() => [initialPeer ?? peers[0]?.fingerprint].filter((x) => x != null));
  const chosen = peers.filter((p) => to.includes(p.fingerprint));
  return { setTo, fps: chosen.map((p) => p.fingerprint), names: chosen.map((p) => p.name).join(', ') };
}

export function SendTextDialog({ t, tErr, locale, peers, initialPeer, onClose, onSent }: SendProps) {
  const { fps, names, setTo } = useRecipients(peers, initialPeer);
  const [value, setValue] = useState('');
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const { text, size } = useMemo(() => encodeText(value), [value]);
  const tooLong = size > TEXT_MAX;
  const paste = async () => {
    setErr(null);
    try {
      const clip = await navigator.clipboard.readText();
      const a = area.current;
      setValue((v) => v.slice(0, a?.selectionStart ?? v.length) + clip + v.slice(a?.selectionEnd ?? v.length));
      a?.focus();
    } catch { setErr(t('pasteFailed')); }
  };
  const send = async () => {
    if (!fps.length || !text.trim() || tooLong || busy) return;
    setBusy(true); setErr(null);
    try { onSent((await api.sendText(fps, text)).ids, names); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="send-text" title={t('sendText')} onClose={onClose} className="ot-wide-dlg" onSubmit={() => void send()}
      footer={<>
        <span className="ot-foot-note">{t('sendFoot')}</span>
        <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
        <button type="submit" className="ou-btn ou-primary" disabled={!fps.length || !text.trim() || tooLong || busy}>{t('send')}</button>
      </>}>
      <div className="ot-form">
        <Recipients t={t} peers={peers} to={fps} setTo={setTo} />
        <Field label={t('field.text')} wide error={tooLong ? t('textTooLong') : undefined} hint={t('textLength', { n: fmtBytes(size, locale), m: fmtBytes(TEXT_MAX, locale) })}>
          <textarea ref={area} className="ou-textarea ot-textarea" aria-label={t('field.text')} rows={8} value={value} spellCheck={false} data-testid="send-text" onChange={(e) => setValue(e.target.value)} autoFocus />
        </Field>
        <div className="ot-actions ot-wide">
          <button type="button" className="ou-btn" onClick={() => void paste()}><Icon name="copy" />{t('fromClipboard')}</button>
        </div>
      </div>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
    </Modal>
  );
}

export function LinkDialog({ t, link, onClose, onOpen }: { t: Tr; link: Link; onClose: () => void; onOpen: () => void }) {
  return (
    <Modal id="link" title={t('openLinkTitle')} onClose={onClose}
      footer={<>
        <button type="button" className="ou-btn" onClick={onClose} autoFocus>{t('cancel')}</button>
        <button type="button" className="ou-btn ou-primary" onClick={onOpen}>{t('openLink')}</button>
      </>}>
      <div className="ot-props-grid">
        <span>{t('field.host')}</span><b className="ou-mono" data-testid="link-host">{link.host}</b>
        <span>{t('field.fullAddress')}</span><code className="ou-mono ot-link-url" data-testid="link-url">{link.url}</code>
      </div>
      {link.idn && <p className="ou-inline-msg ou-warn">{t('linkIdn')}</p>}
      <p className="ot-dlg-text">{t('openLinkNote')}</p>
    </Modal>
  );
}

export function SendDialog({ t, tErr, locale, peers, initialPeer, onClose, onSent }: SendProps) {
  const { fps, names, setTo } = useRecipients(peers, initialPeer);
  const [text, setText] = useState('');
  const [pv, setPv] = useState<Preview | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const paths = useMemo(() => linesToList(text), [text]);
  useEffect(() => {
    setPv(null); setErr(null);
    if (!paths.length) return;
    const h = setTimeout(() => { api.preview(paths).then(setPv).catch((e) => setErr(tErr(e))); }, 250);
    return () => clearTimeout(h);
  }, [paths.join('\n'), tErr]);
  const add = (more: string[]) => setText((x) => [...linesToList(x), ...more].join('\n'));
  const send = async () => {
    if (!fps.length || !paths.length || busy) return;
    setBusy(true); setErr(null);
    try { onSent((await api.send(fps, paths)).ids, names); } catch (e) { setErr(tErr(e)); } finally { setBusy(false); }
  };
  return (
    <Modal id="send" title={t('sendTitle')} onClose={onClose} className="ot-wide-dlg" onSubmit={() => void send()}
      footer={<>
        <span className="ot-foot-note">{t('sendFoot')}</span>
        <button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button>
        <button type="submit" className="ou-btn ou-primary" disabled={!fps.length || !pv || busy || pv.files + pv.dirs === 0}>{t('send')}</button>
      </>}>
      <div className="ot-form">
        <Recipients t={t} peers={peers} to={fps} setTo={setTo} />
        <Field label={t('field.paths')} hint={t('pathsHint')} wide>
          <textarea className="ou-textarea ou-mono ot-paths" aria-label={t('field.paths')} rows={4} value={text} spellCheck={false} data-testid="send-paths" onChange={(e) => setText(e.target.value)} placeholder={t('pathsPlaceholder')} />
        </Field>
        {isDesktop() && (
          <div className="ot-actions ot-wide">
            <button type="button" className="ou-btn" onClick={() => void api.pickFiles().then((f) => f.length && add(f))}><Icon name="file" />{t('addFiles')}</button>
            <button type="button" className="ou-btn" onClick={() => void api.pickFolder().then((f) => f && add([f]))}><Icon name="folder" />{t('addFolder')}</button>
          </div>
        )}
      </div>
      {err && <div className="ou-inline-msg ou-error" role="alert">{err}</div>}
      {pv && (
        <div className="ot-preview" data-testid="send-preview">
          <b>{t('previewLine', { n: fmtCount(pv.files, locale), d: fmtCount(pv.dirs, locale), s: fmtBytes(pv.total, locale) })}</b>
          {pv.skipped.length > 0 && <span className="ot-warn">{t('skippedLinks', { n: pv.skipped.length, l: pv.skipped.slice(0, 5).join(', ') })}</span>}
          <span className="ot-muted">{t('hashNote')}</span>
        </div>
      )}
    </Modal>
  );
}

export function PeerDialog({ t, tErr, peer, field, onClose, onSaved }: { t: Tr; tErr: TErr; peer: Peer; field: 'name' | 'address'; onClose: () => void; onSaved: () => void }) {
  const [v, setV] = useState(field === 'name' ? peer.name : peer.address);
  const [err, setErr] = useState<string | null>(null);
  const save = async () => {
    try { await api.peerUpdate(peer.fingerprint, { [field]: v }); onSaved(); } catch (e) { setErr(tErr(e)); }
  };
  return (
    <Modal id="peer" title={field === 'name' ? t('renameTitle', { n: peer.name }) : t('addressTitle', { n: peer.name })} onClose={onClose} onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('cancel')}</button><button type="submit" className="ou-btn ou-primary" disabled={!v.trim()}>{t('save')}</button></>}>
      <Field label={field === 'name' ? t('field.name') : t('field.address')} error={err ?? undefined} hint={field === 'address' ? t('addressHint') : undefined}>
        <input className={`ou-input${field === 'address' ? ' ou-mono' : ''}`} aria-label={field === 'name' ? t('field.name') : t('field.address')} value={v} onChange={(e) => setV(e.target.value)} autoFocus spellCheck={false} />
      </Field>
    </Modal>
  );
}

export function SettingsDialog({ t, tErr, info, lang, setLang, theme, setTheme, onClose, onSaved }: {
  t: Tr; tErr: TErr; info: Info | null; lang: Lang; setLang: (l: Lang) => void; theme: string; setTheme: (x: string) => void; onClose: () => void; onSaved: (s: Settings) => void;
}) {
  const [s, setS] = useState<Settings | null>(null);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { api.settings().then(setS).catch((e) => setErr(parseError(e))); }, []);
  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => setS((x) => (x ? { ...x, [k]: v } : x));
  const save = async () => {
    if (!s || busy) return;
    setBusy(true);
    try { onSaved(await api.saveSettings({ ...s, port: Number(s.port) })); } catch (e) { setErr(parseError(e)); } finally { setBusy(false); }
  };
  const fe = (k: string) => fieldError(err, k, tErr);
  return (
    <Modal id="settings" title={t('settings')} onClose={onClose} className="ot-settings" onSubmit={() => void save()}
      footer={<><button type="button" className="ou-btn" onClick={onClose}>{t('close')}</button><button type="submit" className="ou-btn ou-primary" disabled={!s || busy}>{t('save')}</button></>}>
      {err && !err.params.field && <div className="ou-inline-msg ou-error" role="alert">{tErr(err)}</div>}
      <div className="ot-section">
        <h4>{t('thisDevice')}</h4>
        {s && (
          <div className="ot-form">
            <Field label={t('field.device_name')} error={fe('device_name')} hint={t('nameHint')} wide>
              <input className="ou-input" aria-label={t('field.device_name')} value={s.device_name} onChange={(e) => set('device_name', e.target.value)} />
            </Field>
            <Field label={t('field.download_dir')} error={fe('download_dir')} hint={t('downloadHint')} wide>
              <div className="ot-path">
                <input className="ou-input ou-mono" aria-label={t('field.download_dir')} value={s.download_dir} spellCheck={false} onChange={(e) => set('download_dir', e.target.value)} data-testid="download-dir" />
                {isDesktop() && <button type="button" className="ou-btn" onClick={() => void api.pickFolder().then((p) => p && set('download_dir', p))}><Icon name="folder" />{t('browse')}</button>}
              </div>
            </Field>
            <Field label={t('field.listen_addr')} error={fe('listen_addr')} hint={t('listenHint')}>
              <input className="ou-input ou-mono" aria-label={t('field.listen_addr')} value={s.listen_addr} spellCheck={false} onChange={(e) => set('listen_addr', e.target.value)} />
            </Field>
            <Field label={t('field.port')} error={fe('port')} hint={t('portHint')}>
              <input className="ou-input ou-mono" aria-label={t('field.port')} inputMode="numeric" value={String(s.port)} onChange={(e) => set('port', Number(e.target.value.replace(/\D/g, '')) || 0)} />
            </Field>
            <label className="ou-check ot-wide">
              <input type="checkbox" aria-label={t('field.discovery')} checked={s.discovery} onChange={(e) => set('discovery', e.target.checked)} />
              <span>{t('field.discovery')}</span>
            </label>
            <p className="ot-side-note ot-wide">{t('discoveryHelp')}</p>
          </div>
        )}
      </div>
      <div className="ot-section">
        <h4>{t('appearance')}</h4>
        <div className="ot-form">
          <Field label={t('language')}>
            <select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="en">English</option><option value="de">Deutsch</option></select>
          </Field>
          <Field label={t('theme')}>
            <select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}>
              <option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option>
            </select>
          </Field>
        </div>
      </div>
      {info && (
        <div className="ot-section ot-datapath">
          <h4>{t('identity')}</h4>
          <div className="ot-props-grid">
            <span>{t('field.fingerprint')}</span><code className="ou-mono">{info.fingerprint}</code>
            <span>{t('keyFile')}</span><code className="ou-mono">{info.key_file}</code>
            <span>{t('database')}</span><code className="ou-mono">{info.db}</code>
          </div>
          <p className="ot-side-note">{t('keyNote')}</p>
        </div>
      )}
    </Modal>
  );
}
