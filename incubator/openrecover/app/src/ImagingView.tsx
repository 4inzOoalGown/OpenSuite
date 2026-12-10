import { useCallback, useEffect, useState } from 'react';
import { api, watchImageProgress, type Identity, type ImagingProgress, type ImagingReport, type ImagingStatus } from './api';
import type { Key } from './i18n';
import { basename, formatBytes, formatCount, formatDuration, formatOffset, formatTime, imagingSummary, percent, speed } from './model';
import { Icon, useSplitter, type Toast } from './ui';

type Tr = (k: Key, v?: Record<string, string | number>) => string;

const errText = (e: unknown) => String((e as Error)?.message ?? e);

export interface ImagingViewProps {
  t: Tr;
  locale: string;
  busy: boolean;
  setBusy: (b: boolean) => void;
  toast: (x: Omit<Toast, 'id'>) => void;
  fail: (e: unknown) => void;
  onStatus: (s: string) => void;
  toasts: React.ReactNode;
}

function ResultView({ r, t, locale }: { r: ImagingReport; t: Tr; locale: string }) {
  const level = imagingSummary(r);
  const verified = r.verified === null ? 'none' : r.verified ? 'yes' : 'no';
  return (
    <section className="or-img-result" aria-label={t('imgResult')}>
      <h4>{t('imgResult')} <span className={`ou-badge ou-${level === 'ok' ? 'ok' : level === 'warn' ? 'warn' : 'error'} or-img-outcome`}>{t(`outcome.${r.outcome}` as Key)}</span></h4>
      {r.error && <div className="ou-inline-msg ou-error or-msg" role="alert"><Icon name="alert" /><span>{r.error}</span></div>}
      <div className="ou-props or-props">
        <span className="ou-key">{t('imgSource')}</span><span className="ou-val ou-mono">{r.source.path}</span>
        <span className="ou-key">{t('imgSize')}</span><span className="ou-val">{formatBytes(r.size, locale)} ({formatCount(r.size, locale)} B)</span>
        <span className="ou-key">{t('imgCopied')}</span><span className="ou-val or-img-copied">{formatBytes(r.copied, locale)} ({formatCount(r.copied, locale)} B){r.resumed_from !== null ? ` · ${t('imgResumedFrom', { a: formatBytes(r.resumed_from, locale) })}` : ''}</span>
        <span className="ou-key">{t('duration')}</span><span className="ou-val">{formatDuration(r.duration_ms, locale)}</span>
        <span className="ou-key">{t('imgVerified')}</span><span className={`ou-val ${r.verified === false ? 'or-bad' : ''}`}>{t(`imgVerified.${verified}` as Key)}</span>
        {r.source_unchanged !== null && <><span className="ou-key">{t('imgSourceState')}</span><span className={`ou-val ${r.source_unchanged ? '' : 'or-bad'}`}>{t(r.source_unchanged ? 'imgSrc.same' : 'imgSrc.changed')}</span></>}
      </div>
      {r.sha256 && <div className="or-hash"><span>{t('sha256')}</span><code className="ou-mono or-img-sha">{r.sha256}</code></div>}
      <h4>{t('imgFiles')}</h4>
      <div className="ou-props or-props or-img-files">
        {r.outcome === 'completed' && r.report ? (<>
          <span className="ou-key">{t('imgImage')}</span><span className="ou-val ou-mono">{r.destination}</span>
          <span className="ou-key">{t('imgHashFile')}</span><span className="ou-val ou-mono">{`${r.destination}.sha256`}</span>
          <span className="ou-key">{t('imgReport')}</span><span className="ou-val ou-mono">{r.report}</span>
        </>) : (<>
          {r.part && <><span className="ou-key">{t('imgPart')}</span><span className="ou-val ou-mono">{r.part}</span></>}
          {r.log && <><span className="ou-key">{t('imgLog')}</span><span className="ou-val ou-mono">{r.log}</span></>}
        </>)}
      </div>
      {r.outcome !== 'completed' && r.part && <p className="or-side-note or-img-kept">{t('imgPartKept')}</p>}
      <h4>{t('imgBad')}</h4>
      {!r.bad.length ? <p className="or-side-note or-img-nobad">{t('imgNoBad')}</p> : (
        <>
          <p className="or-side-note">{t('imgBadSummary', { n: formatCount(r.bad.length, locale), b: formatBytes(r.bad_bytes, locale) })}</p>
          <table className="ou-table ou-dense or-img-bad">
            <thead><tr><th>{t('colOffset')}</th><th className="ou-num">{t('length')}</th><th>{t('colError')}</th></tr></thead>
            <tbody>{r.bad.slice(0, 500).map((b) => <tr key={b.offset}><td className="ou-mono">{formatOffset(b.offset)}</td><td className="ou-num">{formatCount(b.length, locale)}</td><td>{b.error}</td></tr>)}</tbody>
          </table>
        </>
      )}
    </section>
  );
}

export function ImagingView({ t, locale, busy, setBusy, toast, fail, onStatus, toasts }: ImagingViewProps) {
  const [source, setSource] = useState(() => localStorage.getItem('openrecover.imgSource') ?? '');
  const [dest, setDest] = useState(() => localStorage.getItem('openrecover.imgDest') ?? '');
  const [srcId, setSrcId] = useState<Identity | null>(null);
  const [srcErr, setSrcErr] = useState<string | null>(null);
  const [pending, setPending] = useState<ImagingStatus | null>(null);
  const [resume, setResume] = useState(false);
  const [progress, setProgress] = useState<ImagingProgress | null>(null);
  const [report, setReport] = useState<ImagingReport | null>(null);
  const [detW, detHandle] = useSplitter(Math.round(Math.min(560, Math.max(320, window.innerWidth * 0.26))), 280, 800, 'after', 'openrecover.imgDetailsWidth');

  useEffect(() => { localStorage.setItem('openrecover.imgSource', source); }, [source]);
  useEffect(() => { localStorage.setItem('openrecover.imgDest', dest); }, [dest]);

  const checkSource = useCallback(async (p: string) => {
    if (!p.trim()) { setSrcId(null); setSrcErr(null); return null; }
    try { const i = await api.imageSource(p.trim()); setSrcId(i); setSrcErr(null); return i; } catch (e) { setSrcId(null); setSrcErr(errText(e)); return null; }
  }, []);
  const checkDest = useCallback(async (p: string, keepChoice = false) => {
    if (!p.trim()) { setPending(null); setResume(false); return null; }
    try { const s = await api.imageStatus(p.trim()); setPending(s); setResume((r) => (s ? (keepChoice ? r : true) : false)); return s; } catch { setPending(null); setResume(false); return null; }
  }, []);

  useEffect(() => {
    if (source) void checkSource(source);
    if (dest) void checkDest(dest);
  }, []);

  useEffect(() => {
    onStatus(report ? `${t('imgResult')}: ${basename(report.destination)} · ${t(`outcome.${report.outcome}` as Key)}`
      : srcId ? `${t('imgSource')}: ${srcId.path} (${formatBytes(srcId.size, locale)})` : '');
  }, [report, srcId, locale, t, onStatus]);

  const start = async () => {
    if (!dest.trim()) { toast({ kind: 'warn', title: t('chooseDest') }); return; }
    const s = await checkSource(source);
    if (!s) return;
    const hadPending = !!pending;
    setBusy(true); setReport(null);
    setProgress({ copied: pending && resume ? pending.copied : 0, total: s.size, bad: 0, elapsed_ms: 0, done: false });
    const stop = await watchImageProgress((p) => { if (p.total === s.size) setProgress(p); });
    try {
      const r = await api.imageCreate(s.path, dest.trim(), resume && !!pending);
      setReport(r);
      const level = imagingSummary(r);
      if (r.outcome === 'completed') toast({ kind: level === 'error' ? 'error' : level, title: t('imaged'), text: basename(r.destination) });
      else if (r.outcome === 'cancelled') toast({ kind: 'warn', title: t('imgCancelled'), text: t('imgPartKept') });
      else toast({ kind: 'error', title: r.outcome === 'no_space' ? t('noSpace') : t('failed'), text: r.error ?? '' });
    } catch (e) { fail(e); } finally {
      stop(); setBusy(false); setProgress(null);
      void checkDest(dest, hadPending);
    }
  };

  const browse = async (what: 'source' | 'dest') => {
    try {
      const p = what === 'source' ? await api.pickImage() : await api.pickSave();
      if (!p) return;
      if (what === 'source') { setSource(p); void checkSource(p); } else { setDest(p); void checkDest(p); }
    } catch (e) { fail(e); }
  };

  const ptext = progress ? t('imgProgress', { a: formatBytes(progress.copied, locale), b: formatBytes(progress.total, locale), s: formatBytes(speed({ scanned: progress.copied, elapsed_ms: progress.elapsed_ms }), locale), n: formatCount(progress.bad, locale) }) : '';

  return (
    <>
      <div className="or-optbar or-imgbar">
        {busy
          ? <button className="ou-btn or-img-cancel" onClick={() => void api.cancel()}><Icon name="stop" />{t('cancel')}</button>
          : <button className="ou-btn ou-primary or-img-start" disabled={!source.trim() || !dest.trim()} onClick={() => void start()}><Icon name="copy" />{t('imgStart')}</button>}
        <span className="ou-grow" />
        {progress && (
          <div className="or-progress" aria-live="polite">
            <div className="ou-progress or-bar" role="progressbar" aria-label={t('imgCopying')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(percent(progress.copied, progress.total))}>
              <span style={{ width: `${percent(progress.copied, progress.total)}%` }} />
            </div>
            <span className="or-ptext">{ptext}</span>
          </div>
        )}
      </div>
      <div className="ou-workspace">
        <main className="ou-panel or-main">
          <div className="ou-panel-body or-img-body">
            <section className="or-img-form" aria-label={t('imgTitle')}>
              <h3>{t('imgTitle')}</h3>
              <p className="or-img-text">{t('imgText')}</p>
              <fieldset className="or-img-kind">
                <legend>{t('imgSourceKind')}</legend>
                <label className="ou-check"><input type="radio" name="img-kind" checked readOnly disabled={busy} />{t('imgKind.file')}</label>
                <label className="ou-check or-img-device" title={t('imgDeviceWhy')}><input type="radio" name="img-kind" disabled aria-describedby="img-device-why" />{t('imgKind.device')} <span className="ou-badge">{t('imgDeviceOff')}</span></label>
                <p id="img-device-why" className="or-side-note or-img-why"><Icon name="shield" />{t('imgDeviceWhy')}</p>
              </fieldset>
              <div className="or-img-grid">
                <label htmlFor="img-src">{t('imgSource')}</label>
                <div className="or-path">
                  <input id="img-src" className="ou-input ou-mono" placeholder={t('imgSourcePh')} value={source} disabled={busy} spellCheck={false} aria-invalid={!!srcErr}
                    onChange={(e) => setSource(e.target.value)} onBlur={() => void checkSource(source)} onKeyDown={(e) => e.key === 'Enter' && void checkSource(source)} />
                  <button type="button" className="ou-btn or-browse" disabled={busy} aria-label={`${t('browse')}: ${t('imgSource')}`} onClick={() => void browse('source')}><Icon name="file" /><span>{t('browse')}</span></button>
                </div>
                <span />
                <span className="or-side-note or-img-srcinfo">{srcErr ? <span className="or-bad" role="alert">{srcErr}</span> : srcId ? `${formatBytes(srcId.size, locale)} (${formatCount(srcId.size, locale)} B)` : ''}</span>
                <label htmlFor="img-dest">{t('imgDest')}</label>
                <div className="or-path">
                  <input id="img-dest" className="ou-input ou-mono" placeholder={t('imgDestPh')} value={dest} disabled={busy} spellCheck={false}
                    onChange={(e) => setDest(e.target.value)} onBlur={() => void checkDest(dest)} onKeyDown={(e) => e.key === 'Enter' && void checkDest(dest)} />
                  <button type="button" className="ou-btn or-browse" disabled={busy} aria-label={`${t('browse')}: ${t('imgDest')}`} onClick={() => void browse('dest')}><Icon name="folder" /><span>{t('browse')}</span></button>
                </div>
              </div>
              {pending && (
                <div className="ou-inline-msg ou-warn or-msg or-img-pending">
                  <Icon name="alert" />
                  <span>
                    {t('imgInterrupted', { c: formatBytes(pending.copied, locale), s: formatBytes(pending.source.size, locale), d: formatTime(pending.updated, locale) })}
                    <label className="ou-check or-img-resume"><input type="checkbox" checked={resume} disabled={busy} onChange={(e) => setResume(e.target.checked)} />{t('imgResume')}</label>
                  </span>
                </div>
              )}
            </section>
            {report ? <ResultView r={report} t={t} locale={locale} /> : !busy && <p className="or-side-note or-img-none">{t('imgNone')}</p>}
          </div>
          {toasts}
        </main>
        <div {...detHandle} aria-label="Resize details" />
        <aside className="ou-panel or-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('limitsTitle')}>
          <div className="ou-panel-head">{t('limitsTitle')}</div>
          <div className="ou-panel-body">
            <ul className="or-safety or-img-limits">
              <li><Icon name="shield" />{t('imgSafety1')}</li>
              <li><Icon name="check" />{t('imgSafety2')}</li>
              <li><Icon name="alert" />{t('imgSafety3')}</li>
              <li className="or-img-trim"><Icon name="alert" />{t('imgTrim')}</li>
              <li className="or-img-enc"><Icon name="alert" />{t('imgEncryption')}</li>
            </ul>
          </div>
        </aside>
      </div>
    </>
  );
}
