import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, KINDS, watchProgress, type HistoryEntry, type Integrity, type Kind, type OutputInfo, type Progress, type Recovered, type Report, type SourceInfo } from './api';
import { errText, initialLang, translate, type Key, type Lang } from './i18n';
import {
  basename, capsToBytes, clampMiB, countIntegrity, counts, filterFiles, formatBytes, formatCount, formatDuration, formatOffset, formatTime, joinPath, MIB, migrateKinds, newestFirst,
  percent, PREVIEWABLE, shortHash, speed, toggleAll, type SizeBand, type StatusFilter, type TypeFilter,
} from './model';
import { Icon, Toasts, useSplitter, type Toast } from './ui';
import { FsView } from './FsView';
import { IntegrityBadge, IntegritySelect, PreviewPane, SelectBar, SizeSelect, type Tr } from './Preview';
import { ImagingView } from './ImagingView';

type Caps = Partial<Record<Kind, number>>;
type View = 'carve' | 'fs' | 'image';
const VIEWS: View[] = ['carve', 'fs', 'image'];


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
  return (
    <div className="or-details-body">
      <PreviewPane id={`${report.id}:${report.source}:${f.offset}:${f.length}`} load={() => api.previewFound(report.source, f.offset, f.length)} integrity={f.integrity}
        fallback={report.id && PREVIEWABLE.includes(f.type) ? () => api.thumbnail(report.id, f.offset) : undefined}
        name={f.file || formatOffset(f.offset)} base={f.offset} width={width} hexTitle={t('hexPreview')} t={t} locale={locale} />
      <div className="ou-props or-props">
        {f.file && <><span className="ou-key">{t('file')}</span><span className="ou-val ou-mono" title={joinPath(report.output, f.file)}>{f.file}</span></>}
        {f.error && <><span className="ou-key">{t('colResult')}</span><span className="ou-val or-bad">{errText(f.error)}</span></>}
        <span className="ou-key">{t('offset')}</span><span className="ou-val ou-mono">{formatOffset(f.offset)} ({formatCount(f.offset, locale)})</span>
        <span className="ou-key">{t('length')}</span><span className="ou-val">{formatBytes(f.length, locale)} ({formatCount(f.length, locale)} B)</span>
        <span className="ou-key">{t('type')}</span><span className="ou-val">{t(`kind.${f.type}` as Key)}{f.ext && ` (.${f.ext})`}</span>
        <span className="ou-key">{t('status')}</span><span className="ou-val"><StatusBadge f={f} t={t} long /></span>
        <span className="ou-key">{t('end')}</span><span className="ou-val">{t(`end.${f.end}` as Key)}</span>
        <span className="ou-key">{t('integrity')}</span><span className="ou-val"><IntegrityBadge i={f.integrity} t={t} /></span>
      </div>
      {f.sha256 && <div className="or-hash"><span>{t('sha256')}</span><code className="ou-mono">{f.sha256}</code></div>}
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
  const [kinds, setKinds] = useState<Kind[]>(() => migrateKinds(load('openrecover.kinds', null), load('openrecover.knownKinds', null)));
  const [margin, setMargin] = useState(64 * MIB);
  const [source, setSource] = useState(() => localStorage.getItem('openrecover.source') ?? '');
  const [output, setOutput] = useState(() => localStorage.getItem('openrecover.output') ?? '');
  const [srcInfo, setSrcInfo] = useState<SourceInfo | null>(null);
  const [srcErr, setSrcErr] = useState<string | null>(null);
  const [outInfo, setOutInfo] = useState<OutputInfo | null>(null);
  const [outErr, setOutErr] = useState<string | null>(null);
  const [job, setJob] = useState<'scan' | 'all' | 'copy' | null>(null);
  const running = job !== null;
  const [progress, setProgress] = useState<Progress | null>(null);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [report, setReport] = useState<Report | null>(null);
  const [found, setFound] = useState<Report | null>(null);
  const [live, setLive] = useState<Report | null>(null);
  const [checked, setChecked] = useState<Set<number>>(new Set());
  const [byType, setByType] = useState(() => load('openrecover.byType', false));
  const [sizeFilter, setSizeFilter] = useState<SizeBand | 'all'>('all');
  const [integFilter, setIntegFilter] = useState<Integrity | 'all'>('all');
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
    api.defaults().then((d) => { setDefaultCaps(Object.fromEntries(d.kinds.map((k) => [k.id, Math.round(k.cap / MIB)]))); setMargin(d.margin); }).catch(fail);
    void refreshHistory();
    if (source) void checkSrc(source);
    if (output) void checkOut(output, source);
  }, []);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openrecover.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openrecover.lang', lang); }, [lang]);
  useEffect(() => { localStorage.setItem('openrecover.caps', JSON.stringify(caps)); }, [caps]);
  useEffect(() => { localStorage.setItem('openrecover.kinds', JSON.stringify(kinds)); localStorage.setItem('openrecover.knownKinds', JSON.stringify(KINDS)); }, [kinds]);
  useEffect(() => { localStorage.setItem('openrecover.byType', JSON.stringify(byType)); }, [byType]);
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

  const current = running ? live : report ?? found;
  const picking = !!current && (running ? job === 'scan' : !current.id);
  const files = useMemo(() => (current ? filterFiles(current.files, typeFilter, statusFilter, sizeFilter, integFilter) : []), [current, typeFilter, statusFilter, sizeFilter, integFilter]);
  const shown = files.slice(0, 5000);
  const cnt = useMemo(() => counts(current?.files ?? []), [current]);
  const levels = useMemo(() => countIntegrity(current?.files ?? []), [current]);
  const selected = current?.files.find((f) => f.offset === sel) ?? null;
  const chosen = !picking ? [] : checked.size ? current.files.filter((f) => checked.has(f.offset)) : selected ? [selected] : [];
  const allChecked = files.length > 0 && files.every((f) => checked.has(f.offset));
  const resetFilters = () => { setTypeFilter('all'); setStatusFilter('all'); setSizeFilter('all'); setIntegFilter('all'); };

  const open = async (id: string) => {
    try {
      const r = await api.loadRun(id);
      setReport(r); setSel(r.files[0]?.offset ?? null); resetFilters();
    } catch (e) { fail(e); }
  };

  const work = async (kind: 'scan' | 'all' | 'copy', src: string, total: number, size: number, call: () => Promise<Report>) => {
    setJob(kind); setSel(null); resetFilters();
    setLive(null);
    setProgress({ scanned: 0, total, found: 0, written: 0, elapsed_ms: 0, copying: null, done: false });
    const stop = await watchProgress((p) => {
      if (p.done || p.total !== total) return;
      setProgress(p);
      const fresh = p.fresh;
      if (fresh?.length) {
        setLive((l) => ({
          id: '', source: src, source_size: size, output: '', started: 0, finished: 0, duration_ms: 0, scanned: 0, outcome: 'completed', error: null, kinds: [], caps: {},
          files: [...(l?.files ?? []), ...fresh],
        }));
      }
    });
    try {
      const r = await call();
      const n = r.files.length;
      const c = counts(r.files);
      const list = kind === 'scan';
      if (list) { setFound(r); setReport(null); } else setReport(r);
      setSel((s) => s ?? r.files[0]?.offset ?? null);
      const lost = r.files.filter((f) => f.error).length;
      const text = lost ? `${t('notWritten')}: ${lost}` : t('counts', { n, c: c.complete, t: c.truncated });
      if (r.outcome === 'completed') toast({ kind: lost ? 'warn' : 'ok', title: t(list ? 'scanDone' : 'recovered'), text });
      else if (r.outcome === 'cancelled') toast({ kind: 'warn', title: t(list ? 'scanCancelled' : 'cancelled'), text });
      else toast({ kind: 'error', title: r.outcome === 'no_space' ? t('noSpace') : t('failed'), text: r.error ? errText(r.error) : '' });
      if (r.history_error) toast({ kind: 'warn', title: t('historyFailed'), text: r.history_error });
    } catch (e) {
      fail(e);
    } finally { stop(); setJob(null); setProgress(null); setLive(null); }
    if (kind !== 'scan') { void checkOut(output, src); await refreshHistory(); }
  };

  const start = async (kind: 'scan' | 'all') => {
    if (!kinds.length) { toast({ kind: 'warn', title: t('chooseTypes') }); return; }
    const s = await checkSrc(source);
    const o = kind === 'all' ? await checkOut(output, s?.path) : null;
    if (!s || (kind === 'all' && !o)) return;
    const max = capsToBytes({ ...defaultCaps, ...caps });
    setReport(null); setFound(null); setChecked(new Set());
    await work(kind, s.path, s.size, s.size, () => (o ? api.recover(s.path, o.path, kinds, max) : api.scan(s.path, kinds, max)));
  };

  const recoverChosen = async () => {
    if (!found || !chosen.length) return;
    const o = await checkOut(output, found.source);
    if (!o) return;
    const items = chosen.map((f) => ({ offset: f.offset, length: f.length, type: f.type }));
    const bytes = items.reduce((a, x) => a + x.length, 0);
    await work('copy', found.source, bytes, found.source_size, () => api.recoverSelected(found.source, o.path, found.kinds, found.caps, items, byType));
  };

  const browse = async (what: 'image' | 'folder') => {
    try {
      const p = what === 'image' ? await api.pickImage() : await api.pickFolder();
      if (!p) return;
      if (what === 'image') { setSource(p); void checkSrc(p); } else { setOutput(p); void checkOut(p, srcInfo?.path); }
    } catch (e) { fail(e); }
  };

  const toggle = (off: number) => setChecked((c) => toggleAll(c, [off], !c.has(off)));

  const onTableKey = (e: React.KeyboardEvent) => {
    if (e.key === ' ' && picking && selected && e.target === e.currentTarget) { e.preventDefault(); toggle(selected.offset); return; }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const i = shown.findIndex((f) => f.offset === sel);
    const n = Math.max(0, Math.min(shown.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    if (shown[n]) {
      setSel(shown[n].offset);
      tableRef.current?.querySelector(`tr[data-off="${shown[n].offset}"]`)?.scrollIntoView({ block: 'nearest' });
    }
  };

  const copied = job === 'copy' || (!running && !!current?.selection);
  const p: Progress | null = running ? progress : current ? { scanned: current.scanned, total: current.selection?.bytes ?? current.source_size, found: current.files.length, written: 0, elapsed_ms: current.duration_ms, copying: null, done: true } : null;
  const amounts = p && { a: formatBytes(p.scanned, locale), b: formatBytes(p.total, locale), s: formatBytes(speed(p), locale), n: formatCount(p.found, locale), d: formatDuration(p.elapsed_ms, locale) };
  const progressText = p && amounts ? t(p.done ? (copied ? 'finishedCopy' : 'finished') : copied ? 'progressCopy' : 'progress', amounts) : '';
  const busy = running || fsBusy || imgBusy;
  const carveRuns = history.filter((h) => h.mode !== 'filesystem');
  const toastsNode = <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />;
  const canScan = !busy && !!source.trim() && kinds.length > 0;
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
          : <>
            <button className="ou-btn ou-primary or-scan" title={t('scanHint')} disabled={!canScan} onClick={() => void start('scan')}><Icon name="search" />{t('scan')}</button>
            <button className="ou-btn or-action" title={t('recoverAllHint')} disabled={!canScan || !output.trim()} onClick={() => void start('all')}><Icon name="download" />{t('recoverAll')}</button>
          </>)}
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
          toast={toast} fail={fail} history={history} refreshHistory={refreshHistory} onStatus={setFsStatus} toasts={toastsNode}
          free={outInfo?.free ?? null} margin={margin} byType={byType} setByType={setByType} />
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
          {!current ? (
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
              <div className="or-head or-carve-head">
                <div className="or-head-text">
                  <b>{t(picking ? 'foundFiles' : 'results')}</b>
                  <span title={current.source}>{t('resultsOf', { n: formatCount(current.files.length, locale), name: basename(current.source) })}</span>
                </div>
                {report && found && !running && <button className="ou-btn or-back" onClick={() => { setReport(null); setSel(found.files[0]?.offset ?? null); resetFilters(); }}>{t('backFound')}</button>}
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
              <div className="or-filters">
                <SizeSelect value={sizeFilter} onChange={setSizeFilter} t={t} />
                <IntegritySelect value={integFilter} onChange={setIntegFilter} count={levels} t={t} />
              </div>
              <div className="ou-panel-body or-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onTableKey} aria-label={t('results')}>
                {!shown.length ? <div className="ou-empty"><Icon name="filter" /><b>{current.files.length ? t('noMatches') : t('noneFound')}</b></div> : (
                  <table className="ou-table or-results or-carve-table">
                    <colgroup>{picking && <col className="or-c-chk" />}<col className="or-c-off" /><col className="or-c-type" /><col className="or-c-size" /><col className="or-c-status" /><col className="or-c-integ" />{picking ? <col /> : <><col className="or-c-end" /><col /></>}</colgroup>
                    <thead><tr>
                      {picking && <th className="or-chk"><input type="checkbox" aria-label={t('selectAll')} checked={allChecked} disabled={!files.length} onChange={(e) => setChecked((c) => toggleAll(c, files.map((f) => f.offset), e.target.checked))} /></th>}
                      <th>{t('colOffset')}</th><th>{t('colType')}</th><th className="ou-num">{t('colSize')}</th><th className="or-statuscell">{t('colStatus')}</th><th>{t('colIntegrity')}</th><th className={picking ? 'or-endpick' : 'or-endcell'}>{t('colEnd')}</th>{!picking && <th>{t('colHash')}</th>}
                    </tr></thead>
                    <tbody>
                      {shown.map((f) => (
                        <tr key={`${f.offset}:${f.type}`} data-off={f.offset} aria-selected={f.offset === sel} onClick={() => setSel(f.offset)}>
                          {picking && <td className="or-chk"><input type="checkbox" aria-label={`${t(`kind.${f.type}` as Key)} ${formatOffset(f.offset)}`} checked={checked.has(f.offset)} onClick={(e) => e.stopPropagation()} onChange={() => toggle(f.offset)} /></td>}
                          <td className="ou-mono">{formatOffset(f.offset)}</td>
                          <td>{t(`kind.${f.type}` as Key)}</td>
                          <td className="ou-num">{formatBytes(f.length, locale)}</td>
                          <td className="or-statuscell"><StatusBadge f={f} t={t} /></td>
                          <td><IntegrityBadge i={f.integrity} t={t} /></td>
                          <td className={picking ? 'or-endpick' : 'or-endcell'}>{t(`end.${f.end}` as Key)}</td>
                          {!picking && <td className={f.error ? 'or-bad' : 'ou-mono'} title={f.error ? errText(f.error) : f.sha256}>{f.error ? t('notWritten') : shortHash(f.sha256)}</td>}
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
              </div>
              {picking && <SelectBar n={chosen.length} bytes={chosen.reduce((a, f) => a + f.length, 0)} free={outInfo?.free ?? null} margin={margin} byType={byType} setByType={setByType} busy={busy} onRecover={() => void recoverChosen()} t={t} locale={locale} />}
              <p className="or-note">{files.length > shown.length ? t('rowsCut', { n: formatCount(shown.length, locale), m: formatCount(files.length, locale) }) : picking ? t('listNote') : `${t('completeNote')} ${t('integrityNote')}`}</p>
            </>
          )}
          {toastsNode}
        </main>
        <div {...detHandle} aria-label="Resize details" />
        <aside className="ou-panel or-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{t('details')}</div>
          <div className="ou-panel-body">
            {current && selected ? <Details report={current} f={selected} t={t} locale={locale} width={detW} /> : <p className="or-side-note">{t(picking ? 'chooseFound' : 'selectFile')}</p>}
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
        {view === 'carve' && current && <span className="or-sb-counts">{t('counts', { n: formatCount(cnt.total, locale), c: formatCount(cnt.complete, locale), t: formatCount(cnt.truncated, locale) })}</span>}
        <span className="ou-grow" />
        {view === 'carve' && !running && current && <span className={`or-sb-outcome ${current.outcome === 'completed' ? '' : current.outcome === 'cancelled' ? 'or-warn' : 'or-bad'}`}>{t(`outcome.${current.outcome}` as Key)}</span>}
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
