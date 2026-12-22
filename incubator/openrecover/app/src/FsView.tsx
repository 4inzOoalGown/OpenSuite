import { useEffect, useMemo, useRef, useState } from 'react';
import { api, watchFsProgress, type Analysis, type FsEntry, type FsProgress, type FsRecovered, type FsReport, type HistoryEntry, type OutputInfo, type Partition, type SourceInfo } from './api';
import { type Key } from './i18n';
import { basename, countIntegrity, entryCounts, extCounts, filterEntries, folderOf, formatBytes, formatCount, formatOffset, formatStamp, formatTime, joinPath, percent, shortHash, toggleAll, type EntryFilter } from './model';
import { IntegrityBadge, IntegritySelect, PreviewPane, SelectBar, SizeSelect } from './Preview';
import { Icon, useSplitter, type Toast } from './ui';

type Tr = (k: Key, v?: Record<string, string | number>) => string;

const confClass = { high: 'ou-ok', medium: 'ou-info', low: 'ou-warn' } as const;

export interface FsViewProps {
  t: Tr;
  locale: string;
  source: string;
  output: string;
  checkSrc: (p: string) => Promise<SourceInfo | null>;
  checkOut: (p: string, src?: string) => Promise<OutputInfo | null>;
  busy: boolean;
  setBusy: (b: boolean) => void;
  toast: (x: Omit<Toast, 'id'>) => void;
  fail: (e: unknown) => void;
  history: HistoryEntry[];
  refreshHistory: () => Promise<void>;
  onStatus: (s: string) => void;
  free: number | null;
  margin: number;
  byType: boolean;
  setByType: (v: boolean) => void;
  toasts: React.ReactNode;
}

function ConfBadge({ c, t }: { c: FsEntry['confidence']; t: Tr }) {
  return <span className={`ou-badge ${confClass[c]}`} title={t(`conf.${c}.why` as Key)}>{t(`conf.${c}` as Key)}</span>;
}

const layoutText = (e: { layout: FsEntry['layout']; runs: unknown[] }, t: Tr) =>
  e.layout === 'runs' ? (e.runs.length === 1 ? t('layout.run') : t('layout.runs', { n: e.runs.length })) : t(`layout.${e.layout}` as Key);

const owText = (e: { overwritten: FsEntry['overwritten']; live?: boolean }, t: Tr) => (e.live ? '–' : t(`ow.${e.overwritten}` as Key));

function entryText(e: FsEntry, fs: Partition['fs'], t: Tr) {
  if (fs === 'ntfs') return t('entry.ntfs', { n: e.id });
  if (fs === 'exfat') return t('entry.exfat', { n: formatOffset(e.id) });
  if (fs === 'ext') return t('entry.offset', { n: formatOffset(e.id) });
  return t('entry.fat', { n: formatOffset(e.id) });
}

function partTitle(p: Partition, t: Tr) {
  return `#${p.index} ${t(`fs.${p.fs}` as Key)}${p.label ? ` · ${p.label}` : ''}`;
}

function partHint(p: Partition, t: Tr) {
  return [p.note ?? `${p.type_name}${p.name ? ` · ${p.name}` : ''}`, p.found_by === 'signature' ? t('foundBySignature') : ''].filter(Boolean).join('\n');
}

function EntryDetails({ e, part, source, fsName, t, locale, width }: { e: FsEntry; part: Partition; source: string; fsName: string; t: Tr; locale: string; width: number }) {
  const key = `${source}:${part.index}:${e.id}`;
  const readable = e.recoverable && !e.dir && e.size > 0;
  const cs = e.cluster_size;
  const tz = e.local_time ? ` (${t('localTime')})` : '';
  return (
    <div className="or-details-body">
      {readable && <PreviewPane id={key} load={() => api.previewEntry(source, part.index, e.id)} name={e.name} base={0} width={width} hexTitle={t('fsHex')} t={t} locale={locale} />}
      <div className="ou-props or-props">
        <span className="ou-key">{t('file')}</span><span className="ou-val">{e.name}</span>
        <span className="ou-key">{t('fullPath')}</span><span className="ou-val ou-mono">{e.path ?? `?/${e.name}`}</span>
        <span className="ou-key">{t('colState')}</span><span className="ou-val">{e.live ? t('state.live.long') : t('state.deleted')}</span>
        <span className="ou-key">{t('entryId')}</span><span className="ou-val ou-mono">{entryText(e, part.fs, t)}</span>
        {e.inode != null && <><span className="ou-key">{t('inode')}</span><span className="ou-val ou-mono">{formatCount(e.inode, locale)}</span></>}
        <span className="ou-key">{t('length')}</span><span className="ou-val">{formatBytes(e.size, locale)} ({formatCount(e.size, locale)} B)</span>
        <span className="ou-key">{t('created')}</span><span className="ou-val">{formatStamp(e.created, e.local_time, locale)}{e.created !== null ? tz : ''}</span>
        <span className="ou-key">{t('modified')}</span><span className="ou-val">{formatStamp(e.modified, e.local_time, locale)}{e.modified !== null ? tz : ''}</span>
        <span className="ou-key">{t('accessed')}</span><span className="ou-val">{formatStamp(e.accessed, e.local_time, locale)}{e.accessed !== null ? tz : ''}</span>
        <span className="ou-key">{t('method')}</span><span className="ou-val">{t('method.fs', { fs: fsName })}</span>
        <span className="ou-key">{t('layout')}</span><span className="ou-val">{layoutText(e, t)}</span>
        <span className="ou-key">{t('confidence')}</span><span className="ou-val"><span className="or-conf"><ConfBadge c={e.confidence} t={t} />{t(`conf.${e.confidence}.why` as Key)}</span></span>
        {!e.live && <><span className="ou-key">{t('overwritten')}</span><span className="ou-val">{t(`ow.${e.overwritten}.long` as Key, { a: formatCount(e.allocated, locale), c: formatCount(e.clusters, locale) })}</span></>}
      </div>
      {e.notes.length > 0 && (
        <section className="or-notes" aria-label={t('notes')}>
          <h4>{t('notes')}</h4>
          <ul>{e.notes.map((n) => <li key={n}><Icon name="alert" />{t(`note.${n}` as Key)}</li>)}</ul>
        </section>
      )}
      {e.runs.length > 0 && (
        <section className="or-runs-table" aria-label={t('runsTitle')}>
          <h4>{t('runsTitle')}</h4>
          <table className="ou-table ou-dense">
            <colgroup><col className="or-c-vcn" /><col className="or-c-lcn" /><col className="or-c-cnt" /><col /></colgroup>
            <thead><tr><th className="ou-num">{t('colVcn')}</th><th className="ou-num">{t('colLcn')}</th><th className="ou-num">{t('colCount')}</th><th>{t('colImageOffset')}</th></tr></thead>
            <tbody>
              {e.runs.slice(0, 500).map((r) => (
                <tr key={r.vcn}>
                  <td className="ou-num">{formatCount(r.vcn, locale)}</td>
                  <td className="ou-num">{r.lcn === null ? t('sparseRun') : formatCount(r.lcn, locale)}</td>
                  <td className="ou-num">{formatCount(r.clusters, locale)}</td>
                  <td className="ou-mono">{r.lcn === null ? '–' : `0x${(e.run_offset + r.lcn * cs).toString(16)}`}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}
    </div>
  );
}

function RunDetails({ f, report, t, locale }: { f: FsRecovered; report: FsReport; t: Tr; locale: string }) {
  return (
    <div className="or-details-body">
      <div className="ou-props or-props">
        <span className="ou-key">{t('file')}</span><span className="ou-val ou-mono">{f.file ? joinPath(report.output, f.file) : '–'}</span>
        <span className="ou-key">{t('fullPath')}</span><span className="ou-val ou-mono">{f.path ?? `?/${f.name}`}</span>
        <span className="ou-key">{t('length')}</span><span className="ou-val">{formatBytes(f.size, locale)} ({formatCount(f.size, locale)} B)</span>
        <span className="ou-key">{t('method')}</span><span className="ou-val">{t('method.fs', { fs: t(`fs.${report.fs}` as Key) })}</span>
        <span className="ou-key">{t('layout')}</span><span className="ou-val">{layoutText(f, t)}</span>
        <span className="ou-key">{t('confidence')}</span><span className="ou-val"><span className="or-conf"><ConfBadge c={f.confidence} t={t} />{t(`conf.${f.confidence}.why` as Key)}</span></span>
        {!f.live && <><span className="ou-key">{t('overwritten')}</span><span className="ou-val">{t(`ow.${f.overwritten}.long` as Key, { a: formatCount(f.allocated, locale), c: formatCount(f.clusters, locale) })}</span></>}
        {f.live && <><span className="ou-key">{t('colState')}</span><span className="ou-val">{t('state.live.long')}</span></>}
        <span className="ou-key">{t('integrity')}</span><span className="ou-val"><span className="or-conf"><IntegrityBadge i={f.integrity} t={t} />{f.integrity ? t(`integ.${f.integrity}.why` as Key) : ''}</span></span>
        {f.error && <><span className="ou-key">{t('colResult')}</span><span className="ou-val or-bad">{f.error}</span></>}
      </div>
      {f.sha256 && <div className="or-hash"><span>{t('sha256')}</span><code className="ou-mono">{f.sha256}</code></div>}
      {f.notes.length > 0 && (
        <section className="or-notes" aria-label={t('notes')}>
          <h4>{t('notes')}</h4>
          <ul>{f.notes.map((n) => <li key={n}><Icon name="alert" />{t(`note.${n}` as Key)}</li>)}</ul>
        </section>
      )}
    </div>
  );
}

export function FsView(props: FsViewProps) {
  const { t, locale, source, output, checkSrc, checkOut, busy, setBusy, toast, fail, history, refreshHistory, onStatus, toasts, free, margin, byType, setByType } = props;
  const [analysis, setAnalysis] = useState<Analysis | null>(null);
  const [part, setPart] = useState<number | null>(null);
  const [filter, setFilter] = useState<EntryFilter>({ query: '', confidence: 'all', overwrite: 'all', folders: false, live: false });
  const [checked, setChecked] = useState<Set<number>>(new Set());
  const [sel, setSel] = useState<number | null>(null);
  const [progress, setProgress] = useState<FsProgress | null>(null);
  const [run, setRun] = useState<FsReport | null>(null);
  const [runSel, setRunSel] = useState<number | null>(null);
  const [sideW, sideHandle] = useSplitter(230, 170, 460, 'before', 'openrecover.fsSideWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(640, Math.max(360, window.innerWidth * 0.28))), 300, 900, 'after', 'openrecover.fsDetailsWidth');
  const tableRef = useRef<HTMLDivElement>(null);

  const partition = analysis?.table.partitions.find((p) => p.index === part) ?? null;
  const volume = analysis?.volumes.find((v) => v.partition === part) ?? null;
  const all = useMemo(() => volume?.entries ?? [], [volume]);
  const matching = useMemo(() => filterEntries(all, filter), [all, filter]);
  const shown = matching.slice(0, 5000);
  const exts = useMemo(() => extCounts(filter.live ? all : all.filter((e) => !e.live)), [all, filter.live]);
  const levels = useMemo(() => countIntegrity(filter.live ? all : all.filter((e) => !e.live)), [all, filter.live]);
  const cnt = useMemo(() => entryCounts(all), [all]);
  const selected = all.find((e) => e.id === sel) ?? null;
  const pickable = matching.filter((e) => e.recoverable && !e.dir);
  const allChecked = pickable.length > 0 && pickable.every((e) => checked.has(e.id));
  const fsRuns = history.filter((h) => h.mode === 'filesystem');
  const runFile = run?.files.find((f) => f.id === runSel) ?? null;

  const nChosen = checked.size || (selected?.recoverable && !selected.dir ? 1 : 0);
  useEffect(() => {
    onStatus(run ? t('recoveredOf', { n: formatCount(run.files.filter((f) => f.sha256).length, locale), m: formatCount(run.files.length, locale), name: basename(run.output) })
      : volume ? `${t('fsCounts', { f: formatCount(cnt.files, locale), o: formatCount(cnt.overwritten, locale) })} · ${t('selected', { n: formatCount(nChosen, locale) })}` : '');
  }, [run, volume, cnt, nChosen, locale, t, onStatus]);

  const choosePart = (p: number) => { setPart(p); setFilter((f) => ({ ...f, type: 'all', integrity: 'all' })); setChecked(new Set()); setSel(null); setRun(null); };

  const analyse = async () => {
    const s = await checkSrc(source);
    if (!s) return;
    setBusy(true); setRun(null);
    setProgress({ stage: 'mft', partition: 0, done: 0, total: 0, found: 0 });
    const stop = await watchFsProgress((p) => setProgress(p));
    try {
      const a = await api.fsAnalyze(s.path);
      setAnalysis(a);
      const first = a.table.partitions.find((p) => a.volumes.some((v) => v.partition === p.index && !v.error)) ?? a.table.partitions[0];
      setPart(first?.index ?? null); setChecked(new Set()); setSel(null);
      setFilter((f) => ({ ...f, query: '', type: 'all', size: 'all', integrity: 'all', from: '', to: '' }));
    } catch (e) { fail(e); } finally { stop(); setBusy(false); setProgress(null); }
  };

  const recover = async () => {
    if (!analysis || !partition) return;
    const ids = checked.size ? [...checked] : selected && selected.recoverable && !selected.dir ? [selected.id] : [];
    if (!ids.length) { toast({ kind: 'warn', title: t('chooseFiles') }); return; }
    const o = await checkOut(output, analysis.source);
    if (!o) return;
    setBusy(true);
    setProgress({ stage: 'copy', partition: partition.index, done: 0, total: ids.length, found: 0 });
    const stop = await watchFsProgress((p) => setProgress(p));
    try {
      const r = await api.fsRecover(analysis.source, o.path, partition.index, ids, byType);
      const n = r.files.filter((f) => f.sha256).length;
      if (r.outcome === 'completed') toast({ kind: n === r.files.length ? 'ok' : 'warn', title: t('fsRecovered'), text: t('recoveredOf', { n, m: r.files.length, name: basename(r.output) }) });
      else if (r.outcome === 'cancelled') toast({ kind: 'warn', title: t('cancelled'), text: t('recoveredOf', { n, m: r.files.length, name: basename(r.output) }) });
      else toast({ kind: 'error', title: r.outcome === 'no_space' ? t('noSpace') : t('failed'), text: r.error ?? '' });
      if (r.history_error) toast({ kind: 'warn', title: t('historyFailed'), text: r.history_error });
      setRun(r); setRunSel(r.files[0]?.id ?? null);
      void checkOut(output, analysis.source);
      await refreshHistory();
    } catch (e) { fail(e); } finally { stop(); setBusy(false); setProgress(null); }
  };

  const openRun = async (id: string) => {
    try { const r = await api.loadFsRun(id); setRun(r); setRunSel(r.files[0]?.id ?? null); } catch (e) { fail(e); }
  };

  const toggle = (id: number, on: boolean) => setChecked((c) => { const n = new Set(c); if (on) n.add(id); else n.delete(id); return n; });

  const onKey = (e: React.KeyboardEvent) => {
    const list = run ? run.files.map((f) => f.id) : shown.map((x) => x.id);
    const cur = run ? runSel : sel;
    if (e.key === ' ' && !run && selected && selected.recoverable && !selected.dir) { e.preventDefault(); toggle(selected.id, !checked.has(selected.id)); return; }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const i = list.indexOf(cur ?? -1);
    const n = list[Math.max(0, Math.min(list.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))];
    if (n === undefined) return;
    if (run) setRunSel(n); else setSel(n);
    tableRef.current?.querySelector(`tr[data-id="${n}"]`)?.scrollIntoView({ block: 'nearest' });
  };

  const ptext = progress ? (progress.total > 0
    ? t('stage', { s: t(`stage.${progress.stage}` as Key), d: formatCount(progress.done, locale), t: formatCount(progress.total, locale) })
    : `${t(`stage.${progress.stage}` as Key)} ${formatCount(progress.done, locale)}`) : '';
  const chosen = checked.size ? all.filter((e) => checked.has(e.id)) : selected?.recoverable && !selected.dir ? [selected] : [];

  return (
    <>
      <div className="or-optbar or-fsbar">
        <button className="ou-btn ou-primary or-analyse" disabled={busy || !source.trim()} onClick={() => void analyse()}><Icon name="search" />{t('analyse')}</button>
        {busy && <button className="ou-btn" onClick={() => void api.cancel()}><Icon name="stop" />{t('cancel')}</button>}
        <span className="ou-grow" />
        {progress && (
          <div className="or-progress" aria-live="polite">
            <div className={`ou-progress or-bar${progress.total ? '' : ' ou-indeterminate'}`} role="progressbar" aria-label={t('analysing')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(percent(progress.done, progress.total))}>
              <span style={{ width: `${progress.total ? percent(progress.done, progress.total) : 30}%` }} />
            </div>
            <span className="or-ptext">{ptext}</span>
          </div>
        )}
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav or-parts" aria-label={t('partitions')}>
              <h4>{t('partitions')}</h4>
              {!analysis ? <p className="or-side-note">{t('noPartitions')}</p> : (
                <>
                  <p className="or-side-note or-table-info" title={analysis.table.disk_id ?? ''}>{t('tableInfo', { s: t(`scheme.${analysis.table.scheme}` as Key) })}</p>
                  {analysis.table.partitions.map((p) => (
                    <button key={p.index} className="or-run" aria-current={part === p.index && !run ? 'page' : undefined} title={partHint(p, t)} onClick={() => choosePart(p.index)}>
                      <span className="or-run-text">
                        <b>{partTitle(p, t)}</b>
                        <span>{formatBytes(p.length, locale)} · {p.supported ? t('deletedCount', { n: formatCount(p.deleted ?? 0, locale) }) : t('unsupported')}</span>
                      </span>
                      {!p.supported && <span className="ou-dot ou-warn" />}
                    </button>
                  ))}
                  {analysis.table.warnings.map((w) => <p key={w} className="or-side-note or-warn-note"><Icon name="alert" />{w}</p>)}
                </>
              )}
              <h4>{t('fsRuns')}</h4>
              {!fsRuns.length ? <p className="or-side-note">{t('noRuns')}</p> : fsRuns.map((h) => (
                <button key={h.id} className="or-run or-fsrun" aria-current={run?.id === h.id ? 'page' : undefined} title={`${h.source}\n${h.output}`} onClick={() => void openRun(h.id)}>
                  <span className="or-run-text">
                    <b>{basename(h.source)} #{h.partition}</b>
                    <span>{formatTime(h.at, locale)} · {formatCount(h.complete, locale)}/{formatCount(h.found, locale)}</span>
                  </span>
                  {h.outcome !== 'completed' && <span className={`ou-dot ${h.outcome === 'cancelled' ? 'ou-warn' : 'ou-error'}`} title={t(`outcome.${h.outcome}` as Key)} />}
                </button>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label="Resize partitions" />
        <main className="ou-panel or-main">
          {run ? (
            <>
              <div className="or-head">
                <div className="or-head-text">
                  <b>{t('recoveredFiles')}</b>
                  <span title={run.output}>{t('recoveredOf', { n: formatCount(run.files.filter((f) => f.sha256).length, locale), m: formatCount(run.files.length, locale), name: run.output })}</span>
                </div>
                {analysis && <button className="ou-btn" onClick={() => setRun(null)}>{t('back')}</button>}
              </div>
              <div className="ou-panel-body or-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onKey} aria-label={t('recoveredFiles')}>
                <table className="ou-table or-results or-fsrun-table">
                  <colgroup><col /><col className="or-c-size" /><col className="or-c-conf" /><col className="or-c-integ" /><col className="or-c-ow" /><col className="or-c-hash" /></colgroup>
                  <thead><tr><th>{t('fullPath')}</th><th className="ou-num">{t('colSize')}</th><th>{t('colConfidence')}</th><th>{t('colIntegrity')}</th><th>{t('colOverwritten')}</th><th>{t('colHash')}</th></tr></thead>
                  <tbody>
                    {run.files.map((f) => (
                      <tr key={f.id} data-id={f.id} aria-selected={f.id === runSel} onClick={() => setRunSel(f.id)}>
                        <td className="ou-mono" title={f.path ?? f.name}>{f.path ?? `?/${f.name}`}</td>
                        <td className="ou-num">{formatBytes(f.size, locale)}</td>
                        <td><ConfBadge c={f.confidence} t={t} /></td>
                        <td><IntegrityBadge i={f.integrity} t={t} /></td>
                        <td>{owText(f, t)}</td>
                        <td className={f.sha256 ? 'ou-mono' : 'or-bad'} title={f.sha256 ?? f.error ?? ''}>{f.sha256 ? shortHash(f.sha256) : f.error}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <p className="or-note">{t('integrityNote')}</p>
            </>
          ) : !analysis || !partition ? (
            <div className="ou-empty or-intro">
              {busy ? <><span className="ou-spinner" /><b>{t('analysing')}</b></> : (
                <>
                  <Icon name="tree" />
                  <b>{t('fsIntro')}</b>
                  <span>{t('fsIntroText')}</span>
                  <ul className="or-safety">
                    <li><Icon name="shield" />{t('safety1')}</li>
                    <li><Icon name="check" />{t('fsSafety1')}</li>
                    <li><Icon name="alert" />{t('fsSafety2')}</li>
                  </ul>
                </>
              )}
            </div>
          ) : (
            <>
              <div className="or-head or-fs-head">
                <div className="or-head-text">
                  <b>{t('deletedFiles')}</b>
                  <span>{t('deletedOf', { n: formatCount(matching.length, locale), m: formatCount(all.length, locale), p: partTitle(partition, t) })}</span>
                </div>
                <label className="ou-search or-search">
                  <Icon name="search" />
                  <input className="ou-input" type="search" aria-label={t('search')} placeholder={t('search')} value={filter.query} onChange={(e) => setFilter({ ...filter, query: e.target.value })} />
                </label>
                <select className="ou-select" aria-label={t('filterConfidence')} value={filter.confidence} onChange={(e) => setFilter({ ...filter, confidence: e.target.value as EntryFilter['confidence'] })}>
                  <option value="all">{t('anyConfidence')}</option>
                  {(['high', 'medium', 'low'] as const).map((c) => <option key={c} value={c}>{t(`conf.${c}`)} ({cnt[c]})</option>)}
                </select>
                <select className="ou-select" aria-label={t('filterOverwrite')} value={filter.overwrite} onChange={(e) => setFilter({ ...filter, overwrite: e.target.value as EntryFilter['overwrite'] })}>
                  <option value="all">{t('anyOverwrite')}</option>
                  {(['none', 'partial', 'full'] as const).map((c) => <option key={c} value={c}>{t(`ow.${c}`)}</option>)}
                </select>
                <label className="ou-check or-folders"><input type="checkbox" checked={filter.folders} onChange={(e) => setFilter({ ...filter, folders: e.target.checked })} />{t('showFolders')}</label>
                <label className="ou-check or-live" title={t('filterLive')}><input type="checkbox" aria-label={t('filterLive')} checked={!!filter.live} onChange={(e) => setFilter({ ...filter, live: e.target.checked })} />{t('showLive')} ({formatCount(cnt.live, locale)})</label>
              </div>
              <div className="or-filters">
                <select className="ou-select" aria-label={t('filterExt')} value={filter.type ?? 'all'} onChange={(e) => setFilter({ ...filter, type: e.target.value })}>
                  <option value="all">{t('allTypes')}</option>
                  {exts.map(([x, n]) => <option key={x} value={x}>{x ? `.${x}` : t('noExt')} ({n})</option>)}
                </select>
                <SizeSelect value={filter.size ?? 'all'} onChange={(size) => setFilter({ ...filter, size })} t={t} />
                <IntegritySelect value={filter.integrity ?? 'all'} onChange={(integrity) => setFilter({ ...filter, integrity })} count={levels} t={t} />
                <label className="or-date"><span>{t('dateFrom')}</span><input className="ou-input" type="date" value={filter.from ?? ''} onChange={(e) => setFilter({ ...filter, from: e.target.value })} /></label>
                <label className="or-date"><span>{t('dateTo')}</span><input className="ou-input" type="date" value={filter.to ?? ''} onChange={(e) => setFilter({ ...filter, to: e.target.value })} /></label>
              </div>
              {!partition.supported && <div className="ou-inline-msg ou-warn or-msg"><Icon name="alert" /><span>{t('partitionNote', { r: partition.note ?? '' })}</span></div>}
              {volume?.error && <div className="ou-inline-msg ou-error or-msg" role="alert"><Icon name="alert" /><span>{t('volumeError', { e: volume.error })}</span></div>}
              {volume?.warnings?.map((w) => <div key={w} className="ou-inline-msg ou-warn or-msg or-volwarn"><Icon name="alert" /><span>{w}</span></div>)}
              {volume?.truncated && <div className="ou-inline-msg ou-warn or-msg"><Icon name="alert" /><span>{t('truncatedList', { n: formatCount(all.length, locale) })}</span></div>}
              <div className="ou-panel-body or-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onKey} aria-label={t('deletedFiles')}>
                {!shown.length ? <div className="ou-empty"><Icon name="filter" /><b>{all.length ? t('noMatches') : t('noDeleted')}</b></div> : (
                  <table className="ou-table or-results or-fs-table">
                    <colgroup><col className="or-c-chk" /><col className="or-c-name" /><col /><col className="or-c-size" /><col className="or-c-time" /><col className="or-c-conf" /><col className="or-c-ow" /><col className="or-c-layout" /></colgroup>
                    <thead><tr>
                      <th><input type="checkbox" aria-label={t('selectAll')} checked={allChecked} disabled={!pickable.length} onChange={(e) => setChecked((c) => toggleAll(c, pickable.map((x) => x.id), e.target.checked))} /></th>
                      <th>{t('colName')}</th><th>{t('colFolder')}</th><th className="ou-num">{t('colSize')}</th><th>{t('colModified')}</th><th>{t('colConfidence')}</th><th>{t('colOverwritten')}</th><th>{t('colLayout')}</th>
                    </tr></thead>
                    <tbody>
                      {shown.map((e) => (
                        <tr key={e.id} data-id={e.id} aria-selected={e.id === sel} onClick={() => setSel(e.id)}>
                          <td><input type="checkbox" aria-label={e.name} checked={checked.has(e.id)} disabled={!e.recoverable || e.dir} onClick={(x) => x.stopPropagation()} onChange={(x) => toggle(e.id, x.target.checked)} /></td>
                          <td title={e.name}>{e.dir && <Icon name="folder" />}{e.name}{e.live && <span className="ou-badge or-live-badge" title={t('state.live.long')}>{t('state.live')}</span>}</td>
                          <td className="ou-mono" title={folderOf(e)}>{folderOf(e)}</td>
                          <td className="ou-num">{e.dir ? '–' : formatBytes(e.size, locale)}</td>
                          <td>{formatStamp(e.modified, e.local_time, locale, false)}</td>
                          <td><ConfBadge c={e.confidence} t={t} /></td>
                          <td>{e.dir ? '–' : owText(e, t)}</td>
                          <td>{layoutText(e, t)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
              </div>
              <SelectBar n={chosen.length} bytes={chosen.reduce((a, e) => a + e.size, 0)} free={free} margin={margin} byType={byType} setByType={setByType} busy={busy} onRecover={() => void recover()} t={t} locale={locale} />
              <p className="or-note">{matching.length > shown.length ? t('rowsCut', { n: formatCount(shown.length, locale), m: formatCount(matching.length, locale) }) : t('fsNote')}</p>
            </>
          )}
          {toasts}
        </main>
        <div {...detHandle} aria-label="Resize details" />
        <aside className="ou-panel or-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{t('details')}</div>
          <div className="ou-panel-body">
            {run && runFile ? <RunDetails f={runFile} report={run} t={t} locale={locale} />
              : !run && selected && partition && analysis ? <EntryDetails e={selected} part={partition} source={analysis.source} fsName={t(`fs.${partition.fs}` as Key)} t={t} locale={locale} width={detW} />
                : <p className="or-side-note">{t('selectEntry')}</p>}
          </div>
        </aside>
      </div>
    </>
  );
}
