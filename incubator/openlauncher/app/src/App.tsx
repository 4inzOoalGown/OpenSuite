import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, parseError, STORES, type Game, type GameDetail, type Info, type Library, type Period, type Plan, type StoreId, type StoreReport } from './api';
import { EntryDialog, ExportDialog, ImportDialog, LaunchDialog, SettingsDialog, type Notify } from './dialogs';
import { initialLang, translate, translateError, type Key, type Lang, type Tr } from './i18n';
import {
  filterGames, fmtBytes, fmtCount, fmtDate, fmtDay, fmtDuration, fmtTime, isEditable, nextSort, shownSize, sortGames,
  type Locale, type Sort, type SortKey, type View,
} from './model';
import { ChartIcon, initialPeriod, PeriodButtons, StatsView } from './stats';
import { Confirm, Icon, Toasts, useSplitter, type ConfirmSpec, type Toast } from './ui';

type Menu = { x: number; y: number; g: Game } | null;
type Dlg =
  | { k: 'entry'; g: Game | null }
  | { k: 'launch'; g: Game; plan: Plan }
  | { k: 'export' } | { k: 'import' } | { k: 'settings'; store?: StoreId }
  | null;

function applyTheme(theme: string) {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

function Brand() {
  return (
    <div className="ol-brand">
      <svg viewBox="0 0 18 18" aria-hidden="true"><rect x="1.5" y="1.5" width="15" height="15" rx="3" fill="var(--ou-accent)" /><rect x="4.2" y="4.6" width="9.6" height="6.8" rx="1" fill="none" stroke="var(--ou-accent-text)" strokeWidth="1.2" /><path d="M7.9 6.3v3.4l2.9-1.7z" fill="var(--ou-accent-text)" /><path d="M6 13.4h6" stroke="var(--ou-accent-text)" strokeWidth="1.2" strokeLinecap="round" /></svg>
      OpenLauncher
    </div>
  );
}

function StoreBadge({ s, t }: { s: StoreId; t: Tr }) {
  return <span className={`ou-badge ol-s-${s}`}>{t(`store.${s}` as Key)}</span>;
}

function SortTh({ k, sort, setSort, children, num, className }: { k: SortKey; sort: Sort; setSort: (s: Sort) => void; children: React.ReactNode; num?: boolean; className?: string }) {
  return (
    <th className={[num ? 'ou-num' : '', className ?? ''].join(' ').trim() || undefined} aria-sort={sort.key === k ? (sort.dir === 1 ? 'ascending' : 'descending') : 'none'} onClick={() => setSort(nextSort(sort, k))}>{children}</th>
  );
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState(() => localStorage.getItem('openlauncher.theme') ?? 'system');
  const t = useCallback<Tr>((k, v) => translate(lang, k, v), [lang]);
  const locale: Locale = lang === 'de' ? 'de-CH' : 'en-GB';
  const tErr = useCallback((e: unknown) => translateError(lang, parseError(e), locale), [lang, locale]);

  const [lib, setLib] = useState<Library | null>(null);
  const [info, setInfo] = useState<Info | null>(null);
  const [scanning, setScanning] = useState(false);
  const [view, setView] = useState<View>('all');
  const [period, setPeriod] = useState<Period>(initialPeriod);
  const [q, setQ] = useState('');
  const [storeFilter, setStoreFilter] = useState<StoreId | ''>('');
  const [tagFilter, setTagFilter] = useState('');
  const [sort, setSort] = useState<Sort>({ key: 'name', dir: 1 });
  const [sel, setSel] = useState<string | null>(null);
  const [selStore, setSelStore] = useState<StoreId | null>(null);
  const [detail, setDetail] = useState<GameDetail | null>(null);
  const [sizing, setSizing] = useState<string | null>(null);
  const [tagInput, setTagInput] = useState('');
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [confirm, setConfirm] = useState<ConfirmSpec | null>(null);
  const [menu, setMenu] = useState<Menu>(null);
  const [dlg, setDlg] = useState<Dlg>(null);
  const [sideW, sideHandle] = useSplitter(210, 170, 360, 'before', 'openlauncher.sideWidth');
  const [detW, detHandle] = useSplitter(Math.round(Math.min(520, Math.max(380, window.innerWidth * 0.28))), 300, 900, 'after', 'openlauncher.detailsWidth');
  const searchRef = useRef<HTMLInputElement>(null);
  const tableRef = useRef<HTMLDivElement>(null);
  const reveal = useRef<string | null>(null);

  const toast = useCallback<Notify>((kind, title, text) => {
    const id = Date.now() + Math.random();
    setToasts((l) => [...l.slice(-2), { id, kind, title, text }]);
    setTimeout(() => setToasts((l) => l.filter((y) => y.id !== id)), kind === 'error' ? 9000 : 5000);
  }, []);
  const fail = useCallback((e: unknown) => toast('error', t('failed'), tErr(e)), [t, tErr, toast]);

  const load = useCallback(async () => {
    setScanning(true);
    try { setLib(await api.library()); } catch (e) { fail(e); } finally { setScanning(false); }
  }, [fail]);

  const loadDetail = useCallback(async (key: string | null) => {
    if (!key) { setDetail(null); return; }
    try { setDetail(await api.game(key)); } catch (e) { setDetail(null); fail(e); }
  }, [fail]);

  useEffect(() => { void load(); api.info().then(setInfo, fail); }, []);
  useEffect(() => { void loadDetail(sel); setTagInput(''); }, [sel]);
  useEffect(() => { applyTheme(theme); localStorage.setItem('openlauncher.theme', theme); }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; localStorage.setItem('openlauncher.lang', lang); }, [lang]);

  useEffect(() => { localStorage.setItem('openlauncher.statsPeriod', period); }, [period]);

  const runningKeys = useMemo(() => (lib?.running ?? []).map((r) => r.session).join(','), [lib?.running]);
  useEffect(() => {
    if (!runningKeys) return;
    const h = setInterval(async () => {
      try {
        const r = await api.running();
        if (r.map((x) => x.session).join(',') !== runningKeys) { await load(); if (sel) await loadDetail(sel); }
      } catch { /* next tick */ }
    }, 2000);
    return () => clearInterval(h);
  }, [runningKeys, load, loadDetail, sel]);

  const inList = view !== 'stores' && view !== 'stats';
  const games = lib?.games ?? [];
  const shown = useMemo(() => {
    const f = filterGames(games, { q, view, store: storeFilter, tag: tagFilter });
    if (view === 'recent') return [...f].sort((a, b) => (b.last_played ?? 0) - (a.last_played ?? 0));
    return sortGames(f, sort);
  }, [games, q, view, storeFilter, tagFilter, sort]);
  const game = detail?.game ?? null;
  const selected = games.find((g) => g.key === sel) ?? null;
  const report = (s: StoreId) => lib?.stores.find((r) => r.store === s);
  const reloadAll = useCallback(async (key = sel) => { await load(); await loadDetail(key); }, [load, loadDetail, sel]);

  const startLaunch = useCallback(async (g: Game) => {
    try {
      const p = await api.plan(g.key);
      if (p.plan.kind === 'none') { toast('warn', t('notLaunchable', { n: g.name }), t(`reason.${p.plan.reason}` as Key)); return; }
      if (!p.confirmed) { setDlg({ k: 'launch', g, plan: p.plan }); return; }
      await doLaunch(g, p.plan, false);
    } catch (e) { fail(e); }
  }, [fail, t, toast]);

  const doLaunch = async (g: Game, plan: Plan, confirm: boolean) => {
    try {
      const r = await api.launch(g.key, plan.fingerprint, confirm);
      setDlg(null);
      toast('ok', t('launched', { n: g.name }), r.tracked ? t('launchedTracked') : t('launchedStore'));
      await reloadAll(g.key);
    } catch (e) {
      const err = parseError(e);
      if (err.code === 'plan_changed') { setDlg(null); toast('warn', t('failed'), tErr(err)); await reloadAll(g.key); return; }
      fail(err);
    }
  };

  const toggleFav = async (g: Game) => {
    try { await api.setFavourite(g.key, !g.favourite); await reloadAll(); } catch (e) { fail(e); }
  };
  const computeSize = async (g: Game) => {
    setSizing(g.key);
    try {
      const r = await api.computeSize(g.key);
      toast('ok', t('sizeDone', { n: g.name }), t('sizeDetail', { s: fmtBytes(r.size.bytes, locale), f: fmtCount(r.size.files, locale) }));
      await reloadAll();
    } catch (e) { fail(e); } finally { setSizing(null); }
  };
  const saveTags = async (g: Game, tags: string[]) => {
    try { await api.setTags(g.key, tags); await reloadAll(); } catch (e) { fail(e); }
  };
  const remove = (g: Game) => setConfirm({
    title: t('removeTitle', { n: g.name }), body: t('removeBody'), action: t('remove'), danger: true,
    run: () => void api.deleteEntry(g.key).then(() => { toast('ok', t('removed', { n: g.name })); setSel(null); return load(); }, fail),
  });
  const copyCommand = async (g: Game) => {
    try {
      const p = await api.plan(g.key);
      await navigator.clipboard.writeText(p.plan.display);
      toast('ok', t('copied'), p.plan.display);
    } catch (e) { fail(e); }
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && menu) { setMenu(null); return; }
      if (document.querySelector('dialog[open]')) return;
      const mod = e.ctrlKey || e.metaKey;
      if ((mod && e.key.toLowerCase() === 'f') || (e.key === '/' && !isEditable(document.activeElement))) {
        e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); return;
      }
      if (mod && e.key.toLowerCase() === 'n') { e.preventDefault(); setDlg({ k: 'entry', g: null }); return; }
      if (e.key === 'F5' || (mod && e.key.toLowerCase() === 'r')) { e.preventDefault(); void reloadAll(); return; }
      if (isEditable(document.activeElement)) return;
      if (!inList || !selected) return;
      if (mod && e.key.toLowerCase() === 'd') { e.preventDefault(); void toggleFav(selected); return; }
      if (e.key === 'F2' && selected.store === 'manual') { e.preventDefault(); setDlg({ k: 'entry', g: selected }); return; }
      if (e.key === 'Delete' && selected.store === 'manual') { e.preventDefault(); remove(selected); }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [selected, view, menu, reloadAll]);

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    window.addEventListener('click', close);
    window.addEventListener('blur', close);
    return () => { window.removeEventListener('click', close); window.removeEventListener('blur', close); };
  }, [menu]);

  const onTableKey = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && selected) { e.preventDefault(); void startLaunch(selected); return; }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    e.preventDefault();
    const i = shown.findIndex((g) => g.key === sel);
    const n = e.key === 'Home' ? 0 : e.key === 'End' ? shown.length - 1 : Math.max(0, Math.min(shown.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
    if (shown[n]) {
      setSel(shown[n].key);
      tableRef.current?.querySelector(`tr[data-key="${CSS.escape(shown[n].key)}"]`)?.scrollIntoView({ block: 'nearest' });
    }
  };

  const openGame = (key: string) => {
    setQ(''); setStoreFilter(''); setTagFilter(''); setView('all'); setSel(key);
    reveal.current = key;
  };
  useEffect(() => {
    if (!inList || !reveal.current) return;
    tableRef.current?.querySelector(`tr[data-key="${CSS.escape(reveal.current)}"]`)?.scrollIntoView({ block: 'nearest' });
    tableRef.current?.focus();
    reveal.current = null;
  }, [inList, sel]);

  const go = (v: View) => { setView(v); setMenu(null); if (v === 'stores' && !selStore) setSelStore('steam'); };
  const count = (v: View) => filterGames(games, { q: '', view: v, store: '', tag: '' }).length;
  const found = lib?.stores.filter((s) => s.found).length ?? 0;

  const viewTitle = view === 'all' ? t('view.all') : view === 'favourites' ? t('view.favourites') : view === 'recent' ? t('view.recent') : view === 'manual' ? t('view.manual')
    : view === 'stores' ? t('view.stores') : view === 'stats' ? t('view.stats') : view.startsWith('store:') ? t(`store.${view.slice(6)}` as Key) : t('tagView', { t: view.slice(4) });

  const emptyText = () => {
    if (q || storeFilter || tagFilter) return t('noMatch');
    if (view === 'favourites') return t('empty.favourites');
    if (view === 'recent') return t('empty.recent');
    if (view === 'manual') return t('empty.manual');
    if (view.startsWith('store:')) return report(view.slice(6) as StoreId)?.found ? t('empty.storeFound') : t('empty.storeMissing');
    return t('empty.all');
  };

  const gameTable = (
    <table className="ou-table ol-games">
      <colgroup><col className="ol-c-fav" /><col /><col className="ol-c-store" /><col className="ol-c-size" /><col className="ol-c-last" /><col className="ol-c-play" /><col className="ol-c-tags" /></colgroup>
      <thead><tr>
        <th aria-label={t('col.favourite')}><Icon name="star" /></th>
        <SortTh k="name" sort={sort} setSort={setSort}>{t('col.name')}</SortTh>
        <SortTh k="store" sort={sort} setSort={setSort}>{t('col.store')}</SortTh>
        <SortTh k="size" sort={sort} setSort={setSort} num>{t('col.size')}</SortTh>
        <SortTh k="last_played" sort={sort} setSort={setSort}>{t('col.lastPlayed')}</SortTh>
        <SortTh k="play_ms" sort={sort} setSort={setSort} num>{t('col.playTime')}</SortTh>
        <th>{t('col.tags')}</th>
      </tr></thead>
      <tbody>
        {shown.map((g) => {
          const sz = shownSize(g);
          return (
            <tr key={g.key} data-key={g.key} aria-selected={g.key === sel} onClick={() => setSel(g.key)} onDoubleClick={() => void startLaunch(g)}
              onContextMenu={(e) => { e.preventDefault(); setSel(g.key); setMenu({ x: e.clientX, y: e.clientY, g }); }}>
              <td className="ol-fav-cell">
                <button className={`ol-fav${g.favourite ? ' ol-on' : ''}`} aria-pressed={g.favourite} aria-label={t(g.favourite ? 'unfavourite' : 'favourite')} title={t(g.favourite ? 'unfavourite' : 'favourite')}
                  onClick={(e) => { e.stopPropagation(); void toggleFav(g); }}><Icon name="star" /></button>
              </td>
              <td title={g.name}>
                {g.running && <span className="ou-dot ou-ok ol-run" title={t('running')} />}
                {g.name}
                {g.issues.includes('not_fully_installed') && <span className="ou-badge ou-warn ol-inline-badge">{t('issue.not_fully_installed')}</span>}
                {g.launch.kind === 'none' && <span className="ou-badge ol-inline-badge" title={t(`reason.${g.launch.reason}` as Key)}>{t('noLaunch')}</span>}
              </td>
              <td><StoreBadge s={g.store} t={t} />{g.added_by_user && <span className="ou-badge ol-own" title={t('steamAddedHint')}>{t('steamOwn')}</span>}</td>
              <td className="ou-num" title={sz ? t(sz.source === 'computed' ? 'sizeComputedHint' : 'sizeReportedHint') : t('sizeUnknown')}>{sz ? <>{fmtBytes(sz.bytes, locale)}{sz.source === 'reported' && <span className="ol-mark">*</span>}</> : '–'}</td>
              <td title={g.last_played ? fmtDate(g.last_played, locale) : undefined}>{g.last_played ? <><span className="ol-time-full">{fmtDate(g.last_played, locale)}</span><span className="ol-time-short">{fmtDay(g.last_played, locale)}</span></> : <span className="ol-muted">{t('never')}</span>}</td>
              <td className="ou-num">{g.tracked_sessions ? fmtDuration(g.play_ms) : '–'}</td>
              <td className="ol-tags-cell" title={g.tags.join(', ')}>{g.tags.map((x) => <span key={x} className="ol-tag">{x}</span>)}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );

  const storesTable = (
    <table className="ou-table ol-stores">
      <colgroup><col className="ol-c-store2" /><col className="ol-c-status" /><col className="ol-c-n" /><col /><col className="ol-c-n" /></colgroup>
      <thead><tr><th>{t('col.store')}</th><th>{t('col.status')}</th><th className="ou-num">{t('col.games')}</th><th>{t('col.searched')}</th><th className="ou-num">{t('col.problems')}</th></tr></thead>
      <tbody>
        {(lib?.stores ?? []).map((r) => (
          <tr key={r.store} data-store={r.store} aria-selected={r.store === selStore} onClick={() => setSelStore(r.store)}>
            <td><StoreBadge s={r.store} t={t} /></td>
            <td>{r.found ? <span className="ol-found"><span className="ou-dot ou-ok" />{t('found')}</span> : <span className="ol-muted">{t('notFound')}</span>}</td>
            <td className="ou-num">{r.found ? fmtCount(r.games, locale) : '–'}</td>
            <td className="ol-paths" title={r.searched.map((s) => s.path).join('\n')}>{r.searched.length ? t('searchedN', { n: r.searched.length, f: r.searched.filter((s) => s.found).length }) : t(`note.${r.note ?? 'none'}` as Key)}</td>
            <td className={`ou-num${r.problems.length ? ' ol-warn' : ''}`}>{fmtCount(r.problems.length, locale)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );

  const head = (
    <div className="ol-head">
      <div className="ol-head-text">
        <b>{viewTitle}</b>
        <span>{view === 'stores' ? t('storesSub', { f: found, n: lib?.stores.length ?? 5 }) : view === 'stats' ? t('statsScope') : t('countOf', { n: fmtCount(shown.length, locale) })}</span>
      </div>
      {inList && (
        <>
          <select className="ou-select" aria-label={t('filterStore')} value={storeFilter} onChange={(e) => setStoreFilter(e.target.value as StoreId | '')}>
            <option value="">{t('allStores')}</option>
            {[...STORES, 'manual' as const].map((s) => <option key={s} value={s}>{t(`store.${s}` as Key)}</option>)}
          </select>
          <select className="ou-select" aria-label={t('filterTag')} value={tagFilter} onChange={(e) => setTagFilter(e.target.value)}>
            <option value="">{t('allTags')}</option>
            {(lib?.tags ?? []).map((x) => <option key={x.name} value={x.name}>{x.name} ({x.count})</option>)}
          </select>
        </>
      )}
      {view === 'stats' && <PeriodButtons t={t} period={period} setPeriod={setPeriod} />}
      {view === 'stores' && <button className="ou-btn" onClick={() => setDlg({ k: 'settings', store: selStore ?? undefined })}><Icon name="folder" />{t('storeFolders')}</button>}
    </div>
  );

  let main: React.ReactNode;
  if (view === 'stores') {
    main = <div className="ou-panel-body ol-tablewrap" tabIndex={0} aria-label={t('view.stores')}>{storesTable}</div>;
  } else if (view === 'stats') {
    main = <div className="ou-panel-body ol-tablewrap"><StatsView t={t} locale={locale} period={period} lib={lib} onError={fail} openGame={openGame} /></div>;
  } else {
    main = (
      <div className="ou-panel-body ol-tablewrap" ref={tableRef} tabIndex={0} onKeyDown={onTableKey} aria-label={viewTitle}>
        {!lib ? (scanning ? <div className="ou-empty"><span className="ou-spinner" /><b>{t('scanning')}</b></div> : null) : !shown.length ? (
          <div className="ou-empty">
            <Icon name={view === 'favourites' ? 'star' : 'apps'} />
            <b>{emptyText()}</b>
            {view === 'all' && !q && !storeFilter && !tagFilter && <span>{t('emptyAllHint')}</span>}
            {(view === 'all' || view === 'manual') && !q && !storeFilter && !tagFilter && (
              <div className="ol-empty-actions">
                <button className="ou-btn ou-primary" onClick={() => setDlg({ k: 'entry', g: null })}><Icon name="plus" />{t('addGame')}</button>
                <button className="ou-btn" onClick={() => go('stores')}><Icon name="search" />{t('showStores')}</button>
              </div>
            )}
          </div>
        ) : gameTable}
      </div>
    );
  }

  const storeDetails = (r: StoreReport) => (
    <div className="ol-details-body">
      <div className="ol-dhead"><StoreBadge s={r.store} t={t} /><span>{r.found ? t('storeFoundN', { n: r.games }) : t('notFound')}</span></div>
      <p className="ol-side-note">{t(`storeHelp.${r.store}` as Key)}</p>
      {r.note && <p className="ou-inline-msg ou-info">{t(`note.${r.note}` as Key)}</p>}
      <h4>{t('searchedPaths')}</h4>
      {r.searched.length ? (
        <ul className="ol-searched">
          {r.searched.map((s) => (
            <li key={s.path} className={s.found ? 'ol-ok' : ''}>
              <span className={`ou-dot ${s.found ? 'ou-ok' : ''}`} />
              <span className="ou-mono">{s.path}</span>
              <span className="ol-muted">{s.found ? t('found') : t('missing')}{s.extra ? ` · ${t('addedByYou')}` : ''}</span>
            </li>
          ))}
        </ul>
      ) : <p className="ol-side-note">{t('noSearch')}</p>}
      {r.problems.length > 0 && (
        <>
          <h4>{t('problems')}</h4>
          <ul className="ol-problems">{r.problems.map((p, i) => <li key={i}><span className="ou-mono">{p.path}</span><span>{p.message}</span></li>)}</ul>
        </>
      )}
      {r.skipped.length > 0 && (
        <>
          <h4>{t('skipped')}</h4>
          <ul className="ol-problems ol-skipped">{r.skipped.map((s, i) => <li key={i}><span className="ou-mono">{s.path}</span><span>{t(`skipped.${s.reason}` as Key, { n: s.count })}</span></li>)}</ul>
        </>
      )}
      <div className="ol-actions"><button className="ou-btn" onClick={() => setDlg({ k: 'settings', store: r.store })}><Icon name="folder" />{t('addFolder')}</button></div>
    </div>
  );

  let details: React.ReactNode = <p className="ol-side-note ol-pad">{t('selectGame')}</p>;
  if (view === 'stores') {
    const r = selStore ? report(selStore) : undefined;
    details = r ? storeDetails(r) : <p className="ol-side-note ol-pad">{t('selectStore')}</p>;
  } else if (view === 'stats') {
    details = (
      <div className="ol-details-body">
        <div className="ol-dhead"><b>{t('statsHelpTitle')}</b></div>
        {(['statsHelp1', 'statsHelp2', 'statsHelp3', 'statsHelp4'] as const).map((k) => <p key={k} className="ol-side-note">{t(k)}</p>)}
      </div>
    );
  } else if (game && detail && game.key === sel) {
    const plan = detail.plan;
    const sz = game.size;
    details = (
      <div className="ol-details-body">
        <div className="ol-dhead">
          <b title={game.name}>{game.name}</b>
          <StoreBadge s={game.store} t={t} />
          {game.added_by_user && <span className="ou-badge" title={t('steamAddedHint')}>{t('steamAdded')}</span>}
          {game.running && <span className="ou-badge ou-ok">{t('running')}</span>}
        </div>
        <div className="ol-actions" role="toolbar" aria-label={t('actions')}>
          <button className="ou-btn ou-primary ol-launch" disabled={plan.kind === 'none' || (game.running && plan.tracked)} title={plan.kind === 'none' ? t(`reason.${plan.reason}` as Key) : `${t('launch')} (Enter)`} onClick={() => void startLaunch(game)}><Icon name="play" />{t('launch')}</button>
          <button className={`ou-btn${game.favourite ? ' ol-fav-on' : ''}`} aria-pressed={game.favourite} title="Ctrl+D" onClick={() => void toggleFav(game)}><Icon name="star" />{t(game.favourite ? 'unfavourite' : 'favourite')}</button>
          {game.store === 'manual' && <button className="ou-btn" title="F2" onClick={() => setDlg({ k: 'entry', g: game })}><Icon name="pencil" />{t('edit')}</button>}
          {game.store === 'manual' && <button className="ou-btn ou-danger" onClick={() => remove(game)}><Icon name="trash" />{t('remove')}</button>}
        </div>
        {plan.kind === 'none' && <p className="ou-inline-msg ou-warn">{t(`reason.${plan.reason}` as Key)}</p>}
        <h4>{t('launchCommand')}</h4>
        {plan.kind !== 'none' && (
          <div className="ol-command">
            <code className="ou-mono" data-testid="command">{plan.display}</code>
            {plan.cwd && <span>{t('inFolder', { p: plan.cwd })}</span>}
            <span className="ol-muted">{plan.kind === 'url' ? t('viaStore') : plan.tracked ? t('trackedNote') : t('untrackedShortcut')}</span>
            {game.added_by_user && <span className="ol-muted">{t('steamAddedNote')}</span>}
            {plan.kind === 'exec' && <span className={detail.confirmed ? 'ol-muted' : 'ol-warn'}>{detail.confirmed ? t('confirmedNote') : t('confirmNote')}</span>}
            {plan.warnings.map((w) => <span key={w} className="ol-warn">{t(`warn.${w}` as Key)}</span>)}
          </div>
        )}
        <div className="ou-props ol-props">
          <span className="ou-key">{t('field.store')}</span><span className="ou-val">{t(`store.${game.store}` as Key)}{game.runner ? ` · ${game.runner}` : ''}</span>
          <span className="ou-key">{t('field.id')}</span><span className="ou-val ou-mono">{game.id}</span>
          <span className="ou-key">{t('field.installDir')}</span><span className="ou-val ou-mono">{game.install_dir ?? <span className="ol-muted">{t('unknownDir')}</span>}</span>
          <span className="ou-key">{t('field.size')}</span>
          <span className="ou-val ol-size">
            {sz ? <span className="ol-size-v"><span>{fmtBytes(sz.bytes, locale)}</span><span className="ol-muted">{t('sizeAt', { n: fmtCount(sz.files, locale), d: fmtDate(sz.at, locale) })}</span></span> : <span className="ol-muted">{t('notComputed')}</span>}
            <button className="ou-btn ol-small" disabled={!game.install_dir || sizing === game.key} onClick={() => void computeSize(game)}>{sizing === game.key ? <span className="ou-spinner" /> : null}{t('compute')}</button>
          </span>
          {sz && sz.skipped > 0 && <><span className="ou-key" /><span className="ou-val ol-warn">{t('sizeSkipped', { n: sz.skipped })}</span></>}
          <span className="ou-key">{t('field.reported')}</span><span className="ou-val">{game.reported_size != null ? fmtBytes(game.reported_size, locale) : <span className="ol-muted">{t('notReported')}</span>}</span>
          <span className="ou-key">{t('field.lastPlayed')}</span><span className="ou-val">{game.last_played ? fmtDate(game.last_played, locale) : <span className="ol-muted">{t('neverHere')}</span>}</span>
          <span className="ou-key">{t('field.playTime')}</span><span className="ou-val">{game.tracked_sessions ? `${t('playTimeN', { d: fmtDuration(game.play_ms), n: game.tracked_sessions })}${game.partial_sessions ? ` · ${t('partialN', { n: game.partial_sessions })}` : ''}` : <span className="ol-muted">{plan.tracked ? t('noTracked') : t('notTrackable')}</span>}</span>
          {game.version && <><span className="ou-key">{t('field.version')}</span><span className="ou-val">{game.version}</span></>}
          {game.platform && <><span className="ou-key">{t('field.platform')}</span><span className="ou-val">{game.platform}</span></>}
          {game.source && <><span className="ou-key">{t('field.source')}</span><span className="ou-val ou-mono">{game.source}</span></>}
          {game.issues.length > 0 && <><span className="ou-key">{t('field.notes')}</span><span className="ou-val ol-issue">{game.issues.map((i) => t(`issue.${i}` as Key)).join(' · ')}</span></>}
        </div>
        <h4>{t('col.tags')}</h4>
        <div className="ol-tagedit">
          {game.tags.map((x) => (
            <span key={x} className="ol-tag ol-tag-x">{x}<button aria-label={t('removeTag', { t: x })} onClick={() => void saveTags(game, game.tags.filter((y) => y !== x))}><Icon name="x" /></button></span>
          ))}
          <input className="ou-input" aria-label={t('addTag')} placeholder={t('addTag')} value={tagInput} list="ol-taglist" onChange={(e) => setTagInput(e.target.value)}
            onKeyDown={(e) => { if (e.key === 'Enter' && tagInput.trim()) { e.preventDefault(); void saveTags(game, [...game.tags, tagInput.trim()]); setTagInput(''); } }} />
          <datalist id="ol-taglist">{(lib?.tags ?? []).map((x) => <option key={x.name} value={x.name} />)}</datalist>
        </div>
        <h4>{t('sessions')}</h4>
        {detail.sessions.length ? (
          <>
          <table className="ou-table ou-dense ol-sessions">
            <thead><tr><th>{t('col.started')}</th><th className="ou-num">{t('col.duration')}</th><th className="ou-num">{t('col.exit')}</th></tr></thead>
            <tbody>{detail.sessions.slice(0, 20).map((s) => (
              <tr key={s.session} title={s.end_reason ? `${t(`end.${s.end_reason}`)}: ${t(`endHelp.${s.end_reason}`)}` : s.command}>
                <td>{fmtDate(s.start, locale)}</td>
                <td className="ou-num">{s.duration_ms != null ? <span className={s.end_reason ? 'ol-end' : undefined} data-end={s.end_reason ?? undefined}>{s.end_reason ? '≥ ' : ''}{fmtDuration(s.duration_ms)}</span> : s.tracked ? (game.running && !s.end ? t('stillRunning') : t('noEnd')) : t('notTracked')}</td>
                <td className="ou-num">{s.exit ?? '–'}</td>
              </tr>
            ))}</tbody>
          </table>
          {detail.sessions.slice(0, 20).some((s) => s.end_reason) && (
            <p className="ol-side-note ol-end-legend">{t('endLegend')} {(['estimated', 'launcher_closed'] as const).map((r) => [r, detail.sessions.slice(0, 20).filter((s) => s.end_reason === r).length] as const).filter(([, n]) => n > 0).map(([r, n]) => `${t(`end.${r}`)}: ${n}`).join(' · ')}</p>
          )}
          </>
        ) : <p className="ol-side-note">{t('noSessions')}</p>}
      </div>
    );
  }

  const nav: { v: View; icon: string }[] = [
    { v: 'all', icon: 'apps' }, { v: 'favourites', icon: 'star' }, { v: 'recent', icon: 'clock' }, { v: 'manual', icon: 'file' },
  ];
  const running = lib?.running ?? [];

  return (
    <div className="ou-app ol-app">
      <div className="ou-toolbar ol-toolbar" role="toolbar" aria-label="OpenLauncher">
        <Brand />
        <span className="ou-sep" />
        <div className="ou-search ol-search">
          <Icon name="search" />
          <input ref={searchRef} className="ou-input" type="search" aria-label={t('search')} placeholder={t('searchPlaceholder')} value={q} spellCheck={false}
            onChange={(e) => { setQ(e.target.value); if (!inList) setView('all'); }} onKeyDown={(e) => { if (e.key === 'Escape') setQ(''); if (e.key === 'Enter' && shown[0]) { setSel(shown[0].key); tableRef.current?.focus(); } }} />
          <kbd>Ctrl F</kbd>
        </div>
        <span className="ou-sep" />
        <button className="ou-btn ou-primary" disabled={!game || detail?.plan.kind === 'none' || !inList} title={`${t('launch')} (Enter)`} onClick={() => game && void startLaunch(game)}><Icon name="play" /><span>{t('launch')}</span></button>
        <button className="ou-btn" title={`${t('addGame')} (Ctrl+N)`} aria-label={t('addGame')} onClick={() => setDlg({ k: 'entry', g: null })}><Icon name="plus" /><span>{t('addGame')}</span></button>
        <button className="ou-btn" title={`${t('rescan')} (F5)`} aria-label={t('rescan')} disabled={scanning} onClick={() => void reloadAll()}><Icon name="refresh" /><span>{t('rescan')}</span></button>
        <span className="ou-grow" />
        <button className="ou-btn" title={t('import')} aria-label={t('import')} onClick={() => setDlg({ k: 'import' })}><Icon name="download" /><span>{t('import')}</span></button>
        <button className="ou-btn" title={t('export')} aria-label={t('export')} onClick={() => setDlg({ k: 'export' })}><Icon name="open" /><span>{t('export')}</span></button>
        <button className="ou-icon-btn" aria-label={t('settings')} title={t('settings')} onClick={() => setDlg({ k: 'settings' })}><Icon name="gear" /></button>
      </div>
      <div className="ou-workspace">
        <aside className="ou-panel ou-side" style={{ flex: `0 0 ${sideW}px` }}>
          <div className="ou-panel-body">
            <nav className="ou-nav" aria-label={t('navigation')}>
              <h4>{t('nav.library')}</h4>
              {nav.map((n) => (
                <button key={n.v} aria-current={view === n.v ? 'page' : undefined} onClick={() => go(n.v)}>
                  <Icon name={n.icon} /><span className="ou-trunc">{t(`view.${n.v}` as Key)}</span>
                  {lib && <span className="ou-count">{fmtCount(count(n.v), locale)}</span>}
                </button>
              ))}
              <button aria-current={view === 'stats' ? 'page' : undefined} onClick={() => go('stats')}><ChartIcon /><span className="ou-trunc">{t('view.stats')}</span></button>
              <h4>{t('nav.stores')}</h4>
              {STORES.map((s) => {
                const r = report(s);
                return (
                  <button key={s} className={r && !r.found ? 'ol-nav-missing' : undefined} aria-current={view === `store:${s}` ? 'page' : undefined} onClick={() => go(`store:${s}`)} title={r && !r.found ? t('notFound') : undefined}>
                    <span className={`ol-sdot ol-s-${s}`} /><span className="ou-trunc">{t(`store.${s}` as Key)}</span>
                    {r && <span className="ou-count">{r.found ? fmtCount(r.games, locale) : '–'}</span>}
                  </button>
                );
              })}
              <button aria-current={view === 'stores' ? 'page' : undefined} onClick={() => go('stores')}>
                <Icon name="search" /><span className="ou-trunc">{t('view.stores')}</span>
                {lib && <span className="ou-count">{found}/{lib.stores.length}</span>}
              </button>
              {(lib?.tags.length ?? 0) > 0 && <h4>{t('nav.tags')}</h4>}
              {(lib?.tags ?? []).map((x) => (
                <button key={x.name} className="ol-tagnav" aria-current={view === `tag:${x.name}` ? 'page' : undefined} onClick={() => go(`tag:${x.name}`)}>
                  <span className="ou-trunc">{x.name}</span><span className="ou-count">{fmtCount(x.count, locale)}</span>
                </button>
              ))}
            </nav>
          </div>
        </aside>
        <div {...sideHandle} aria-label={t('resizeNav')} />
        <main className="ou-panel ol-main">
          {head}
          {main}
          {inList && shown.some((g) => !g.size && g.reported_size != null) && <p className="ol-note">{t('reportedNote')}</p>}
          <Toasts items={toasts} dismiss={(id) => setToasts((l) => l.filter((x) => x.id !== id))} closeLabel={t('close')} />
        </main>
        <div {...detHandle} aria-label={t('resizeDetails')} />
        <aside className="ou-panel ol-details" style={{ flex: `0 0 ${detW}px` }} aria-label={t('details')}>
          <div className="ou-panel-head">{t('details')}</div>
          <div className="ou-panel-body ol-details-scroll">{details}</div>
        </aside>
      </div>
      <footer className="ou-statusbar">
        <span className="ol-sb-item">{lib ? t('sbGames', { n: fmtCount(games.length, locale) }) : t('scanning')}</span>
        {lib && <span className="ol-sb-item">{t('sbStores', { f: found, n: lib.stores.length })}</span>}
        {running.length > 0 && <span className="ol-sb-item ol-sb-run"><span className="ou-dot ou-ok" />{t('sbRunning', { n: running.map((r) => `${r.name} (${fmtTime(r.started, locale)})`).join(', ') })}</span>}
        {lib && lib.bad_log_lines > 0 && <span className="ol-sb-item ol-warn">{t('sbBadLog', { n: lib.bad_log_lines })}</span>}
        <span className="ou-grow" />
        {info?.scan_root && <span className="ol-sb-item ol-warn" title={info.scan_root}>{t('sbScanRoot')}</span>}
        <span className="ol-sb-path" title={info?.library_file ?? ''}>{info ? t('sbData', { p: info.data }) : ''}</span>
        {lib && <span className="ol-sb-item">{t('sbScanned', { d: fmtTime(lib.scanned_at, locale) })}</span>}
      </footer>
      {menu && (
        <div className="ou-menu ol-menu" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 250), top: Math.min(menu.y, window.innerHeight - 260) }} onClick={(e) => e.stopPropagation()}>
          <button role="menuitem" disabled={menu.g.launch.kind === 'none'} onClick={() => { setMenu(null); void startLaunch(menu.g); }}>{t('launch')}<kbd>Enter</kbd></button>
          <button role="menuitem" onClick={() => { setMenu(null); void toggleFav(menu.g); }}>{t(menu.g.favourite ? 'unfavourite' : 'favourite')}<kbd>Ctrl+D</kbd></button>
          <button role="menuitem" disabled={!menu.g.install_dir} onClick={() => { setMenu(null); void computeSize(menu.g); }}>{t('computeSize')}</button>
          <button role="menuitem" disabled={menu.g.launch.kind === 'none'} onClick={() => { setMenu(null); void copyCommand(menu.g); }}>{t('copyCommand')}</button>
          {menu.g.store === 'manual' && <hr />}
          {menu.g.store === 'manual' && <button role="menuitem" onClick={() => { setMenu(null); setDlg({ k: 'entry', g: menu.g }); }}>{t('edit')}…<kbd>F2</kbd></button>}
          {menu.g.store === 'manual' && <button role="menuitem" onClick={() => { setMenu(null); remove(menu.g); }}>{t('remove')}…<kbd>Del</kbd></button>}
        </div>
      )}
      {dlg?.k === 'entry' && (
        <EntryDialog t={t} tErr={tErr} game={dlg.g} tags={(lib?.tags ?? []).map((x) => x.name)} onClose={() => setDlg(null)}
          onSaved={(key, name) => { setDlg(null); toast('ok', t('saved', { n: name })); setSel(key); if (view !== 'all' && view !== 'manual') setView('manual'); void reloadAll(key); }} />
      )}
      {dlg?.k === 'launch' && <LaunchDialog t={t} game={dlg.g} plan={dlg.plan} onClose={() => setDlg(null)} onLaunch={() => doLaunch(dlg.g, dlg.plan, true)} />}
      {dlg?.k === 'export' && <ExportDialog t={t} tErr={tErr} onClose={() => setDlg(null)} onDone={(title, p) => { setDlg(null); toast('ok', title, p); }} />}
      {dlg?.k === 'import' && <ImportDialog t={t} tErr={tErr} locale={locale} onClose={() => setDlg(null)} onImported={(m) => { setDlg(null); toast('ok', t('importedTitle'), m); void reloadAll(); }} />}
      {dlg?.k === 'settings' && (
        <SettingsDialog t={t} tErr={tErr} lang={lang} setLang={setLang} theme={theme} setTheme={setTheme} info={info} focusStore={dlg.store} onClose={() => setDlg(null)}
          onSaved={() => { setDlg(null); toast('ok', t('foldersSaved')); void reloadAll(); }} />
      )}
      <Confirm spec={confirm} cancelLabel={t('cancel')} onClose={() => setConfirm(null)} />
    </div>
  );
}

