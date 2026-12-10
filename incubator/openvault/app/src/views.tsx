import { useEffect, useRef, useState } from 'react';
import { api, parseError, type ApiError, type Detail, type Estimate, type GenOptions, type Generated, type Kdf, type Report, type ReportEntry, type Status, type TotpRow } from './api';
import type { Notify, TErr } from './dialogs';
import type { Key, Lang, Tr } from './i18n';
import { Ic } from './icons';
import { fmtDate, fmtDay, fmtNumber, groupCode, mib, scoreClass, type Locale } from './model';

export function Brand() {
  return (
    <div className="ov-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><rect x="4.2" y="4.6" width="9.6" height="8.8" rx="1" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.2" /><circle cx="9" cy="9" r="2" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.2" /></svg>
      OpenVault
    </div>
  );
}

export function ScoreBadge({ t, score }: { t: Tr; score: number | null }) {
  return <span className={`ou-badge ov-score ${scoreClass(score)}`}>{score == null ? t('score.none') : t(`score.${score}` as Key)}</span>;
}

export function StrengthMeter({ t, est, locale }: { t: Tr; est: Estimate | null; locale: Locale }) {
  if (!est || !est.length) return <div className="ov-meter" aria-hidden="true"><span /></div>;
  return (
    <div className="ov-meter-wrap" data-testid="strength">
      <div className={`ov-meter ${scoreClass(est.score)}`} role="meter" aria-valuemin={0} aria-valuemax={4} aria-valuenow={est.score} aria-label={t('col.strength')}>
        <span style={{ width: `${(est.score + 1) * 20}%` }} />
      </div>
      <span className="ov-meter-text">{t(`score.${est.score}` as Key)} · {t('guesses', { n: fmtNumber(est.guesses_log10, locale, 1, 1) })}{est.hints.length > 0 && ` · ${est.hints.map((h) => t(`hint.${h}` as Key)).join(' · ')}`}</span>
    </div>
  );
}

export function useStrength(pw: string, inputs: string[]) {
  const [est, setEst] = useState<Estimate | null>(null);
  const key = inputs.join('\u0001');
  useEffect(() => {
    if (!pw) { setEst(null); return; }
    let live = true;
    const h = setTimeout(() => void api.strength(pw, inputs).then((e) => { if (live) setEst(e); }, () => undefined), 150);
    return () => { live = false; clearTimeout(h); };
  }, [pw, key]);
  return est;
}

function KdfFields({ t, kdf, setKdf }: { t: Tr; kdf: Kdf; setKdf: (k: Kdf) => void }) {
  return (
    <div className="ov-form3">
      <label className="ou-field"><span className="ou-label">{t('kdfMemory')}</span>
        <input className="ou-input" type="number" min={8} max={1024} aria-label={t('kdfMemory')} value={mib(kdf.m_kib)} onChange={(e) => setKdf({ ...kdf, m_kib: Math.max(0, Number(e.target.value)) * 1024 })} /></label>
      <label className="ou-field"><span className="ou-label">{t('kdfPasses')}</span>
        <input className="ou-input" type="number" min={1} max={20} aria-label={t('kdfPasses')} value={kdf.t} onChange={(e) => setKdf({ ...kdf, t: Number(e.target.value) })} /></label>
      <label className="ou-field"><span className="ou-label">{t('kdfLanes')}</span>
        <input className="ou-input" type="number" min={1} max={8} aria-label={t('kdfLanes')} value={kdf.p} onChange={(e) => setKdf({ ...kdf, p: Number(e.target.value) })} /></label>
    </div>
  );
}

export const isWeakKdf = (k: Kdf) => k.m_kib < 64 * 1024 || k.t < 2;
export { KdfFields };

export function LockScreen({ t, tErr, locale, status, note, lang, setLang, onDone }: {
  t: Tr; tErr: TErr; locale: Locale; status: Status; note: string | null; lang: Lang; setLang: (l: Lang) => void; onDone: () => Promise<void>;
}) {
  const create = !status.exists;
  const [pw, setPw] = useState('');
  const [pw2, setPw2] = useState('');
  const [show, setShow] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [adv, setAdv] = useState(false);
  const [kdf, setKdf] = useState<Kdf>(status.default_kdf);
  const [weakOk, setWeakOk] = useState(false);
  const est = useStrength(create ? pw : '', []);
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => { ref.current?.focus(); }, [create]);
  const weak = isWeakKdf(kdf);
  const can = !busy && pw !== '' && (!create || (pw === pw2 && (!weak || weakOk)));
  const submit = async () => {
    if (!can) return;
    setBusy(true);
    setErr(null);
    try {
      if (create) await api.create(pw, kdf, weak && weakOk);
      else await api.unlock(pw);
      setPw(''); setPw2('');
      await onDone();
    } catch (e) {
      setErr(tErr(e));
      setPw('');
      ref.current?.focus();
    } finally { setBusy(false); }
  };
  const k = status.kdf;
  return (
    <div className="ov-lock">
      <form className="ov-lockbox" onSubmit={(e) => { e.preventDefault(); void submit(); }} noValidate aria-label={create ? t('createVault') : t('unlockVault')}>
        <div className="ov-lockhead"><Brand /><select className="ou-select ov-langsel" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="en">English</option><option value="de">Deutsch</option></select></div>
        <h1 className="ov-locktitle">{create ? t('createVault') : t('unlockVault')}</h1>
        <p className="ou-inline-msg ou-warn ov-proto">{t('prototypeLong')}</p>
        {note && <p className="ou-inline-msg ou-info" role="status" data-testid="lock-note">{note}</p>}
        <div className="ov-props-grid">
          <span>{t('vaultFile')}</span><code className="ou-mono" data-testid="vault-path">{status.path}</code>
          {k && <><span>{t('kdf')}</span><span>{t('kdfSummary', { m: mib(k.m_kib), t: k.t, p: k.p })}</span></>}
          {status.header_error && <><span>{t('problem')}</span><span className="ov-warn">{tErr(status.header_error)}</span></>}
        </div>
        <label className="ou-field"><span className="ou-label">{create ? t('newMaster') : t('masterPassword')}</span>
          <div className="ov-pwrow">
            <input ref={ref} className="ou-input ou-mono" type={show ? 'text' : 'password'} autoComplete={create ? 'new-password' : 'current-password'} aria-label={create ? t('newMaster') : t('masterPassword')}
              value={pw} onChange={(e) => setPw(e.target.value)} spellCheck={false} data-testid="master" />
            <button type="button" className="ou-icon-btn" aria-label={t(show ? 'hide' : 'show')} title={t(show ? 'hide' : 'show')} aria-pressed={show} onClick={() => setShow(!show)}><Ic name={show ? 'eyeoff' : 'eye'} /></button>
          </div>
        </label>
        {create && (
          <>
            <StrengthMeter t={t} est={est} locale={locale} />
            <label className="ou-field"><span className="ou-label">{t('repeatMaster')}</span>
              <input className="ou-input ou-mono" type={show ? 'text' : 'password'} autoComplete="new-password" aria-label={t('repeatMaster')} value={pw2} onChange={(e) => setPw2(e.target.value)} data-testid="master2" />
              {pw2 !== '' && pw !== pw2 && <span className="ou-error-text">{t('mismatch')}</span>}
            </label>
            <p className="ov-side-note">{t('masterHint')}</p>
            <button type="button" className="ov-linkbtn" aria-expanded={adv} onClick={() => setAdv(!adv)}>{t('kdfAdvanced')}</button>
            {adv && (
              <div className="ov-section">
                <p className="ov-side-note">{t('kdfExplain')}</p>
                <KdfFields t={t} kdf={kdf} setKdf={setKdf} />
                {weak && <label className="ov-check ov-warn"><input type="checkbox" checked={weakOk} onChange={(e) => setWeakOk(e.target.checked)} />{t('kdfWeakConfirm')}</label>}
              </div>
            )}
          </>
        )}
        {err && <p className="ou-inline-msg ou-error" role="alert" data-testid="lock-error">{err}</p>}
        <button type="submit" className="ou-btn ou-primary ov-unlock" disabled={!can}>{busy ? <span className="ou-spinner" /> : <Ic name="lock" />}{create ? t('createVault') : t('unlock')}</button>
        {busy && <p className="ov-side-note">{t('deriving')}</p>}
      </form>
    </div>
  );
}

export function ItemDetails({ t, tErr, locale, d, code, copy, notify, onEdit, onFav, onDelete, onMove }: {
  t: Tr; tErr: TErr; locale: Locale; d: Detail; code: TotpRow | null; copy: (id: string, f: 'password' | 'username' | 'totp_code' | 'notes') => Promise<void>; notify: Notify;
  onEdit: () => void; onFav: () => void; onDelete: () => void; onMove: () => void;
}) {
  const [pw, setPw] = useState<string | null>(null);
  const [notes, setNotes] = useState<string | null>(null);
  const [hist, setHist] = useState<{ password: string; until: number }[] | null>(null);
  useEffect(() => {
    if (pw == null && notes == null && hist == null) return;
    const h = setTimeout(() => { setPw(null); setNotes(null); setHist(null); }, 30000);
    return () => clearTimeout(h);
  }, [pw, notes, hist]);
  const fail = (e: unknown) => notify('error', t('failed'), tErr(e));
  const reveal = async () => { if (pw != null) { setPw(null); return; } try { setPw((await api.reveal(d.id, 'password')).value); } catch (e) { fail(e); } };
  const showNotes = async () => { if (notes != null) { setNotes(null); return; } try { setNotes((await api.reveal(d.id, 'notes')).value); } catch (e) { fail(e); } };
  const showHist = async () => { if (hist != null) { setHist(null); return; } try { setHist((await api.history(d.id)).value); } catch (e) { fail(e); } };
  const ti = d.totp_info;
  return (
    <div className="ov-details-body">
      <div className="ov-dhead">
        <b title={d.title}>{d.title}</b>
        <span className="ou-badge">{t(`kind.${d.kind}` as Key)}</span>
        {d.favourite && <span className="ou-badge ou-warn">{t('favourite')}</span>}
      </div>
      <div className="ov-actions" role="toolbar" aria-label={t('actions')}>
        <button className="ou-btn" title="F2" onClick={onEdit}><Ic name="pencil" />{t('edit')}</button>
        <button className={`ou-btn${d.favourite ? ' ov-fav-on' : ''}`} aria-pressed={d.favourite} title="Ctrl+D" onClick={onFav}><Ic name="star" />{t(d.favourite ? 'unfavourite' : 'favourite')}</button>
        <button className="ou-btn" onClick={onMove}><Ic name="folder" />{t('moveTo')}</button>
        <button className="ou-btn ou-danger" title="Del" onClick={onDelete}><Ic name="trash" />{t('delete')}</button>
      </div>
      <div className="ov-fields">
        {d.kind === 'login' && (
          <>
            <span className="ov-fk">{t('field.username')}</span>
            <span className="ov-fv" data-testid="username">{d.username || <span className="ov-muted">–</span>}</span>
            <span className="ov-fa">{d.username && <button className="ou-icon-btn" aria-label={t('copyUsername')} title={`${t('copyUsername')} (Ctrl+B)`} onClick={() => void copy(d.id, 'username')}><Ic name="copy" /></button>}</span>
            <span className="ov-fk">{t('field.password')}</span>
            <span className="ov-fv ou-mono" data-testid="password">{d.has_password ? (pw ?? '•'.repeat(Math.min(16, Math.max(8, d.password_len)))) : <span className="ov-muted">{t('noPassword')}</span>}</span>
            <span className="ov-fa">{d.has_password && <>
              <button className="ou-icon-btn" aria-label={t(pw != null ? 'hide' : 'show')} title={t(pw != null ? 'hide' : 'show')} aria-pressed={pw != null} onClick={() => void reveal()}><Ic name={pw != null ? 'eyeoff' : 'eye'} /></button>
              <button className="ou-icon-btn" aria-label={t('copyPassword')} title={`${t('copyPassword')} (Ctrl+C)`} onClick={() => void copy(d.id, 'password')}><Ic name="copy" /></button>
            </>}</span>
            {d.has_password && <><span className="ov-fk">{t('col.strength')}</span><span className="ov-fv"><ScoreBadge t={t} score={d.score} /></span><span className="ov-fa" /></>}
          </>
        )}
        {d.has_totp && (
          <>
            <span className="ov-fk">{t('field.totp')}</span>
            <span className="ov-fv">
              {code ? <span className="ov-code" data-testid="detail-code"><b className="ou-mono">{groupCode(code.code)}</b><Countdown r={code.remaining} p={code.period} /></span> : <span className="ou-spinner" />}
              {ti && (ti.issuer || ti.account) && <span className="ov-muted ov-small-text">{[ti.issuer, ti.account].filter(Boolean).join(' · ')}</span>}
            </span>
            <span className="ov-fa"><button className="ou-icon-btn" aria-label={t('copyTotp')} title={`${t('copyTotp')} (Ctrl+T)`} onClick={() => void copy(d.id, 'totp_code')}><Ic name="copy" /></button></span>
          </>
        )}
        {d.urls.map((u, i) => (
          <span key={u + i} className="ov-contents">
            <span className="ov-fk">{i === 0 ? t('field.urls') : ''}</span>
            <span className="ov-fv ou-mono ov-url">{u}{u.toLowerCase().startsWith('http://') && <span className="ou-badge ou-warn ov-inline-badge">{t('insecureUrl')}</span>}</span>
            <span className="ov-fa"><button className="ou-icon-btn" aria-label={t('copyUrl')} title={t('copyUrl')} onClick={() => void navigator.clipboard.writeText(u).then(() => notify('ok', t('copied.url')), fail)}><Ic name="link" /></button></span>
          </span>
        ))}
      </div>
      <h4>{t('field.notes')}</h4>
      {d.has_notes ? (
        <div className="ov-notes">
          {notes != null ? <pre className="ov-notes-text" data-testid="notes">{notes}</pre> : <span className="ov-muted">{t('notesHidden')}</span>}
          <div className="ov-actions">
            <button className="ou-btn ov-small" onClick={() => void showNotes()}><Ic name={notes != null ? 'eyeoff' : 'eye'} />{t(notes != null ? 'hideNotes' : 'showNotes')}</button>
            <button className="ou-btn ov-small" onClick={() => void copy(d.id, 'notes')}><Ic name="copy" />{t('copyNotes')}</button>
          </div>
        </div>
      ) : <p className="ov-side-note">{t('noNotes')}</p>}
      <div className="ou-props ov-props">
        <span className="ou-key">{t('field.folder')}</span><span className="ou-val">{d.folder || <span className="ov-muted">{t('view.nofolder')}</span>}</span>
        <span className="ou-key">{t('field.tags')}</span><span className="ou-val">{d.tags.length ? d.tags.map((x) => <span key={x} className="ov-tag">{x}</span>) : <span className="ov-muted">–</span>}</span>
        <span className="ou-key">{t('field.created')}</span><span className="ou-val">{fmtDate(d.created, locale)}</span>
        <span className="ou-key">{t('field.updated')}</span><span className="ou-val">{fmtDate(d.updated, locale)}</span>
        {d.kind === 'login' && d.has_password && <><span className="ou-key">{t('field.pwChanged')}</span><span className="ou-val">{fmtDate(d.password_changed, locale)}</span></>}
        {d.history > 0 && <><span className="ou-key">{t('field.history')}</span><span className="ou-val"><button className="ov-linkbtn" onClick={() => void showHist()}>{t(hist ? 'hideHistory' : 'showHistory', { n: d.history })}</button></span></>}
      </div>
      {hist && (
        <table className="ou-table ou-dense ov-hist">
          <thead><tr><th>{t('field.password')}</th><th>{t('replacedOn')}</th></tr></thead>
          <tbody>{hist.map((h, i) => <tr key={i}><td className="ou-mono">{h.password}</td><td>{fmtDay(h.until, locale)}</td></tr>)}</tbody>
        </table>
      )}
      {(pw != null || notes != null || hist != null) && <p className="ov-side-note">{t('autoHide')}</p>}
    </div>
  );
}

function Countdown({ r, p }: { r: number; p: number }) {
  return (
    <span className={`ov-countdown${r <= 5 ? ' ov-low' : ''}`} title={`${r} s`}>
      <span className="ov-cbar"><span style={{ width: `${(r / p) * 100}%` }} /></span>
      <span className="ov-csec">{r} s</span>
    </span>
  );
}

export function TotpView({ t, codes, copy, select, sel }: { t: Tr; codes: TotpRow[]; copy: (id: string) => void; select: (id: string) => void; sel: string | null }) {
  if (!codes.length) return <div className="ou-panel-body"><div className="ou-empty"><Ic name="clock" /><b>{t('noTotp')}</b><span>{t('noTotpHint')}</span></div></div>;
  return (
    <div className="ou-panel-body ov-tablewrap">
      <table className="ou-table ov-totp">
        <colgroup><col /><col className="ov-c-user" /><col className="ov-c-code" /><col className="ov-c-count" /><col className="ov-c-act" /></colgroup>
        <thead><tr><th>{t('col.title')}</th><th>{t('col.account')}</th><th>{t('col.code')}</th><th>{t('col.validFor')}</th><th aria-label={t('actions')} /></tr></thead>
        <tbody>
          {codes.map((c) => (
            <tr key={c.id} data-id={c.id} aria-selected={c.id === sel} onClick={() => select(c.id)}>
              <td>{c.title}</td>
              <td className="ov-muted-cell">{[c.issuer, c.account || c.username].filter(Boolean).join(' · ') || '–'}</td>
              <td className="ou-mono ov-codecell">{groupCode(c.code)}</td>
              <td><Countdown r={c.remaining} p={c.period} /></td>
              <td><button className="ou-icon-btn" aria-label={t('copyTotp')} title={t('copyTotp')} onClick={(e) => { e.stopPropagation(); copy(c.id); }}><Ic name="copy" /></button></td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const GEN_KEY = 'openvault.generator';
function loadGen(): GenOptions {
  const d: GenOptions = { mode: 'chars', length: 20, lower: true, upper: true, digits: true, symbols: true, avoid_ambiguous: false, words: 6, separator: '-', capitalize: false, add_digit: false };
  try { return { ...d, ...JSON.parse(localStorage.getItem(GEN_KEY) ?? '{}') }; } catch { return d; }
}

export function GeneratorView({ t, tErr, locale, notify, onUse, onCopied }: { t: Tr; tErr: TErr; locale: Locale; notify: Notify; onUse: (pw: string) => void; onCopied: () => void }) {
  const [o, setO] = useState<GenOptions>(loadGen);
  const [g, setG] = useState<Generated | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const est = useStrength(g?.password ?? '', []);
  const run = async (opts = o) => {
    try { setG(await api.generate(opts)); setErr(null); } catch (e) { setG(null); setErr(tErr(e)); }
  };
  useEffect(() => { localStorage.setItem(GEN_KEY, JSON.stringify(o)); void run(o); }, [o]);
  const set = <K extends keyof GenOptions>(k: K, v: GenOptions[K]) => setO((x) => ({ ...x, [k]: v }));
  const copyIt = async () => {
    if (!g) return;
    try { const r = await api.copyValue(g.password); notify('ok', t('copied.password'), t('clipboardClears', { n: Math.round(r.clear_in_ms / 1000) })); onCopied(); } catch (e) { notify('error', t('failed'), tErr(e)); }
  };
  const chk = (k: 'lower' | 'upper' | 'digits' | 'symbols' | 'avoid_ambiguous' | 'capitalize' | 'add_digit') => (
    <label className="ov-check"><input type="checkbox" checked={o[k]} aria-label={t(`gen.${k}` as Key)} onChange={(e) => set(k, e.target.checked)} />{t(`gen.${k}` as Key)}</label>
  );
  return (
    <div className="ou-panel-body ov-gen">
      <div className="ov-genout">
        <output className="ou-mono" data-testid="generated" aria-live="polite">{g?.password ?? ''}</output>
        <div className="ov-actions">
          <button className="ou-btn ou-primary" onClick={() => void run()}><Ic name="refresh" />{t('gen.again')}</button>
          <button className="ou-btn" disabled={!g} onClick={() => void copyIt()}><Ic name="copy" />{t('copy')}</button>
          <button className="ou-btn" disabled={!g} onClick={() => g && onUse(g.password)}><Ic name="plus" />{t('gen.use')}</button>
        </div>
        {err && <p className="ou-inline-msg ou-error" role="alert">{err}</p>}
        {g && <p className="ov-side-note" data-testid="entropy">{t('gen.entropy', { b: fmtNumber(g.entropy_bits, locale, 0, 0), n: fmtNumber(g.pool, locale) })}</p>}
        <StrengthMeter t={t} est={est} locale={locale} />
      </div>
      <div className="ov-section">
        <div className="ov-seg" role="radiogroup" aria-label={t('gen.mode')}>
          {(['chars', 'words'] as const).map((m) => <button key={m} role="radio" aria-checked={o.mode === m} className={`ou-btn${o.mode === m ? ' ov-segon' : ''}`} onClick={() => set('mode', m)}>{t(`gen.mode.${m}` as Key)}</button>)}
        </div>
        {o.mode === 'chars' ? (
          <>
            <label className="ou-field ov-range"><span className="ou-label">{t('gen.length')}</span>
              <input type="range" min={4} max={128} value={o.length} aria-label={t('gen.length')} onChange={(e) => set('length', Number(e.target.value))} />
              <input className="ou-input" type="number" min={4} max={128} value={o.length} aria-label={t('gen.lengthNumber')} onChange={(e) => set('length', Number(e.target.value))} />
            </label>
            <div className="ov-checks">{chk('lower')}{chk('upper')}{chk('digits')}{chk('symbols')}{chk('avoid_ambiguous')}</div>
          </>
        ) : (
          <>
            <label className="ou-field ov-range"><span className="ou-label">{t('gen.words')}</span>
              <input type="range" min={3} max={20} value={o.words} aria-label={t('gen.words')} onChange={(e) => set('words', Number(e.target.value))} />
              <input className="ou-input" type="number" min={3} max={20} value={o.words} aria-label={t('gen.wordsNumber')} onChange={(e) => set('words', Number(e.target.value))} />
            </label>
            <label className="ou-field ov-sep"><span className="ou-label">{t('gen.separator')}</span><input className="ou-input ou-mono" maxLength={3} aria-label={t('gen.separator')} value={o.separator} onChange={(e) => set('separator', e.target.value)} /></label>
            <div className="ov-checks">{chk('capitalize')}{chk('add_digit')}</div>
            <p className="ov-side-note">{t('gen.wordlist')}</p>
          </>
        )}
        <p className="ov-side-note">{t('gen.note')}</p>
      </div>
    </div>
  );
}

function EntryTable({ t, rows, open, locale, date }: { t: Tr; rows: ReportEntry[]; open: (id: string) => void; locale: Locale; date?: boolean }) {
  return (
    <table className="ou-table ou-dense ov-rep">
      <thead><tr><th>{t('col.title')}</th><th>{t('col.username')}</th><th>{date ? t('field.pwChanged') : t('col.strength')}</th></tr></thead>
      <tbody>{rows.map((e) => (
        <tr key={e.id} data-id={e.id} onClick={() => open(e.id)} title={t('openItem')}>
          <td>{e.title}</td><td>{e.username || '–'}</td><td>{date ? fmtDay(e.password_changed, locale) : <ScoreBadge t={t} score={e.score} />}</td>
        </tr>
      ))}</tbody>
    </table>
  );
}

export function ReportView({ t, tErr, locale, open }: { t: Tr; tErr: TErr; locale: Locale; open: (id: string) => void }) {
  const [r, setR] = useState<Report | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const load = () => void api.report().then((x) => { setR(x); setErr(null); }, (e) => setErr(tErr(parseError(e) as ApiError)));
  useEffect(load, []);
  if (err) return <div className="ou-panel-body"><p className="ou-inline-msg ou-error ov-pad">{err}</p></div>;
  if (!r) return <div className="ou-panel-body"><div className="ou-empty"><span className="ou-spinner" /></div></div>;
  const sec = (title: string, n: number, help: string, body: React.ReactNode, id: string) => (
    <section className="ov-repsec" data-section={id}>
      <h4>{title} <span className={`ou-badge ${n ? 'ou-warn' : 'ou-ok'}`}>{fmtNumber(n, locale)}</span></h4>
      <p className="ov-side-note">{help}</p>
      {n > 0 ? body : <p className="ov-ok-text">{t('rep.none')}</p>}
    </section>
  );
  return (
    <div className="ou-panel-body ov-report">
      <div className="ov-repsum" data-testid="report-summary">
        <span>{t('rep.logins', { n: fmtNumber(r.logins, locale) })}</span>
        <span>{t('rep.withPw', { n: fmtNumber(r.with_password, locale) })}</span>
        <span>{t('rep.withTotp', { n: fmtNumber(r.with_totp, locale) })}</span>
        <span className="ov-muted">{t('rep.checked', { d: fmtDate(r.checked_at, locale) })}</span>
        <button className="ou-btn ov-small" onClick={load}><Ic name="refresh" />{t('rep.again')}</button>
      </div>
      <p className="ov-side-note">{t('rep.local')}</p>
      {sec(t('rep.weak'), r.weak.length, t('rep.weakHelp'), <EntryTable t={t} rows={r.weak} open={open} locale={locale} />, 'weak')}
      {sec(t('rep.reused'), r.reused.length, t('rep.reusedHelp'), r.reused.map((g, i) => (
        <div key={i} className="ov-group"><span className="ov-muted">{t('rep.group', { n: i + 1, c: g.length })}</span><EntryTable t={t} rows={g} open={open} locale={locale} /></div>
      )), 'reused')}
      {sec(t('rep.old'), r.old.length, t('rep.oldHelp'), <EntryTable t={t} rows={r.old} open={open} locale={locale} date />, 'old')}
      {sec(t('rep.http'), r.insecure_url.length, t('rep.httpHelp'), <EntryTable t={t} rows={r.insecure_url} open={open} locale={locale} />, 'http')}
    </div>
  );
}
