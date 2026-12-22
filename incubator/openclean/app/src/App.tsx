import { useCallback, useEffect, useMemo, useState } from 'react';
import { api, held, isDesktop, onProgress, type Analysis, type Category, type Options, type Progress, type Status } from './api';
import { DiskView, useDisk } from './Disk';
import { errText, initialLang, translate, type Key, type Lang } from './i18n';
import { baseName, capacity, defaultOptions, formatCount, formatSize, formatTime, GiB, MiB, parseAmount, recommended, remoteSelection, selectDuplicatesKeepingOldest, selectionInfo, sortItems, type SortKey } from './model';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type View = 'all' | Category | 'disk' | 'quarantine' | 'history';
type T = (k: Key, v?: Record<string, string | number>) => string;
const CATS: Category[] = ['temp', 'cache', 'large', 'duplicate'];

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function loadOptions(st: Status): Options {
  const base = defaultOptions(st.temp_dirs, st.cache_dirs);
  try { return { ...base, ...JSON.parse(localStorage.getItem('openclean.options') ?? '{}') }; } catch { return base; }
}

type ListKey = 'temp_dirs' | 'cache_dirs' | 'large_roots' | 'dupe_roots' | 'excludes';

function PathList({ label, items, onChange, t, placeholder }: { label: string; items: string[]; onChange: (f: (v: string[]) => string[]) => void; t: T; placeholder?: string }) {
  const [v, setV] = useState('');
  const add = (p: string) => { const s = p.trim(); if (s) onChange((l) => (l.includes(s) ? l : [...l, s])); setV(''); };
  return (
    <div className="oc-list" role="group" aria-label={label}>
      <ul>
        {items.map((p) => (
          <li key={p}><span className="ou-mono" title={p}><bdi>{p}</bdi></span><button className="ou-icon-btn" aria-label={`${t('remove')} ${p}`} onClick={() => onChange((l) => l.filter((x) => x !== p))}><Icon name="x" /></button></li>
        ))}
      </ul>
      <form className="oc-add" onSubmit={(e) => { e.preventDefault(); add(v); }}>
        <input className="ou-input" aria-label={label} placeholder={placeholder ?? t('folderPath')} value={v} onChange={(e) => setV(e.target.value)} />
        {isDesktop() && <button type="button" className="ou-btn" title={t('browse')} aria-label={t('browse')} onClick={() => api.pickFolder().then((p) => p && add(p), () => {})}><Icon name="folder" /></button>}
        <button className="ou-btn" disabled={!v.trim()}>{t('add')}</button>
      </form>
    </div>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openclean.theme') ?? 'system');
  const [scale, setScale] = useState(() => Number(localStorage.getItem('openclean.scale')) || 100);
  const t = useCallback<T>((k, v) => translate(lang, k, v), [lang]);
  const locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const [status, setStatus] = useState<Status | null>(null);
  const [loadErr, setLoadErr] = useState<string | null>(null);
  const [opts, setOpts] = useState<Options | null>(null);
  const [view, setView] = useState<View>('all');
  const [sel, setSel] = useState<Set<number>>(new Set());
  const [focus, setFocus] = useState<number | null>(null);
  const [sort, setSort] = useState<{ key: SortKey; desc: boolean }>({ key: 'size', desc: true });
  const [busy, setBusy] = useState<'analyse' | 'clean' | 'disk' | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [cleaning, setCleaning] = useState(false);
  const [netOk, setNetOk] = useState(false);
  const [settings, setSettings] = useState(false);
  const [capDraft, setCapDraft] = useState<{ limit: string; margin: string } | null>(null);
  const [sideW, sideHandle] = useSplitter(300, 220, 480, 'before', 'openclean.sideWidth');
  const [detW, detHandle] = useSplitter(320, 240, 560, 'after', 'openclean.detailsWidth');

  const toast = useCallback((x: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { ...x, id }]);
    if (x.kind !== 'error' && x.kind !== 'warn') setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast({ kind: 'error', title: t('failed2'), text: errText(e) }), [t, toast]);

  const disk = useDisk({
    active: view === 'disk',
    begin: () => { setBusy('disk'); setProgress(null); },
    end: () => { setBusy(null); setProgress(null); },
    stopped: () => toast({ kind: 'warn', title: t('diskStopped') }),
    fail,
  });

  const load = useCallback(async () => {
    try {
      const st = await api.status();
      setStatus(st);
      setOpts((o) => o ?? loadOptions(st));
      setLoadErr(null);
      return st;
    } catch (e) { setLoadErr(errText(e)); return null; }
  }, []);
  useEffect(() => {
    void load().then((st) => {
      if (st?.analysis) setSel(recommended(st.analysis));
      const r = st?.recovered;
      if (r && r.completed + r.rolled_back + r.attention > 0) {
        toast({ kind: r.attention ? 'warn' : 'info', title: t('recovered'), text: t('recoveredText', { done: r.completed, back: r.rolled_back, att: r.attention }) });
      }
    });
  }, [load]);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openclean.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openclean.lang', lang); }, [lang]);
  useEffect(() => {
    document.documentElement.style.zoom = scale === 100 ? '' : String(scale / 100);
    localStorage.setItem('openclean.scale', String(scale));
  }, [scale]);
  useEffect(() => { if (opts) localStorage.setItem('openclean.options', JSON.stringify(opts)); }, [opts]);
  useEffect(() => {
    let off = () => {};
    onProgress(setProgress).then((f) => (off = f));
    return () => off();
  }, []);

  const a: Analysis | null = status?.analysis ?? null;
  const byId = useMemo(() => new Map((a?.items ?? []).map((i) => [i.id, i])), [a]);
  const info = useMemo(() => selectionInfo(a, sel), [a, sel]);
  const remote = useMemo(() => remoteSelection(a, sel), [a, sel]);
  const appData = useMemo(() => (a ? a.items.filter((i) => sel.has(i.id) && i.kind === 'app-data').length : 0), [a, sel]);
  const rows = useMemo(() => {
    if (!a || view === 'disk' || view === 'quarantine' || view === 'history') return [];
    const of = view === 'all' ? a.items : a.items.filter((i) => i.category === view);
    return sortItems(of, sort.key, sort.desc);
  }, [a, view, sort]);
  const focused = focus !== null ? byId.get(focus) ?? null : null;
  const setO = (patch: Partial<Options>) => setOpts((o) => (o ? { ...o, ...patch } : o));
  const setList = (k: ListKey) => (f: (v: string[]) => string[]) => setOpts((o) => (o ? { ...o, [k]: f(o[k]) } : o));

  const lookForLarge = (path: string) => {
    if (!opts) return;
    const has = opts.large_roots.includes(path);
    if (!has) setList('large_roots')((l) => [...l, path]);
    toast({ kind: 'info', title: t(has ? 'diskPrefilledHas' : 'diskPrefilled'), text: t('diskPrefilledText', { path }) });
  };

  const analyse = async () => {
    if (!opts) return;
    setBusy('analyse');
    setProgress(null);
    try {
      const res = await api.analyze(opts);
      setStatus((s) => (s ? { ...s, analysis: res } : s));
      setSel(recommended(res));
      setFocus(null);
      if (view === 'disk' || view === 'quarantine' || view === 'history') setView('all');
    } catch (e) {
      if (String((e as Error).message ?? e) === 'cancelled') toast({ kind: 'warn', title: t('analysisStopped') });
      else fail(e);
    } finally { setBusy(null); setProgress(null); }
  };

  const clean = async () => {
    if (!a) return;
    setCleaning(false);
    setBusy('clean');
    try {
      const r = await api.clean(a.id, [...sel], remote.count > 0 && netOk);
      if (r.cancelled) toast({ kind: 'warn', title: t('cleanStopped') });
      const space = r.moved > 0 ? t('cleanSpace', { same: formatSize(r.same_volume_bytes ?? 0, locale), other: formatSize(r.other_volume_bytes ?? 0, locale), later: formatSize(r.reclaimable_after_purge ?? 0, locale) }) : '';
      const skipped = r.failed.length ? `${t('cleanSkipped', { n: r.failed.length })}: ${r.failed[0].reason}` : '';
      toast({ kind: r.failed.length ? 'warn' : 'ok', title: t('cleanDone', { n: r.moved, size: formatSize(r.bytes, locale) }), text: [space, skipped].filter(Boolean).join(' ') || undefined });
      const st = await load();
      if (st?.analysis) {
        const gone = new Set(st.batches.flatMap((b) => b.entries.filter(held).map((e) => e.original)));
        const left = { ...st.analysis, items: st.analysis.items.filter((i) => !gone.has(i.path)) };
        setStatus({ ...st, analysis: left });
        setSel(new Set());
      }
    } catch (e) { fail(e); } finally { setBusy(null); setProgress(null); }
  };

  const restore = (id: string) => api.restore(id).then((r) => {
    toast({ kind: r.failed.length ? 'warn' : 'ok', title: t('restored', { n: r.moved }), text: r.failed.length ? `${t('restoreFailed', { n: r.failed.length })}: ${r.failed[0].reason}` : undefined });
    return load();
  }, fail);

  const rollback = (id: string) => api.rollback(id).then((r) => {
    toast({ kind: r.failed.length ? 'warn' : 'ok', title: t('rolledBack', { n: r.moved }), text: r.failed.length ? `${t('rollbackLeft', { n: r.failed.length })}: ${r.failed[0].reason}` : undefined });
    return load();
  }, fail);

  const verify = () => api.verify().then((v) => {
    const lines = [
      v.damaged.length ? `${t('verifyBad', { n: v.damaged.length })}: ${v.damaged.map((d) => `${baseName(d.path)} (${d.reason})`).join('; ')}` : '',
      v.unverifiable.length ? t('verifyNone', { n: v.unverifiable.length }) : '',
    ].filter(Boolean);
    toast({ kind: v.damaged.length ? 'error' : v.unverifiable.length ? 'warn' : 'ok', title: v.damaged.length ? t('verifyBad', { n: v.damaged.length }) : t('verifyOk', { n: v.ok }), text: lines.join(' ') || undefined });
  }, fail);

  const purged = (p: { bytes: number; reclaimable: number; free_before: number | null; free_after: number | null }) => {
    const freed = p.free_before != null && p.free_after != null ? Math.max(0, p.free_after - p.free_before) : null;
    toast({ kind: 'ok', title: t('purged', { size: formatSize(p.bytes, locale) }), text: freed === null ? t('purgedUnknown', { est: formatSize(p.reclaimable, locale) }) : t('purgedMeasured', { est: formatSize(p.reclaimable, locale), freed: formatSize(freed, locale) }) });
    return load();
  };
  const purge = (id: string) => api.purge(id).then(purged, (e: unknown) => {
    const msg = String((e as Error).message ?? e);
    if (!msg.includes('no longer match their record')) return fail(e);
    setConfirm({
      title: t('confirm.purge.changed.title'), body: t('confirm.purge.changed.body', { text: msg.replace(/^refused: /, '') }), action: t('purgeAnyway'), danger: true,
      run: () => { api.purge(id, true).then(purged, fail); },
    });
  });

  const openSettings = () => {
    const st = status?.settings;
    setCapDraft({ limit: st?.quarantine_limit != null ? String(Math.round((st.quarantine_limit / GiB) * 1000) / 1000) : '', margin: String(Math.round((st?.free_margin ?? GiB) / MiB)) });
    setSettings(true);
  };
  const limitValue = capDraft ? parseAmount(capDraft.limit, GiB) : null;
  const marginValue = capDraft ? parseAmount(capDraft.margin, MiB) : null;
  const capInvalid = limitValue === undefined || marginValue === undefined || marginValue === null;
  const saveSettings = async () => {
    if (!capDraft || capInvalid || !status) return;
    const next = { quarantine_limit: limitValue ?? null, free_margin: marginValue ?? 0 };
    const cur = status.settings;
    if (!cur || cur.quarantine_limit !== next.quarantine_limit || cur.free_margin !== next.free_margin) {
      try {
        await api.setSettings(next);
        await load();
        toast({ kind: 'ok', title: t('saved') });
      } catch (e) { fail(e); return; }
    }
    setSettings(false);
  };

  const toggle = (id: number, on?: boolean) => setSel((s) => { const n = new Set(s); if (on ?? !n.has(id)) n.add(id); else n.delete(id); return n; });
  const allOn = rows.length > 0 && rows.every((r) => sel.has(r.id));
  const someOn = rows.some((r) => sel.has(r.id));
  const onSort = (key: SortKey) => setSort((s) => (s.key === key ? { key, desc: !s.desc } : { key, desc: key === 'size' || key === 'mtime' }));
  const ariaSort = (key: SortKey) => (sort.key === key ? (sort.desc ? 'descending' : 'ascending') : 'none');
  const copy = async (s: string) => { try { await navigator.clipboard.writeText(s); toast({ kind: 'info', title: t('copied'), text: s }); } catch (e) { fail(e); } };
  const sumOf = (c: Category) => a?.summary.find((s) => s.category === c);
  const reclaimable = (a?.summary ?? []).reduce((n, s) => n + s.reclaimable, 0);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'F5' && !busy) { e.preventDefault(); void (view === 'disk' ? disk.measure() : analyse()); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  if (loadErr && !status)
    return <div className="ou-empty" style={{ height: '100vh' }}><Icon name="alert" /><b>OpenClean</b><span>{loadErr}</span><button className="ou-btn" onClick={() => void load()}>OK</button></div>;
  if (!status || !opts) return <div className="ou-empty" style={{ height: '100vh' }}><span className="ou-spinner" /></div>;

  const nav = (v: View, label: string, count?: string, icon = 'file') => (
    <button key={v} aria-current={view === v ? 'page' : undefined} onClick={() => setView(v)}><Icon name={icon} />{label}{count !== undefined && <span className="ou-count">{count}</span>}</button>
  );
  const quarantined = status.batches.reduce((n, b) => n + b.entries.filter(held).reduce((m, e) => m + e.size, 0), 0);
  const usage = status.quarantine ?? null;
  const freeText = usage && usage.free !== null ? formatSize(usage.free, locale) : t('freeUnknown');
  const limitText = usage && usage.limit !== null ? formatSize(usage.limit, locale) : t('noLimit');
  const cap = capacity(usage, info.bytes);

  return (
    <div className="ou-app oc-app">
      <div className="ou-toolbar" role="toolbar" aria-label="OpenClean">
        <div className="oc-brand"><svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><path d="M5 12.5h8M6 12.5l1-6h4l1 6M8 6.5V4.5h2v2" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.5" strokeLinejoin="round" /></svg>OpenClean</div>
        <span className="ou-sep" />
        {busy === 'analyse'
          ? <button className="ou-btn" onClick={() => void api.cancel()}><Icon name="stop" />{t('stop')}</button>
          : <button className="ou-btn" disabled={busy !== null} onClick={() => void analyse()} title={view === 'disk' ? undefined : 'F5'}><Icon name="search" />{t('analyse')}</button>}
        <span className="ou-grow" />
        {a && view !== 'disk' && <span className="oc-selinfo">{t('selected', { n: formatCount(info.count, locale), size: formatSize(info.bytes, locale) })}</span>}
        {view !== 'disk' && <button className="ou-btn ou-primary" disabled={!a || info.count === 0 || busy !== null || info.wholeGroups.length > 0} onClick={() => { setNetOk(false); setCleaning(true); }}><Icon name="trash" />{t('toQuarantine')}</button>}
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={openSettings}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body oc-side">
            <nav className="ou-nav oc-nav" aria-label={t('category')}>
              {nav('all', t('all'), a ? formatCount(a.items.length, locale) : undefined, 'apps')}
              {CATS.map((c) => nav(c, t(`cat.${c}` as Key), a ? formatSize(sumOf(c)?.bytes ?? 0, locale) : undefined, c === 'duplicate' ? 'copy' : c === 'large' ? 'box' : 'file'))}
              <h4>OpenClean</h4>
              {nav('disk', t('disk'), undefined, 'tree')}
              {nav('quarantine', t('quarantine'), status.batches.length ? formatSize(quarantined, locale) : undefined, 'shield')}
              {nav('history', t('history'), undefined, 'clock')}
            </nav>
            <section className="oc-scope" aria-label={t('scope')}>
              <h4>{t('scope')}</h4>
              <label className="ou-check"><input type="checkbox" checked={opts.temp} onChange={(e) => setO({ temp: e.target.checked })} />{t('tempLocs')}</label>
              {opts.temp && <>
                <PathList label={t('tempLocs')} items={opts.temp_dirs} onChange={setList('temp_dirs')} t={t} />
                <div className="oc-num"><span>{t('olderThan')}</span><input className="ou-input" type="number" min={0} max={365} aria-label={t('olderThan')} value={opts.temp_min_age_days} onChange={(e) => setO({ temp_min_age_days: Math.max(0, Number(e.target.value) || 0) })} /><span>{t('days')}</span></div>
              </>}
              <label className="ou-check"><input type="checkbox" checked={opts.cache} onChange={(e) => setO({ cache: e.target.checked })} />{t('cacheLocs')}</label>
              {opts.cache && <PathList label={t('cacheLocs')} items={opts.cache_dirs} onChange={setList('cache_dirs')} t={t} />}
              <div className="oc-label">{t('largeFolders')}</div>
              <PathList label={t('largeFolders')} items={opts.large_roots} onChange={setList('large_roots')} t={t} />
              <div className="oc-num"><span>{t('largeMin')}</span><input className="ou-input" type="number" min={1} aria-label={t('largeMin')} value={Math.round(opts.large_min / MiB)} onChange={(e) => setO({ large_min: Math.max(1, Number(e.target.value) || 1) * MiB })} /><span>MB</span></div>
              <div className="oc-label">{t('dupeFolders')}</div>
              <PathList label={t('dupeFolders')} items={opts.dupe_roots} onChange={setList('dupe_roots')} t={t} />
              <div className="oc-num"><span>{t('dupeMin')}</span><input className="ou-input" type="number" min={0} aria-label={t('dupeMin')} value={Math.round(opts.dupe_min / 1024)} onChange={(e) => setO({ dupe_min: Math.max(0, Number(e.target.value) || 0) * 1024 })} /><span>KB</span></div>
              <div className="oc-label">{t('exclusions')}</div>
              <PathList label={t('exclusions')} items={opts.excludes} onChange={setList('excludes')} t={t} placeholder="*.iso" />
              <button className="ou-btn ou-ghost oc-defaults" onClick={() => setOpts(defaultOptions(status.temp_dirs, status.cache_dirs))}>{t('defaults')}</button>
              <p className="oc-note">{t('protectedNote')} {t('registryNote')}</p>
            </section>
          </div>
        </aside>
        <div {...sideHandle} aria-label="Resize sidebar" />
        <main className="ou-panel oc-main" style={{ flex: 1 }}>
          {(status.interrupted ?? []).map((r) => (
            <div key={r.batch} className="ou-inline-msg ou-warn oc-banner oc-interrupted" role="alert">
              <Icon name="alert" />
              <div><b>{t('intTitle')}</b> {t('intText', { when: formatTime(r.started, locale), done: formatCount(r.restored, locale), left: formatCount(r.remaining, locale) })}</div>
              <div className="oc-banner-actions">
                <button className="ou-btn oc-mini" disabled={busy !== null} onClick={() => void restore(r.batch)}><Icon name="undo" />{t('resume')}</button>
                <button className="ou-btn ou-ghost oc-mini" disabled={busy !== null} onClick={() => void rollback(r.batch)}>{t('undoRestore')}</button>
              </div>
            </div>
          ))}
          {view === 'disk' ? (
            <DiskView disk={disk} t={t} locale={locale} busy={busy !== null} measuring={busy === 'disk'} progress={progress} fail={fail} onLarge={lookForLarge} />
          ) : view === 'quarantine' ? (<>
            {usage && (
              <div className="oc-head oc-usage" aria-label={t('quarantine')}>
                <div className="oc-head-text">
                  <b>{t('qUsage', { items: formatCount(usage.items, locale), batches: formatCount(usage.batches, locale), size: formatSize(usage.bytes, locale) })}{usage.attention > 0 && <span className="ou-badge ou-warn oc-att">{t('attention', { n: usage.attention })}</span>}</b>
                  <span>{t('qSpace', { free: freeText, limit: limitText, margin: formatSize(usage.margin, locale) })}</span>
                </div>
                <div className="oc-head-actions">
                  <button className="ou-btn ou-ghost oc-mini" disabled={busy !== null || status.batches.length === 0} onClick={() => void verify()}><Icon name="check" />{t('verify')}</button>
                  <button className="ou-btn ou-ghost oc-mini" onClick={openSettings}>{t('qChange')}</button>
                </div>
              </div>
            )}
            {status.batches.length === 0 ? <div className="ou-empty"><Icon name="shield" /><b>{t('noBatches')}</b><span>{t('noBatchesHint')}</span></div> : (
              <div className="ou-panel-body">
                <table className="ou-table oc-batches">
                  <thead><tr><th>{t('created')}</th><th className="ou-num">{t('items')}</th><th className="ou-num">{t('size')}</th><th className="ou-num" title={t('reclaimHint')}>{t('reclaimLater')}</th><th>{t('path')}</th><th /></tr></thead>
                  <tbody>
                    {status.batches.map((b) => {
                      const live = b.entries.filter(held);
                      const bytes = live.reduce((n, e) => n + e.size, 0);
                      const later = live.filter((e) => (e.links ?? 1) <= 1).reduce((n, e) => n + e.size, 0);
                      const attention = live.filter((e) => e.state === 'attention');
                      return (
                        <tr key={b.id}>
                          <td>{formatTime(b.created, locale)}</td>
                          <td className="ou-num">{formatCount(live.length, locale)}</td>
                          <td className="ou-num">{formatSize(bytes, locale)}</td>
                          <td className="ou-num">{formatSize(later, locale)}</td>
                          <td className="ou-mono oc-trunc" title={live.map((e) => e.original + (e.note ? ` (${e.note})` : '')).join('\n')}>{attention.length > 0 && <span className="ou-badge ou-warn" title={attention.map((e) => e.note).join('\n')}>{t('attention', { n: attention.length })}</span>} <bdi>{live.map((e) => baseName(e.original)).join(', ')}</bdi></td>
                          <td className="oc-actions">
                            <button className="ou-btn oc-mini" disabled={busy !== null} onClick={() => void restore(b.id)}><Icon name="undo" />{t('restore')}</button>
                            <button className="ou-btn ou-ghost oc-mini" disabled={busy !== null} onClick={() => setConfirm({
                              title: t('confirm.purge.title'), body: t('confirm.purge.body', { n: live.length, size: formatSize(bytes, locale) }), action: t('purge'), danger: true,
                              run: () => { void purge(b.id); },
                            })}>{t('purge')}</button>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
          </>) : view === 'history' ? (
            status.history.length === 0 ? <div className="ou-empty"><Icon name="clock" /><b>{t('noHistory')}</b></div> : (
              <div className="ou-panel-body">
                <table className="ou-table oc-history">
                  <thead><tr><th>{t('when')}</th><th>{t('action')}</th><th className="ou-num">{t('items')}</th><th className="ou-num">{t('size')}</th><th className="ou-num">{t('failed')}</th></tr></thead>
                  <tbody>
                    {[...status.history].reverse().map((h, i) => (
                      <tr key={i}><td>{formatTime(h.at, locale)}</td><td>{t(`action.${h.action}` as Key)}</td><td className="ou-num">{formatCount(h.items, locale)}</td><td className="ou-num">{formatSize(h.bytes, locale)}</td><td className="ou-num">{h.failed || ''}</td></tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )
          ) : !a ? (
            <div className="ou-empty"><Icon name="search" /><b>{t('noAnalysis')}</b><span>{t('noAnalysisHint')}</span>{busy !== 'analyse' && <button className="ou-btn ou-primary" onClick={() => void analyse()}>{t('analyse')}</button>}</div>
          ) : (
            <>
              <div className="oc-head">
                <div className="oc-head-text">
                  <b>{view === 'all' ? t('all') : t(`cat.${view}` as Key)}</b>
                  <span>{view === 'all' ? t('savings', { size: formatSize(reclaimable, locale) }) : t(`desc.${view}` as Key)}</span>
                </div>
                <div className="oc-head-actions">
                  <button className="ou-btn ou-ghost oc-mini" onClick={() => setSel(recommended(a))}>{t('selectRecommended')}</button>
                  {(view === 'all' || view === 'duplicate') && a.groups.length > 0 && <button className="ou-btn ou-ghost oc-mini" onClick={() => setSel((s) => selectDuplicatesKeepingOldest(a, s))}>{t('keepOldest')}</button>}
                  <button className="ou-btn ou-ghost oc-mini" onClick={() => setSel(new Set())}>{t('selectNone')}</button>
                </div>
              </div>
              {info.wholeGroups.length > 0 && <div className="ou-inline-msg ou-warn oc-banner"><Icon name="alert" /><div>{t('wholeGroup')}</div></div>}
              {rows.length === 0 ? <div className="ou-empty"><Icon name="check" /><b>{t('nothing')}</b><span>{t('nothingHint')}</span></div> : (
                <div className="ou-panel-body oc-tablewrap">
                  <table className="ou-table ou-dense oc-items" aria-label={t('items')}>
                    <colgroup><col className="oc-c-check" /><col /><col className="oc-c-cat" /><col className="oc-c-size" /><col className="oc-c-files" /><col className="oc-c-date" /><col className="oc-c-notes" /></colgroup>
                    <thead>
                      <tr>
                        <th><input type="checkbox" aria-label={t('selectRecommended')} checked={allOn} ref={(el) => { if (el) el.indeterminate = !allOn && someOn; }} onChange={() => setSel((s) => { const n = new Set(s); rows.forEach((r) => (allOn ? n.delete(r.id) : n.add(r.id))); return n; })} /></th>
                        <th aria-sort={ariaSort('path')} onClick={() => onSort('path')}>{t('name')}</th>
                        <th aria-sort={ariaSort('category')} onClick={() => onSort('category')}>{t('category')}</th>
                        <th className="ou-num" aria-sort={ariaSort('size')} onClick={() => onSort('size')}>{t('size')}</th>
                        <th className="ou-num">{t('files')}</th>
                        <th aria-sort={ariaSort('mtime')} onClick={() => onSort('mtime')}>{t('modified')}</th>
                        <th>{t('notes')}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {rows.map((i) => (
                        <tr key={i.id} aria-selected={focus === i.id} onClick={() => setFocus(i.id)} onDoubleClick={() => toggle(i.id)}>
                          <td><input type="checkbox" aria-label={i.path} checked={sel.has(i.id)} onChange={(e) => toggle(i.id, e.target.checked)} onClick={(e) => e.stopPropagation()} /></td>
                          <td className="oc-name" title={i.path}><Icon name={i.folder ? 'folder' : 'file'} /><span className="oc-base">{baseName(i.path)}</span><span className="oc-dir ou-mono"><bdi>{i.path.slice(0, i.path.length - baseName(i.path).length)}</bdi></span></td>
                          <td>{t(`cat.${i.category}` as Key)}{i.group !== null && <span className="oc-gid" title={t('groupOf', { g: i.group })}> #{i.group}</span>}</td>
                          <td className="ou-num">{formatSize(i.size, locale)}</td>
                          <td className="ou-num">{formatCount(i.files, locale)}</td>
                          <td>{formatTime(i.mtime, locale)}</td>
                          <td className="oc-notes">
                            {i.documents > 0 && <span className="ou-badge ou-warn">{t('docs', { n: i.documents })}</span>}
                            {i.kind === 'app-data' && <span className="ou-badge" title={t('kind.app-data.hint')}>{t('kind.app-data')}</span>}
                            {(i.links ?? 1) > 1 && <span className="ou-badge" title={t('linksHint')}>{t('links', { n: i.links ?? 1 })}</span>}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </>
          )}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} />
        </main>
        {a && view !== 'disk' && view !== 'quarantine' && view !== 'history' && <>
          <div {...detHandle} aria-label="Resize details" />
          <aside className="ou-panel oc-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
            <div className="ou-panel-head">{t('details')}</div>
            {!focused ? <div className="ou-empty"><span>{t('selectItem')}</span></div> : (
              <div className="ou-panel-body">
                <div className="oc-detail-name"><Icon name={focused.folder ? 'folder' : 'file'} /><b>{baseName(focused.path)}</b></div>
                <div className="ou-props">
                  <div className="ou-key">{t('category')}</div><div className="ou-val">{t(`cat.${focused.category}` as Key)}</div>
                  <div className="ou-key">{t('size')}</div><div className="ou-val">{formatSize(focused.size, locale)}</div>
                  <div className="ou-key">{t('files')}</div><div className="ou-val">{formatCount(focused.files, locale)}</div>
                  <div className="ou-key">{t('modified')}</div><div className="ou-val">{formatTime(focused.mtime, locale)}</div>
                  <div className="ou-key">{t('location')}</div><div className="ou-val ou-mono oc-trunc" title={focused.location}><bdi>{focused.location}</bdi></div>
                  {focused.kind && <><div className="ou-key">{t('kind')}</div><div className="ou-val">{t(`kind.${focused.kind}` as Key)}</div></>}
                  <div className="ou-key">{t('preselect')}</div><div className="ou-val">{focused.recommended ? t('yes') : t('no')}</div>
                </div>
                <div className="oc-path ou-mono">{focused.path}</div>
                <p className="oc-explain">{t(`desc.${focused.category}` as Key)}</p>
                {focused.kind === 'app-data' && <div className="ou-inline-msg ou-warn"><Icon name="alert" /><div>{t('kind.app-data.hint')}</div></div>}
                {(focused.links ?? 1) > 1 && <div className="ou-inline-msg"><Icon name="link" /><div>{t('linksHint')}</div></div>}
                {focused.documents > 0 && <div className="ou-inline-msg ou-warn"><Icon name="alert" /><div>{t('confirm.clean.docs', { n: focused.documents })}</div></div>}
                {focused.group !== null && (() => {
                  const g = a.groups.find((x) => x.id === focused.group)!;
                  return (
                    <div className="oc-group">
                      <div className="oc-label">{t('copies')} · {t('sha256')}</div>
                      <div className="ou-mono oc-hash">{g.sha256}</div>
                      <ul>
                        {g.items.map((id) => { const m = byId.get(id); return m && (
                          <li key={id}><label className="ou-check"><input type="checkbox" checked={sel.has(id)} onChange={(e) => toggle(id, e.target.checked)} /><span className="ou-mono" title={m.path}><bdi>{m.path}</bdi></span></label></li>
                        ); })}
                      </ul>
                    </div>
                  );
                })()}
                <div className="oc-detail-actions">
                  {isDesktop() && <button className="ou-btn" onClick={() => api.reveal(focused.path).catch(fail)}><Icon name="folder" />{t('reveal')}</button>}
                  <button className="ou-btn" onClick={() => void copy(focused.path)}><Icon name="copy" />{t('copyPath')}</button>
                </div>
              </div>
            )}
          </aside>
        </>}
      </div>
      <footer className="ou-statusbar">
        {busy === 'analyse'
          ? <span><span className="ou-spinner oc-inline-spin" />{progress ? t('analysing', { phase: progress.phase, n: formatCount(progress.count, locale) }) : t('analyse')}</span>
          : a && view !== 'disk' && <span>{t('analysedIn', { d: formatTime(a.created, locale), ms: formatCount(a.duration_ms, locale) })}</span>}
        {a && view !== 'disk' && <span>{t('skipped', { p: formatCount(a.protected_skipped, locale), u: formatCount(a.unreadable, locale) })}</span>}
        <span className="ou-grow" />
        {a && view !== 'disk' && <span>{t('savings', { size: formatSize(reclaimable, locale) })}</span>}
        {usage && <span className="oc-qstatus" title={usage.path}>{t('qStatus', { size: formatSize(usage.bytes, locale), free: freeText })}</span>}
      </footer>
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
      {cleaning && (
        <dialog className="ou-dialog oc-confirm" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setCleaning(false)} aria-labelledby="clean-title">
          <header id="clean-title">{t('confirm.clean.title')}</header>
          <div className="ou-dialog-body">
            <p>{t('confirm.clean.body', { n: formatCount(info.count, locale), size: formatSize(info.bytes, locale) })}</p>
            <table className="ou-table ou-dense oc-confirm-table">
              <tbody>
                {CATS.filter((c) => info.byCategory[c] > 0).map((c) => <tr key={c}><td>{t(`cat.${c}` as Key)}</td><td className="ou-num">{formatCount(info.byCategory[c], locale)}</td></tr>)}
              </tbody>
            </table>
            {info.documents > 0 && <div className="ou-inline-msg ou-warn"><Icon name="alert" /><div>{t('confirm.clean.docs', { n: info.documents })}</div></div>}
            {info.byCategory.large > 0 && <div className="ou-inline-msg ou-warn"><Icon name="alert" /><div>{t('confirm.clean.large', { n: info.byCategory.large })}</div></div>}
            {appData > 0 && <div className="ou-inline-msg ou-warn"><Icon name="alert" /><div>{t('confirm.clean.appData', { n: appData })}</div></div>}
            <p className="oc-explain">{t('confirm.clean.space')}</p>
            {cap && <p className="oc-explain oc-capline">{t('qAfter', { after: formatSize(cap.after, locale), limit: limitText, free: freeText })}</p>}
            {cap?.overLimit && <div className="ou-inline-msg ou-error oc-over"><Icon name="alert" /><div>{t('qOver', { limit: limitText })}</div></div>}
            {remote.count > 0 && <div className="ou-inline-msg ou-warn oc-net"><Icon name="alert" /><div>{t('netWarn', { n: formatCount(remote.count, locale), kinds: remote.kinds.join(', ') })}<label className="ou-check"><input type="checkbox" checked={netOk} onChange={(e) => setNetOk(e.target.checked)} />{t('netConfirm')}</label></div></div>}
          </div>
          <footer><button className="ou-btn" autoFocus onClick={() => setCleaning(false)}>{t('cancel')}</button><button className="ou-btn ou-primary" disabled={cap?.overLimit === true || (remote.count > 0 && !netOk)} onClick={() => void clean()}>{t('toQuarantine')}</button></footer>
        </dialog>
      )}
      {settings && (
        <dialog className="ou-dialog" ref={(d) => { if (d && !d.open) d.showModal(); }} onClose={() => setSettings(false)} aria-labelledby="set-title">
          <header id="set-title">{t('settings')}</header>
          <div className="ou-dialog-body ou-settings">
            <div className="ou-setting"><div>{t('language')}</div><select className="ou-select" aria-label={t('language')} value={lang} onChange={(e) => setLang(e.target.value as Lang)}><option value="de">Deutsch (Schweiz)</option><option value="en">English</option></select></div>
            <div className="ou-setting"><div>{t('theme')}</div><select className="ou-select" aria-label={t('theme')} value={theme} onChange={(e) => setTheme(e.target.value)}><option value="system">{t('theme.system')}</option><option value="light">{t('theme.light')}</option><option value="dark">{t('theme.dark')}</option></select></div>
            <div className="ou-setting"><div>{t('scale')}</div><select className="ou-select" aria-label={t('scale')} value={scale} onChange={(e) => setScale(Number(e.target.value))}>{[90, 100, 110, 125, 150, 175, 200].map((n) => <option key={n} value={n}>{n} %</option>)}</select></div>
            <div className="ou-setting"><div>{t('dataFolder')}</div><div className="ou-mono oc-datadir" title={status.data_dir}>{status.data_dir}</div></div>
            {capDraft && <>
              <div className="ou-setting"><div>{t('qLimit')}<p>{t('qLimitHint')}</p></div><input className="ou-input oc-amount" inputMode="decimal" aria-label={t('qLimit')} placeholder={t('noLimit')} aria-invalid={limitValue === undefined} value={capDraft.limit} onChange={(e) => setCapDraft({ ...capDraft, limit: e.target.value })} /></div>
              <div className="ou-setting"><div>{t('qMargin')}<p>{t('qMarginHint')}</p></div><input className="ou-input oc-amount" inputMode="numeric" aria-label={t('qMargin')} aria-invalid={marginValue === undefined || marginValue === null} value={capDraft.margin} onChange={(e) => setCapDraft({ ...capDraft, margin: e.target.value })} /></div>
              {capInvalid ? <div className="ou-inline-msg ou-error"><Icon name="alert" /><div>{t('qInvalid')}</div></div> : <p className="oc-note">{t('qRule')}</p>}
            </>}
          </div>
          <footer><button className="ou-btn" onClick={() => setSettings(false)}>{t('cancel')}</button><button className="ou-btn ou-primary" autoFocus disabled={capInvalid} onClick={() => void saveSettings()}>OK</button></footer>
        </dialog>
      )}
    </div>
  );
}
