import { useEffect, useMemo, useRef, useState } from 'react';
import type { Category, Comparison, CompareRow, Defaults, FolderInfo, Inventory, Progress, ProfileName, RunResult, Summary, TestId, TestResult, ThenNow } from './api';
import { BarChart, LatencyChart, TrendChart, type BarRow } from './charts';
import type { Key } from './i18n';
import { areaText, blockedText, factValue, fullName, modeName, testName, trError, unitLabel, workText, type Tr } from './labels';
import { ALL_TESTS, CATEGORIES, categoryOf, type CustomSettings, fmtBytes, fmtDate, fmtCi, fmtDuration, fmtInt, fmtNum, fmtPct, fmtTemp, inProfile, parts } from './model';
import { Icon } from './ui';

export interface L { t: Tr; locale: string }

export function OutcomeBadge({ t, o }: { t: Tr; o: RunResult['outcome'] }) {
  const cls = o === 'completed' ? 'ou-ok' : o === 'cancelled' ? 'ou-warn' : 'ou-error';
  return <span className={`ou-badge ${cls}`}>{t(`outcome.${o}` as Key)}</span>;
}

function StatusText({ t, s }: { t: Tr; s: TestResult['status'] }) {
  const cls = s === 'completed' ? 'ou-ok' : s === 'not_run' ? '' : s === 'failed' ? 'ou-error' : 'ou-warn';
  return <span className={`ou-badge ${cls}`}>{t(`status.${s}` as Key)}</span>;
}

function useVSplit(initial: number, min: number, key: string) {
  const [h, setH] = useState(() => { const v = Number(localStorage.getItem(key)); return Number.isFinite(v) && v >= min ? v : initial; });
  useEffect(() => { localStorage.setItem(key, String(h)); }, [h, key]);
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    const start = e.clientY;
    const base = h;
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => setH(Math.max(min, Math.min(window.innerHeight - 260, base - (ev.clientY - start))));
    const up = () => { el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up); };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    const d = e.key === 'ArrowUp' ? 20 : e.key === 'ArrowDown' ? -20 : 0;
    if (d) { e.preventDefault(); setH((x) => Math.max(min, x + d)); }
  };
  return [h, { role: 'separator', 'aria-orientation': 'horizontal' as const, tabIndex: 0, className: 'ob-hsplit', onPointerDown, onKeyDown, 'aria-valuenow': h }] as const;
}

function moveSel<T>(list: T[], cur: T | null, e: React.KeyboardEvent, set: (x: T) => void) {
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
  e.preventDefault();
  const i = cur == null ? -1 : list.indexOf(cur);
  const n = Math.max(0, Math.min(list.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
  if (list[n] != null) set(list[n]);
}

export function SetupView({ t, locale, defaults, selected, setSelected, progress, running, last, storageReady, threads, focus, setFocus, profile }: L & {
  defaults: Defaults; profile: ProfileName; selected: TestId[]; setSelected: (f: (s: TestId[]) => TestId[]) => void; progress: Progress | null; running: boolean;
  last: RunResult | null; storageReady: boolean; threads: number; focus: TestId | null; setFocus: (id: TestId) => void;
}) {
  const info = (id: TestId) => defaults.tests.find((x) => x.id === id)!;
  const state = (id: TestId): { text: string; mean: number | null; cv: number | null; cls: string } => {
    const f = progress?.finished.find((x) => x.id === id);
    if (f) return { text: t(`status.${f.status}` as Key), mean: f.mean, cv: f.cv_percent, cls: f.status === 'completed' ? 'ou-ok' : f.status === 'failed' ? 'ou-error' : 'ou-warn' };
    if (running && progress?.test === id) {
      const ph = progress.phase;
      const text = ph === 'measure' ? t('phase.rep', { r: Math.min(progress.rep + 1, progress.reps), n: progress.reps }) : t(`phase.${ph}` as Key);
      return { text, mean: null, cv: null, cls: 'ou-info' };
    }
    if (running && selected.includes(id)) return { text: t('phase.waiting'), mean: null, cv: null, cls: '' };
    const r = !running ? last?.tests.find((x) => x.id === id) : undefined;
    if (r) return { text: t(`status.${r.status}` as Key), mean: r.stats?.mean ?? null, cv: r.stats?.cv_percent ?? null, cls: r.status === 'completed' ? 'ou-ok' : r.status === 'failed' ? 'ou-error' : 'ou-warn' };
    return { text: '', mean: null, cv: null, cls: '' };
  };
  const toggle = (ids: TestId[], on: boolean) => setSelected((s) => (on ? ALL_TESTS.filter((x) => s.includes(x) || ids.includes(x)) : s.filter((x) => !ids.includes(x))));
  const visible = ALL_TESTS;
  const offered = ALL_TESTS.filter((x) => inProfile(x, profile));
  const threadsOf = (id: TestId) => info(id).threads ?? (info(id).multi ? threads : undefined);
  return (
    <>
      <div className="ob-head">
        <div className="ob-head-text">
          <b>{t('tests')}</b>
          <span>{t('selectedCount', { n: selected.filter((x) => offered.includes(x)).length, m: offered.length })}</span>
        </div>
        <button className="ou-btn" disabled={running} onClick={() => setSelected(() => offered.filter((x) => storageReady || categoryOf(x) !== 'storage'))}>{t('selectAll')}</button>
        <button className="ou-btn" disabled={running} onClick={() => setSelected(() => [])}>{t('selectNone')}</button>
      </div>
      <div className="ou-panel-body ob-tablewrap" tabIndex={0} aria-label={t('tests')} onKeyDown={(e) => moveSel(visible, focus, e, setFocus)}>
        <table className="ou-table ob-tests">
          <colgroup><col className="ob-c-cb" /><col className="ob-c-name" /><col className="ob-c-mode" /><col className="ob-c-work" /><col className="ob-c-unit" /><col className="ob-c-status" /><col className="ob-c-num" /><col className="ob-c-cv" /></colgroup>
          <thead><tr><th /><th>{t('colTest')}</th><th>{t('colMode')}</th><th>{t('colWork')}</th><th>{t('colUnit')}</th><th>{t('colStatus')}</th><th className="ou-num">{t('colMean')}</th><th className="ou-num">{t('colCv')}</th></tr></thead>
          <tbody>
            {CATEGORIES.map((c) => {
              const all = ALL_TESTS.filter((x) => categoryOf(x) === c);
              const ids = all.filter((x) => offered.includes(x));
              const on = ids.filter((x) => selected.includes(x)).length;
              const disabled = running || (c === 'storage' && !storageReady);
              return [
                <tr key={c} className="ob-group">
                  <td><input type="checkbox" aria-label={t(`cat.${c}` as Key)} disabled={disabled} checked={on === ids.length && !(c === 'storage' && !storageReady)} ref={(el) => { if (el) el.indeterminate = on > 0 && on < ids.length && !(c === 'storage' && !storageReady); }} onChange={(e) => toggle(ids, e.target.checked)} /></td>
                  <td colSpan={7}><b>{t(`cat.${c}` as Key)}</b> <span className="ob-muted">{on} / {ids.length}{c === 'storage' && !storageReady ? ` · ${t('storageNeedsFolder')}` : ''}</span></td>
                </tr>,
                ...all.map((id) => {
                  const s = state(id);
                  const i = info(id);
                  const off = !offered.includes(id);
                  return (
                    <tr key={id} data-id={id} aria-selected={focus === id} onClick={() => setFocus(id)} className={selected.includes(id) && !off ? '' : 'ob-off'}>
                      <td><input type="checkbox" aria-label={fullName(t, id)} disabled={running || off || (c === 'storage' && !storageReady)} checked={selected.includes(id) && !off && (c !== 'storage' || storageReady)} onChange={(e) => toggle([id], e.target.checked)} onClick={(e) => e.stopPropagation()} /></td>
                      <td>{testName(t, id)}</td>
                      <td>{modeName(t, id, threadsOf(id))}</td>
                      <td className="ob-work" title={workText(t, id, i.spec, locale)}>{workText(t, id, i.spec, locale)}</td>
                      <td>{unitLabel(t, i.unit)}</td>
                      <td>{off ? <span className="ob-muted ob-notquick">{t('notInQuick')}</span> : s.text && <span className={`ou-badge ${s.cls}`}>{s.text}</span>}</td>
                      <td className="ou-num">{s.mean != null ? fmtNum(s.mean, locale) : ''}</td>
                      <td className="ou-num">{s.cv != null ? fmtPct(s.cv, locale) : ''}</td>
                    </tr>
                  );
                }),
              ];
            })}
          </tbody>
        </table>
      </div>
      <p className="ob-note">{focus ? `${fullName(t, focus, threadsOf(focus))}: ${workText(t, focus, info(focus).spec, locale)}${parts(focus).mode === 'multi' ? ` (${t('perThread')})` : ''}` : t('focusHint')}</p>
    </>
  );
}

function Num({ label, value, onChange, min, max, step = 1, disabled, unit }: { label: string; value: number; onChange: (v: number) => void; min: number; max: number; step?: number; disabled?: boolean; unit?: string }) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);
  return (
    <label className="ob-row">
      <span>{label}</span>
      <span className="ob-inline">
        <input className="ou-input" type="number" aria-label={label} min={min} max={max} step={step} value={text} disabled={disabled}
          onChange={(e) => setText(e.target.value)}
          onBlur={() => { const v = Number(text); const c = Number.isFinite(v) && text !== '' ? Math.min(max, Math.max(min, v)) : value; setText(String(c)); onChange(c); }}
          onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur(); }} />
        {unit && <span className="ob-unit">{unit}</span>}
      </span>
    </label>
  );
}

export function ConfigPanel({ t, locale, defaults, profile, setProfile, custom, setCustom, folder, setFolder, checkFolder, folderInfo, folderErr, browse, running, label, setLabel, estimate, needsFolder }: L & {
  defaults: Defaults; profile: ProfileName; setProfile: (p: ProfileName) => void; custom: CustomSettings; setCustom: (f: (c: CustomSettings) => CustomSettings) => void;
  folder: string; setFolder: (s: string) => void; checkFolder: () => void; folderInfo: FolderInfo | null; folderErr: string | null; browse: () => void;
  running: boolean; label: string; setLabel: (s: string) => void; estimate: number; needsFolder: boolean;
}) {
  const fixed = profile !== 'custom';
  const p = profile === 'custom' ? null : defaults.profiles[profile];
  const st = profile === 'custom' ? null : defaults.storage[profile];
  const val = <K extends keyof CustomSettings>(k: K, fromProfile?: CustomSettings[K]): CustomSettings[K] => (fromProfile ?? custom[k]);
  const set = <K extends keyof CustomSettings>(k: K) => (v: CustomSettings[K]) => setCustom((c) => ({ ...c, [k]: v }));
  const lim = defaults.limits;
  const io = folderInfo?.io;
  return (
    <div className="ob-config">
      <section>
        <h4>{t('profile')}: {t(`profile.${profile}` as Key)}</h4>
        <p className="ob-hint">{t(`profileHint.${profile}` as Key)}</p>
        {fixed && <button className="ou-btn ob-customise" disabled={running} onClick={() => setProfile('custom')}>{t('customise')}</button>}
        <Num label={t('repetitions')} value={val('repetitions', p?.repetitions)} min={1} max={lim.repetitions} disabled={fixed || running} onChange={set('repetitions')} />
        <label className="ob-row"><span>{t('warmup')}</span><input type="checkbox" aria-label={t('warmup')} checked={val('warmup', p?.warmup)} disabled={fixed || running} onChange={(e) => set('warmup')(e.target.checked)} /></label>
        <Num label={t('threads')} value={val('threads', p?.threads)} min={0} max={1024} disabled={fixed || running} onChange={set('threads')} unit={val('threads', p?.threads) === 0 ? t('allThreads', { n: defaults.logical_threads }) : undefined} />
        <Num label={t('memoryMib')} value={val('memory_mib', p?.memory_mib)} min={lim.memory_mib[0]} max={lim.memory_mib[1]} disabled={fixed || running} onChange={set('memory_mib')} unit="MiB" />
        <Num label={t('tempLimit')} value={custom.temp_limit_c} min={lim.temp_limit_c[0]} max={lim.temp_limit_c[1]} disabled={running} onChange={set('temp_limit_c')} unit="°C" />
      </section>
      <section>
        <h4>{t('storage')}</h4>
        <label className="ob-col"><span>{t('folder')}</span>
          <span className="ob-inline">
            <input className="ou-input ou-mono" aria-label={t('folder')} placeholder={t('folderPlaceholder')} value={folder} disabled={running} spellCheck={false} aria-invalid={!!folderErr}
              onChange={(e) => setFolder(e.target.value)} onBlur={checkFolder} onKeyDown={(e) => e.key === 'Enter' && checkFolder()} />
            <button className="ou-icon-btn" disabled={running} aria-label={`${t('browse')}: ${t('folder')}`} title={t('browse')} onClick={browse}><Icon name="folder" /></button>
          </span>
        </label>
        {folderErr && <div className="ou-inline-msg ou-error ob-msg" role="alert"><Icon name="alert" /><span>{trError(t, folderErr)}</span></div>}
        {needsFolder && !folder.trim() && <p className="ob-hint ob-warn-text">{t('storageNeedsFolder')}</p>}
        {folderInfo && (
          <div className="ou-props ob-props">
            <span className="ou-key">{t('drive')}</span><span className="ou-val" title={folderInfo.info.mount_point ?? ''}>{[folderInfo.info.device, folderInfo.info.file_system].filter(Boolean).join(' · ') || t('unavailable')}</span>
            <span className="ou-key">{t('driveKind')}</span><span className="ou-val">{t(`kind.${folderInfo.info.kind}` as Key)}</span>
            <span className="ou-key">{t('free')}</span><span className="ou-val">{fmtBytes(folderInfo.free, locale)}</span>
            <span className="ou-key">{t('ioMode')}</span><span className="ou-val" title={io?.note ?? ''}>{io?.mode === 'direct' ? t('io.direct', { m: io.method }) : t('io.cached')}</span>
          </div>
        )}
        <Num label={t('fileMib')} value={val('file_mib', st?.file_mib)} min={lim.file_mib[0]} max={lim.file_mib[1]} disabled={fixed || running} onChange={set('file_mib')} unit="MiB" />
        <Num label={t('randomSeconds')} value={val('random_seconds', st?.random_seconds)} min={lim.random_seconds[0]} max={lim.random_seconds[1]} step={0.5} disabled={fixed || running} onChange={set('random_seconds')} unit="s" />
        <label className="ob-row"><span>{t('directIo')}</span><input type="checkbox" aria-label={t('directIo')} checked={custom.direct} disabled={running} onChange={(e) => set('direct')(e.target.checked)} /></label>
        <p className="ob-hint">{t('storageSafety')}</p>
      </section>
      <section>
        <h4>{t('run')}</h4>
        <label className="ob-col"><span>{t('label')}</span><input className="ou-input" aria-label={t('label')} value={label} maxLength={120} disabled={running} placeholder={t('labelPlaceholder')} onChange={(e) => setLabel(e.target.value)} /></label>
        <p className="ob-hint">{t('estimate', { d: fmtDuration(estimate * 1000, locale) })}</p>
      </section>
    </div>
  );
}

export function NowLine({ t, now, open, setRef }: Pick<L, 't'> & { now: ThenNow; open: () => void; setRef: (id: string, on: boolean) => void }) {
  if (now.run.outcome !== 'completed' || now.status === 'older') return null;
  const o = now.overall;
  const cls = !o ? '' : ['slower', 'partly_slower'].includes(o.change) ? 'ou-warn' : ['same', 'faster', 'partly_faster'].includes(o.change) ? 'ou-ok' : '';
  return (
    <div className={`ou-inline-msg ${cls} ob-msg ob-nowline`} data-change={o?.change ?? now.status}>
      <Icon name="clock" />
      <span>{o ? areaText(t, o) : t(`now.${now.status}` as Key)}</span>
      {now.status === 'no_reference'
        ? <button className="ou-btn" onClick={() => setRef(now.run.id, true)}>{t('setRef')}</button>
        : <button className="ou-btn" onClick={open}>{t('details')}</button>}
    </div>
  );
}

export function ResultsView({ t, locale, run, sel, setSel, now, openNow, setRef }: L & {
  run: RunResult | null; sel: TestId | null; setSel: (id: TestId) => void; now: ThenNow | null; openNow: () => void; setRef: (id: string, on: boolean) => void;
}) {
  const [chartH, split] = useVSplit(260, 120, 'openbench.chartHeight');
  const [cat, setCat] = useState<Category | 'all'>('all');
  if (!run) return <div className="ou-empty ob-empty"><Icon name="clock" /><b>{t('noResult')}</b><span>{t('noResultHint')}</span></div>;
  const tests = run.tests.filter((x) => cat === 'all' || x.category === cat);
  const selected = run.tests.find((x) => x.id === sel);
  const chartCat = cat === 'all' ? (selected?.category ?? tests[0]?.category ?? 'cpu') : cat;
  const rows: BarRow[] = run.tests.filter((x) => x.category === chartCat).map((x) => ({ key: x.id, label: fullName(t, x.id, x.threads), unit: unitLabel(t, x.unit), stats: x.stats, samples: x.samples }));
  const cached = run.storage?.io?.mode === 'cached';
  return (
    <>
      <div className="ob-head">
        <div className="ob-head-text">
          <b>{run.label || t('runOf', { d: fmtDate(run.started, locale) })}</b>
          <span>{t('runLine', { p: t(`profile.${run.config.profile}` as Key), n: run.config.repetitions, d: fmtDuration(run.duration_ms, locale), m: run.methodology_version, b: run.build })}</span>
        </div>
        <OutcomeBadge t={t} o={run.outcome} />
        <select className="ou-select" aria-label={t('filterCategory')} value={cat} onChange={(e) => setCat(e.target.value as Category | 'all')}>
          <option value="all">{t('allCategories')}</option>
          {CATEGORIES.filter((c) => run.tests.some((x) => x.category === c)).map((c) => <option key={c} value={c}>{t(`cat.${c}` as Key)}</option>)}
        </select>
      </div>
      {now && now.run.id === run.id && <NowLine t={t} now={now} open={openNow} setRef={setRef} />}
      {run.error && <div className={`ou-inline-msg ${run.outcome === 'cancelled' ? 'ou-warn' : 'ou-error'} ob-msg`}><Icon name="alert" /><span>{trError(t, run.error)}</span></div>}
      {cached && <div className="ou-inline-msg ou-warn ob-msg"><Icon name="alert" /><span>{t('cachedWarning')}</span></div>}
      {run.build === 'debug' && <div className="ou-inline-msg ou-info ob-msg"><Icon name="alert" /><span>{t('debugWarning')}</span></div>}
      <div className="ou-panel-body ob-tablewrap" tabIndex={0} aria-label={t('results')} onKeyDown={(e) => moveSel(tests.map((x) => x.id), sel, e, setSel)}>
        <table className="ou-table ob-results">
          <colgroup><col className="ob-c-name2" /><col className="ob-c-thr" /><col className="ob-c-unit" /><col className="ob-c-num" /><col className="ob-c-num" /><col className="ob-c-num" /><col className="ob-c-num" /><col className="ob-c-cv" /><col className="ob-c-n" /><col /></colgroup>
          <thead><tr><th>{t('colTest')}</th><th className="ou-num">{t('colThreads')}</th><th>{t('colUnit')}</th><th className="ou-num">{t('colMean')}</th><th className="ou-num">{t('colMin')}</th><th className="ou-num">{t('colMax')}</th><th className="ou-num">{t('colStdev')}</th><th className="ou-num">{t('colCv')}</th><th className="ou-num">n</th><th>{t('colNotes')}</th></tr></thead>
          <tbody>
            {tests.map((x) => (
              <tr key={x.id} data-id={x.id} aria-selected={sel === x.id} onClick={() => setSel(x.id)}>
                <td title={fullName(t, x.id, x.threads)}><div className="ob-namecell"><span>{fullName(t, x.id)}</span>{x.status !== 'completed' && <StatusText t={t} s={x.status} />}</div></td>
                <td className="ou-num">{x.threads}</td>
                <td>{unitLabel(t, x.unit)}</td>
                <td className="ou-num ob-strong">{fmtNum(x.stats?.mean, locale)}</td>
                <td className="ou-num">{fmtNum(x.stats?.min, locale)}</td>
                <td className="ou-num">{fmtNum(x.stats?.max, locale)}</td>
                <td className="ou-num">{fmtNum(x.stats?.stdev, locale)}</td>
                <td className={`ou-num${(x.stats?.cv_percent ?? 0) > 5 ? ' ob-warn-text' : ''}`}>{fmtPct(x.stats?.cv_percent, locale)}</td>
                <td className="ou-num">{x.stats?.n ?? 0}</td>
                <td className="ob-notecell"><div className="ob-notes">
                  {x.latency && <span>p99 {fmtNum(x.latency.p99_us, locale)} µs</span>}
                  {x.io && <span className={x.io.mode === 'cached' ? 'ob-warn-text' : ''}>{x.io.mode === 'direct' ? t('io.directShort') : t('io.cached')}</span>}
                </div></td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div {...split} aria-label={t('resizeChart')} />
      <section className="ob-chartpane" style={{ flex: `0 0 ${chartH}px` }} aria-label={t('chart')}>
        <div className="ob-chart-head"><b>{t('chartTitle', { c: t(`cat.${chartCat}` as Key) })}</b><span>{t('chartHint')}</span></div>
        <div className="ob-chart-body"><BarChart rows={rows} locale={locale} selected={sel} onSelect={(k) => setSel(k as TestId)} /></div>
      </section>
    </>
  );
}

export function TestInspector({ t, locale, run, test }: L & { run: RunResult; test: TestResult }) {
  const s = test.stats;
  const mbs = test.samples.filter((x) => x.mb_s != null).map((x) => x.mb_s!);
  return (
    <div className="ob-insp">
      <h3>{fullName(t, test.id, test.threads)}</h3>
      <p className="ob-hint">{workText(t, test.id, test.spec ?? {}, locale)}{parts(test.id).mode === 'multi' ? ` · ${t('perThread')}` : ''}</p>
      <div className="ou-props ob-props">
        <span className="ou-key">{t('colStatus')}</span><span className="ou-val"><StatusText t={t} s={test.status} /></span>
        <span className="ou-key">{t('colMean')}</span><span className="ou-val ob-strong">{s ? `${fmtNum(s.mean, locale)} ${unitLabel(t, test.unit)}` : '–'}</span>
        <span className="ou-key">{t('colMedian')}</span><span className="ou-val">{fmtNum(s?.median, locale)}</span>
        <span className="ou-key">{t('range')}</span><span className="ou-val">{s ? `${fmtNum(s.min, locale)} – ${fmtNum(s.max, locale)}` : '–'}</span>
        <span className="ou-key">{t('colStdev')}</span><span className="ou-val">{s ? `${fmtNum(s.stdev, locale)} (${t('colCv')} ${fmtPct(s.cv_percent, locale)})` : '–'}</span>
        <span className="ou-key">{t('better')}</span><span className="ou-val">{test.higher_is_better ? t('higherBetter') : t('lowerBetter')}</span>
        <span className="ou-key">{t('colThreads')}</span><span className="ou-val">{test.threads}</span>
        <span className="ou-key">{t('warmup')}</span><span className="ou-val">{test.warmup ? t('yes') : t('no')}</span>
        <span className="ou-key">{t('testTime')}</span><span className="ou-val">{fmtDuration(test.duration_ms, locale)}</span>
        {mbs.length > 0 && <><span className="ou-key">MB/s</span><span className="ou-val">{fmtNum(mbs.reduce((a, b) => a + b, 0) / mbs.length, locale)}</span></>}
        {test.io && <><span className="ou-key">{t('ioMode')}</span><span className="ou-val" title={test.io.note ?? ''}>{test.io.mode === 'direct' ? t('io.direct', { m: test.io.method }) : t('io.cached')}</span></>}
        {test.checksum && <><span className="ou-key">{t('checksum')}</span><span className="ou-val ou-mono">{test.checksum}</span></>}
      </div>
      {test.error && <div className={`ou-inline-msg ${test.status === 'failed' ? 'ou-error' : 'ou-warn'} ob-msg`}><Icon name="alert" /><span>{trError(t, test.error)}</span></div>}
      {test.samples.length > 0 && <>
      <h4>{t('samples')}</h4>
      <table className="ou-table ob-samples">
        <thead><tr><th className="ou-num">#</th><th className="ou-num">{unitLabel(t, test.unit)}</th><th className="ou-num">{t('seconds')}</th>{mbs.length > 0 && <th className="ou-num">MB/s</th>}</tr></thead>
        <tbody>{test.samples.map((x, i) => <tr key={i}><td className="ou-num">{i + 1}</td><td className="ou-num">{fmtNum(x.value, locale)}</td><td className="ou-num">{fmtNum(x.seconds, locale, 3)}</td>{mbs.length > 0 && <td className="ou-num">{fmtNum(x.mb_s, locale)}</td>}</tr>)}</tbody>
      </table>
      </>}
      {test.latency && (
        <>
          <h4>{t('latencyDist')}</h4>
          <div className="ou-props ob-props">
            <span className="ou-key">p50</span><span className="ou-val">{fmtNum(test.latency.p50_us, locale)} µs</span>
            <span className="ou-key">p95</span><span className="ou-val">{fmtNum(test.latency.p95_us, locale)} µs</span>
            <span className="ou-key">p99</span><span className="ou-val">{fmtNum(test.latency.p99_us, locale)} µs</span>
            <span className="ou-key">{t('minMax')}</span><span className="ou-val">{fmtNum(test.latency.min_us, locale)} – {fmtNum(test.latency.max_us, locale)} µs</span>
            <span className="ou-key">{t('operations')}</span><span className="ou-val">{fmtInt(test.latency.count, locale)}</span>
          </div>
          <LatencyChart hist={test.latency.histogram} p50={test.latency.p50_us} p95={test.latency.p95_us} p99={test.latency.p99_us} locale={locale}
            label={(le) => (le < 0 ? '>1 s' : le >= 1000 ? `${fmtNum(le / 1000, locale, 0)} ms` : fmtNum(le, locale, 0))} />
        </>
      )}
      {run.storage && test.category === 'storage' && <p className="ob-hint">{t('storageFileNote', { f: run.storage.file, s: run.storage.removed ? t('deleted') : t('notDeleted') })}</p>}
    </div>
  );
}

export function Conditions({ t, locale, run, onLabel, isRef, setRef }: L & { run: RunResult; onLabel?: (l: string) => void; isRef?: boolean; setRef?: (id: string, on: boolean) => void }) {
  const s = run.system;
  const [label, setLabel] = useState(run.label ?? '');
  useEffect(() => setLabel(run.label ?? ''), [run.id, run.label]);
  const th = run.thermal;
  return (
    <div className="ob-insp">
      <div className="ou-props ob-props">
        <span className="ou-key">{t('runId')}</span><span className="ou-val ou-mono">{run.id}</span>
        <span className="ou-key">{t('started')}</span><span className="ou-val">{fmtDate(run.started, locale)}</span>
        <span className="ou-key">{t('duration')}</span><span className="ou-val">{fmtDuration(run.duration_ms, locale)}</span>
        <span className="ou-key">{t('outcome')}</span><span className="ou-val"><OutcomeBadge t={t} o={run.outcome} /></span>
        <span className="ou-key">{t('cpu')}</span><span className="ou-val">{s.cpu_model}</span>
        <span className="ou-key">{t('coresThreads')}</span><span className="ou-val">{s.physical_cores ?? t('unavailable')} / {s.logical_threads}</span>
        <span className="ou-key">{t('multiThreads')}</span><span className="ou-val">{run.threads}</span>
        <span className="ou-key">{t('ram')}</span><span className="ou-val">{fmtBytes(s.ram_total, locale)}</span>
        <span className="ou-key">{t('os')}</span><span className="ou-val">{`${s.os_name} ${s.os_version} · ${run.target}`}</span>
        <span className="ou-key">{t('virtual')}</span><span className="ou-val">{s.virtualized == null ? t('unknown') : s.virtualized ? t('yes') : t('no')}</span>
        <span className="ou-key">{t('software')}</span><span className="ou-val">OpenBench {run.app_version} ({t(`build.${run.build}` as Key)})</span>
        <span className="ou-key">{t('methodology')}</span><span className="ou-val">{run.methodology_version}</span>
        <span className="ou-key">{t('profile')}</span><span className="ou-val">{t(`profile.${run.config.profile}` as Key)}</span>
        <span className="ou-key">{t('repetitions')}</span><span className="ou-val">{run.config.repetitions}{run.config.warmup ? ` + ${t('warmup')}` : ''}</span>
        <span className="ou-key">{t('memoryMib')}</span><span className="ou-val">{run.config.memory_mib} MiB</span>
        {(run.config.work_divisor ?? 1) > 1 && <><span className="ou-key">{t('workDivisor')}</span><span className="ou-val ob-warn-text">1/{run.config.work_divisor}</span></>}
        <span className="ou-key">{t('cpuTemp')}</span>
        <span className="ou-val" title={th.note ?? ''}>{th.available ? t('tempRange', { a: fmtTemp(th.start_c, locale), m: fmtTemp(th.max_c, locale), e: fmtTemp(th.end_c, locale) }) : t('tempUnavailable')}</span>
        <span className="ou-key">{t('tempLimit')}</span><span className="ou-val">{fmtTemp(th.limit_c, locale)}{th.available ? '' : ` (${t('inactive')})`}{th.tripped ? ` · ${t('tripped')}` : ''}</span>
        <span className="ou-key">{t('fact.power_source')}</span><span className="ou-val">{run.facts?.power_source ? t(`power.${run.facts.power_source}` as Key) : t('notRecorded')}</span>
        <span className="ou-key">{t('fact.power_plan')}</span><span className="ou-val">{run.facts?.power_plan ?? t('notRecorded')}</span>
        <span className="ou-key">{t('fact.cpu_load')}</span><span className="ou-val">{run.facts?.cpu_load_percent != null ? fmtPct(run.facts.cpu_load_percent, locale) : t('notRecorded')}</span>
        {run.storage && <>
          <span className="ou-key">{t('folder')}</span><span className="ou-val ou-mono">{run.storage.folder}</span>
          <span className="ou-key">{t('drive')}</span><span className="ou-val">{[run.storage.target?.device, run.storage.target?.file_system, run.storage.target?.kind ? t(`kind.${run.storage.target.kind}` as Key) : null].filter(Boolean).join(' · ')}</span>
          <span className="ou-key">{t('fileMib')}</span><span className="ou-val">{run.storage.file_mib} MiB · {fmtNum(run.storage.random_seconds, locale, 1)} s</span>
          <span className="ou-key">{t('ioMode')}</span><span className="ou-val" title={run.storage.io?.note ?? ''}>{run.storage.io?.mode === 'direct' ? t('io.direct', { m: run.storage.io.method }) : t('io.cached')}</span>
          <span className="ou-key">{t('tempFile')}</span><span className={`ou-val${run.storage.removed ? '' : ' ob-bad'}`}>{run.storage.removed ? t('deleted') : t('notDeleted')}</span>
        </>}
      </div>
      {setRef && run.outcome === 'completed' && (
        <button className="ou-btn ob-customise" onClick={() => setRef(run.id, !isRef)}>{t(isRef ? 'clearRef' : 'setRef')}</button>
      )}
      {onLabel && (
        <label className="ob-col ob-label"><span>{t('label')}</span>
          <span className="ob-inline">
            <input className="ou-input" aria-label={t('runLabel')} value={label} maxLength={120} onChange={(e) => setLabel(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && onLabel(label)} />
            <button className="ou-btn" disabled={label === (run.label ?? '')} onClick={() => onLabel(label)}>{t('save')}</button>
          </span>
        </label>
      )}
    </div>
  );
}

export function HistoryView({ t, locale, runs, sel, setSel, open, menu, query, setQuery, remove, setBase, setOther }: L & {
  runs: Summary[]; sel: string | null; setSel: (id: string) => void; open: (id: string) => void; menu: (e: React.MouseEvent, id: string) => void;
  query: string; setQuery: (q: string) => void; remove: (id: string) => void; setBase: (id: string) => void; setOther: (id: string) => void;
}) {
  return (
    <>
      <div className="ob-head">
        <div className="ob-head-text"><b>{t('history')}</b><span>{t('runsCount', { n: runs.length })}</span></div>
        <label className="ou-search ob-search"><Icon name="search" /><input className="ou-input" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={query} onChange={(e) => setQuery(e.target.value)} /></label>
        <button className="ou-btn" disabled={!sel} onClick={() => sel && open(sel)}><Icon name="open" />{t('open')}</button>
        <button className="ou-btn" disabled={!sel} onClick={() => sel && setBase(sel)}>{t('useAsBase')}</button>
        <button className="ou-btn" disabled={!sel} onClick={() => sel && setOther(sel)}>{t('compareWith')}</button>
        <button className="ou-btn" disabled={!sel} onClick={() => sel && remove(sel)}><Icon name="trash" />{t('delete')}</button>
      </div>
      <div className="ou-panel-body ob-tablewrap" tabIndex={0} aria-label={t('history')}
        onKeyDown={(e) => { if (e.key === 'Enter' && sel) open(sel); else if (e.key === 'Delete' && sel) remove(sel); else moveSel(runs.map((r) => r.id), sel, e, setSel); }}>
        {!runs.length ? <div className="ou-empty"><Icon name="clock" /><b>{query ? t('noMatches') : t('noRuns')}</b></div> : (
          <table className="ou-table ob-history">
            <colgroup><col className="ob-c-date" /><col /><col className="ob-c-prof" /><col className="ob-c-out" /><col className="ob-c-n" /><col className="ob-c-n" /><col className="ob-c-dur" /><col className="ob-c-cpu" /><col className="ob-c-meth" /></colgroup>
            <thead><tr><th>{t('started')}</th><th>{t('label')}</th><th>{t('profile')}</th><th>{t('outcome')}</th><th className="ou-num">{t('colTests')}</th><th className="ou-num">{t('colReps')}</th><th className="ou-num">{t('duration')}</th><th>{t('cpu')}</th><th>{t('methodologyShort')}</th></tr></thead>
            <tbody>
              {runs.map((r) => (
                <tr key={r.id} data-id={r.id} aria-selected={sel === r.id} onClick={() => setSel(r.id)} onDoubleClick={() => open(r.id)} onContextMenu={(e) => { setSel(r.id); menu(e, r.id); }}>
                  <td className="ob-tnum">{fmtDate(r.started, locale)}</td>
                  <td><div className="ob-namecell"><span>{r.label ?? ''}</span>{r.reference && <span className="ou-badge ou-info">{t('reference')}</span>}</div></td>
                  <td>{t(`profile.${r.profile}` as Key)}</td>
                  <td><OutcomeBadge t={t} o={r.outcome} /></td>
                  <td className="ou-num">{r.tests}</td>
                  <td className="ou-num">{r.repetitions}</td>
                  <td className="ou-num">{fmtDuration(r.duration_ms, locale)}</td>
                  <td title={r.cpu_model}>{r.cpu_model}</td>
                  <td>{r.methodology_version}{r.build === 'debug' ? ` · ${t('build.debug')}` : ''}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </>
  );
}

function RunSet({ t, label, ids, runs, name, set, add }: Pick<L, 't'> & {
  label: string; ids: string[]; runs: Summary[]; name: (id: string) => string; set: (ids: string[]) => void; add: (id: string) => void;
}) {
  const rest = runs.filter((r) => !ids.includes(r.id));
  return (
    <div className="ob-field ob-set">
      <span>{label}</span>
      <select className="ou-select" aria-label={label} value={ids[0] ?? ''} onChange={(e) => set(e.target.value ? [e.target.value, ...ids.slice(1).filter((x) => x !== e.target.value)] : ids.slice(1))}>
        <option value="">{t('chooseRun')}</option>
        {runs.map((r) => <option key={r.id} value={r.id}>{name(r.id)}</option>)}
      </select>
      <select className="ou-select ob-add" aria-label={t('addRunTo', { side: label })} title={t('addRunTo', { side: label })} value="" disabled={!ids.length || !rest.length} onChange={(e) => e.target.value && add(e.target.value)}>
        <option value="">+</option>
        {rest.map((r) => <option key={r.id} value={r.id}>{name(r.id)}</option>)}
      </select>
    </div>
  );
}

export function CompareView({ t, locale, runs, base, other, setBase, setOther, addTo, cmp, sel, setSel }: L & {
  runs: Summary[]; base: string[]; other: string[]; setBase: (ids: string[]) => void; setOther: (ids: string[]) => void; addTo: (side: 'base' | 'other', id: string) => void;
  cmp: Comparison | null; sel: TestId | null; setSel: (id: TestId) => void;
}) {
  const name = (id: string) => { const r = runs.find((x) => x.id === id); return r ? `${fmtDate(r.started, locale)}${r.label ? ` · ${r.label}` : ''}` : id; };
  const rows: BarRow[] = useMemo(() => (cmp?.rows ?? []).map((r) => ({ key: r.id, label: fullName(t, r.id), unit: unitLabel(t, r.unit), stats: r.other, base: r.base })), [cmp, t]);
  const setName = (ids: string[]) => (ids.length > 1 ? t('runsCount', { n: ids.length }) : name(ids[0] ?? ''));
  const extras = (ids: string[], side: 'base' | 'other', set: (ids: string[]) => void) => ids.slice(1).map((id) => (
    <span key={id} className="ou-badge ob-chip" data-side={side}>{name(id)}<button className="ob-chip-x" aria-label={t('removeRun', { run: name(id) })} title={t('removeRun', { run: name(id) })} onClick={() => set(ids.filter((x) => x !== id))}><Icon name="x" /></button></span>
  ));
  const byReps = cmp?.rows.some((r) => r.basis === 'repetitions');
  return (
    <>
      <div className="ob-head">
        <RunSet t={t} label={t('base')} ids={base} runs={runs} name={name} set={setBase} add={(id) => addTo('base', id)} />
        <button className="ou-icon-btn" aria-label={t('swap')} title={t('swap')} disabled={!base.length || !other.length} onClick={() => { setBase(other); setOther(base); }}><Icon name="refresh" /></button>
        <RunSet t={t} label={t('other')} ids={other} runs={runs} name={name} set={setOther} add={(id) => addTo('other', id)} />
      </div>
      {(base.length > 1 || other.length > 1) && (
        <div className="ob-sets">
          <div><span className="ob-sets-label">{t('base')}: {t('runsCount', { n: base.length })}</span>{extras(base, 'base', setBase)}</div>
          <div><span className="ob-sets-label">{t('other')}: {t('runsCount', { n: other.length })}</span>{extras(other, 'other', setOther)}</div>
        </div>
      )}
      {cmp?.warnings.map((w) => (
        <div key={w.code} className="ou-inline-msg ou-warn ob-msg"><Icon name="alert" /><span>{t(`warn.${w.code}` as Key)}: {w.code === 'outcome' ? `${w.base.split(', ').map((x) => t(`outcome.${x}` as Key)).join(', ')} → ${w.other.split(', ').map((x) => t(`outcome.${x}` as Key)).join(', ')}` : `${w.base || '–'} → ${w.other || '–'}`}</span></div>
      ))}
      {cmp && byReps && <div className="ou-inline-msg ob-msg ob-basis-msg"><Icon name="alert" /><span>{t('basisRepsNote', { n: cmp.rule.min_samples })}</span></div>}
      <div className="ou-panel-body ob-tablewrap" tabIndex={0} aria-label={t('comparison')} onKeyDown={(e) => moveSel((cmp?.rows ?? []).map((r) => r.id), sel, e, setSel)}>
        {!cmp ? <div className="ou-empty"><Icon name="filter" /><b>{t('compareEmpty')}</b><span>{t('compareHint')}</span></div> : (
          <>
            <table className="ou-table ob-compare">
              <colgroup><col className="ob-c-name2" /><col className="ob-c-unit" /><col className="ob-c-num2" /><col className="ob-c-num2" /><col className="ob-c-num" /><col className="ob-c-ci" /><col className="ob-c-verdict" /></colgroup>
              <thead><tr><th>{t('colTest')}</th><th>{t('colUnit')}</th><th className="ou-num">{t('base')}</th><th className="ou-num">{t('other')}</th><th className="ou-num">Δ</th><th className="ou-num" title={t('ciLong')}>{t('ciShort')}</th><th>{t('verdict')}</th></tr></thead>
              <tbody>
                {cmp.rows.map((r) => (
                  <tr key={r.id} data-id={r.id} aria-selected={sel === r.id} onClick={() => setSel(r.id)}>
                    <td>{fullName(t, r.id)}</td>
                    <td>{unitLabel(t, r.unit)}</td>
                    <td className="ou-num">{r.base ? `${fmtNum(r.base.mean, locale)} (n ${r.base.n})` : '–'}</td>
                    <td className="ou-num">{r.other ? `${fmtNum(r.other.mean, locale)} (n ${r.other.n})` : '–'}</td>
                    <td className="ou-num">{fmtPct(r.delta_percent, locale, true)}</td>
                    <td className="ou-num">{fmtCi(r.ci_percent, locale)}</td>
                    <td><span className={`ou-badge ${r.verdict === 'better' ? 'ou-ok' : r.verdict === 'worse' ? 'ou-error' : r.verdict === 'insufficient' ? 'ou-warn' : ''}`}>{t(`verdict.${r.verdict}` as Key)}</span></td>
                  </tr>
                ))}
              </tbody>
            </table>
            <div className="ob-chart-head"><b>{t('compareChart')}</b><span>{t('chartHint')}</span></div>
            <BarChart rows={rows} locale={locale} selected={sel} onSelect={(k) => setSel(k as TestId)} legend={{ base: `${t('base')}: ${setName(base)}`, other: `${t('other')}: ${setName(other)}` }} />
          </>
        )}
      </div>
    </>
  );
}

export function CompareInspector({ t, locale, cmp, sel }: L & { cmp: Comparison | null; sel: TestId | null }) {
  const r = cmp?.rows.find((x) => x.id === sel);
  const rule = cmp?.rule;
  const side = (st: CompareRow['base'], q: CompareRow['base_iqr'], runsN: number) => st
    ? `${fmtNum(st.mean, locale)} · ${t('median')} ${fmtNum(st.median, locale)} · IQR ${q ? `${fmtNum(q[0], locale)} – ${fmtNum(q[1], locale)}` : '–'} · n ${st.n}${runsN > 1 ? ` (${t('runsCount', { n: runsN })})` : ''}`
    : '–';
  return (
    <div className="ob-insp">
      <p className="ob-hint">{t('noiseRule', { n: rule?.min_samples ?? 3, c: rule?.confidence_percent ?? 95, e: rule?.min_effect_percent ?? 3 })}</p>
      {r && (
        <>
          <h3>{fullName(t, r.id)}</h3>
          <div className="ou-props ob-props">
            <span className="ou-key">{t('base')}</span><span className="ou-val">{side(r.base, r.base_iqr, r.base_runs)}</span>
            <span className="ou-key">{t('other')}</span><span className="ou-val">{side(r.other, r.other_iqr, r.other_runs)}</span>
            <span className="ou-key">{t('basis')}</span><span className="ou-val">{r.basis ? t(`basis.${r.basis}` as Key) : '–'}</span>
            <span className="ou-key">Δ</span><span className="ou-val">{fmtPct(r.delta_percent, locale, true)}</span>
            <span className="ou-key">{t('ciLong')}</span><span className="ou-val">{fmtCi(r.ci_percent, locale)}</span>
            <span className="ou-key">{t('better')}</span><span className="ou-val">{r.higher_is_better ? t('higherBetter') : t('lowerBetter')}</span>
            <span className="ou-key">{t('verdict')}</span><span className="ou-val">{t(`verdict.${r.verdict}` as Key)}</span>
          </div>
        </>
      )}
    </div>
  );
}

export function ThenNowView({ t, locale, runs, now, loading, choose, setRef, openCompare }: L & {
  runs: Summary[]; now: ThenNow | null; loading: boolean; choose: (id: string) => void; setRef: (id: string, on: boolean) => void; openCompare: (base: string, other: string) => void;
}) {
  const done = runs.filter((r) => r.outcome === 'completed');
  if (!now) return <div className="ou-empty ob-empty">{loading ? <span className="ou-spinner" /> : <><Icon name="clock" /><b>{t('noRuns')}</b><span>{t('now.empty')}</span></>}</div>;
  const name = (r: Summary) => `${fmtDate(r.started, locale)}${r.label ? ` · ${r.label}` : ''}`;
  const rows = now.comparison?.rows.filter((r) => r.verdict === 'better' || r.verdict === 'worse') ?? [];
  const o = now.overall;
  const reasons = now.facts.filter((f) => f.state === 'differs');
  const unknown = now.facts.filter((f) => f.state === 'not_recorded');
  const tone = (c: string) => (c === 'slower' || c === 'partly_slower' ? ' ob-slower' : c === 'faster' || c === 'partly_faster' ? ' ob-faster' : '');
  return (
    <>
      <div className="ob-head">
        <div className="ob-head-text"><b>{t('nav.now')}</b><span>{t('now.hint')}</span></div>
        <select className="ou-select" aria-label={t('now.run')} title={t('now.run')} value={now.run.id} onChange={(e) => choose(e.target.value)}>
          {!done.some((r) => r.id === now.run.id) && <option value={now.run.id}>{name(now.run)}</option>}
          {done.map((r) => <option key={r.id} value={r.id}>{name(r)}</option>)}
        </select>
        {now.run.outcome === 'completed' && <button className="ou-btn" onClick={() => setRef(now.run.id, !now.run.reference)}>{t(now.run.reference ? 'clearRef' : 'setRef')}</button>}
      </div>
      <div className="ou-panel-body ob-now">
        <section className="ob-now-main" data-status={now.status}>
          <p className={`ob-now-sentence${o ? tone(o.change) : ''}`}>{o ? areaText(t, o) : t(`now.${now.status}` as Key)}</p>
          {now.reference && now.status !== 'is_reference' && <p className="ob-hint">{t('now.versus', { r: name(now.reference), n: name(now.run) })}</p>}
          {!o && now.blocked.map((w) => <p key={w.code} className="ob-hint">{blockedText(t, w)}</p>)}
          {o && <p className="ob-hint">{t('now.basis')}</p>}
        </section>
        {o && (
          <div className="ob-now-areas">
            {now.areas.map((a) => (
              <section key={a.category} data-area={a.category} data-change={a.change}>
                <h4>{t(`cat.${a.category}` as Key)}</h4>
                <p className={`ob-now-area${tone(a.change)}`}>{areaText(t, a)}</p>
                {a.blocked.map((w) => <p key={w.code} className="ob-hint">{blockedText(t, w)}</p>)}
                {a.change !== 'not_comparable' && rows.some((r) => categoryOf(r.id) === a.category) && (
                  <ul>
                    {rows.filter((r) => categoryOf(r.id) === a.category).map((r) => (
                      <li key={r.id}><span>{fullName(t, r.id)}</span> <span className="ob-tnum">{t(r.verdict === 'better' ? 'now.better' : 'now.worse')}: {fmtPct(r.delta_percent, locale, true)} ({fmtCi(r.ci_percent, locale)})</span></li>
                    ))}
                  </ul>
                )}
              </section>
            ))}
          </div>
        )}
        {o && now.reference && <button className="ou-btn ob-customise" onClick={() => openCompare(now.reference!.id, now.run.id)}><Icon name="filter" />{t('now.openCompare')}</button>}
        {o && (
          <section className="ob-reasons">
            <h4>{t('now.reasons')}</h4>
            <p className="ob-hint">{t(reasons.length ? 'now.reasonsHint' : 'now.noReasons')}</p>
            {reasons.length > 0 && (
              <table className="ou-table">
                <thead><tr><th>{t('now.fact')}</th><th>{t('reference')}</th><th>{t('now.thisRun')}</th></tr></thead>
                <tbody>{reasons.map((f) => <tr key={f.code} data-fact={f.code}><td>{t(`fact.${f.code}` as Key)}</td><td>{factValue(t, f, f.reference, locale)}</td><td>{factValue(t, f, f.run, locale)}</td></tr>)}</tbody>
              </table>
            )}
            {unknown.length > 0 && <p className="ob-hint ob-unknown">{t('now.notRecorded', { l: unknown.map((f) => t(`fact.${f.code}` as Key)).join(', ') })}</p>}
          </section>
        )}
        <section className="ob-trends">
          <h4>{t('now.trend')}</h4>
          <p className="ob-hint">{t('now.trendHint')}{now.trend_skipped > 0 ? ` ${t('now.skipped', { n: now.trend_skipped })}` : ''}</p>
          <div className="ob-trend-legend"><span><i className="ob-key-ref" />{t('reference')}</span><span><i className="ob-key-cur" />{t('now.thisRun')}</span></div>
          <div className="ob-trend-grid">
            {CATEGORIES.flatMap((c) => now.trend.filter((x) => categoryOf(x.id) === c)).map((x) => (
              <figure key={x.id} data-id={x.id}>
                <figcaption><b>{fullName(t, x.id)}</b><span>{unitLabel(t, x.unit)} · {t(x.higher_is_better ? 'now.higher' : 'now.lower')}</span></figcaption>
                <TrendChart points={x.points} unit={unitLabel(t, x.unit)} locale={locale} reference={now.reference?.id ?? null} current={now.run.id} label={`${t('now.trend')}: ${fullName(t, x.id)}`} />
              </figure>
            ))}
          </div>
        </section>
      </div>
    </>
  );
}

export function SystemView({ t, locale, sys, refresh, loading }: L & { sys: Inventory | null; refresh: () => void; loading: boolean }) {
  return (
    <>
      <div className="ob-head">
        <div className="ob-head-text"><b>{t('system')}</b><span>{t('systemHint')}</span></div>
        <button className="ou-btn" onClick={refresh} disabled={loading}><Icon name="refresh" />{t('refresh')}</button>
      </div>
      <div className="ou-panel-body ob-sys">
        {!sys ? <div className="ou-empty"><span className="ou-spinner" /></div> : (
          <div className="ob-sys-grid">
            <section><h4>{t('processor')}</h4><div className="ou-props ob-props">
              <span className="ou-key">{t('model')}</span><span className="ou-val">{sys.cpu_model}</span>
              <span className="ou-key">{t('vendor')}</span><span className="ou-val">{sys.cpu_vendor || t('unavailable')}</span>
              <span className="ou-key">{t('physicalCores')}</span><span className="ou-val">{sys.physical_cores ?? t('unavailable')}</span>
              <span className="ou-key">{t('logicalThreads')}</span><span className="ou-val">{sys.logical_threads}</span>
              <span className="ou-key">{t('frequency')}</span><span className="ou-val">{sys.cpu_mhz ? `${fmtInt(sys.cpu_mhz, locale)} MHz (${t('reported')})` : t('unavailable')}</span>
              <span className="ou-key">{t('cpuTemp')}</span><span className="ou-val" title={sys.cpu_temp_note ?? ''}>{sys.cpu_temp_c != null ? `${fmtTemp(sys.cpu_temp_c, locale)} (${sys.cpu_temp_sensor})` : `${t('unavailable')}: ${sys.cpu_temp_note && /no temperature sensors/.test(sys.cpu_temp_note) ? t('noSensors') : (sys.cpu_temp_note ?? '')}`}</span>
            </div></section>
            <section><h4>{t('memoryOs')}</h4><div className="ou-props ob-props">
              <span className="ou-key">{t('ram')}</span><span className="ou-val">{fmtBytes(sys.ram_total, locale)}</span>
              <span className="ou-key">{t('ramAvailable')}</span><span className="ou-val">{fmtBytes(sys.ram_available, locale)}</span>
              <span className="ou-key">{t('os')}</span><span className="ou-val">{`${sys.os_name} ${sys.os_version}`}</span>
              <span className="ou-key">{t('kernel')}</span><span className="ou-val">{sys.kernel || t('unavailable')}</span>
              <span className="ou-key">{t('arch')}</span><span className="ou-val">{sys.arch}</span>
              <span className="ou-key">{t('virtual')}</span><span className="ou-val">{sys.virtualized == null ? t('unknown') : sys.virtualized ? t('virtualYes') : t('virtualNo')}</span>
            </div></section>
            <section><h4>{t('storageTarget')}</h4>{sys.storage ? <div className="ou-props ob-props">
              <span className="ou-key">{t('folder')}</span><span className="ou-val ou-mono">{sys.storage.folder}</span>
              <span className="ou-key">{t('mount')}</span><span className="ou-val ou-mono">{sys.storage.mount_point ?? t('unavailable')}</span>
              <span className="ou-key">{t('device')}</span><span className="ou-val">{sys.storage.device ?? t('unavailable')}</span>
              <span className="ou-key">{t('fileSystem')}</span><span className="ou-val">{sys.storage.file_system ?? t('unavailable')}</span>
              <span className="ou-key">{t('driveKind')}</span><span className="ou-val">{t(`kind.${sys.storage.kind}` as Key)}</span>
              <span className="ou-key">{t('total')}</span><span className="ou-val">{fmtBytes(sys.storage.total, locale)}</span>
              <span className="ou-key">{t('free')}</span><span className="ou-val">{fmtBytes(sys.storage.available, locale)}</span>
              <span className="ou-key">{t('removable')}</span><span className="ou-val">{sys.storage.removable == null ? t('unknown') : sys.storage.removable ? t('yes') : t('no')}</span>
            </div> : <p className="ob-hint">{t('noFolderChosen')}</p>}</section>
          </div>
        )}
      </div>
    </>
  );
}

function inline(s: string) {
  const out: React.ReactNode[] = [];
  const re = /(\*\*[^*]+\*\*|`[^`]+`)/g;
  let last = 0;
  let m: RegExpExecArray | null;
  let i = 0;
  while ((m = re.exec(s))) {
    out.push(s.slice(last, m.index));
    const x = m[0];
    out.push(x.startsWith('**') ? <b key={i++}>{x.slice(2, -2)}</b> : <code key={i++}>{x.slice(1, -1)}</code>);
    last = m.index + x.length;
  }
  out.push(s.slice(last));
  return out;
}

export function Markdown({ text }: { text: string }) {
  const blocks: React.ReactNode[] = [];
  const lines = text.split('\n');
  let i = 0;
  while (i < lines.length) {
    const l = lines[i];
    if (l.startsWith('# ')) { blocks.push(<h2 key={i}>{l.slice(2)}</h2>); i++; continue; }
    if (l.startsWith('## ')) { blocks.push(<h3 key={i}>{l.slice(3)}</h3>); i++; continue; }
    if (l.startsWith('|')) {
      const rows: string[][] = [];
      while (i < lines.length && lines[i].startsWith('|')) { if (!/^\|[-| ]+\|$/.test(lines[i])) rows.push(lines[i].slice(1, -1).split('|').map((c) => c.trim())); i++; }
      blocks.push(<table key={i} className="ou-table ob-mdtable"><thead><tr>{rows[0].map((c, j) => <th key={j}>{inline(c)}</th>)}</tr></thead><tbody>{rows.slice(1).map((r, k) => <tr key={k}>{r.map((c, j) => <td key={j}>{inline(c)}</td>)}</tr>)}</tbody></table>);
      continue;
    }
    if (l.startsWith('- ')) {
      const items: string[] = [];
      while (i < lines.length && lines[i].startsWith('- ')) { items.push(lines[i].slice(2)); i++; }
      blocks.push(<ul key={i}>{items.map((x, j) => <li key={j}>{inline(x)}</li>)}</ul>);
      continue;
    }
    if (l.trim()) blocks.push(<p key={i}>{inline(l)}</p>);
    i++;
  }
  return <div className="ob-md">{blocks}</div>;
}

export function MethodologyView({ t, text }: { t: Tr; text: string }) {
  const ref = useRef<HTMLDivElement>(null);
  return (
    <>
      <div className="ob-head"><div className="ob-head-text"><b>{t('methodology')}</b><span>{t('methodologyHint')}</span></div></div>
      <div className="ou-panel-body ob-method" ref={ref}>{text ? <Markdown text={text} /> : <div className="ou-empty"><span className="ou-spinner" /></div>}</div>
    </>
  );
}
