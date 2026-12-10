import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, KINDS, watchProgress, type HistoryEntry, type Kind, type OutputInfo, type Progress, type Recovered, type Report, type SourceInfo } from './api';
import { initialLang, translate, type Key, type Lang } from './i18n';
import {
  basename, capsToBytes, clampMiB, counts, filterFiles, formatBytes, formatCount, formatDuration, formatOffset, formatTime, hexRows, joinPath, MIB, newestFirst,
  percent, PREVIEWABLE, shortHash, speed, type StatusFilter, type TypeFilter,
} from './model';
import { Icon, Toasts, useSplitter, type Toast } from './ui';
import { FsView, IntegrityBadge } from './FsView';
import { ImagingView } from './ImagingView';

type Tr = (k: Key, v?: Record<string, string | number>) => string;
type Caps = Partial<Record<Kind, number>>;
type View = 'carve' | 'fs' | 'image';
const VIEWS: View[] = ['carve', 'fs', 'image'];

const errText = (e: unknown) => String((e as Error)?.message ?? e);

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function load<T>(key: string, fallback: T): T {
  try { const v = localStorage.getItem(key); return v ? (JSON.parse(v) as T) : fallback; } catch { return fallback; }
}

function Brand() {
  return (
    <div className="or-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><rect x="4.5" y="4" width="6" height="8" rx="1" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.3" /><circle cx="11" cy="11" r="2.2" fill="var(--ou-accent)" stroke="var(--ou-accent-text)" strokeWidth="1.3" /><path d="m12.6 12.6 1.8 1.8" stroke="var(--ou-accent-text)" strokeWidth="1.4" strokeLinecap="round" /></svg>
      OpenRecover
    </div>
  );
}

function StatusBadge({ f, t, long }: { f: Recovered; t: Tr; long?: boolean }) {
  return <span className={`ou-badge ${f.status === 'complete' ? 'ou-ok' : 'ou-warn'}`} title={t(`status.${f.status}` as Key)}>{t(`${long ? 'status' : 'badge'}.${f.status}` as Key)}</span>;
}

function Details({ report, f, t, locale, width }: { report: Report; f: Recovered; t: Tr; locale: string; width: number }) {
  const [hex, setHex] = useState<{ key: string; hex: string; err?: string } | null>(null);
  const [thumb, setThumb] = useState<{ key: string; url: string | null; broken?: boolean } | null>(null);
  const key = `${report.id}:${f.offset}`;
  useEffect(() => {
    let live = true;
    api.preview(report.id, f.offset).then((p) => live && setHex({ key, hex: p.hex }), (e) => live && setHex({ key, hex: '', err: errText(e) }));
    if (PREVIEWABLE.includes(f.type)) api.thumbnail(report.id, f.offset).then((u) => live && setThumb({ key, url: u }), () => live && setThumb({ key, url: null }));
    else setThumb(null);
    return () => { live = false; };
  }, [report.id, f.offset, f.type, key]);
  const rows = hex?.key === key ? hexRows(hex.hex, f.offset, width >= 560 ? 16 : 8) : [];
  return (
    <div className="or-details-body">
      <div className="ou-props or-props">
        <span className="ou-key">{t('file')}</span><span className="ou-val ou-mono" title={joinPath(report.output, f.file)}>{f.file}</span>
        <span className="ou-key">{t('offset')}</span><span className="ou-val ou-mono">{formatOffset(f.offset)} ({formatCount(f.offset, locale)})</span>
        <span className="ou-key">{t('length')}</span><span className="ou-val">{formatBytes(f.length, locale)} ({formatCount(f.length, locale)} B)</span>
        <span className="ou-key">{t('type')}</span><span className="ou-val">{t(`kind.${f.type}` as Key)} (.{f.ext})</span>
        <span className="ou-key">{t('status')}</span><span className="ou-val"><StatusBadge f={f} t={t} long /></span>
        <span className="ou-key">{t('end')}</span><span className="ou-val">{t(`end.${f.end}` as Key)}</span>
        <span className="ou-key">{t('integrity')}</span><span className="ou-val"><span className="or-conf"><IntegrityBadge i={f.integrity} t={t} />{f.integrity ? t(`integ.${f.integrity}.why` as Key) : ''}</span></span>
      </div>
      <div className="or-hash"><span>{t('sha256')}</span><code className="ou-mono">{f.sha256}</code></div>
      {PREVIEWABLE.includes(f.type) && (
        <section className="or-thumb" aria-label={t('thumbnail')}>
          <h4>{t('thumbnail')}</h4>
          {thumb?.key === key && (thumb.url && !thumb.broken
            ? <img src={thumb.url} alt={f.file} onError={() => setThumb({ ...thumb, broken: true })} />
            : <p className="or-muted">{t('noThumb')}</p>)}
        </section>
      )}
      <section className="or-hexwrap" aria-label={t('hexPreview')}>
        <h4>{t('hexPreview')}</h4>
        {hex?.key === key && hex.err ? <p className="or-muted">{hex.err}</p> : (
          <pre className="or-hex ou-mono">{rows.map((r) => <div key={r.addr}><span className="or-addr">{r.addr}</span>  {r.hex}  <span className="or-ascii">{r.ascii}</span></div>)}</pre>
        )}
      </section>
    </div>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openrecover.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const [defaultCaps, setDefaultCaps] = useState<Caps>({});
  const [caps, setCaps] = useState<Caps>(() => load('openrecover.caps', {}));
  const [kinds, setKinds] = useState<Kind[]>(() => load('openrecover.kinds', KINDS));
  const [source, setSource] = useState(() => localStorage.getItem('openrecover.source') ?? '');
  const [output, setOutput] = useState(() => localStorage.getItem('openrecover.output') ?? '');
  const [srcInfo, setSrcInfo] = useState<SourceInfo | null>(null);
  const [srcErr, setSrcErr] = useState<string | null>(null);
  const [outInfo, setOutInfo] = useState<OutputInfo | null>(null);
  const [outErr, setOutErr] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [report, setReport] = useState<Report | null>(null);
  const [sel, setSel] = useState<number | null>(null);
  const [typeFilter, setTypeFilter] = useState<TypeFilter>('all');
  const [statusFilter, setStatusFilter] = useState<StatusFilter>('all');
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [settings, setSettings] = useState(false);
  const [view, setView] = useState<View>(() => { const v = localStorage.getItem('openrecover.view'); return v === 'fs' || v === 'image' ? v : 'carve'; });
  const [fsBusy, setFsBusy] = useState(false);
  const [imgBusy, setImgBusy] = useState(false);
  const [fsStatus, setFsStatus] = useState('');
  const [imgStatus, setImgStatus] = useState('');
  const [sideW, sideHandle] = useSplitter(210, 170, 420, 'before', 'openrecover.sideWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(640, Math.max(340, window.innerWidth * 0.26))), 300, 900, 'after', 'openrecover.detailsWidth');
  const tableRef = useRef<HTMLDivElement>(null);

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), x.kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast({ kind: 'error', title: t('failed'), text: errText(e) }), [t, toast]);

  const checkSrc = useCallback(async (p: string) => {
    if (!p.trim()) { setSrcInfo(null); setSrcErr(null); return null; }
    try { const i = await api.checkSource(p.trim()); setSrcInfo(i); setSrcErr(null); return i; } catch (e) { setSrcInfo(null); setSrcErr(errText(e)); return null; }
  }, []);
  const checkOut = useCallback(async (p: string, src?: string) => {
    if (!p.trim()) { setOutInfo(null); setOutErr(null); return null; }
    try { const i = await api.checkOutput(p.trim(), src); setOutInfo(i); setOutErr(null); return i; } catch (e) { setOutInfo(null); setOutErr(errText(e)); return null; }
  }, []);

  const refreshHistory = useCallback(async () => {
    try { setHistory(newestFirst(await api.history())); } catch (e) { fail(e); }
  }, [fail]);

  useEffect(() => {
    api.defaults().then((d) => setDefaultCaps(Object.fromEntries(d.kinds.map((k) => [k.id, Math.round(k.cap / MIB)])))).catch(fail);
    void refreshHistory();
    if (source) void checkSrc(source);
    if (output) void checkOut(output, source);
  }, []);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openrecover.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openrecover.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('openrecover.caps', JSON.stringify(caps)); }, [caps]);
  useEffect(() => { localStorage.setItem('openrecover.kinds', JSON.stringify(kinds)); }, [kinds]);
  useEffect(() => { localStorage.setItem('openrecover.source', source); }, [source]);
  useEffect(() => { localStorage.setItem('openrecover.output', output); }, [output]);
  useEffect(() => { localStorage.setItem('openrecover.view', view); }, [view]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || running || fsBusy || imgBusy) return;
      const v = VIEWS[Number(e.key) - 1];
      if (v) { e.preventDefault(); setView(v); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [running, fsBusy, imgBusy]);

  const files = useMemo(() => (report ? filterFiles(report.files, typeFilter, statusFilter) : []), [report, typeFilter, statusFilter]);
  const shown = files.slice(0, 5000);
  const cnt = useMemo(() => counts(report?.files ?? []), [report]);
  const selected = report?.files.find((f) => f.offset === sel) ?? null;

  const open = async (id: string) => {
    try {
      const r = await api.loadRun(id);
      setReport(r); setSel(r.files[0]?.offset ?? null); setTypeFilter('all'); setStatusFilter('all');
    } catch (e) { fail(e); }
  };

  const start = async () => {
    if (!kinds.length) { toast({ kind: 'warn', title: t('chooseTypes') }); return; }
    const s = await checkSrc(source);
    const o = await checkOut(output, s?.path);
    if (!s || !o) return;
    setRunning(true);
    setReport(null); setSel(null);
    setProgress({ scanned: 0, total: s.size, found: 0, written: 0, elapsed_ms: 0, copying: null, done: false });
    const stop = await watchProgress((p) => { if (!p.done && p.total === s.size) setProgress(p); });
    try {
      const r = await api.recover(s.path, o.path, kinds, capsToBytes({ ...defaultCaps, ...caps }));
      setReport(r); setSel(r.files[0]?.offset ?? null); setTypeFilter('all'); setStatusFilter('all');
      if (r.outcome === 'completed') toast({ kind: 'ok', title: t('recovered'), text: t('counts', { n: r.files.length, c: counts(r.files).complete, t: counts(r.files).truncated }) });
      else if (r.outcome === 'cancelled') toast({ kind: 'warn', title: t('cancelled'), text: t('counts', { n: r.files.length, c: counts(r.files).complete, t: counts(r.files).truncated }) });
      else toast({ kind: 'error', title: r.outcome === 'no_space' ? t('noSpace') : t('failed'), text: r.error ?? '' });
      if (r.history_error) toast({ kind: 'warn', title: t('historyFailed'), text: r.history_error });
      void checkOut(output, s.path);
      await refreshHistory();
    } catch (e) {
      fail(e);
    } finally { stop(); setRunning(false); setProgress(null); }
  };

  const browse = async (what: 'image' | 'folder') => {
    try {
      const p = what === 'image' ? await api.pickImage() : await api.pickFolder();
      if (!p) return;
      if (what === 'image') { setSource(p); void checkSrc(p); } else { setOutput(p); void checkOut(p, srcInfo?.path); }
    } catch (e) { fail(e); }
  };

  const onTableKey = (e: React.KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const i = shown.findIndex((f) => f.offset === sel);
    const n = Math.max(0, Math.min(shown.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    if (shown[n]) {
      setSel(shown[n].offset);
      tableRef.current?.querySelector(`tr[data-off="${shown[n].offset}"]`)?.scrollIntoView({ block: 'nearest' });
    }
  };

  const p: Progress | null = running ? progress : report ? { scanned: report.scanned, total: report.source_size, found: report.files.length, written: 0, elapsed_ms: report.duration_ms, copying: null, done: true } : null;
  const progressText = p
    ? (p.done ? t('finished', { a: formatBytes(p.scanned, locale), d: formatDuration(p.elapsed_ms, locale), s: formatBytes(speed(p), locale) })
      : t('progress', { a: formatBytes(p.scanned, locale), b: formatBytes(p.total, locale), s: formatBytes(speed(p), locale), n: formatCount(p.found, locale) }))
    : '';
  const busy = running || fsBusy || imgBusy;
  const carveRuns = history.filter((h) => h.mode !== 'filesystem');
  const toastsNode = <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />;
  const canStart = !running && !!source.trim() && !!output.trim() && kinds.length > 0;
  const message = srcErr ?? outErr;

  return (
    <div className="ou-app or-app">
      <div className="ou-toolbar or-toolbar" role="toolbar" aria-label="OpenRecover">
        <Brand />
        <span className="ou-sep" />
        {view !== 'image' && (<>
        <label className="or-path">
          <span>{t('image')}</span>
          <input className="ou-input ou-mono" aria-label={t('image')} placeholder={t('imagePlaceholder')} value={source} disabled={busy} spellCheck={false}
            aria-invalid={!!srcErr} title={srcErr ?? srcInfo?.path ?? ''}
            onChange={(e) => setSource(e.target.value)} onBlur={() => void checkSrc(source)} onKeyDown={(e) => e.key === 'Enter' && void checkSrc(source)} />
          <button type="button" className="ou-btn or-browse" disabled={busy} title={t('browse')} aria-label={`${t('browse')}: ${t('image')}`} onClick={() => void browse('image')}><Icon name="file" /><span>{t('browse')}</span></button>
        </label>
        <label className="or-path">
          <span>{t('output')}</span>
          <input className="ou-input ou-mono" aria-label={t('output')} placeholder={t('outputPlaceholder')} value={output} disabled={busy} spellCheck={false}
            aria-invalid={!!outErr} title={outErr ?? outInfo?.path ?? ''}
            onChange={(e) => setOutput(e.target.value)} onBlur={() => void checkOut(output, srcInfo?.path)} onKeyDown={(e) => e.key === 'Enter' && void checkOut(output, srcInfo?.path)} />
          <button type="button" className="ou-btn or-browse" disabled={busy} title={t('browse')} aria-label={`${t('browse')}: ${t('output')}`} onClick={() => void browse('folder')}><Icon name="folder" /><span>{t('browse')}</span></button>
        </label>
        </>)}
        <span className="ou-grow" />
        {view === 'carve' && (running
          ? <button className="ou-btn or-action" onClick={() => void api.cancel()}><Icon name="stop" />{t('cancel')}</button>
          : <button className="ou-btn ou-primary or-action" disabled={!canStart || fsBusy} onClick={() => void start()}><Icon name="play" />{t('start')}</button>)}
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setSettings(true)}><Icon name="gear" /></button>
      </div>
      <div className="ou-tabs or-tabs" role="tablist" aria-label={t('viewsLabel')}>
        {VIEWS.map((v, i) => (
          <button key={v} role="tab" aria-selected={view === v} disabled={busy && view !== v} title={`Ctrl+${i + 1}`} onClick={() => setView(v)}>{t(`view.${v}`)}</button>
        ))}
      </div>
      {view === 'image' ? (
        <ImagingView t={t} locale={locale} busy={imgBusy} setBusy={setImgBusy} toast={toast} fail={fail} onStatus={setImgStatus} toasts={toastsNode} />
      ) : view === 'fs' ? (
        <FsView t={t} locale={locale} source={source} output={output} checkSrc={checkSrc} checkOut={checkOut} busy={fsBusy} setBusy={setFsBusy}
          toast={toast} fail={fail} history={history} refreshHistory={refreshHistory} onStatus={setFsStatus} toasts={toastsNode} />
      ) : (<>
      <div className="or-optbar">
        <span className="or-label">{t('types')}</span>
        <div className="or-kinds" role="group" aria-label={t('types')}>
          {KINDS.map((k) => (
            <label key={k} className="ou-check">
              <input type="checkbox" disabled={running} checked={kinds.includes(k)} onChange={(e) => setKinds((l) => (e.target.checked ? KINDS.filter((x) => x === k || l.includes(x)) : l.filter((x) => x !== k)))} />
              {t(`kind.${k}` as Key)}
            </label>
          ))}
        </div>
        <span className="ou-grow" />
        {p && (
          <div className="or-progress" aria-live="polite">
            <div className="ou-progress or-bar" role="progressbar" aria-label={t('scanning')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(percent(p.scanned, p.total))}>
              <span style={{ width: `${percent(p.scanned, p.total)}%` }} />
            </div>
            <span className="or-ptext">{progressText}</span>
          </div>
        )}
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav or-runs" aria-label={t('runs')}>
              <h4>{t('runs')}</h4>
              {!carveRuns.length ? <p className="or-side-note">{t('noRuns')}</p> : carveRuns.map((h) => (
                <button key={h.id} className="or-run" aria-current={report?.id === h.id ? 'page' : undefined} title={`${h.source}\n${h.output}`} onClick={() => void open(h.id)}>
                  <span className="or-run-text">
                    <b>{basename(h.source)}</b>
                    <span>{formatTime(h.at, locale)} · {t('found', { n: formatCount(h.found, locale) })}</span>
                  </span>
                  {h.outcome !== 'completed' && <span className={`ou-dot ${h.outcome === 'cancelled' ? 'ou-warn' : 'ou-error'}`} title={t(`outcome.${h.outcome}` as Key)} />}
                </button>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label="Resize runs" />
        <main className="ou-panel or-main">
          {message && <div className="ou-inline-msg ou-error or-msg" role="alert"><Icon name="alert" /><span>{message}</span></div>}
          {!report ? (
            <div className="ou-empty or-intro">
              {running ? <><span className="ou-spinner" /><b>{t('scanning')}</b><span>{t('scanningHint')}</span></> : (
                <>
                  <Icon name="search" />
                  <b>{t('emptyTitle')}</b>
                  <span>{t('emptyText')}</span>
                  <ul className="or-safety">
                    <li><Icon name="shield" />{t('safety1')}</li>
                    <li><Icon name="alert" />{t('safety2')}</li>
                    <li><Icon name="check" />{t('safety3')}</li>
                  </ul>
                </>
              )}
            </div>
          ) : (
            <>
              <div className="or-head">
                <div className="or-head-text">
                  <b>{t('results')}</b>
                  <span title={report.source}>{t('resultsOf', { n: formatCount(report.files.length, locale), name: basename(report.source) })}</span>
                </div>
                <select className="ou-select" aria-label={t('filterType')} value={typeFilter} onChange={(e) => setTypeFilter(e.target.value as TypeFilter)}>
                  <option value="all">{t('allTypes')} ({cnt.total})</option>
                  {KINDS.filter((k) => cnt.byType[k]).map((k) => <option key={k} value={k}>{t(`kind.${k}` as Key)} ({cnt.byType[k]})</option>)}
                </select>
                <select className="ou-select" aria-label={t('filterStatus')} value={statusFilter} onChange={(e) => setStatusFilter(e.target.value as StatusFilter)}>
                  <option value="all">{t('anyStatus')}</option>
                  <option value="complete">{t('status.complete')} ({cnt.complete})</option>
                  <option value="truncated">{t('status.truncated')} ({cnt.truncated})</option>
                </select>
              </div>
              <div className="ou-panel-body or-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onTableKey} aria-label={t('results')}>
                {!shown.length ? <div className="ou-empty"><Icon name="filter" /><b>{report.files.length ? t('noMatches') : t('noneFound')}</b></div> : (
                  <table className="ou-table or-results or-carve-table">
                    <colgroup><col className="or-c-off" /><col className="or-c-type" /><col className="or-c-size" /><col className="or-c-status" /><col className="or-c-integ" /><col className="or-c-end" /><col /></colgroup>
                    <thead><tr><th>{t('colOffset')}</th><th>{t('colType')}</th><th className="ou-num">{t('colSize')}</th><th>{t('colStatus')}</th><th>{t('colIntegrity')}</th><th>{t('colEnd')}</th><th>{t('colHash')}</th></tr></thead>
                    <tbody>
                      {shown.map((f) => (
                        <tr key={f.offset} data-off={f.offset} aria-selected={f.offset === sel} onClick={() => setSel(f.offset)}>
                          <td className="ou-mono">{formatOffset(f.offset)}</td>
                          <td>{t(`kind.${f.type}` as Key)}</td>
                          <td className="ou-num">{formatBytes(f.length, locale)}</td>
                          <td><StatusBadge f={f} t={t} /></td>
                          <td><IntegrityBadge i={f.integrity} t={t} /></td>
                          <td>{t(`end.${f.end}` as Key)}</td>
                          <td className="ou-mono" title={f.sha256}>{shortHash(f.sha256)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
              </div>
              <p className="or-note">{t('completeNote')} {t('integrityNote')}</p>
            </>
          )}
          {toastsNode}
        </main>
        <div {...detHandle} aria-label="Resize details" />
        <aside className="ou-panel or-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{t('details')}</div>
          <div className="ou-panel-body">
            {report && selected ? <Details report={report} f={selected} t={t} locale={locale} width={detW} /> : <p className="or-side-note">{t('selectFile')}</p>}
          </div>
        </aside>
      </div>
      </>)}
      <footer className="ou-statusbar">
        {view === 'image' ? <span className="or-sb-path or-sb-img">{imgStatus}</span> : (<>
        <span className="or-sb-path" title={srcInfo?.path ?? source}>{srcInfo ? t('sourceInfo', { p: `${srcInfo.path} (${formatBytes(srcInfo.size, locale)})` }) : source ? t('sourceInfo', { p: source }) : t('noSource')}</span>
        <span className="or-sb-path" title={report?.output ?? outInfo?.path ?? output}>{report && view === 'carve' ? t('outputInfo', { p: report.output }) : outInfo ? t('outputInfo', { p: `${outInfo.path} (${t('freeSpace', { f: formatBytes(outInfo.free, locale) })})` }) : output ? t('outputInfo', { p: output }) : t('noOutput')}</span>
        </>)}
        {view === 'fs' && fsStatus && <span className="or-sb-counts">{fsStatus}</span>}
        {view === 'carve' && report && <span className="or-sb-counts">{t('counts', { n: formatCount(cnt.total, locale), c: formatCount(cnt.complete, locale), t: formatCount(cnt.truncated, locale) })}</span>}
        <span className="ou-grow" />
        {view === 'carve' && report && <span className={`or-sb-outcome ${report.outcome === 'completed' ? '' : report.outcome === 'cancelled' ? 'or-warn' : 'or-bad'}`}>{t(`outcome.${report.outcome}` as Key)}</span>}
      </footer>
      {settings && (
        <dialog className="ou-dialog or-settings" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setSettings(false)} aria-labelledby="set-title">
          <header id="set-title">{t('settings')}</header>
          <div className="ou-dialog-body ou-settings">
            <div className="ou-setting"><div>{t('language')}</div><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="en">English</option><option value="de">Deutsch</option></select></div>
            <div className="ou-setting"><div>{t('theme')}</div><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
            <div className="or-caps">
              <div className="or-caps-head"><div><b>{t('maxSizes')}</b><p>{t('maxSizesHint')}</p></div><button className="ou-btn" onClick={() => setCaps({})}>{t('reset')}</button></div>
              <div className="or-caps-grid">
                {KINDS.map((k) => (
                  <label key={k}>
                    <span>{t(`kind.${k}` as Key)}</span>
                    <input className="ou-input" type="number" min={1} aria-label={`${t('maxSizes')} ${t(`kind.${k}` as Key)}`} value={caps[k] ?? defaultCaps[k] ?? ''}
                      onChange={(e) => { const v = Number(e.target.value); setCaps((c) => ({ ...c, [k]: e.target.value === '' ? undefined : clampMiB(v) })); }} />
                    <span className="or-unit">{t('mib')}</span>
                  </label>
                ))}
              </div>
            </div>
          </div>
          <footer><button className="ou-btn ou-primary" autoFocus onClick={() => setSettings(false)}>{t('ok')}</button></footer>
        </dialog>
      )}
    </div>
  );
}
